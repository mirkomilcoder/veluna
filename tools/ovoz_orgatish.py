"""Velunaning o'zbekcha qiz ovozini o'rgatish. Kaggle yoki Colab'da yuradi.

FeruzaSpeech yozuvlaridan (16 kHz, bepul, faqat shaxsiy va tadqiqot uchun)
mosini tanlaydi, tozalaydi va gapira oladigan tayyor ovozni o'zbekchaga
o'rgatadi (Piper, VITS). Oxirida `veluna-ovoz.zip` chiqadi.

    python ovoz_orgatish.py            # o'rgatish yoki davom ettirish
    python ovoz_orgatish.py --sinov --davr 2    # yasama ovozda, bir necha daqiqada tekshirish

Har bosqichda namunalar, grafik va oxirgi holat egasining Hugging Face'dagi
yopiq sahifasiga (<ism>/veluna-ovoz) saqlanadi: jarayonni o'sha yerda ko'rib,
eshitib turish mumkin. To'xtab qolsa, yana shu buyruq beriladi: o'sha
sahifadagi oxirgi joyidan davom etadi.

Ovoz yozuvlari ham, tayyor model ham ochiq repoga qo'yilmaydi.
"""

import argparse
import csv
import html
import json
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.request
import wave
import zipfile
from pathlib import Path

PIPER = "https://github.com/OHF-Voice/piper1-gpl.git"
COMMIT = "30dbae43de808be99772ec9b5563dde1b3cec483"
YOZUV = "k2speech/FeruzaSpeech"
ASOS = "rhasspy/piper-checkpoints"
JADVAL = "https://raw.githubusercontent.com/mirkomilcoder/veluna/claude/ovoz/crates/veluna-voice/src/uz.json"
TEZLIK = 22050
GAPLAR = [
    "Labbay?",
    "Salom! Nima qilay?",
    "Telegram ochilyapti.",
    "Tushunmadim, qayta ayting.",
    "Bugun havo ochiq, kunduzi o'n ikki daraja iliq bo'ladi.",
    "Kompyuterni o'chiraymi?",
    "Ko'zlaringiz charchadi. Yigirma soniya derazadan uzoqqa qarang.",
    "Yaxshi dam oling, ertaga davom ettiramiz.",
]

olish = argparse.ArgumentParser()
olish.add_argument("--sinov", action="store_true", help="yasama ovozda tekshirish")
olish.add_argument("--soat", type=float, default=5.0, help="necha soatlik yozuv olinadi")
olish.add_argument("--davr", type=int, default=1200, help="necha marta aylanib o'qiydi")
olish.add_argument("--vaqt", default="00:11:00:00", help="kun:soat:daqiqa:soniya, shundan keyin to'xtaydi")
olish.add_argument("--toplam", type=int, default=20, help="birdaniga necha gap (xotira yetmasa, kamaytir)")
olish.add_argument("--oraliq", type=float, default=30, help="necha daqiqada bir namuna saqlanadi")
olish.add_argument("--piper", help="tayyor Piper papkasi")
olish.add_argument("--jadval", help="uz.json")
olish.add_argument("--asos", help="asos ovozning .ckpt fayli")
tanlov = olish.parse_args()

KAGGLE = Path("/kaggle/working").is_dir()
CHIQISH = Path("/kaggle/working" if KAGGLE else ".").resolve() / "veluna-ovoz"
# Vaqtinchalik fayllar natijaga qo'shilmaydi.
ISH = Path("/tmp/veluna-ovoz-ish" + ("-sinov" if tanlov.sinov else ""))
if tanlov.sinov:
    CHIQISH = ISH / "natija"


def ayt(gap):
    print(f"\n=== {gap}", flush=True)


def yur(*buyruq, **qolgan):
    subprocess.run([str(bolak) for bolak in buyruq], check=True, **qolgan)


