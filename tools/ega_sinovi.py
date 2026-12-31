"""Egasining ovozini tanish: Vosk'ning ovoz izi modeli o'zbekcha gaplarda.

Bitta yozuvning bo'laklari bitta odam, boshqa yozuvlar ko'pincha boshqa odam.
Chaqiruv qisqa (1.3 s), gap uzunroq: izlar orasidagi yaqinlik ikkalasida
qanday tarqalishi ko'rinadi, chegara shundan tanlanadi.
"""

import csv
import hashlib
import json
import tarfile
import urllib.request
import zipfile
from pathlib import Path

import numpy
import soundfile
from vosk import KaldiRecognizer, Model, SetLogLevel, SpkModel

FLEURS = "https://huggingface.co/datasets/google/fleurs/resolve/main/data/uz_uz/"


def ol(manzil, nom):
    with urllib.request.urlopen(urllib.request.Request(manzil, headers={"User-Agent": "veluna"})) as sahifa:
        Path(nom).write_bytes(sahifa.read())
    bayt = Path(nom).read_bytes()
    print(f"{nom}: {len(bayt)} bayt, sha256 {hashlib.sha256(bayt).hexdigest()}", flush=True)


ol("https://alphacephei.com/vosk/models/vosk-model-spk-0.4.zip", "spk.zip")
ol("https://alphacephei.com/vosk/models/vosk-model-small-uz-0.22.zip", "model.zip")
for arxiv in ("spk.zip", "model.zip"):
    zipfile.ZipFile(arxiv).extractall()
print(sorted(str(yol) for yol in Path("vosk-model-spk-0.4").rglob("*")))
SetLogLevel(-1)
model, spk = Model("vosk-model-small-uz-0.22"), SpkModel("vosk-model-spk-0.4")


def iz(tovush):
    quloq = KaldiRecognizer(model, 16000)
    quloq.SetSpkModel(spk)
    quloq.AcceptWaveform(tovush.tobytes())
    natija = json.loads(quloq.FinalResult())
    if "spk" not in natija:
        return None, 0
    vektor = numpy.array(natija["spk"])
    return vektor / numpy.linalg.norm(vektor), natija.get("spk_frames", 0)


ol(FLEURS + "test.tsv", "test.tsv")
ol(FLEURS + "audio/test.tar.gz", "test.tar.gz")
jins = {q[1]: q[6] for q in csv.reader(open("test.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)}
odamlar = []
with tarfile.open("test.tar.gz") as pack:
    for item in pack:
        nom = Path(item.name).name
        if nom not in jins:
            continue
        tovush, tezlik = soundfile.read(pack.extractfile(item), dtype="float32")
        if len(tovush) < 16000 * 8:
            continue
        tovush = (tovush * 32767).astype(numpy.int16)
        boshi = int(numpy.flatnonzero(numpy.abs(tovush) > 1200)[0])
        tovush = tovush[boshi:]
        # To'rtta qisqa "chaqiruv", keyin yana bir chaqiruv va bitta uzun gap.
        kesik = int(16000 * 1.3)
        bolak = [iz(tovush[i * kesik:(i + 1) * kesik]) for i in range(5)]
        uzun = iz(tovush[-int(16000 * 3):])
        if all(v is not None for v, _ in [*bolak, uzun]):
            odamlar.append((nom, jins[nom], [v for v, _ in bolak], uzun[0], [k for _, k in bolak], uzun[1]))
        if len(odamlar) == 60:
            break
print("odam:", len(odamlar), {j: sum(o[1] == j for o in odamlar) for j in set(jins.values())})
print("kadrlar: qisqa", odamlar[0][4], "uzun", odamlar[0][5])


def korsat(nom, qiymatlar):
    print(f"{nom}: " + " ".join(f"{p}%={numpy.percentile(qiymatlar, p):.2f}" for p in (1, 5, 10, 25, 50, 75, 90, 95, 99)))


ortacha = [numpy.mean(o[2][:4], axis=0) for o in odamlar]
ortacha = [v / numpy.linalg.norm(v) for v in ortacha]
korsat("o'zi, qisqa", [float(ortacha[i] @ o[2][4]) for i, o in enumerate(odamlar)])
korsat("o'zi, uzun ", [float(ortacha[i] @ o[3]) for i, o in enumerate(odamlar)])
juft = [(i, j) for i in range(len(odamlar)) for j in range(len(odamlar)) if i != j]
korsat("boshqa, qisqa", [float(ortacha[i] @ odamlar[j][2][4]) for i, j in juft])
korsat("boshqa, uzun ", [float(ortacha[i] @ odamlar[j][3]) for i, j in juft])
# O'zbekcha to'plamda o'quvchilar kam: begonalar boshqa tillardan, erkak ham, ayol ham.
begona = []
for til in ("kk_kz", "tr_tr"):
    manzil = f"https://huggingface.co/datasets/google/fleurs/resolve/main/data/{til}/"
    ol(manzil + "dev.tsv", "b.tsv")
    ol(manzil + "audio/dev.tar.gz", "b.tar.gz")
    jinslar = {q[1]: q[6] for q in csv.reader(open("b.tsv", encoding="utf-8"), delimiter="\t", quoting=csv.QUOTE_NONE)}
    with tarfile.open("b.tar.gz") as pack:
        for item in pack:
            nom = Path(item.name).name
            if nom not in jinslar:
                continue
            tovush, _ = soundfile.read(pack.extractfile(item), dtype="float32")
            tovush = (tovush * 32767).astype(numpy.int16)
            boshi = int(numpy.flatnonzero(numpy.abs(tovush) > 1200)[0]) if (numpy.abs(tovush) > 1200).any() else 0
            qisqa, uzun = iz(tovush[boshi:boshi + int(16000 * 1.3)]), iz(tovush[-16000 * 3:])
            if qisqa[0] is not None and uzun[0] is not None:
                begona.append((jinslar[nom], qisqa[0], uzun[0]))
            if len(begona) % 50 == 0 and begona:
                break
for jins_ in ("FEMALE", "MALE"):
    bor = [b for b in begona if b[0] == jins_]
    if bor:
        korsat(f"begona {jins_} ({len(bor)}), qisqa", [float(v @ b[1]) for v in ortacha for b in bor])
        korsat(f"begona {jins_} ({len(bor)}), uzun ", [float(v @ b[2]) for v in ortacha for b in bor])
