"""Exercise the actual NSIS upgrade UI on the disposable Windows CI desktop."""
import ctypes
from ctypes import wintypes as wt
import os
from pathlib import Path
import subprocess
import sys
import time

# Only address controls belonging to the exact Setup process we just started.
user = ctypes.WinDLL("user32", use_last_error=True)
enum_proc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)


def bind(name, result, *params):
    fn = getattr(user, name)
    fn.restype = result
    fn.argtypes = params
    return fn


windows = bind("EnumWindows", wt.BOOL, enum_proc, wt.LPARAM)
children = bind("EnumChildWindows", wt.BOOL, wt.HWND, enum_proc, wt.LPARAM)
owner = bind("GetWindowThreadProcessId", wt.DWORD, wt.HWND, ctypes.POINTER(wt.DWORD))
visible = bind("IsWindowVisible", wt.BOOL, wt.HWND)
enabled = bind("IsWindowEnabled", wt.BOOL, wt.HWND)
dialog_item = bind("GetDlgItem", wt.HWND, wt.HWND, ctypes.c_int)
send = bind("SendMessageTimeoutW", wt.LPARAM, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM,
            wt.UINT, wt.UINT, ctypes.POINTER(wt.WPARAM))
post = bind("PostMessageW", wt.BOOL, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)


def message(hwnd, code, count=0, buf=0):
    result = wt.WPARAM()
    if not send(hwnd, code, count, buf, 2, 2000, ctypes.byref(result)):
        raise RuntimeError("NSIS not responding")
    return result.value


def label(hwnd):
    buf = ctypes.create_unicode_buffer(256)
    message(hwnd, 0x000D, len(buf), ctypes.addressof(buf))  # WM_GETTEXT
    return buf.value.replace("&", "").strip()


def controls(pid, parent=None):
    found = []

    @enum_proc
    def collect(hwnd, _):
        process = wt.DWORD()
        owner(hwnd, ctypes.byref(process))
        if process.value == pid and visible(hwnd):
            found.append(hwnd)
        return True

    if parent is None:
        windows(collect, 0)
    else:
        children(parent, collect, 0)
    return found


def advance(proc, finish):
    until = time.monotonic() + 30
    while time.monotonic() < until and proc.poll() is None:
        for main in controls(proc.pid):
            button = dialog_item(main, 1)
            if not button or not visible(button) or not enabled(button):
                continue
            if finish:
                boxes = [hwnd for hwnd in controls(proc.pid, main) if label(hwnd) == "Relancer Sentinel"]
                if not boxes:
                    continue
                if len(boxes) != 1 or message(boxes[0], 0x00F0) != 1:  # BM_GETCHECK
                    raise RuntimeError("Relaunch checkbox not selected")
                print("Verified: Relancer Sentinel is checked by default", flush=True)
            elif not any("Bienvenue dans Sentinel" in label(h) for h in controls(proc.pid, main)):
                continue
            if not post(button, 0x00F5, 0, 0):  # BM_CLICK
                raise RuntimeError("Could not advance NSIS")
            return
        time.sleep(0.25)
    raise RuntimeError(f"NSIS page unavailable: finish={finish}, exit={proc.poll()}")


def test_upgrade():
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_OS") != "Windows":
        raise RuntimeError("Only run this on a disposable GitHub Windows VM")
    setup = Path(sys.argv[1]).resolve(strict=True)
    dist = (Path(__file__).resolve().parents[1] / "dist").resolve(strict=True)
    if setup.parent != dist or not setup.match("Sentinel-Setup-*-x64.exe"):
        raise RuntimeError("Unexpected installer")
    with subprocess.Popen([str(setup)], cwd=dist) as proc:
        try:
            advance(proc, finish=False)
            advance(proc, finish=True)
            if proc.wait(timeout=45) != 0:
                raise RuntimeError("Interactive upgrade failed")
        finally:
            if proc.poll() is None:
                proc.terminate()


if __name__ == "__main__":
    test_upgrade()
