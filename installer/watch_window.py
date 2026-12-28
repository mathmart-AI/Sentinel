"""Restore the installed GitHub edition from its own notification window on CI."""
import ctypes
from ctypes import wintypes as wt
import os
from pathlib import Path
import subprocess
import time
import winreg

from test_upgrade import bind, controls, label, owner, post, visible

find = bind("FindWindowW", wt.HWND, wt.LPCWSTR, wt.LPCWSTR)
iconic = bind("IsIconic", wt.BOOL, wt.HWND)
show = bind("ShowWindowAsync", wt.BOOL, wt.HWND, ctypes.c_int)
PREFERENCES = r"Software\SentinelMaintenance"
OPTION = "WatchOptionsV1"


def check_window(proc):
    def ours(hwnd):
        pid = wt.DWORD()
        return hwnd and owner(hwnd, ctypes.byref(pid)) and pid.value == proc.pid and proc.poll() is None

    def wait(read, description):
        until = time.monotonic() + 30
        while time.monotonic() < until and proc.poll() is None:
            value = read()
            if value:
                return value
            time.sleep(0.1)
        raise RuntimeError(f"Missing {description} (process exit: {proc.poll()})")

    main = wait(lambda: next((h for h in controls(proc.pid)
                               if "Maintenance Windows" in label(h)), None), "main window")
    tray = wait(lambda: find("Sentinel.Tray.1", None), "notification window")
    if not ours(tray) or visible(tray):
        raise RuntimeError("Unexpected tray window")
    if not ours(main) or not show(main, 6):  # SW_MINIMIZE
        raise RuntimeError("Failed to minimize")
    wait(lambda: ours(main) and iconic(main), "minimized state")
    # Simulate the shell's version 4 callback (icon 1, NIN_SELECT) for
    # this instance only; never send keystrokes or events to Explorer.
    if not ours(tray) or not post(tray, 0x8000 + 21, 0, (1 << 16) | 0x400):
        raise RuntimeError("Tray selection failed")
    wait(lambda: ours(main) and visible(main) and not iconic(main), "tray restore")
    if not ours(main) or not post(main, 0x10, 0, 0) or proc.wait(timeout=20) != 0:
        raise RuntimeError("Normal close failed")
    print("Verified: installed application, tray callback, restore and clean exit")


def run():
    if os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("RUNNER_ENVIRONMENT") != "github-hosted":
        raise RuntimeError("Disposable hosted Windows runner required")
    app = Path(os.environ["ProgramFiles"]) / "Sentinel Maintenance" / "Sentinel.exe"
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, PREFERENCES, 0,
                            winreg.KEY_QUERY_VALUE | winreg.KEY_SET_VALUE) as key:
        try:
            winreg.QueryValueEx(key, OPTION)
        except FileNotFoundError:
            pass
        else:
            raise RuntimeError("Refusing to overwrite an existing preference")
        # Enable fixed drive readings and notification icon only.
        sample = (10 << 8) | 6
        winreg.SetValueEx(key, OPTION, 0, winreg.REG_DWORD, sample)
        try:
            with subprocess.Popen([str(app)]) as proc:
                try:
                    check_window(proc)
                finally:
                    if proc.poll() is None:
                        proc.terminate()
            if winreg.QueryValueEx(key, OPTION) != (sample, winreg.REG_DWORD):
                raise RuntimeError("Unexpected change to preferences")
        finally:
            winreg.DeleteValue(key, OPTION)


if __name__ == "__main__":
    run()
