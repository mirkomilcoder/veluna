"""Velunaning qulog'i boshidan oxirigacha: `veluna.exe --ear`.

Til yuklanadi va tekshiriladi, keyin haqiqiy odamlarning FLEURS yozuvlari
mikrofon o'rniga (faqat debug yig'ishda, VELUNA_EAR_WAV) beriladi.
"""

import csv
import json
import os
import subprocess
import sys
import tarfile
import threading
import time
import urllib.request
import queue
from pathlib import Path

import numpy
import soundfile

EXE = sys.argv[1]
FLEURS = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/uz_uz/"


def fetch(address, to):
    with urllib.request.urlopen(urllib.request.Request(address, headers={"User-Agent": "veluna"})) as page:
        Path(to).write_bytes(page.read())


def start(wav=None):
    env = dict(os.environ, **({"VELUNA_EAR_WAV": wav} if wav else {}))
    ear = subprocess.Popen([EXE, "--ear", "0"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env, text=True, encoding="utf-8")
    heard = queue.Queue()

    def read():
        for line in ear.stdout:
            heard.put(json.loads(line))
        heard.put(None)

    threading.Thread(target=read, daemon=True).start()
    return ear, heard


def tell(ear, word):
    ear.stdin.write(word + "\n")
    ear.stdin.flush()


def until(heard, kinds, seconds):
    seen, by = [], time.time() + seconds
    while time.time() < by:
        try:
            one = heard.get(timeout=1)
        except queue.Empty:
            continue
        if one is None:
            raise SystemExit(f"quloq to'xtab qoldi: {seen[-3:]}")
        seen.append(one)
        if one["e"] in kinds:
            return one, seen
    raise SystemExit(f"{kinds} kelmadi: {seen[-3:]}")


# Mikrofonsiz kompyuterda qotib qolmaydi, sababini aytadi.
ear, heard = start()
tell(ear, "listen")
one, _ = until(heard, {"failed", "open"}, 30)
print("mikrofonsiz:", one)

began = time.time()
tell(ear, "fetch")
one, seen = until(heard, {"ready", "failed"}, 900)
shares = [each["v"] for each in seen if each["e"] == "fetched"]
print(f"yuklash: {one}, {time.time() - began:.0f} soniya, {len(shares)} ta foiz, oxirgisi {shares[-1:]}")
assert one["e"] == "ready" and shares == sorted(shares)
tell(ear, "quit")
print("chiqdi:", ear.wait(timeout=10))

fetch(FLEURS + "test.tsv", "test.tsv")
fetch(FLEURS + "audio/test.tar.gz", "test.tar.gz")
texts = {row[1]: row[2] for row in csv.reader(open("test.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)}
done = 0
with tarfile.open("test.tar.gz") as pack:
    for item in pack:
        name = Path(item.name).name
        if name not in texts:
            continue
        sound, rate = soundfile.read(pack.extractfile(item), dtype="float32")
        if rate != 16000 or len(sound) > rate * 9:
            continue
        soundfile.write("gap.wav", (sound * 32767).astype(numpy.int16), rate, subtype="PCM_16")
        ear, heard = start(str(Path("gap.wav").resolve()))
        began = time.time()
        tell(ear, "listen")
        until(heard, {"open"}, 20)
        opened = time.time() - began
        one, seen = until(heard, {"said", "silent", "failed"}, 60)
        parts = sum(each["e"] == "part" for each in seen)
        levels = [each["v"] for each in seen if each["e"] == "level"]
        after = time.time() - began - len(sound) / rate
        print(f"- aytilgan: {texts[name]}\n  eshitgan: {one}\n  {parts} ta oraliq, balandlik {min(levels):.2f}-{max(levels):.2f}, "
              f"mikrofon {opened * 1000:.0f} ms, gapdan keyin {after:.1f} s")
        assert one["e"] == "said" and parts > 1
        tell(ear, "quit")
        ear.wait(timeout=10)
        done += 1
        if done == 6:
            break
print("Quloq ishladi")