def piper():
    if tanlov.piper:
        return Path(tanlov.piper).resolve()
    papka = ISH / "piper"
    if not (papka / "tayyor").exists():
        ayt("O'qitish dasturi o'rnatilyapti (5-10 daqiqa)")
        shutil.rmtree(papka, ignore_errors=True)
        yur("git", "clone", "-q", PIPER, papka)
        yur("git", "checkout", "-q", COMMIT, cwd=papka)
        yur(sys.executable, "-m", "pip", "install", "-q", "cmake", "ninja", "cython<4", "scikit-build<1", "huggingface_hub", "soundfile")
        yur(sys.executable, "-m", "pip", "install", "-q", "-e", ".[train]", cwd=papka)
        yur("bash", "build_monotonic_align.sh", cwd=papka)
        yur(sys.executable, "setup.py", "-q", "build_ext", "--inplace", cwd=papka)
        (papka / "tayyor").touch()
    return papka


def kalit():
    """Hugging Face kaliti: Kaggle yoki Colab'ning yashirin joyidan. Chatga va kodga yozilmaydi."""
    if os.environ.get("HF_TOKEN"):
        return os.environ["HF_TOKEN"]
    try:
        from kaggle_secrets import UserSecretsClient

        return UserSecretsClient().get_secret("HF_TOKEN")
    except Exception:
        pass
    try:
        from google.colab import userdata

        return userdata.get("HF_TOKEN")
    except Exception:
        raise SystemExit("HF_TOKEN topilmadi. Kaggle: Add-ons, Secrets bo'limida HF_TOKEN nomi bilan qo'sh.")


def mos(matn):
    """Raqam va begona belgi bor gaplar olinmaydi: qanday o'qilgani noma'lum."""
    matn = re.sub("[‘’ʻʼ`´]", "'", matn).strip()
    if re.search(r"[0-9%$€#@&/\\<>=+*]", matn) or re.search(r"[^a-zA-Z' ,.!?:;\"“”«»()\-–—…]", matn):
        return None
    matn = re.sub(r"[\"“”«»()]", "", matn)
    matn = re.sub(r"\s*[–—…]\s*", ", ", matn).replace("|", " ")
    matn = re.sub(r"\s+", " ", matn).strip(" ,")
    return matn if len(matn.split()) > 1 else None


def tayyorla(yol, chiq):
    """Bir xil balandlikda, chetidagi jimliksiz, 22 kHz."""
    import librosa
    import numpy
    import soundfile

    tovush, _ = librosa.load(yol, sr=TEZLIK, mono=True)
    tovush, _ = librosa.effects.trim(tovush, top_db=38)
    kuch = float(numpy.sqrt((tovush**2).mean())) if len(tovush) else 0.0
    if kuch < 1e-3:
        return False
    tovush = tovush * (0.08 / kuch)
    # Juda baland joylari qirqilmaydi, butun gap pasayadi.
    tovush = tovush * min(1.0, 0.97 / float(numpy.abs(tovush).max()))
    jim = numpy.zeros(int(TEZLIK * 0.08), dtype=numpy.float32)
    soundfile.write(chiq, numpy.concatenate([jim, tovush, jim]), TEZLIK, subtype="PCM_16")
    return True


