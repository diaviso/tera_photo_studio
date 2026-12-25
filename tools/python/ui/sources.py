"""Une photothèque inventée : noms de tous les pays, copies, rafales, photos ratées, fichiers abîmés."""

import datetime
import random
import shutil
from pathlib import Path

from PIL import Image, ImageEnhance, ImageFilter
from scenery import SRGB, scene

NAMES = ["Été – plage n°{n}", "日本の海 {n}", "نخلة {n}", "Ñandú & fils ({n})", "🌴 palmier {n}", "Крым {n}", "a'b#c%d {n}"]
#: Photos différentes, puis fichiers qui sont des copies exactes, puis fichiers refusés.
DIFFERENT, COPIES, REFUSED = 89, 8, 3


def taken(at, camera="Appareil fictif X1"):
    exif = Image.Exif()
    exif[0x010F], exif[0x0110] = "Marque fictive", camera
    exif.get_ifd(0x8769)[0x9003] = at.strftime("%Y:%m:%d %H:%M:%S")
    return exif


def library(folder):
    """Cent fichiers, une rafale de six, un groupe de trois ressemblantes. De petites tailles : on essaie le tri."""
    folder = Path(folder)
    if folder.exists() and sum(1 for f in folder.rglob("*") if f.is_file()) == DIFFERENT + COPIES + REFUSED:
        return folder
    shutil.rmtree(folder, ignore_errors=True)
    day = datetime.datetime(2026, 7, 14, 10, 0)
    made = []

    def late(minutes):
        return day + datetime.timedelta(days=6, minutes=minutes)

    def save(image, place, name, at, **more):
        target = folder / place
        target.mkdir(parents=True, exist_ok=True)
        file = target / name
        if name.endswith(".png"):
            image.save(file, icc_profile=SRGB)
        else:
            image.save(file, quality=more.get("quality", 90), icc_profile=SRGB, exif=taken(at, more.get("camera", "X1")))
        made.append(file)

    for i in range(35):  # voyage : noms de tous les pays
        name = NAMES[i % len(NAMES)].format(n=i + 1) + (".png" if i % 9 == 8 else ".jpg")
        save(scene(i, 900, 600), "Voyage à Dakar", name, day + datetime.timedelta(hours=i))
    for i in range(35):  # mariage : deux dossiers, un autre appareil
        place = "Mariage/Cérémonie" if i < 18 else "Mariage/Soirée"
        size = (600, 900) if i % 4 == 3 else (900, 600)
        save(scene(100 + i, *size), place, f"IMG_{i + 1:04}.jpg", day + datetime.timedelta(days=30, minutes=i * 7), camera="Z9")
    wide = scene(300, 1100, 700)
    for i in range(6):  # rafale : une photo par seconde, le cadre bouge un peu
        frame = wide.crop((i * 24, i * 6, 900 + i * 24, 600 + i * 6))
        frame = frame if i == 2 else frame.filter(ImageFilter.GaussianBlur(0.8 + i * 0.3))
        save(frame, "Rafale", f"rafale-{i + 1}.jpg", day + datetime.timedelta(days=2, seconds=i))
    same = scene(400, 1200, 800)  # la même image, enregistrée trois fois autrement
    save(same, "Retouches", "phare.jpg", day + datetime.timedelta(days=3))
    save(same.resize((900, 600), Image.Resampling.LANCZOS), "Retouches", "phare petit.jpg", day + datetime.timedelta(days=4))
    save(same, "Retouches", "phare compressé.jpg", day + datetime.timedelta(days=5), quality=55)
    for i in range(3):
        save(scene(500 + i, 900, 600).filter(ImageFilter.GaussianBlur(9)), "Ratées", f"floue-{i + 1}.jpg", late(i))
    for i in range(3):
        save(ImageEnhance.Brightness(scene(510 + i, 900, 600)).enhance(0.05), "Ratées", f"sombre-{i + 1}.jpg", late(3 + i))
    for i in range(3):
        save(ImageEnhance.Brightness(scene(520 + i, 900, 600)).enhance(4.5), "Ratées", f"claire-{i + 1}.jpg", late(6 + i))
    deep = "/".join(["Un dossier au nom vraiment très long pour essayer les chemins"] * 5)
    save(scene(600, 900, 600), deep, "tout au fond.jpg", late(9))
    assert len(made) == DIFFERENT, len(made)
    copies = folder / "Copies de secours"
    copies.mkdir()
    for i, file in enumerate(made[:COPIES]):
        shutil.copy2(file, copies / f"copie {i + 1}{file.suffix}")
    odd = folder / "Autres"
    odd.mkdir()
    (odd / "pas une photo.jpg").write_text("Du texte, pas une image.", "utf8")
    (odd / "coupée.jpg").write_bytes(made[3].read_bytes()[:9000])
    (odd / "vide.png").write_bytes(b"")
    return folder


def many(folder, count):
    """Beaucoup de petits fichiers, tous différents."""
    folder = Path(folder)
    if folder.exists() and sum(1 for _ in folder.rglob("*.jpg")) == count:
        return folder
    shutil.rmtree(folder, ignore_errors=True)
    r = random.Random(7)
    bases = [scene(700 + i, 320, 214) for i in range(24)]
    for i in range(count):
        place = folder / f"{2000 + i // 500}"
        place.mkdir(parents=True, exist_ok=True)
        image = ImageEnhance.Color(bases[i % 24]).enhance(r.uniform(0.5, 1.6))
        image.putpixel((i % 320, i // 320 % 214), (255, 0, 0))
        at = datetime.datetime(2000 + i // 500, 1 + i % 12, 1 + i % 28, i % 24, i % 60)
        image.save(place / f"photo {i + 1:05}.jpg", quality=80, exif=taken(at))
    return folder
