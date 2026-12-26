"""Relit les images de test avec d'autres bibliothèques que celles qui les ont écrites.

    python -I tools/python/fixtures/verify.py

Un décodeur de référence qui se trompe sur un fichier piégé n'est pas un échec : c'est
l'application qui devra bien se comporter. Ici, on prouve que chaque fichier est ce que
le manifeste annonce.
"""

import hashlib
import json
import struct
import sys
import warnings
from pathlib import Path

import cv2
import imagecodecs
import numpy as np
import pillow_heif
import tifffile
from PIL import Image, ImageFile, ImageOps

BASE = Path(__file__).resolve().parents[3] / "fixtures"
MANIFEST = json.loads((BASE / "manifest.json").read_text("utf8"))
FILES = {e["path"]: e for e in MANIFEST["files"]}
ImageFile.LOAD_TRUNCATED_IMAGES = False
failures = []
# Les fichiers piégés font protester les lecteurs : c'est leur rôle.
warnings.filterwarnings("ignore", module="PIL")


def check(path, ok, what):
    if not ok:
        failures.append(f"{path} : {what}")


def read_cv(path):
    """OpenCV, sans orientation, en RVB(A)."""
    data = np.frombuffer((BASE / "images" / path).read_bytes(), np.uint8)
    a = cv2.imdecode(data, cv2.IMREAD_UNCHANGED | cv2.IMREAD_IGNORE_ORIENTATION) if data.size else None
    if a is None or a.ndim == 2:
        return a
    return a[..., [2, 1, 0, 3][: a.shape[2]]]


def psnr(a, b):
    mse = np.mean((a.astype(np.float64) - b.astype(np.float64)) ** 2)
    return 99.0 if mse == 0 else 10 * np.log10(255**2 / mse)


def opened(path, e):
    if path.startswith("heic/"):
        return heic(path, e)
    a = read_cv(path)
    if a is None:
        return check(path, False, "illisible par OpenCV")
    size = [a.shape[1], a.shape[0]]
    if e.get("orientation", 1) >= 5:
        size.reverse()
    check(path, size == e["size"], f"taille {size} au lieu de {e['size']}")
    check(path, a.dtype.itemsize * 8 == e["depth"], f"profondeur {a.dtype}")
    check(path, bool(e.get("alpha")) == (a.ndim == 3 and a.shape[2] == 4), "présence de transparence")
    ref = FILES.get(e.get("reference"))
    if ref and "orientation" in e:
        with Image.open(BASE / "images" / path) as im:
            upright = np.asarray(ImageOps.exif_transpose(im))
        gap = np.abs(upright.astype(int) - read_cv(ref["path"]).astype(int))
        # Les bords des aplats sont adoucis par le JPEG : on juge les surfaces.
        check(path, np.percentile(gap, 98) <= e["tolerance"], f"redressement faux, écart {np.percentile(gap, 98)}")
    elif path.startswith(("tiff/", "geometry/alpha.webp", "hostile/")) and ref:
        check(path, np.array_equal(a, read_cv(ref["path"])), "pixels différents de la référence")
    elif path.startswith("quality/") and ref and e["size"] == ref["size"]:
        p = psnr(a, read_cv(ref["path"]))
        check(path, 15 < p < 60, f"dégradation inattendue, {p:.1f} dB")


def heic(path, e):
    """libheif redresse lui-même la photo, d'après le fichier et non d'après l'EXIF."""
    image = pillow_heif.open_heif(BASE / "images" / path, convert_hdr_to_8bit=False)
    a = np.asarray(image)
    check(path, [a.shape[1], a.shape[0]] == e["size"], f"taille {a.shape}")
    check(path, image.info["bit_depth"] == e["depth"], f"profondeur {image.info['bit_depth']}")
    check(path, bool(image.info.get("icc_profile")) == ("icc" in e), "présence du profil")
    if "orientation" in e:
        gap = np.abs(a.astype(int) - read_cv(e["reference"]).astype(int))
        check(path, np.percentile(gap, 98) <= e["tolerance"], "redressement faux")
    elif path.startswith("heic/p3"):
        chart = read_cv("colour/chart-display-p3.tif") / 257
        gap = np.abs(a / (257 if a.dtype == np.uint16 else 1) - chart).reshape(4, 32, 6, 32, 3)[:, 8:24, :, 8:24]
        check(path, gap.max() <= 3, f"couleurs fausses, écart {gap.max():.1f}")
    elif path == "heic/cropped.heic":
        gap = np.abs(a.astype(int) - read_cv("orientation/upright.png")[24:72, 40:120].astype(int))
        check(path, np.percentile(gap, 98) <= 8, "recadrage faux")


