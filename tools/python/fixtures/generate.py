"""Fabrique les images de test. Tout est calculé : aucune photo, aucune personne.

python -I tools/python/fixtures/generate.py            écrit fixtures/images et le manifeste
python -I tools/python/fixtures/generate.py --check    refait tout à part et compare
python -I tools/python/fixtures/generate.py --lot 500 DOSSIER   lot synthétique pour T02, T14, T29
"""

import argparse
import hashlib
import io
import json
import struct
import sys
import tempfile
import zlib
from pathlib import Path

import cv2
import numpy as np
import tifffile
from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import icc  # noqa: E402
from heif import box, heif  # noqa: E402

ROOT = HERE.parents[2]
SEED = 20261224
entries = []


def rng(name):
    """Graine propre à chaque image : en ajouter une ne change pas les autres."""
    return np.random.default_rng([SEED, zlib.crc32(name.encode())])


def u8(v):
    return np.round(np.clip(v, 0, 1) * 255).astype(np.uint8)


def u16(v):
    return np.round(np.clip(v, 0, 1) * 65535).astype(np.uint16)


class Out:
    def __init__(self, base):
        self.base = base

    def add(self, path, data, about, tests, expect="open", **extra):
        """`expect` : open (doit s'ouvrir), refuse (doit être refusé), open_or_refuse (jamais faux)."""
        target = self.base / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        entries.append(
            {
                "path": path,
                "sha256": hashlib.sha256(data).hexdigest(),
                "bytes": len(data),
                "about": about,
                "tests": tests,
                "expect": expect,
                **extra,
            }
        )


def png(a, profile=None):
    """PNG 8 ou 16 bits. L'encodeur est écrit ici : Pillow ne sait pas écrire le RGB 16 bits."""
    a = np.asarray(a)
    channels = 1 if a.ndim == 2 else a.shape[2]
    depth = a.dtype.itemsize * 8
    kind = {1: 0, 3: 2, 4: 6}[channels]
    h, w = a.shape[:2]
    rows = a.astype(">u2" if depth == 16 else "u1").reshape(h, -1)
    raw = b"".join(b"\0" + r.tobytes() for r in rows)
    chunks = [(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, kind, 0, 0, 0))]
    if profile:
        chunks.append((b"iCCP", b"test\0\0" + zlib.compress(profile, 9)))
    chunks += [(b"IDAT", zlib.compress(raw, 9)), (b"IEND", b"")]
    return b"\x89PNG\r\n\x1a\n" + b"".join(chunk(*c) for c in chunks)


def chunk(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))


def pil(a, fmt, **kw):
    b = io.BytesIO()
    Image.fromarray(a).save(b, fmt, **kw)
    return b.getvalue()


def tif(a, **kw):
    b = io.BytesIO()
    kw.setdefault("photometric", "rgb" if a.ndim == 3 else "minisblack")
    tifffile.imwrite(b, a, metadata=None, software=False, datetime=None, **kw)
    return b.getvalue()


