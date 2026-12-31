"""Velunaning qulog'i boshidan oxirigacha: `veluna.exe --ear`.

Til yuklanadi va tekshiriladi, keyin haqiqiy odamlarning FLEURS yozuvlari
mikrofon o'rniga (faqat debug yig'ishda, VELUNA_EAR_WAV) beriladi.
"""

import atexit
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
sys.stdout.reconfigure(line_buffering=True)
OCHIQ = []
# Xato chiqsa ham hech bir jarayon qolmaydi: ish cheksiz kutib turmasin.
atexit.register(lambda: [bir.kill() for bir in OCHIQ if bir.poll() is None])
FLEURS = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/uz_uz/"


def fetch(address, to):
    with urllib.request.urlopen(urllib.request.Request(address, headers={"User-Agent": "veluna"})) as page:
        Path(to).write_bytes(page.read())


def start(wav=None):
    env = dict(os.environ, **({"VELUNA_EAR_WAV": wav} if wav else {}))
    ear = subprocess.Popen([EXE, "--ear", "0"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env, text=True, encoding="utf-8")
    OCHIQ.append(ear)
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
gaplar = []
with tarfile.open("test.tar.gz") as pack:
    for item in pack:
        if len(gaplar) == 6:
            break
        name = Path(item.name).name
        if name not in texts:
            continue
        sound, rate = soundfile.read(pack.extractfile(item), dtype="float32")
        if rate == 16000 and len(sound) < rate * 9:
            gaplar.append(((sound * 32767).astype(numpy.int16), texts[name]))


def yoz(nom, tovush):
    soundfile.write(nom, tovush, 16000, subtype="PCM_16")
    return str(Path(nom).resolve())


def eshit(tovush, *buyruqlar):
    """Bitta gapni eshitadi, qancha kutganini aytadi."""
    ear, heard = start(yoz("gap.wav", tovush))
    for buyruq in buyruqlar:
        tell(ear, buyruq)
    began = time.time()
    tell(ear, "listen")
    until(heard, {"open"}, 20)
    one, seen = until(heard, {"said", "silent", "failed"}, 90)
    after = time.time() - began - len(tovush) / 16000
    tell(ear, "quit")
    ear.wait(timeout=10)
    return one, seen, after


for tovush, matn in gaplar:
    one, seen, after = eshit(tovush)
    parts = sum(each["e"] == "part" for each in seen)
    print(f"- aytilgan: {matn}\n  eshitgan: {one}  ({parts} ta oraliq, gapdan keyin {after:.1f} s)")
    assert one["e"] == "said" and parts > 1

# Sozlash va chaqiruv: gaplarni sun'iy ovozlar aytadi. O'zbekchasi yo'q, turkchasi
# eng yaqini, shuning uchun yozuvi turkcha. Begona italyancha gapiradi.
from piper_tts import PiperVoice, SynthesisConfig

PIPER = "https://huggingface.co/rhasspy/piper-voices/resolve/main/"
ovozlar = {}
for kim, joyi in (("egasi", "tr/tr_TR/dfki/medium/tr_TR-dfki-medium"), ("begona", "it/it_IT/paola/medium/it_IT-paola-medium")):
    for oxiri in (".onnx", ".onnx.json"):
        fetch(f"{PIPER}{joyi}{oxiri}", f"{kim}{oxiri}")
    ovozlar[kim] = PiperVoice.load(f"{kim}.onnx")


def ayt(kim, gap, tezlik=1.0):
    bolaklar = list(ovozlar[kim].synthesize(gap, SynthesisConfig(length_scale=tezlik)))
    tovush = numpy.concatenate([bir.audio_int16_array for bir in bolaklar]).astype(numpy.float32)
    eski = bolaklar[0].sample_rate
    joy = numpy.arange(int(len(tovush) * 16000 / eski)) * eski / 16000
    # Quyi chastotalar qoladi: 16000 ga o'tganda shovqin chiqmaydi.
    tovush = numpy.convolve(tovush, numpy.hanning(5) / numpy.hanning(5).sum(), "same")
    return numpy.interp(joy, numpy.arange(len(tovush)), tovush).astype(numpy.int16)


jim = lambda soniya: numpy.random.default_rng(1).integers(-12, 12, int(16000 * soniya)).astype(numpy.int16)
DARSLAR = ["Veluna!", "Salom Veluna!", "Veluna, soat neça?", "Veluna, yutubni oç!", "Yutubni oç, Veluna!"]
XATO = []


def orgat(nom, gaplar):
    ear, heard = start(yoz("orgat.wav", numpy.concatenate([jim(1.0), *[bolak for gap in gaplar + gaplar for bolak in (gap, jim(2.2))]])))
    tell(ear, "teach")
    # Gap ikki marta aylanadi: odam ham o'tmaganini qayta aytadi.
    seen, by = [], time.time() + 120
    while time.time() < by and not (seen and seen[-1]["e"] in ("learned", "failed", "silent")):
        try:
            seen.append(heard.get(timeout=1) or {"e": "failed", "why": "to'xtab qoldi"})
        except queue.Empty:
            pass
    one = seen[-1]
    print(f"{nom}:", [each for each in seen if each["e"] != "level"])
    tell(ear, "quit")
    ear.wait(timeout=10)
    xotira = Path(os.environ["LOCALAPPDATA"]) / "Veluna/voice/name.json"
    print("  eslab qolgani:", xotira.read_text(encoding="utf-8") if xotira.exists() else None)
    if one != {"e": "learned", "owner": True}:
        XATO.append(nom)
    return seen


sekin = 1.15
darslar = [ayt("egasi", gap, sekin) for gap in DARSLAR]
for gap, tovush in zip(DARSLAR, darslar):
    print(f"  {gap} -> {eshit(tovush)[0]}")
# Boshqa gap aytildi: hisobga olinmaydi, yana so'raladi.
notogri = [ayt("egasi", "Bugun havo qanday?", sekin), ayt("egasi", "Hey Malika!", sekin)]
seen = orgat("o'rgatish, avval boshqa gaplar", [notogri[0], darslar[0], notogri[1], *darslar[1:]])
if sum(each["e"] == "again" for each in seen) < 2:
    XATO.append("boshqa gap o'tib ketdi")
orgat("o'rgatish", darslar)

for nom, tovush, chaqiradi, aytadi, faqat in [
    ("ismi, buyruq", ayt("egasi", "Veluna, telegramni oç!", sekin), True, True, True),
    ("salom, kutib", numpy.concatenate([ayt("egasi", "Salom Veluna!", sekin), jim(1.4), ayt("egasi", "Yutubni oç!", sekin)]), True, True, True),
    ("faqat ismi, kutib", numpy.concatenate([ayt("egasi", "Veluna!", sekin), jim(1.4), ayt("egasi", "Telegramni oç!", sekin)]), True, True, True),
    ("ismi oxirida", ayt("egasi", "Yutubni oç, Veluna!", sekin), True, True, True),
    ("ismi oxirida, nafas olib", numpy.concatenate([ayt("egasi", "Telegramni oç!", sekin), jim(0.5), ayt("egasi", "Veluna!", sekin)]), None, None, True),
    ("begona, faqat egasiga", ayt("begona", "Veluna, telegramni occi!", sekin), None, False, True),
    ("begona, ismi oxirida", ayt("begona", "Iutubni occi, Veluna!", sekin), None, False, True),
    ("begona, hammaga", ayt("begona", "Veluna, telegramni occi!", sekin), None, None, False),
    ("ismisiz buyruq", ayt("egasi", "Yutubni oç!", sekin), False, False, True),
    ("o'xshash ism", ayt("egasi", "Hey Malika, telegramni oç!", sekin), False, False, True),
    ("begona gap", numpy.concatenate([gaplar[3][0], jim(1.5), gaplar[5][0]]), False, False, False),
]:
    ear, heard = start(yoz("chaqir.wav", numpy.concatenate([jim(1.5), tovush, jim(1.5)])))
    tell(ear, "owner on" if faqat else "owner off")
    tell(ear, "wake on")
    seen, by = [], time.time() + len(tovush) / 16000 + 12
    while time.time() < by:
        try:
            one = heard.get(timeout=0.5)
        except queue.Empty:
            continue
        if one is None:
            raise SystemExit(f"quloq to'xtab qoldi: {seen[-3:]}")
        if one["e"] != "level":
            seen.append(one)
    kinds = [each["e"] for each in seen]
    print(f"{nom}: {[each for each in seen if each['e'] in ('called', 'said', 'silent', 'stranger')]}")
    for bormi, kerak in (("called" in kinds, chaqiradi), ("said" in kinds, aytadi)):
        if kerak is not None and bormi != kerak:
            XATO.append(nom)
    tell(ear, "quit")
    ear.wait(timeout=10)
print("xatolar:", XATO)
if XATO:
    raise SystemExit(f"chaqiruv: {XATO}")

# Kuchli tinglash: yuklanadi, bo'lingan joyidan davom etadi, shubhali gapni qayta yozadi.
ear, heard = start()
began = time.time()
tell(ear, "fetch strong")
until(heard, {"fetched"}, 120)
time.sleep(4)
tell(ear, "quit")
ear.wait(timeout=10)
qismi = [(f.name, f.stat().st_size) for f in (Path(os.environ["LOCALAPPDATA"]) / "Veluna/voice").glob("*.part")]
print("yarmida to'xtadi:", qismi)
ear, heard = start()
tell(ear, "fetch strong")
one, seen = until(heard, {"ready", "failed"}, 1200)
print(f"kuchlisi: {one}, {time.time() - began:.0f} soniya, davomi {[each['v'] for each in seen if each['e'] == 'fetched'][:1]} dan")
assert one["e"] == "ready" and one["strong"]
tell(ear, "quit")
ear.wait(timeout=10)
for tovush, matn in gaplar[:3]:
    for uzun in (len(tovush), 16000 * 3):
        one, seen, after = eshit(tovush[:uzun], "strong on")
        print(f"- kuchli, {uzun / 16000:.1f} s gap: {one}  (keyin {after:.1f} s, qayta yozdi: {any(each['e'] == 'weighing' for each in seen)})")
        assert one["e"] == "said"
print("jarayon qolmadi:", "whisper-server" not in subprocess.run(["tasklist"], capture_output=True, text=True).stdout)
print("Quloq ishladi")
