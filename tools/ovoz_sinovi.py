"""O'zbekcha tinglash modeli qanchalik aniq: haqiqiy odamlar ovozida.

Vosk'ning kichik o'zbekcha modeli yuklanadi (hajmi va sha256 si chiqadi),
keyin FLEURS to'plamidagi yozuvlar tanitilib, xato ulushi hisoblanadi.
"""

import csv
import hashlib
import json
import re
import tarfile
import time
import urllib.request
import wave
import zipfile
from pathlib import Path

import numpy
import soundfile
from vosk import KaldiRecognizer, Model, SetLogLevel

MODEL = "vosk-model-small-uz-0.22"
FLEURS = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/uz_uz/"
HOW_MANY = 60


def fetch(address, to):
    with urllib.request.urlopen(urllib.request.Request(address, headers={"User-Agent": "veluna"})) as page:
        Path(to).write_bytes(page.read())
    data = Path(to).read_bytes()
    print(f"{to}: {len(data)} bayt, sha256 {hashlib.sha256(data).hexdigest()}", flush=True)


def plain(text):
    text = re.sub("[’‘ʻʼ`´']", "", text.lower())
    return re.sub(r"[^\w ]", " ", text).split()


def slips(said, heard):
    row = list(range(len(heard) + 1))
    for i, a in enumerate(said, 1):
        before, row[0] = row[0], i
        for j, b in enumerate(heard, 1):
            before, row[j] = row[j], min(row[j] + 1, row[j - 1] + 1, before + (a != b))
    return row[-1]


fetch(f"https://alphacephei.com/vosk/models/{MODEL}.zip", "model.zip")
zipfile.ZipFile("model.zip").extractall()
print("fayllar:", sorted(str(p.relative_to(MODEL)) for p in Path(MODEL).rglob("*") if p.is_file()))
SetLogLevel(-1)
began = time.time()
model = Model(MODEL)
print(f"model {time.time() - began:.1f} soniyada ochildi")
for word in ("veluna", "hey", "yutub", "youtube", "telegram", "och", "taymer", "daqiqa", "musiqa", "ovozni", "chrome", "xrom"):
    print(f"  lug'atda {word}: {model.vosk_model_find_word(word)}")

fetch(FLEURS + "test.tsv", "test.tsv")
fetch(FLEURS + "audio/test.tar.gz", "test.tar.gz")
texts = {row[1]: row[2] for row in csv.reader(open("test.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)}
wrong = total = done = 0
heard_for = spent = 0.0
with tarfile.open("test.tar.gz") as pack:
    for item in pack:
        name = Path(item.name).name
        if name not in texts or done >= HOW_MANY:
            continue
        sound, rate = soundfile.read(pack.extractfile(item), dtype="float32")
        listener = KaldiRecognizer(model, rate)
        began = time.time()
        listener.AcceptWaveform((sound * 32767).astype(numpy.int16).tobytes())
        heard = json.loads(listener.FinalResult())["text"]
        spent += time.time() - began
        heard_for += len(sound) / rate
        said = plain(texts[name])
        slip = slips(said, plain(heard))
        wrong, total, done = wrong + slip, total + len(said), done + 1
        if done <= 12:
            print(f"- aytilgan: {' '.join(said)}\n  eshitgan: {heard}  ({slip}/{len(said)})")
print(f"\n{done} yozuv: so'zlarning {wrong / total:.1%} xato, {heard_for / spent:.1f} barobar tez")
