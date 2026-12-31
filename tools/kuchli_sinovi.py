"""Kuchli tinglash: whisper.cpp va o'zbekcha Whisper haqiqiy Windowsda.

Fayllarning hajmi va sha256 si, 60 ta emas, 20 ta FLEURS gapida xatosi va
necha soniyada javob berishi. Yengili (Vosk) bilan yonma-yon.
"""

import csv
import hashlib
import json
import re
import subprocess
import sys
import tarfile
import time
import urllib.parse
import urllib.request
import uuid
import zipfile
from pathlib import Path

import numpy
import soundfile

FLEURS = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/uz_uz/"
MODELLAR = ["jurabeka/uzbek_stt_v1.cpp", *sys.argv[1:]]


def ol(manzil):
    return urllib.request.urlopen(urllib.request.Request(manzil, headers={"User-Agent": "veluna"}), timeout=60)


def yukla(manzil, nom):
    hisob, hajm = hashlib.sha256(), 0
    with ol(manzil) as sahifa, open(nom, "wb") as fayl:
        while bolak := sahifa.read(1 << 20):
            hisob.update(bolak)
            hajm += len(bolak)
            fayl.write(bolak)
    print(f"{nom}: {hajm} bayt, sha256 {hisob.hexdigest()}\n  {manzil}", flush=True)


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


zip_ = None
for reliz in json.load(ol("https://api.github.com/repos/ggml-org/whisper.cpp/releases?per_page=30")):
    nomlar = {fayl["name"]: fayl for fayl in reliz["assets"]}
    print("whisper.cpp", reliz["tag_name"], [(nom, fayl["size"]) for nom, fayl in nomlar.items() if "x64" in nom or "vulkan" in nom.lower()])
    zip_ = zip_ or nomlar.get("whisper-bin-x64.zip")
    if zip_:
        break
yukla(zip_["browser_download_url"], "whisper.zip")
zipfile.ZipFile("whisper.zip").extractall("whisper")
for fayl in sorted(Path("whisper").rglob("*")):
    if fayl.is_file():
        print("  ", fayl, fayl.stat().st_size)
server = next(Path("whisper").rglob("whisper-server.exe"))

yukla(FLEURS + "test.tsv", "test.tsv")
yukla(FLEURS + "audio/test.tar.gz", "test.tar.gz")
texts = {row[1]: row[2] for row in csv.reader(open("test.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)}
gaplar = []
with tarfile.open("test.tar.gz") as pack:
    for item in pack:
        name = Path(item.name).name
        if name in texts and len(gaplar) < 20:
            sound, rate = soundfile.read(pack.extractfile(item), dtype="float32")
            if len(sound) < rate * 10:
                gaplar.append((sound, texts[name]))

for repo in MODELLAR:
    ichi = json.load(ol(f"https://huggingface.co/api/models/{repo}/tree/main?recursive=true"))
    for fayl in ichi:
        print("  ", repo, fayl["path"], fayl.get("size"), (fayl.get("lfs") or {}).get("oid", ""))
    nomzod = [fayl["path"] for fayl in ichi if fayl["path"].endswith(".bin") and "q" in fayl["path"].lower()]
    if not nomzod:
        continue
    for tanlangan in nomzod[:2]:
        yukla(f"https://huggingface.co/{repo}/resolve/main/{urllib.parse.quote(tanlangan)}", "model.bin")
        for usul in (["-ac", "768"], ["-ac", "512"]):
            jarayon = subprocess.Popen(
                [str(server), "-m", "model.bin", "--host", "127.0.0.1", "--port", "8178", "-l", "uz", "-t", "4", "-nt", *usul],
                stdout=subprocess.DEVNULL, stderr=open("server.log", "w"),
            )
            boshi = time.time()
            while time.time() - boshi < 90:
                try:
                    urllib.request.urlopen("http://127.0.0.1:8178/", timeout=2).read()
                    break
                except Exception:
                    time.sleep(0.3)
            print(f"\n{tanlangan} {usul}: {time.time() - boshi:.1f} soniyada ochildi")
            xato = jami = 0
            vaqt = uzun = 0.0
            for son, (sound, matn) in enumerate(gaplar):
                soundfile.write("g.wav", (sound * 32767).astype(numpy.int16), 16000, subtype="PCM_16")
                chegara = uuid.uuid4().hex
                tana = b"".join(
                    [f"--{chegara}\r\nContent-Disposition: form-data; name=\"{nom}\"\r\n\r\n{qiymat}\r\n".encode() for nom, qiymat in
                     (("response_format", "json"), ("temperature", "0.0"), ("temperature_inc", "0.0"), ("language", "uz"))]
                    + [f"--{chegara}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"g.wav\"\r\nContent-Type: audio/wav\r\n\r\n".encode(),
                       Path("g.wav").read_bytes(), f"\r\n--{chegara}--\r\n".encode()]
                )
                boshi = time.time()
                try:
                    javob = urllib.request.urlopen(urllib.request.Request(
                        "http://127.0.0.1:8178/inference", data=tana,
                        headers={"Content-Type": f"multipart/form-data; boundary={chegara}"}), timeout=120).read()
                except Exception as sabab:
                    print("  xato:", sabab)
                    break
                ketdi = time.time() - boshi
                eshitgan = json.loads(javob).get("text", "").strip()
                slip = slips(plain(matn), plain(eshitgan))
                xato, jami = xato + slip, jami + len(plain(matn))
                vaqt, uzun = vaqt + ketdi, uzun + len(sound) / 16000
                if son < 6:
                    print(f"- {matn}\n  {eshitgan}  ({slip}/{len(plain(matn))}, {len(sound) / 16000:.1f} s gap, {ketdi:.1f} s javob)")
            if jami:
                print(f"= so'zlarning {xato / jami:.1%} xato, o'rtacha {vaqt / len(gaplar):.1f} s javob ({uzun / len(gaplar):.1f} s gap)", flush=True)
            jarayon.kill()
            jarayon.wait()
            print("  ", Path("server.log").read_text(errors="replace")[-300:].replace("\n", " | "))