def odd_heic(path):
    """Chaque HEIC à refuser a bien la particularité annoncée."""
    name = path.removeprefix("heic/")
    if name == "avif.heic":
        return check(path, (BASE / "images" / path).read_bytes()[4:12] == b"ftypavif", "n'est pas un AVIF")
    try:
        image = pillow_heif.open_heif(BASE / "images" / path)
        codes = image.info.get("nclx_profile") or {}
        np.asarray(image)
    except (OSError, ValueError, RuntimeError, SyntaxError, EOFError, IndexError):
        return check(path, name in ("truncated.heic", "bomb.heic"), "illisible par libheif")
    hdr = name == "hdr.heic" and codes.get("transfer_characteristics") == 16
    return check(path, hdr, "libheif l'ouvre et il n'est pas en HDR")


def tonal():
    for path in ("tonal/ramp16.png", "tonal/ramp16.tif", "tonal/gray16.tif"):
        a = read_cv(path)
        first = a if a.ndim == 2 else a[..., 0]
        check(path, np.array_equal(np.sort(first.ravel()), np.arange(65536)), "valeurs manquantes")


def colour():
    """Little CMS retrouve-t-il les couleurs réelles à partir de chaque fichier ?"""
    ref = json.loads((BASE / "images/colour/chart.json").read_text("utf8"))
    want = np.array(ref["lab"])
    lab = imagecodecs.cms_profile("lab4")
    worst = {}
    for path, e in FILES.items():
        if not path.startswith("colour/chart-"):
            continue
        with tifffile.TiffFile(BASE / "images" / path) as t:
            page = t.pages[0]
            a, icc = page.asarray(), page.tags[34675].value
        check(path, icc == (BASE / f"images/colour/{e['icc']}.icc").read_bytes(), "profil différent du fichier .icc")
        px = a[16::32, 16::32].reshape(-1, 3)
        got = imagecodecs.cms_transform(px[None], icc, lab, outcolorspace="lab", outdtype=np.float64, intent=1)[0]
        worst[e["icc"]] = float(np.linalg.norm(got - want, axis=1).max())
        check(path, worst[e["icc"]] < 0.05, f"couleur fausse, écart {worst[e['icc']]:.3f}")
    return worst


def hostile(path, e):
    """Chaque fichier à refuser doit l'être par au moins un lecteur strict."""
    if path.startswith("heic/"):
        return odd_heic(path)
    if path.endswith("bomb.png"):
        head = (BASE / "images" / path).read_bytes()[16:24]
        check(path, list(struct.unpack(">II", head)) == e["size"], "dimensions annoncées")
    if path.endswith("cmyk.tif"):
        with Image.open(BASE / "images" / path) as im:
            return check(path, im.mode == "CMYK", "n'est pas en CMJN")
    if path.endswith("palette.tif"):
        with Image.open(BASE / "images" / path) as im:
            return check(path, im.mode == "P", "n'a pas de palette")
    if path.endswith("float.tif"):
        return check(path, tifffile.imread(BASE / "images" / path).dtype == np.float32, "n'est pas à virgule")
    if path.endswith("animated.webp"):
        with Image.open(BASE / "images" / path) as im:
            return check(path, im.is_animated, "n'est pas animée")
    try:
        with Image.open(BASE / "images" / path) as im:
            im.load()
    except (OSError, SyntaxError, ValueError, Image.DecompressionBombError):
        return None
    return check(path, False, "Pillow l'ouvre sans se plaindre")


def protection():
    scene, bad = read_cv("protection/scene.png"), read_cv("protection/tampered.png")
    mask = read_cv("protection/mask.png")
    diff = np.argwhere(scene != bad)
    check("protection/tampered.png", len(diff) == 1 and mask[diff[0][0], diff[0][1]] == 255, "altération mal placée")


def main():
    on_disk = {p.relative_to(BASE / "images").as_posix() for p in (BASE / "images").rglob("*") if p.is_file()}
    check("fixtures", on_disk == FILES.keys(), f"fichiers en trop ou absents : {sorted(on_disk ^ FILES.keys())}")
    for path, e in FILES.items():
        data = (BASE / "images" / path).read_bytes()
        check(path, hashlib.sha256(data).hexdigest() == e["sha256"], "empreinte différente")
        if e["expect"] == "open":
            opened(path, e)
        elif e["expect"] == "refuse":
            hostile(path, e)
    with tifffile.TiffFile(BASE / "images/tiff/planar.tif") as t:
        same = np.array_equal(t.asarray().transpose(1, 2, 0), read_cv("tiff/plain.tif"))
        check("tiff/planar.tif", same and t.pages[0].planarconfig == 2, "plans séparés")
    with Image.open(BASE / "images/orientation/gps.jpg") as im:
        check("orientation/gps.jpg", 0x8825 in im.getexif(), "position GPS absente")
    tonal()
    protection()
    worst = colour()
    print(f"{len(FILES)} fichiers relus ; écart de couleur maximal " + ", ".join(f"{k} {v:.4f}" for k, v in worst.items()))
    print("\n".join(failures) or "aucun problème")
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()