def scene(w, h):
    """Décor calculé : ciel, relief, feuillage, briques, fils fins. Linéaire, [0, 1]."""
    r = rng("scene")
    y, x = np.mgrid[0:h, 0:w].astype(np.float64)
    x, y = x / w, y / h
    img = np.stack([0.18 + 0.30 * y, 0.32 + 0.28 * y, 0.62 + 0.10 * y], -1)
    ridge = 0.45 + sum(np.sin(x * f + p) * a for f, p, a in [(7, 0.3, 0.06), (19, 1.1, 0.025), (53, 2.0, 0.008)])
    noise = np.zeros((h, w))
    for k in (8, 16, 32, 64, 128, 256):
        small = Image.fromarray(r.standard_normal((k * h // w + 2, k + 2)).astype(np.float32))
        noise += np.asarray(small.resize((w, h), Image.Resampling.BICUBIC), np.float64) / k**0.6
    noise = (noise - noise.min()) / np.ptp(noise)
    leaf = np.stack([0.05 + 0.18 * noise, 0.10 + 0.30 * noise, 0.03 + 0.08 * noise], -1)
    img = np.where((y > ridge)[..., None], leaf, img)
    wall = (x > 0.62) & (y > 0.35)
    row = np.floor(y * 40)
    joint = ((y * 40) % 1 < 0.12) | (((x * 40 + 0.5 * (row % 2)) % 1) < 0.07)
    brick = np.where(joint[..., None], 0.45, np.array([0.38, 0.13, 0.08]) * (0.7 + 0.6 * noise[..., None]))
    img = np.where(wall[..., None], brick, img)
    for i in range(5):
        wire = np.abs(y - (0.08 + 0.035 * i + 0.05 * (x - 0.5) ** 2)) < 0.6 / h
        img = np.where(wire[..., None], 0.02, img)
    return np.clip(img, 0, 1)


def shrink(a, k):
    h, w = a.shape[0] // k * k, a.shape[1] // k * k
    return a[:h, :w].reshape(h // k, k, w // k, k, -1).mean((1, 3))


def oriented():
    """Quatre coins de couleurs différentes et une barre : toute erreur d'orientation se voit."""
    a = np.full((96, 160, 3), 128, np.uint8)
    a[:48, :80], a[:48, 80:], a[48:, :80], a[48:, 80:] = (220, 40, 40), (40, 200, 60), (50, 70, 220), (230, 210, 50)
    a[16:32, 16:112] = 255
    return a


def exif(orientation=None, gps=False):
    e = Image.Exif()
    e[0x010F], e[0x0110] = "TeraPhoto", "Appareil fictif"
    if orientation:
        e[0x0112] = orientation
    if gps:
        # Latitude 0, longitude 0 : un point en pleine mer, qui n'appartient à personne.
        e[0x8825] = {1: "N", 2: (0.0, 0.0, 0.0), 3: "E", 4: (0.0, 0.0, 0.0)}
    return e.tobytes()


def tonal(out):
    ramp = np.arange(65536, dtype=np.uint32).reshape(256, 256)
    rgb = np.stack([ramp, 65535 - ramp, (ramp * 40503) & 65535], -1).astype(np.uint16)
    p = icc.profile("prophoto")
    about = "Les 65 536 valeurs possibles sur chaque canal"
    out.add("tonal/ramp16.png", png(rgb, p), about, ["T03"], size=[256, 256], depth=16, icc="prophoto")
    out.add("tonal/ramp16.tif", tif(rgb, iccprofile=p, compression="deflate"), about, ["T03"], size=[256, 256], depth=16, icc="prophoto")
    out.add("tonal/gray16.tif", tif(ramp.astype(np.uint16)), "Niveaux de gris 16 bits", ["T03"], size=[256, 256], depth=16)
    out.add("tonal/gray8.jpg", pil(u8(ramp / 65535), "JPEG", quality=95), "JPEG en niveaux de gris", ["T03"], size=[256, 256], depth=8)


def colour(out):
    """24 plages définies par leur couleur réelle, puis écrites dans quatre espaces."""
    lab = [(10 + 16 * i, 0, 0) for i in range(6)]
    lab += [(50, 28 * np.cos(t), 28 * np.sin(t)) for t in np.arange(6) * np.pi / 3]
    lab += [(38, 34, 22), (55, 22, 20), (68, 18, 19), (78, 12, 18), (28, 14, 14), (85, 5, 12)]
    lab += [(60, -30, 25), (35, 10, -38), (45, 45, 25), (75, 0, 55), (50, 35, -15), (50, -25, -18)]
    lab = np.array(lab, np.float64)
    f = np.stack([(lab[:, 0] + 16) / 116 + lab[:, 1] / 500, (lab[:, 0] + 16) / 116, (lab[:, 0] + 16) / 116 - lab[:, 2] / 200], -1)
    xyz = np.where(f > 6 / 29, f**3, 3 * (6 / 29) ** 2 * (f - 4 / 29)) * icc.D50
    for space in icc.SPACES:
        linear = xyz @ np.linalg.inv(icc.matrix(space)).T
        assert linear.min() > -1e-3 and linear.max() < 1.001, (space, linear.min(), linear.max())
        a = u16(icc.encode(space, linear)).reshape(4, 6, 3).repeat(32, 0).repeat(32, 1)
        out.add(
            f"colour/chart-{space}.tif",
            tif(a, iccprofile=icc.profile(space), compression="deflate"),
            f"24 plages de couleur connues, codées en {space}",
            ["T03", "T10"],
            size=[192, 128],
            depth=16,
            icc=space,
            reference="colour/chart.json",
        )
    ref = {"illuminant": "D50", "patchPx": 32, "columns": 6, "rows": 4, "lab": [[round(float(c), 4) for c in p] for p in lab]}
    out.add(
        "colour/chart.json",
        (json.dumps(ref, indent=1) + "\n").encode(),
        "Couleurs réelles (Lab D50) des 24 plages",
        ["T03", "T10"],
        expect="data",
    )
    for space in icc.SPACES:
        out.add(f"colour/{space}.icc", icc.profile(space), f"Profil {space} de test", ["T03"], expect="data")


def geometry(out):
    y, x = np.mgrid[0:256, 0:256]
    out.add(
        "geometry/checker.png", png(((x // 8 + y // 8) % 2 * 255).astype(np.uint8)), "Damier de 8 pixels", ["T06"], size=[256, 256], depth=8
    )
    pos = (x - 128) * np.cos(np.radians(5)) + (y - 128) * np.sin(np.radians(5))
    out.add(
        "geometry/edge.png",
        png(u16(0.2 + 0.6 * np.clip(pos + 0.5, 0, 1))),
        "Bord net incliné de 5 degrés : halos et netteté",
        ["T06", "T07"],
        size=[256, 256],
        depth=16,
    )
    r2 = (x - 128.0) ** 2 + (y - 128.0) ** 2
    out.add(
        "geometry/zoneplate.png",
        png(u8(0.5 + 0.5 * np.cos(np.pi * r2 / 256))),
        "Cercles de plus en plus serrés : moiré",
        ["T06", "T07"],
        size=[256, 256],
        depth=8,
    )
    lines = np.full((128, 256), 255, np.uint8)
    for i, step in enumerate((2, 3, 4, 6, 8, 12)):
        lines[8:56, 8 + i * 40 : 40 + i * 40][:, ::step] = 0
        lines[72:120, 8 + i * 40 : 40 + i * 40][::step] = 0
    out.add("geometry/lines.png", png(lines), "Traits fins, comme un texte ou un plan", ["T06"], size=[256, 128], depth=8)
    r = rng("wide")
    out.add(
        "geometry/wide.png",
        png((r.integers(0, 2, (24, 1250), dtype=np.uint8) * 255).repeat(16, 1)),
        "Très large : 20 000 pixels",
        ["T06", "T26"],
        size=[20000, 24],
        depth=8,
    )
    out.add(
        "geometry/tall.png",
        png(np.arange(5000, dtype=np.uint32).astype(np.uint8)[:, None]),
        "Un pixel de large",
        ["T06", "T26"],
        size=[1, 5000],
        depth=8,
    )
    out.add("geometry/one.png", png(np.array([[[200, 100, 50]]], np.uint8)), "Un seul pixel", ["T06", "T26"], size=[1, 1], depth=8)
    a = np.linspace(0, 1, 128)[None, :].repeat(96, 0)
    rgba = np.stack([u8(a * 0 + 0.9), u8(1 - a), u8(a), u8(a)], -1)
    out.add("geometry/alpha8.png", png(rgba), "Transparence progressive", ["T19"], size=[128, 96], depth=8, alpha=True)
    out.add(
        "geometry/alpha16.png", png(rgba.astype(np.uint16) * 257), "Transparence, 16 bits", ["T19"], size=[128, 96], depth=16, alpha=True
    )
    out.add(
        "geometry/alpha.webp",
        pil(rgba, "WEBP", lossless=True, exact=True),
        "Transparence, WebP sans perte",
        ["T19"],
        size=[128, 96],
        depth=8,
        alpha=True,
        reference="geometry/alpha8.png",
    )


def as_stored(base):
    """L'image telle qu'elle est enregistrée quand le sens n la redresse vers `base`."""
    stored = {1: base, 2: base[:, ::-1], 3: base[::-1, ::-1], 4: base[::-1], 5: base.transpose(1, 0, 2)}
    stored[6] = np.rot90(base, 1)
    stored[7] = base[::-1, ::-1].transpose(1, 0, 2)
    stored[8] = np.rot90(base, -1)
    return {n: np.ascontiguousarray(a) for n, a in stored.items()}


def orientation(out):
    base = oriented()
    out.add("orientation/upright.png", png(base), "Image droite, référence des huit suivantes", ["T03"], size=[160, 96], depth=8)
    for n, a in as_stored(base).items():
        data = pil(a, "JPEG", quality=98, subsampling=0, exif=exif(n))
        out.add(
            f"orientation/exif-{n}.jpg",
            data,
            f"Orientation EXIF {n}",
            ["T03"],
            size=[160, 96],
            depth=8,
            orientation=n,
            reference="orientation/upright.png",
            tolerance=8,
        )
    out.add(
        "orientation/gps.jpg",
        pil(base, "JPEG", quality=95, exif=exif(1, gps=True)),
        "Position GPS fictive, à retirer à l'export",
        ["T19", "T27"],
        size=[160, 96],
        depth=8,
        gps=True,
    )


def quality(out):
    big = scene(960, 640)
    enc = lambda a: u8(icc.encode("srgb", a))  # noqa: E731
    out.add("quality/truth.png", png(enc(big)), "Décor calculé : vérité terrain", ["T06", "T07"], size=[960, 640], depth=8)
    for k in (2, 4):
        small = shrink(big, k)
        out.add(
            f"quality/half-{k}.png",
            png(enc(small)),
            f"Même décor, réduit {k} fois en lumière linéaire",
            ["T06"],
            size=[960 // k, 640 // k],
            depth=8,
            reference="quality/truth.png",
        )
    small = shrink(big, 2)
    r = rng("noise")
    electrons = r.poisson(small * 400) + r.normal(0, 4, small.shape)
    out.add(
        "quality/noisy.png",
        png(enc(electrons / 400)),
        "Réduit 2 fois, bruit de capteur simulé",
        ["T07"],
        size=[480, 320],
        depth=8,
        reference="quality/half-2.png",
    )
    hot = enc(small)
    hot[r.integers(0, 320, 60), r.integers(0, 480, 60)] = 255
    out.add(
        "quality/hot-pixels.png",
        png(hot),
        "Réduit 2 fois, 60 pixels chauds",
        ["T07"],
        size=[480, 320],
        depth=8,
        reference="quality/half-2.png",
    )
    for q in (10, 50, 90):
        out.add(
            f"quality/jpeg-{q}.jpg",
            pil(enc(small), "JPEG", quality=q),
            f"Réduit 2 fois, JPEG qualité {q}",
            ["T07"],
            size=[480, 320],
            depth=8,
            reference="quality/half-2.png",
        )
    out.add(
        "quality/progressive.jpg",
        pil(enc(small), "JPEG", quality=90, progressive=True),
        "JPEG progressif",
        ["T03"],
        size=[480, 320],
        depth=8,
        reference="quality/half-2.png",
    )
    out.add(
        "quality/lossy.webp",
        pil(enc(small), "WEBP", quality=80),
        "WebP avec pertes",
        ["T03", "T19"],
        size=[480, 320],
        depth=8,
        reference="quality/half-2.png",
    )


def protection(out):
    """Zone protégée dessinée : vérifie le contrôle pixel à pixel, pas la détection des visages."""
    w, h = 480, 320
    base = shrink(scene(960, 640), 2)
    y, x = np.mgrid[0:h, 0:w]
    dist = np.hypot((x - 200) / 70, (y - 150) / 92)
    r = rng("texture")
    skin = np.array([0.42, 0.24, 0.16]) * (0.85 + 0.3 * r.random((h, w, 1)))
    a = np.where((dist < 1)[..., None], skin, base)
    mask = np.clip((1.12 - dist) / 0.12, 0, 1)
    out.add(
        "protection/scene.png", png(u16(icc.encode("srgb", a))), "Ovale texturé sur un décor", ["T08", "T32", "T34"], size=[w, h], depth=16
    )
    out.add(
        "protection/mask.png",
        png(u8(mask)),
        "Masque de référence : 255 dans l'ovale, bord progressif",
        ["T08", "T32", "T34"],
        size=[w, h],
        depth=8,
    )
    bad = u16(icc.encode("srgb", a))
    bad[150, 200, 0] ^= 1
    out.add(
        "protection/tampered.png",
        png(bad),
        "Un seul bit changé dans la zone protégée : doit être rejeté",
        ["T08"],
        size=[w, h],
        depth=16,
        reference="protection/scene.png",
    )


def tiff_variants(out):
    a = rng("tiff").integers(0, 65536, (160, 240, 3), dtype=np.uint16)
    ref = "tiff/plain.tif"
    kw = {"size": [240, 160], "depth": 16}
    out.add(ref, tif(a), "TIFF 16 bits simple, référence des suivants", ["T03"], **kw)
    for name, about, opts in [
        ("lzw-predictor", "LZW avec prédiction", {"compression": "lzw", "predictor": True}),
        ("tiled", "Pavé par tuiles", {"tile": (64, 64), "compression": "deflate"}),
        ("bigtiff", "BigTIFF", {"bigtiff": True}),
    ]:
        out.add(f"tiff/{name}.tif", tif(a, **opts), about, ["T03"], reference=ref, **kw)
    out.add("tiff/bigendian.tif", tif(a.astype(">u2"), byteorder=">"), "Octets inversés", ["T03"], reference=ref, **kw)
    # libtiff, donc la plupart des logiciels, répète certaines valeurs pour chaque couleur.
    libtiff = cv2.imencode(".tif", a[..., ::-1])[1].tobytes()
    out.add("tiff/libtiff.tif", libtiff, "Écrit par libtiff : une valeur par couleur", ["T03"], reference=ref, **kw)
    planar = tif(a.transpose(2, 0, 1), planarconfig="separate")
    out.add(
        "tiff/planar.tif",
        planar,
        "Plans séparés : à réassembler ou à refuser, jamais à lire de travers",
        ["T03", "T26"],
        expect="open_or_refuse",
        reference=ref,
        **kw,
    )
    cmyk = rng("cmyk").integers(0, 256, (64, 64, 4), dtype=np.uint8)
    out.add(
        "tiff/cmyk.tif",
        tif(cmyk, photometric="separated"),
        "CMJN : non pris en charge",
        ["T03", "T26"],
        expect="refuse",
        size=[64, 64],
        depth=8,
    )
    first, second = rng("pages").integers(0, 256, (2, 24, 32, 3), dtype=np.uint8)
    kw = {"size": [32, 24], "depth": 8}
    for name, after, kind, about in [
        ("two-pages", second, 0, "Deux pages : la première s'ouvre, avec un avertissement"),
        ("with-preview", first[::2, ::2], 1, "Copie réduite à la suite : ce n'est pas une autre page"),
    ]:
        file = io.BytesIO()
        with tifffile.TiffWriter(file) as t:
            for a, subfile in [(first, 0), (after, kind)]:
                t.write(a, photometric="rgb", subfiletype=subfile, metadata=None, software=False, datetime=None)
        out.add(f"tiff/{name}.tif", file.getvalue(), about, ["T03"], **kw)
    ramp = np.linspace(0, 65535, 256).astype(np.uint16)
    odd = {
        "palette": tif(first[..., 0], photometric="palette", colormap=np.stack([ramp, ramp[::-1], ramp])),
        "float": tif(first.astype(np.float32) / 255),
    }
    for name, about in [("palette", "Couleurs à palette"), ("float", "Nombres à virgule de 32 bits")]:
        text = f"{about} : refusé, avec sa raison"
        out.add(f"tiff/{name}.tif", odd[name], text, ["T03", "T26"], expect="refuse", size=[32, 24])


def webp(out):
    """Pillow utilise la bibliothèque de référence, libwebp ; le moteur en a une autre."""
    ref = "webp/lossless.webp"
    a = scene(240, 160)
    a = a if a.dtype == np.uint8 else u8(a)
    kw = {"size": [240, 160], "depth": 8}
    out.add(
        ref,
        pil(np.ascontiguousarray(np.rot90(a)), "WEBP", lossless=True, exif=exif(6)),
        "WebP sans perte, à redresser",
        ["T03", "T04"],
        orientation=6,
        reference="webp/plain.png",
        tolerance=0,
        **kw,
    )
    out.add("webp/plain.png", png(a), "La même image en PNG, non tournée", ["T03"], **kw)
    out.add("webp/lossy.webp", pil(a, "WEBP", quality=90), "WebP avec perte", ["T03"], **kw)
    clear = np.dstack([a, np.linspace(0, 255, a.shape[1]).round().astype(np.uint8)[None].repeat(a.shape[0], 0)])
    out.add("webp/alpha.webp", pil(clear, "WEBP", lossless=True, exact=True), "WebP transparent", ["T03"], alpha=True, **kw)
    frames = [Image.fromarray(np.full((32, 32, 3), v, np.uint8)) for v in (0, 255)]
    b = io.BytesIO()
    frames[0].save(b, "WEBP", save_all=True, append_images=frames[1:], lossless=True)
    out.add("webp/animated.webp", b.getvalue(), "Animation : refusée", ["T26"], expect="refuse", size=[32, 32], depth=8)


def heic(out):
    """Fichiers bâtis comme ceux d'un iPhone. Les pixels ne se lisent qu'avec les extensions de Windows."""
    base = oriented()
    ref = "orientation/upright.png"
    kw = {"size": [160, 96], "depth": 8, "reference": ref, "tolerance": 8}
    xmp = b"""<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Titre d'essai</rdf:li>
</rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"""
    for n, a in as_stored(base).items():
        # L'EXIF annonce un autre sens : seul celui du fichier compte.
        data = heif(a, turn=n, exif=exif(n % 8 + 1, gps=n == 6), xmp=xmp)
        out.add(f"heic/turn-{n}.heic", data, f"Mosaïque à redresser, sens {n}", ["T03"], orientation=n, gps=n == 6, **kw)
    out.add("heic/single.heic", heif(base, tile=0), "Une seule image, sans mosaïque", ["T03"], orientation=1, **kw)
    chart = tifffile.imread(io.BytesIO((out.base / "colour/chart-display-p3.tif").read_bytes()))
    small = {"size": [192, 128], "depth": 8, "reference": "colour/chart.json"}
    data = heif(np.round(chart / 257).astype(np.uint8), icc=icc.profile("display-p3"))
    out.add("heic/p3.heic", data, "24 couleurs connues, profil Display P3", ["T03", "T10"], icc="display-p3", **small)
    data = heif(np.round(chart / 257).astype(np.uint8), nclx=(12, 13, 6))
    out.add("heic/p3-coded.heic", data, "Les mêmes, Display P3 donné par un code", ["T03", "T10"], **small)
    data = heif(chart, icc=icc.profile("display-p3"))
    out.add("heic/p3-10bit.heic", data, "Les mêmes, en 10 bits", ["T03", "T10"], icc="display-p3", **{**small, "depth": 10})
    t = ["T26"]
    no = lambda n, d, about, **k: out.add(f"heic/{n}.heic", d, about, t, expect="refuse", **k)  # noqa: E731
    no("hdr", heif(chart, nclx=(9, 16, 9)), "Couleurs HDR : refusées, avec leur raison")
    no("cropped", heif(base, crop=(80, 48)), "Recadrage caché : refusé, la partie coupée ne doit pas réapparaître")
    good = heif(base)
    no("truncated", good[: len(good) * 6 // 10], "HEIC coupé")
    no("bomb", heif(base, size=(60000, 60000)), "Petit fichier annonçant 3,6 milliards de pixels", size=[60000, 60000])
    avif = box("ftyp", b"avif", bytes(4), b"mif1avif") + good[24:]
    no("avif", avif, "AVIF : pas encore pris en charge")


def hostile(out):
    """Fichiers abîmés ou piégés : refus propre attendu, sans blocage ni mémoire démesurée."""
    good = png(oriented())
    jpg = pil(oriented(), "JPEG", quality=90)
    t = ["T26"]
    add = lambda n, d, about, **k: out.add(f"hostile/{n}", d, about, t, **{"expect": "refuse", **k})  # noqa: E731
    add("empty.jpg", b"", "Fichier vide")
    add("text.jpg", b"Ceci n'est pas une image.\n" * 20, "Texte renommé en .jpg")
    add(
        "really-png.jpg",
        good,
        "PNG renommé en .jpg : le contenu fait foi",
        expect="open",
        size=[160, 96],
        depth=8,
        reference="orientation/upright.png",
    )
    add("truncated.png", good[: len(good) * 6 // 10], "PNG coupé")
    add("truncated.jpg", jpg[: len(jpg) // 2], "JPEG coupé")
    crc = bytearray(good)
    crc[good.index(b"IDAT") + 20] ^= 0xFF
    add("corrupt.png", bytes(crc), "PNG dont un octet a changé")
    ihdr = struct.pack(">IIBBBBB", 60000, 60000, 8, 2, 0, 0, 0)
    bomb = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(b"\0" * 180001, 9)) + chunk(b"IEND", b"")
    add("bomb.png", bomb, "Petit fichier annonçant 3,6 milliards de pixels", size=[60000, 60000])
    zero = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 0, 10, 8, 2, 0, 0, 0)) + chunk(b"IEND", b"")
    add("zero-width.png", zero, "Largeur nulle")
    small = tif(np.zeros((8, 8, 3), np.uint8))
    add("bad-offset.tif", small[:4] + struct.pack("<I", 0x7FFFFFF0) + small[8:], "TIFF pointant hors du fichier")
    ifd = struct.unpack("<I", small[4:8])[0]
    count = struct.unpack("<H", small[ifd : ifd + 2])[0]
    end = ifd + 2 + 12 * count
    add(
        "loop.tif",
        small[:end] + struct.pack("<I", ifd) + small[end + 4 :],
        "TIFF dont les pages tournent en rond : première page ou refus, sans blocage",
        expect="open_or_refuse",
        size=[8, 8],
        depth=8,
    )
    icc_bad = png(oriented(), b"\0\0\0\x80" + b"\xff" * 124)
    add(
        "bad-icc.png",
        icc_bad,
        "Profil couleur illisible : image ouverte, sRGB supposé et annoncé",
        expect="open",
        size=[160, 96],
        depth=8,
        reference="orientation/upright.png",
    )


def lot(count, folder):
    """Images toutes différentes, avec 5 % de doublons exacts et 5 % de doublons proches."""
    folder.mkdir(parents=True, exist_ok=True)
    if any(folder.iterdir()):
        sys.exit(f"dossier non vide : {folder}")
    base = scene(1200, 800)
    data = []
    for i in range(count):
        r = np.random.default_rng([SEED, i])
        if i % 20 == 7:
            data.append(data[i - 1])
        else:
            j = i - 1 if i % 20 == 14 else i
            s = np.random.default_rng([SEED, j])
            w, h = int(s.integers(500, 1000)), int(s.integers(400, 700))
            x, y = int(s.integers(0, 1200 - w)), int(s.integers(0, 800 - h))
            gain = s.uniform(0.6, 1.3, 3) * (1.02 if j != i else 1.0)
            a = base[y : y + h, x : x + w] * gain
            data.append(pil(u8(icc.encode("srgb", a)), "JPEG", quality=int(r.integers(80, 96))))
        name = f"{i:04d} été ü 写真.jpg" if i % 25 == 3 else f"{i:04d}.jpg"
        (folder / name).write_bytes(data[-1])
    print(f"{count} images dans {folder}")


def build(base):
    entries.clear()
    out = Out(base)
    for step in (tonal, colour, geometry, orientation, quality, protection, tiff_variants, webp, heic, hostile):
        step(out)
    return {
        "schemaVersion": 1,
        "origin": "Images entièrement calculées par tools/python/fixtures/generate.py. Aucune photo, aucune personne.",
        "files": sorted(entries, key=lambda e: e["path"]),
    }


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--check", action="store_true")
    p.add_argument("--lot", nargs=2, metavar=("NOMBRE", "DOSSIER"))
    args = p.parse_args()
    if args.lot:
        return lot(int(args.lot[0]), Path(args.lot[1]))
    target = ROOT / "fixtures"
    if not args.check:
        manifest = build(target / "images")
        text = json.dumps(manifest, indent=1, ensure_ascii=False) + "\n"
        (target / "manifest.json").write_bytes(text.encode())
        total = sum(e["bytes"] for e in manifest["files"])
        return print(f"{len(manifest['files'])} fichiers, {total / 1e6:.2f} Mo")
    with tempfile.TemporaryDirectory() as tmp:
        fresh = {e["path"]: e["sha256"] for e in build(Path(tmp))["files"]}
    known = {e["path"]: e["sha256"] for e in json.loads((target / "manifest.json").read_text("utf8"))["files"]}
    wrong = sorted(k for k in fresh.keys() | known.keys() if fresh.get(k) != known.get(k))
    print("identiques" if not wrong else "différents : " + ", ".join(wrong), f"({len(fresh)} fichiers refaits)")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
