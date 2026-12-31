"""Har bir sozlama haqiqatan ishlaydimi: haqiqiy Windowsda, haqiqiy Veluna.

Veluna bo'sh sozlama bilan ochiladi. Keyin sozlamalar bittadan o'zgartiriladi,
ekranning suratlari solishtiriladi va jadval chiqadi. Ko'rinmaydigan sozlamalar
(tovush, internet, qo'shiq kerak bo'ladiganlar) alohida aytiladi.

    python tools/sozlamalar.py target/release/veluna.exe natija
"""

import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from PIL import Image, ImageChops, ImageGrab

user32 = ctypes.windll.user32
user32.FindWindowW.restype = ctypes.c_void_p
user32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p]

# Nomi, yangi qiymati, qayerda ko'rinishi kerak: tepa panel, dock yoki hammasi.
SINOV = [
    ("language", "uz", "tepa"),
    ("language", "ru", "tepa"),
    ("appearance", "light", "dock"),
    ("appearance", "dark", "dock"),
    ("appearance", "frosted", "dock"),
    ("appearance", "clear", "dock"),
    ("menuBarAppearance", "dark", "tepa"),
    ("iconSize", 64, "dock"),
    ("iconTiles", False, "dock"),
    ("iconTileStyle", "light", "dock"),
    ("iconTileStyle", "dark", "dock"),
    ("iconTileStyle", "tinted", "dock"),
    ("iconTileScale", 118, "dock"),
    ("explorerIcon", "native", "dock"),
    ("startIcon", "tile", "dock"),
    ("dockDensity", "compact", "dock"),
    ("dockDensity", "spacious", "dock"),
    ("dockEdgeGap", 30, "dock"),
    ("dockPosition", "left", "hammasi"),
    ("showStart", False, "dock"),
    ("showTrash", False, "dock"),
    ("showDownloads", False, "dock"),
    ("pinExplorer", False, "dock"),
    ("separatePinned", False, "dock"),
    ("showIndicators", False, "dock"),
    ("dockClock", True, "dock"),
    ("weather", False, "dock"),
    ("weatherStyle", "glass", "dock"),
    ("weatherCompact", True, "dock"),
    ("dockSystemMonitor", True, "dock"),
    ("dockShelf", True, "dock"),
    ("dockStatus", True, "dock"),
    ("companion", True, "hammasi"),
    ("menuBar", False, "tepa"),
    ("menuBarExtras", True, "tepa"),
    ("menuBarNotifications", True, "tepa"),
    ("menuBarSystemMonitor", True, "tepa"),
    ("menuBarCircle", False, "tepa"),
    ("menuBarIcon", "ring", "tepa"),
    ("menuBarIsland", False, "tepa"),
    ("menuBarIslandStyle", "bubble", "tepa"),
    ("menuBarIslandPosition", "left", "tepa"),
    ("menuBarIslandPosition", "right", "tepa"),
    ("menuBarIconSize", 18, "tepa"),
    ("menuBarIconSpacing", 28, "tepa"),
    ("menuBarClockFormat", "time", "tepa"),
    ("menuBarClockSize", 16, "tepa"),
    ("menuBarQuote", True, "tepa"),
    ("menuBarAutoHide", True, "tepa"),
    ("liveWallpaper", False, "hammasi"),
    ("liveWallpaperWorld", "emerald", "hammasi"),
]


def config_path():
    return Path(os.environ["APPDATA"]) / "Veluna" / "config.json"


def tell():
    window = user32.FindWindowW("VelunaWindow", None)
    message = user32.RegisterWindowMessageW("Veluna.ConfigChanged")
    return bool(window) and bool(user32.PostMessageW(window, message, None, None))


def put(change):
    path = config_path()
    config = json.loads(path.read_text("utf-8"))
    before = {name: config.get(name) for name in change}
    # Yozilmagan sozlama o'z holiga qaytadi.
    for name, value in change.items():
        if value is None:
            config.pop(name, None)
        else:
            config[name] = value
    path.write_text(json.dumps(config, ensure_ascii=False), "utf-8")
    if not tell():
        raise SystemExit("Veluna'ning oynasi topilmadi")
    return before


def shot():
    return ImageGrab.grab(all_screens=False).convert("L")


def zone(image, where):
    width, height = image.size
    if where == "tepa":
        return image.crop((0, 0, width, 60))
    if where == "dock":
        return image.crop((0, height - 170, width, height))
    return image


def calm(where, count=4):
    """Bir necha surat: fonning o'zi qanchalik qimirlashi ham bilinadi."""
    shots = []
    for _ in range(count):
        shots.append(zone(shot(), where))
        time.sleep(0.35)
    return shots


def differs(before, after):
    """Eng o'xshash juftlik farqi: qimirlaydigan fon farq hisoblanmaydi."""
    best = None
    for a in before:
        for b in after:
            changed = ImageChops.difference(a, b).point(lambda v: 255 if v > 14 else 0)
            share = changed.histogram()[255] / (a.width * a.height)
            best = share if best is None else min(best, share)
    return best


def main():
    exe, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    os.environ["APPDATA"] = tempfile.mkdtemp()
    base = {"quotes": ["Bugun zo'r kun"], "checkUpdates": False, "smartHide": False, "autoHide": False}
    living = "--jonli" in sys.argv
    base["liveWallpaper"] = living
    config_path().parent.mkdir(parents=True)
    config_path().write_text(json.dumps(base), "utf-8")
    dock = subprocess.Popen([str(exe)])
    try:
        for _ in range(60):
            time.sleep(1)
            if user32.FindWindowW("VelunaWindow", None):
                break
        time.sleep(25)
        # Faylda hamma maydon bo'lsin.
        rows, dead = [], []
        for name, value, where in SINOV:
            if living and name == "liveWallpaper":
                continue
            before = calm(where)
            noise = differs(before[:2], before[2:])
            old = put({name: value})
            time.sleep(2.2)
            after = calm(where)
            share = differs(before, after)
            works = share > max(noise * 2.0, 0.0004)
            rows.append((name, value, share, noise, works))
            if not works:
                dead.append(f"{name}={value}")
            after[-1].save(out / f"{name}-{value}.png")
            put(old)
            time.sleep(1.8)
            print(f"{'ISHLADI' if works else 'KORINMADI':10} {name}={value}  {share:.4%} (fon {noise:.4%})", flush=True)
            if dock.poll() is not None:
                raise SystemExit(f"Veluna yopilib qoldi: {name}={value}, kod {dock.returncode}")
        print(f"\n{len(rows) - len(dead)}/{len(rows)} ishladi. Ko'rinmagani: {', '.join(dead) or 'yoq'}")
    finally:
        dock.kill()


main()
