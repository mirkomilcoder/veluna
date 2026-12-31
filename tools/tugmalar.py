"""Win+S va Win tugmasi: haqiqiy Windowsda, haqiqiy Veluna bilan.

Har bir uslubda (qidiruv, Launchpad, ikkalasi) Win+S bosiladi va oyna
chiqqani, yana bosilganda yopilgani tekshiriladi. Qidiruv jarayoni majburan
to'xtatilsa, Veluna uni o'zi qaytarishi kerak.

    python tools/tugmalar.py target/release/veluna.exe
"""

import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

user32 = ctypes.windll.user32
user32.FindWindowW.restype = ctypes.c_void_p
user32.IsWindowVisible.argtypes = [ctypes.c_void_p]
WIN, S, UP = 0x5B, 0x53, 2


def press(*keys):
    for key in keys:
        user32.keybd_event(key, 0, 0, 0)
        time.sleep(0.05)
    for key in reversed(keys):
        user32.keybd_event(key, 0, UP, 0)
        time.sleep(0.05)


def window():
    return user32.FindWindowW("VelunaSearchWindow", None)


def shown():
    found = window()
    return bool(found and user32.IsWindowVisible(found))


def width():
    area = (ctypes.c_long * 4)()
    user32.GetWindowRect(ctypes.c_void_p(window()), area)
    return area[2] - area[0]


def wait(wanted, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if shown() == wanted:
            return True
        time.sleep(0.1)
    return False


def main():
    exe = Path(sys.argv[1]).resolve()
    os.environ["APPDATA"] = tempfile.mkdtemp()
    config = Path(os.environ["APPDATA"]) / "Veluna" / "config.json"
    config.parent.mkdir(parents=True)
    bad = []

    def say(name, good):
        print(f"{'ISHLADI' if good else 'ISHLAMADI':10} {name}", flush=True)
        if not good:
            bad.append(name)

    for style in ("spotlight", "both", "launchpad"):
        config.write_text(json.dumps({"checkUpdates": False, "liveWallpaper": False, "search": {"enabled": True, "style": style}}), "utf-8")
        dock = subprocess.Popen([str(exe)])
        try:
            for _ in range(60):
                time.sleep(1)
                if window():
                    break
            time.sleep(12)
            press(WIN, S)
            say(f"{style}: Win+S ochadi", wait(True, 4))
            # Butun ekran emas, qidiruv oynasi bo'lsin.
            say(f"{style}: bu qidiruv, Launchpad emas", width() < user32.GetSystemMetrics(0) * 0.8)
            time.sleep(1)
            press(WIN, S)
            say(f"{style}: Win+S yopadi", wait(False, 4))
            if style == "both":
                # Ilgak yangilanadigan vaqtdan keyin ham ishlasin.
                time.sleep(45)
                press(WIN, S)
                say("both: 45 soniyadan keyin ham", wait(True, 4))
                press(WIN, S)
                wait(False, 4)
                pid = ctypes.c_ulong()
                user32.GetWindowThreadProcessId(ctypes.c_void_p(window()), ctypes.byref(pid))
                subprocess.run(["taskkill", "/F", "/PID", str(pid.value)], check=False)
                for _ in range(80):
                    time.sleep(1)
                    if window():
                        break
                time.sleep(5)
                press(WIN, S)
                say("both: qidiruv to'xtab qolgandan keyin", wait(True, 4))
        finally:
            subprocess.run(["taskkill", "/F", "/IM", exe.name], check=False, capture_output=True)
            time.sleep(4)
    print("\nHammasi ishladi" if not bad else f"\nIshlamadi: {', '.join(bad)}")
    sys.exit(bool(bad))


main()