def yozuvlar():
    """(yozuvlar papkasi, metadata.csv)"""
    papka = ISH / "wav"
    royxat = ISH / "metadata.csv"
    if royxat.exists():
        return papka, royxat
    papka.mkdir(parents=True, exist_ok=True)
    qatorlar = []
    if tanlov.sinov:
        import numpy

        for son in range(24):
            uzun = 1.6 + son % 5 * 0.4
            vaqt = numpy.arange(int(TEZLIK * uzun)) / TEZLIK
            ton = 0.3 * numpy.sin(2 * numpy.pi * (180 + son * 6) * vaqt) * (0.6 + 0.4 * numpy.sin(2 * numpy.pi * 3 * vaqt))
            with wave.open(str(papka / f"{son}.wav"), "wb") as fayl:
                fayl.setparams((1, 2, TEZLIK, 0, "NONE", ""))
                fayl.writeframes((ton * 32767).astype("<i2").tobytes())
            qatorlar.append((f"{son}.wav", mos(GAPLAR[son % len(GAPLAR)]) or "salom dunyo"))
    else:
        from huggingface_hub import hf_hub_download, snapshot_download

        ayt("Yozuvlar tanlanyapti")
        token = kalit()
        try:
            jadval = hf_hub_download(YOZUV, "train.tsv", repo_type="dataset", token=token)
        except Exception as xato:
            raise SystemExit(
                f"Yozuvlarga kirib bo'lmadi: {xato}\n"
                f"https://huggingface.co/datasets/{YOZUV} sahifasida shartlarga rozilik berganingni tekshir."
            )
        tanlangan, jami = [], 0.0
        with open(jadval, encoding="utf-8") as fayl:
            for qator in csv.DictReader(fayl, delimiter="\t", quoting=csv.QUOTE_NONE):
                uzun, matn = float(qator["duration"]), mos(qator["text_latin"])
                if matn and 4 <= uzun <= 12 and jami < tanlov.soat * 3600:
                    tanlangan.append((qator["audio"].lstrip("./"), matn))
                    jami += uzun
        if not tanlangan:
            raise SystemExit("Mos yozuv topilmadi: to'plamning tuzilishi o'zgargan ko'rinadi.")
        print(f"{len(tanlangan)} gap, {jami / 3600:.1f} soat")
        ayt("Yozuvlar yuklanyapti")
        asl = Path(snapshot_download(
            YOZUV, repo_type="dataset", token=token, allow_patterns=[yol for yol, _ in tanlangan], max_workers=8,
        ))
        for son, (yol, matn) in enumerate(tanlangan):
            nom = f"{son:05}.wav"
            if (asl / yol).is_file() and tayyorla(asl / yol, papka / nom):
                qatorlar.append((nom, matn))
            if son % 500 == 0:
                print(f"  {son}/{len(tanlangan)}", flush=True)
        if len(qatorlar) < len(tanlangan) * 0.8:
            raise SystemExit(f"Yozuvlarning faqat {len(qatorlar)} tasi yuklandi.")
    # Yarim yozilgan ro'yxat tayyor deb olinmaydi.
    vaqtincha = royxat.with_suffix(".yangi")
    vaqtincha.write_text("".join(f"{nom}|{matn}\n" for nom, matn in qatorlar), encoding="utf-8")
    vaqtincha.rename(royxat)
    return papka, royxat


def davomi():
    """Oxirgi saqlangan joy: shu yerdan yoki "Input" qilib qo'shilgan eski natijadan."""
    topilgan = [*CHIQISH.rglob("last.ckpt")]
    if KAGGLE:
        topilgan += Path("/kaggle/input").rglob("last.ckpt")
    return max(topilgan, key=lambda yol: yol.stat().st_mtime, default=None)


def asos():
    """Gapira oladigan inglizcha ayol ovozi: noldan boshlagandan ancha tez."""
    from huggingface_hub import HfApi, hf_hub_download

    fayllar = HfApi().list_repo_files(ASOS, repo_type="dataset")
    nomzod = [nom for nom in fayllar if nom.startswith("en/en_US/lessac/medium/") and nom.endswith(".ckpt")]
    if not nomzod:
        raise SystemExit("Asos ovoz topilmadi: en/en_US/lessac/medium")
    return hf_hub_download(ASOS, sorted(nomzod)[-1], repo_type="dataset")


