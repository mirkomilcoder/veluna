"""Veluna nashrini yig'adi va imzolaydi.

    python tools/nashr.py yig        zip va o'rnatuvchi (imzosiz)
    python tools/nashr.py imzola     ustiga veluna.json, kalit VELUNA_KALIT da

Dock faqat `assets/yangilanish.pub` ga mos kalit imzolagan nashrni qabul
qiladi (`apps/dock/src/update.rs`). Shuning uchun imzo shu yerda ham o'sha
ochiq kalit bilan tekshiriladi: noto'g'ri kalit nashrgacha yetib bormaydi.
Kalitning o'zi hech qachon ekranga chiqmaydi.
"""

import base64
import binascii
import glob
import hashlib
import json
import os
import re
import struct
import sys
import zipfile

ILDIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TAYYOR = "tayyor"
OXIRI = b"VELUNAZ1"


def toxta(sabab):
    sys.exit(f"XATO: {sabab}")


def versiya():
    with open("Cargo.toml", encoding="utf-8") as fayl:
        topildi = re.search(r'^version = "(\d+\.\d+\.\d+)"', fayl.read(), re.M)
    return topildi[1] if topildi else toxta("Cargo.toml da versiya topilmadi")


def yig():
    nomer, chiqqan = versiya(), "target/release/"
    yuklovchi = [
        yol
        for yol in glob.glob(chiqqan + "build/**/WebView2Loader.dll", recursive=True)
        if "x64" in yol
    ]
    if not yuklovchi:
        toxta("WebView2Loader.dll topilmadi")
    fayllar = {
        "LICENSE": "LICENSE",
        "ochir.ps1": "tools/ochir.ps1",
        "WebView2Loader.dll": yuklovchi[0],
    }
    for nom in ("veluna.exe", "veluna-settings.exe", "veluna_hook.dll"):
        fayllar[nom] = chiqqan + nom
    for yol in sorted(glob.glob("apps/settings/wallpapers/*")):
        fayllar["wallpapers/" + os.path.basename(yol)] = yol
    os.makedirs(TAYYOR, exist_ok=True)
    paket = f"{TAYYOR}/Veluna-{nomer}.zip"
    with zipfile.ZipFile(paket, "w", zipfile.ZIP_DEFLATED) as zip_fayl:
        for nom, yol in fayllar.items():
            zip_fayl.write(yol, nom)
    with open(paket, "rb") as fayl:
        ichi = fayl.read()
    with open(chiqqan + "Veluna-Setup.exe", "rb") as fayl:
        ornatuvchi = fayl.read()
    with open(f"{TAYYOR}/Veluna-Setup-{nomer}.exe", "wb") as fayl:
        fayl.write(ornatuvchi + ichi + OXIRI + struct.pack("<Q", len(ichi)))
    print(f"Yig'ildi: {nomer}, {len(ichi) / 1e6:.1f} MB")


def xabar(nashr):
    """`Manifest::message` bilan bir xil."""
    qismlar = ("version", "file", "size", "sha256")
    return "\n".join(["veluna", *(str(nashr[qism]) for qism in qismlar)]).encode()


def ochiq_kalit():
    from cryptography.hazmat.primitives.asymmetric import ec

    with open("assets/yangilanish.pub", "rb") as fayl:
        blob = fayl.read()
    if len(blob) != 72 or blob[:4] != b"ECS1":
        toxta("assets/yangilanish.pub o'qilmadi")
    x, y = (int.from_bytes(blob[a : a + 32], "big") for a in (8, 40))
    return ec.EllipticCurvePublicNumbers(x, y, ec.SECP256R1()).public_key()


def maxfiy_kalit(matn):
    """PEM, base64 dagi PKCS#8/SEC1 yoki Windows'ning ECS2 blobi."""
    from cryptography.hazmat.primitives import serialization
    from cryptography.hazmat.primitives.asymmetric import ec

    matn = matn.strip().lstrip("\ufeff")
    try:
        if matn.startswith("-----"):
            kalit = serialization.load_pem_private_key(matn.encode(), None)
        else:
            blob = base64.b64decode("".join(matn.split()), validate=True)
            if blob[:4] == b"ECS2" and len(blob) == 104:
                son = int.from_bytes(blob[72:], "big")
                kalit = ec.derive_private_key(son, ec.SECP256R1())
            else:
                kalit = serialization.load_der_private_key(blob, None)
    except (ValueError, TypeError, binascii.Error):
        # Sababi aytilmaydi: unda kalitning bo'lagi bo'lishi mumkin.
        toxta("VELUNA_KALIT o'qilmadi: PEM yoki base64 bo'lishi kerak")
    if not isinstance(kalit, ec.EllipticCurvePrivateKey):
        toxta("VELUNA_KALIT boshqa turdagi kalit")
    return kalit


def togri(nashr):
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec, utils

    imzo = bytes.fromhex(nashr["signature"])
    if len(imzo) != 64:
        return False
    r, s = (int.from_bytes(imzo[a : a + 32], "big") for a in (0, 32))
    try:
        ochiq_kalit().verify(
            utils.encode_dss_signature(r, s), xabar(nashr), ec.ECDSA(hashes.SHA256())
        )
    except InvalidSignature:
        return False
    return True


def imzola():
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec, utils

    matn = os.environ.pop("VELUNA_KALIT", "")
    if not matn.strip():
        toxta("VELUNA_KALIT yo'q: Settings > Environments > reliz ga qo'yiladi")
    nomer = versiya()
    with open(f"{TAYYOR}/Veluna-{nomer}.zip", "rb") as fayl:
        ichi = fayl.read()
    nashr = {
        "version": nomer,
        "file": f"Veluna-{nomer}.zip",
        "size": len(ichi),
        "sha256": hashlib.sha256(ichi).hexdigest(),
    }
    imzo = maxfiy_kalit(matn).sign(xabar(nashr), ec.ECDSA(hashes.SHA256()))
    # Windows imzoni ikki yalang'och 32 baytlik son qilib o'qiydi.
    nashr["signature"] = b"".join(
        son.to_bytes(32, "big") for son in utils.decode_dss_signature(imzo)
    ).hex()
    if not togri(nashr):
        toxta("bu kalit assets/yangilanish.pub niki emas")
    with open(f"{TAYYOR}/veluna.json", "w", encoding="utf-8", newline="\n") as fayl:
        json.dump(nashr, fayl, indent=2)
    print("Imzolandi va tekshirildi")


if __name__ == "__main__":
    os.chdir(ILDIZ)
    ishlar = {"yig": yig, "imzola": imzola}
    if len(sys.argv) != 2 or sys.argv[1] not in ishlar:
        sys.exit(__doc__)
    ishlar[sys.argv[1]]()
