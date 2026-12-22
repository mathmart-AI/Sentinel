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


class PageChanged(Exception):
    """A control disappeared while NSIS switched pages."""


def message(hwnd, code, count=0, buf=0):
    result = wt.WPARAM()
    ctypes.set_last_error(0)
    if not send(hwnd, code, count, buf, 2, 2000, ctypes.byref(result)):
        error = ctypes.get_last_error()
        if error == 1400 or not visible(hwnd):  # ERROR_INVALID_WINDOW_HANDLE
            raise PageChanged
        raise RuntimeError(f"NSIS not responding: message={code:#x}, error={error}")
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


def advance(proc, finish, decline=False):
    until = time.monotonic() + 30
    last_button = None
    ready = None
    while time.monotonic() < until and proc.poll() is None:
        for main in controls(proc.pid):
            button = dialog_item(main, 1)
            if not enabled(main) or not button or not visible(button) or not enabled(button):
                continue
            try:
                # The default button survives the transition; the old page's
                # controls do not. Wait for the final button before reading them.
                last_button = label(button)
                state = (main, button, last_button)
                if ready != state:
                    ready = state
                    continue
                if finish:
                    if last_button != "Terminer":
                        continue
                    boxes = [h for h in controls(proc.pid, main) if label(h) == "Relancer Sentinel"]
                    if not boxes:
                        continue
                    if len(boxes) != 1 or message(boxes[0], 0x00F0) != 1:  # BM_GETCHECK
                        raise RuntimeError("Relaunch checkbox not selected")
                    print("Verified: Relancer Sentinel is checked by default", flush=True)
                    if decline:
                        message(boxes[0], 0x00F5)  # BM_CLICK
                        if message(boxes[0], 0x00F0) != 0:
                            raise RuntimeError("Could not uncheck Relancer Sentinel")
                elif not last_button.startswith("Suivant") or not any(
                    "Bienvenue dans Sentinel" in label(h) for h in controls(proc.pid, main)
                ):
                    continue
            except PageChanged:
                ready = None
                continue
            # BM_CLICK can be lost when a CI dialog lacks focus. Notify the
            # verified Setup dialog of its enabled default button's click.
            if not post(main, 0x0111, 1, button):  # WM_COMMAND, IDOK + BN_CLICKED
                raise RuntimeError("Could not advance NSIS")
            print(f"Requested NSIS action: {last_button}", flush=True)
            if not finish:
                # Require the welcome page to disappear; never blindly click
                # again on the same button shared with the finish page.
                while time.monotonic() < until and proc.poll() is None:
                    time.sleep(0.1)
                    try:
                        if not any("Bienvenue dans Sentinel" in label(h) for h in controls(proc.pid, main)):
                            break
                    except PageChanged:
                        continue
                else:
                    raise RuntimeError(f"NSIS did not leave the welcome page: exit={proc.poll()}")
            return
        time.sleep(0.25)
    raise RuntimeError(f"NSIS page unavailable: finish={finish}, button={last_button!r}, exit={proc.poll()}")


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
            advance(proc, finish=True, decline=sys.argv[2:] == ["--decline-relaunch"])
            if proc.wait(timeout=45) != 0:
                raise RuntimeError("Interactive upgrade failed")
        finally:
            if proc.poll() is None:
                proc.terminate()


if __name__ == "__main__":
    test_upgrade()
