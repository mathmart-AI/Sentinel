"""Verify the actual Sentinel window and persisted samples only on GitHub's throwaway VM."""
import ctypes as c
from ctypes import wintypes as w
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import time


def check(ok, reason):
    if not ok:
        raise RuntimeError(reason)


check(os.name == "nt" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
      and os.environ.get("GITHUB_REF") == "refs/heads/codex/test-63-window"
      and os.environ.get("GITHUB_REPOSITORY") == "mathmart-AI/Sentinel",
      "Only on the dedicated disposable Windows runner")
from test_upgrade import bind, controls, owner, post, send

caption = bind("GetWindowTextW", c.c_int, w.HWND, w.LPWSTR, c.c_int)
is_minimized = bind("IsIconic", w.BOOL, w.HWND)
set_show = bind("ShowWindowAsync", w.BOOL, w.HWND, c.c_int)
dpi = bind("GetDpiForWindow", w.UINT, w.HWND)
rect = bind("GetClientRect", w.BOOL, w.HWND, c.POINTER(w.RECT))
bind("SetProcessDPIAware", w.BOOL)()
folder = Path(os.environ["LOCALAPPDATA"]) / "SentinelMaintenance" / "Activite-v1"
exe = Path(os.environ["ProgramFiles"]) / "Sentinel Maintenance" / "Sentinel.exe"
check(not folder.exists(), "Existing activity records; stop")
check(exe.is_file(), "Missing program")


def wait_for(predicate, seconds, why):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := predicate():
            return result
        time.sleep(0.25)
    raise RuntimeError(why)


def window(proc):
    # Window creation can precede the first frame and the message pump.
    # Read the top-level caption, then wait for a responsive app before input.
    check(proc.poll() is None, "Sentinel exited before its window was ready")
    title = c.create_unicode_buffer(256)
    for h in controls(proc.pid):
        if not caption(h, title, len(title)) or title.value != "Sentinel   ·   Maintenance Windows":
            continue
        valid(proc, h)
        reply = w.WPARAM()
        if send(h, 0, 0, 0, 2, 500, c.byref(reply)):  # WM_NULL, SMTO_ABORTIFHUNG
            return h
    return None


def valid(proc, h):
    pid = w.DWORD()
    check(proc.poll() is None and owner(h, c.byref(pid)) and pid.value == proc.pid,
          "Sentinel window unavailable")


def client(proc, h):
    valid(proc, h)
    scale = dpi(h) / 96
    bounds = w.RECT()
    check(rect(h, c.byref(bounds)) and 0.9 <= scale <= 2, "Unexpected DPI")
    check(bounds.right >= 880 * scale - 2 and bounds.bottom >= 580 * scale - 2, "Small client")
    return scale, bounds.bottom / scale < 750


def click(proc, h, x, y):
    scale, _ = client(proc, h)
    coords = round(x * scale) | (round(y * scale) << 16)
    # See installed_window_navigation_layout for both menu densities.
    # No global input or cursor control. Only target this app's own window.
    for event, flags in [(0x0200, 0), (0x0201, 1), (0x0202, 0)]:
        valid(proc, h)
        check(post(h, event, flags, coords), "Button event failed")
        time.sleep(0.12)
    time.sleep(1.3)


def records():
    data = [json.loads(p.read_bytes()) for p in folder.glob("periode-???.json")]
    return (sum(b["elapsed_ms"] for b in data),
            sum(len(b["apps"]) for b in data),
            max((b["last"] for b in data), default=0))


def signatures():
    return sorted(sha256(p.read_bytes()).digest() for p in folder.glob("periode-???.json"))


def close(proc, h):
    valid(proc, h)
    check(post(h, 0x0010, 0, 0), "Could not close")
    check(proc.wait(timeout=20) == 0, "Sentinel did not exit cleanly")


def exercise():
    with subprocess.Popen([str(exe)]) as proc:
        try:
            h = wait_for(lambda: window(proc), 25, "No Sentinel window")
            time.sleep(4)
            _, compact = client(proc, h)
            click(proc, h, 87, 74 if compact else 124)  # Vue d’ensemble
            click(proc, h, 375, 416)   # Direct shortcut without recording
            time.sleep(3)
            check(not signatures(), "Unexpected automatic persistence")
            click(proc, h, 316, 207)   # Activer le suivi 7 j
            wait_for(lambda: signatures(), 30, "Tracking did not start")
            print("Dashboard shortcut, manual start and initial write confirmed.", flush=True)
            valid(proc, h)
            check(set_show(h, 6), "Cannot minimize")
            wait_for(lambda: is_minimized(h), 5, "Not minimized")
            baseline = records()[0]
            start = time.monotonic()
            while time.monotonic() - start < 77:
                valid(proc, h)
                check(is_minimized(h), "Window restored unexpectedly")
                time.sleep(1)
            elapsed, groups, last = records()
            print(f"While minimized: {elapsed - baseline} ms additional persisted observations; "
                  f"{groups} group entries. No names or IDs.", flush=True)
            check(elapsed - baseline >= 25000 and groups > 0 and abs(time.time() - last) < 70,
                  "No observations persisted while minimized")
            check(set_show(h, 9), "Cannot restore")
            wait_for(lambda: not is_minimized(h), 5, "Not restored")
            time.sleep(7)
            close(proc, h)
            total = records()[0]
            check(total > elapsed, "Last interval missing after close")
            print(f"Restored and closed normally. Observed: {total} ms.", flush=True)
        finally:
            if proc.poll() is None:
                proc.terminate()
    prior = signatures()
    with subprocess.Popen([str(exe)]) as proc:
        try:
            h = wait_for(lambda: window(proc), 25, "No relaunched window")
            time.sleep(4)
            _, compact = client(proc, h)
            click(proc, h, 87, 159 if compact else 234)  # Moniteur
            click(proc, h, 330, 149)
            time.sleep(4)
            click(proc, h, 480, 159)  # browse 7 days; do not activate
            time.sleep(9)
            close(proc, h)
            check(prior and prior == signatures(), "Tracking resumed or data changed on reopen")
            print("Records preserved without automatic restart. No activity records uploaded.")
        finally:
            if proc.poll() is None:
                proc.terminate()


if __name__ == "__main__":
    exercise()