def main():
    ISH.mkdir(parents=True, exist_ok=True)
    CHIQISH.mkdir(parents=True, exist_ok=True)
    dastur = piper()
    # O'rnatilganidan keyin shu jarayon ham ko'rsin.
    sys.path.insert(0, str(dastur / "src"))
    import torch

    if not tanlov.sinov and not torch.cuda.is_available():
        raise SystemExit("GPU yoqilmagan. Kaggle: o'ngdagi Accelerator dan GPU ni tanla.")
    jadval = ISH / "uz.json"
    if tanlov.jadval:
        shutil.copy(tanlov.jadval, jadval)
    elif not jadval.exists():
        urllib.request.urlretrieve(JADVAL, jadval)
    papka, royxat = yozuvlar()

    omborxona = Omborxona()
    if not davomi():
        omborxona.qaytar()
    toplam = tanlov.toplam
    while True:
        try:
            orgat(dastur, papka, royxat, jadval, toplam, omborxona)
            break
        except subprocess.CalledProcessError:
            # Eng ko'p sabab: videokarta xotirasi yetmadi.
            if tanlov.sinov or toplam <= 8:
                raise
            toplam = max(8, toplam * 2 // 3)
            ayt(f"To'xtadi. Birdaniga {toplam} tadan qilib qayta boshlanyapti")
    chiqar(dastur, omborxona)


def orgat(dastur, papka, royxat, jadval, toplam, omborxona):
    buyruq = [
        sys.executable, "-m", "piper_tts.train", "fit",
        "--data.voice_name", "veluna", "--data.csv_path", royxat, "--data.audio_dir", papka,
        "--data.cache_dir", ISH / "cache", "--data.config_path", CHIQISH / "veluna.onnx.json",
        "--data.phoneme_type", "rules", "--data.espeak_voice", jadval, "--data.length_bucketing", "true",
        "--data.num_workers", "2", "--data.validation_split", "0.02" if not tanlov.sinov else "0.2",
        "--data.num_test_examples", "3", "--model.sample_rate", TEZLIK, "--model.mos_metric", "none",
        "--data.batch_size", 4 if tanlov.sinov else toplam,
        "--trainer.max_epochs", tanlov.davr, "--trainer.max_time", tanlov.vaqt,
        "--trainer.default_root_dir", CHIQISH, "--trainer.devices", "1",
        "--trainer.accelerator", "cpu" if tanlov.sinov else "gpu", "--trainer.log_every_n_steps", "5" if tanlov.sinov else "50",
        "--trainer.check_val_every_n_epoch", "1" if tanlov.sinov else "10",
    ]
    eski = davomi()
    if eski:
        ayt(f"Davom etyapti: {eski}")
        buyruq += ["--ckpt_path", eski]
    elif tanlov.asos or not tanlov.sinov:
        ayt("Asos ovoz yuklanyapti")
        buyruq += ["--model.warmstart_ckpt", tanlov.asos or asos()]
    ayt("O'rgatish boshlandi")
    jarayon = subprocess.Popen([str(bolak) for bolak in buyruq], cwd=dastur)
    keyingi = time.time() + tanlov.oraliq * 60
    try:
        while jarayon.poll() is None:
            time.sleep(5)
            if time.time() > keyingi:
                keyingi = time.time() + tanlov.oraliq * 60
                # Namuna chiqmasa ham o'qish to'xtamaydi.
                try:
                    bosqich(dastur, omborxona)
                except Exception as xato:
                    print(f"  namuna saqlanmadi: {xato}", flush=True)
    finally:
        if jarayon.poll() is None:
            jarayon.terminate()
            jarayon.wait()
    if jarayon.returncode:
        raise subprocess.CalledProcessError(jarayon.returncode, "o'rgatish")


class Omborxona:
    """Egasining yopiq sahifasi. Kalit bo'lmasa (sinovda) shu yerdagi papka."""

    def __init__(self):
        self.papka = CHIQISH / "jarayon"
        self.papka.mkdir(parents=True, exist_ok=True)
        self.api = self.repo = None
        if tanlov.sinov:
            return
        from huggingface_hub import HfApi

        self.api = HfApi(token=kalit())
        kim = self.api.whoami()["name"]
        self.repo = f"{kim}/veluna-ovoz"
        try:
            self.api.create_repo(self.repo, private=True, exist_ok=True)
        except Exception as xato:
            raise SystemExit(f"Sahifa ochilmadi: {xato}\nHF_TOKEN **Write** turida bo'lishi kerak.")
        # Yozuv shartlari va ovoz egasi uchun: hech qachon ochiq emas.
        if not self.api.repo_info(self.repo).private:
            raise SystemExit(f"{self.repo} ochiq turibdi. Sozlamasidan yopiq (private) qil.")
        ayt(f"Jarayon shu yerda ko'rinadi: https://huggingface.co/{self.repo}")

    def qaytar(self):
        """Oxirgi holatni qaytarib oladi: Kaggle hammasini unutgan bo'ladi."""
        if not self.api:
            return
        fayllar = self.api.list_repo_files(self.repo)
        if "last.ckpt" in fayllar:
            ayt("Oldingi o'qish topildi, davom etadi")
            joy = CHIQISH / "qaytgan" / "checkpoints"
            self.api.hf_hub_download(self.repo, "last.ckpt", local_dir=joy)
        for fayl in fayllar:
            if fayl.startswith("jarayon/") and not fayl.endswith(".onnx"):
                self.api.hf_hub_download(self.repo, fayl, local_dir=CHIQISH)

    def saqla(self, holat):
        (self.papka / "README.md").write_text(self.sahifa(), encoding="utf-8")
        if not self.api:
            return
        self.api.upload_folder(folder_path=self.papka, path_in_repo="jarayon", repo_id=self.repo, ignore_patterns=["README.md"])
        self.api.upload_file(path_or_fileobj=self.papka / "README.md", path_in_repo="README.md", repo_id=self.repo)
        self.api.upload_file(path_or_fileobj=holat, path_in_repo="last.ckpt", repo_id=self.repo)
        # Eski holatlar joyni to'ldirmasin.
        self.api.super_squash_history(self.repo)

    def sahifa(self):
        bosqichlar = sorted((yol for yol in self.papka.iterdir() if yol.is_dir()), reverse=True)
        manzil = f"https://huggingface.co/{self.repo}/resolve/main/jarayon" if self.repo else "."
        qator = ["# Veluna ovozi qanday o'rganyapti", "", "Eng yangisi tepada. Yoqqanining raqamini eslab qol.", ""]
        if (self.papka / "grafik.png").exists():
            qator += [f"![Xato pasayib borishi kerak]({manzil}/grafik.png)", ""]
        for yol in bosqichlar:
            qator += [f"## {int(yol.name)}-aylanish", ""]
            for son, gap in enumerate(GAPLAR, 1):
                if (yol / f"{son}.wav").exists():
                    qator += [f"{html.escape(gap)}", "", f'<audio controls preload="none" src="{manzil}/{yol.name}/{son}.wav"></audio>', ""]
        return "\n".join(qator)


def aylanish(holat):
    import torch

    return int(torch.load(holat, map_location="cpu", mmap=True, weights_only=False)["epoch"]) + 1


def grafik(omborxona):
    """Eshitilish xatosi: pastga tushsa, ovoz silliqlashyapti."""
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as rasm
    from tensorboard.backend.event_processing.event_accumulator import EventAccumulator

    nuqta = json.loads((omborxona.papka / "grafik.json").read_text()) if (omborxona.papka / "grafik.json").exists() else {}
    for papka in CHIQISH.rglob("version_*"):
        hisob = EventAccumulator(str(papka))
        hisob.Reload()
        nomlar = hisob.Tags()["scalars"]
        davr = {bir.step: bir.value for bir in hisob.Scalars("epoch")} if "epoch" in nomlar else {}
        for nom in ("val_mel", "val_vocoder_mel"):
            if nom in nomlar:
                for bir in hisob.Scalars(nom):
                    nuqta.setdefault(nom, {})[str(int(davr.get(bir.step, bir.step)))] = bir.value
    (omborxona.papka / "grafik.json").write_text(json.dumps(nuqta))
    chiziqlar = {nom: sorted((int(x), y) for x, y in bor.items()) for nom, bor in nuqta.items() if len(bor) > 1}
    if not chiziqlar:
        return
    rasm.figure(figsize=(9, 4))
    for nom, bor in chiziqlar.items():
        rasm.plot(*zip(*bor), label={"val_mel": "gapning xatosi", "val_vocoder_mel": "tovushning xatosi"}[nom])
    rasm.xlabel("aylanish")
    rasm.title("Past bo'lsa, yaxshi")
    rasm.grid(alpha=0.3)
    rasm.legend()
    rasm.tight_layout()
    rasm.savefig(omborxona.papka / "grafik.png", dpi=110)
    rasm.close()


def bosqich(dastur, omborxona):
    asl = davomi()
    if not asl:
        return
    # Yozilayotgan fayl olinmaydi.
    while time.time() - asl.stat().st_mtime < 8:
        time.sleep(3)
    holat = ISH / "holat.ckpt"
    shutil.copy(asl, holat)
    davr = aylanish(holat)
    joy = omborxona.papka / f"{davr:05}"
    if joy.exists():
        return
    vaqtincha = ISH / "bosqich"
    shutil.rmtree(vaqtincha, ignore_errors=True)
    vaqtincha.mkdir()
    onnx = eksport(dastur, holat, vaqtincha / "veluna.onnx")
    gapir(onnx, vaqtincha)
    shutil.move(vaqtincha, joy)
    grafik(omborxona)
    omborxona.saqla(holat)
    print(f"  {davr}-aylanish namunasi saqlandi", flush=True)


def eksport(dastur, holat, onnx):
    # Videokarta o'qish bilan band: bu protsessorda.
    yur(sys.executable, "-W", "ignore", "-m", "piper_tts.train.export_onnx", "--checkpoint", holat, "--output-file", onnx,
        cwd=dastur, env=dict(os.environ, CUDA_VISIBLE_DEVICES=""))
    return onnx


def gapir(onnx, papka):
    import numpy
    import onnxruntime
    from piper_tts.phoneme_ids import phonemes_to_ids
    from piper_tts.phonemize_rules import RulesPhonemizer

    ovoz = onnxruntime.InferenceSession(str(onnx), providers=["CPUExecutionProvider"])
    talaffuz = RulesPhonemizer(ISH / "uz.json")
    for son, gap in enumerate(GAPLAR, 1):
        qismlar = []
        for jumla in talaffuz.phonemize(gap):
            sonlar = phonemes_to_ids(jumla)
            tovush = ovoz.run(None, {
                "input": numpy.array([sonlar], dtype=numpy.int64),
                "input_lengths": numpy.array([len(sonlar)], dtype=numpy.int64),
                "scales": numpy.array([0.5, 1.0, 0.7], dtype=numpy.float32),
            })[0].reshape(-1)
            qismlar += [tovush, numpy.zeros(int(TEZLIK * 0.18), dtype=numpy.float32)]
        butun = numpy.concatenate(qismlar)
        butun = butun * (0.9 / max(0.05, float(numpy.abs(butun).max())))
        with wave.open(str(papka / f"{son}.wav"), "wb") as fayl:
            fayl.setparams((1, 2, TEZLIK, 0, "NONE", ""))
            fayl.writeframes((butun * 32767).astype("<i2").tobytes())


def chiqar(dastur, omborxona):
    oxirgi = davomi()
    if not oxirgi:
        raise SystemExit("Saqlangan model yo'q.")
    ayt("Oxirgi namuna va ovoz fayli tayyorlanyapti")
    bosqich(dastur, omborxona)
    joy = max((yol for yol in omborxona.papka.iterdir() if yol.is_dir()), key=lambda yol: yol.name)
    paket = CHIQISH / "veluna-ovoz.zip"
    paket.unlink(missing_ok=True)
    with zipfile.ZipFile(paket, "w", zipfile.ZIP_DEFLATED) as arxiv:
        for fayl in [*sorted(joy.iterdir()), CHIQISH / "veluna.onnx.json"]:
            arxiv.write(fayl, fayl.name)
    # Holat sahifada turibdi; bu yerda joyni to'ldirmaydi.
    if omborxona.api:
        for ortiqcha in CHIQISH.rglob("*.ckpt"):
            ortiqcha.unlink()
    ayt(f"Tayyor: {paket} ({paket.stat().st_size / 1e6:.0f} MB)")


if __name__ == "__main__":
    main()
