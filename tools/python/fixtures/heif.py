"""Assemble des fichiers HEIC comme ceux d'un iPhone : une mosaïque de tuiles, un sens, un profil.

La compression HEVC vient de pillow-heif, outil d'essai jamais livré. L'assemblage est écrit ici
pour pouvoir fabriquer aussi des fichiers rares ou piégés.
"""

import io
import struct

import numpy as np
import pillow_heif

# Rotations (quarts de tour, sens inverse des aiguilles) et miroirs qui valent chaque sens EXIF.
TURNS = {
    1: [],
    2: [("imir", 1)],
    3: [("irot", 2)],
    4: [("imir", 0)],
    5: [("irot", 1), ("imir", 0)],
    6: [("irot", 3)],
    7: [("irot", 3), ("imir", 0)],
    8: [("irot", 1)],
}


def box(kind, *parts):
    body = b"".join(parts)
    return struct.pack(">I", len(body) + 8) + kind.encode() + body


def full(kind, *parts, version=0, flags=0):
    return box(kind, struct.pack(">I", version << 24 | flags), *parts)


def find(data, *path):
    """Contenu de la première boîte de ce chemin."""
    skip = {"meta": 4}
    for name in path:
        at = 0
        while data[at + 4 : at + 8] != name.encode():
            at += struct.unpack(">I", data[at : at + 4])[0]
        size = struct.unpack(">I", data[at : at + 4])[0] or len(data) - at
        data = data[at + 8 + skip.get(name, 0) : at + size]
    return data


def coded(a, quality):
    """Une image HEVC : ses réglages (`hvcC`) et ses octets."""
    deep = a.dtype == np.uint16
    h, w = a.shape[:2]
    image = pillow_heif.from_bytes("RGB;16" if deep else "RGB", (w, h), a.tobytes())
    out = io.BytesIO()
    image.save(out, quality=quality, chroma=420)
    data = out.getvalue()
    return box("hvcC", find(data, "meta", "iprp", "ipco", "hvcC")), find(data, "mdat")


def heif(a, turn=1, quality=95, tile=64, icc=None, nclx=(1, 13, 6), exif=None, xmp=None, crop=None, size=None, kind="hvc1"):
    """`a` : pixels tels qu'enregistrés. `tile` nul : une seule image, sans mosaïque."""
    h, w = a.shape[:2]
    tiles = [a]
    if tile:
        rows, columns = -(-h // tile), -(-w // tile)
        whole = np.pad(a, ((0, rows * tile - h), (0, columns * tile - w), (0, 0)), "edge")
        tiles = [whole[y : y + tile, x : x + tile] for y in range(0, rows * tile, tile) for x in range(0, columns * tile, tile)]
    codes = [coded(np.ascontiguousarray(t), quality) for t in tiles]
    assert all(c[0] == codes[0][0] for c in codes)
    th, tw = tiles[0].shape[:2]
    bits = 10 if a.dtype == np.uint16 else 8
    w, h = size or (w, h)

    # Propriétés : 1 à 3 pour les tuiles, les suivantes pour la photo entière.
    shared = [codes[0][0], full("ispe", struct.pack(">II", tw, th)), full("pixi", bytes([3, bits, bits, bits]))]
    own = [full("ispe", struct.pack(">II", w, h)), shared[2]]
    if nclx:
        own.append(box("colr", b"nclx", struct.pack(">HHHB", *nclx, 0x80)))
    if icc:
        own.append(box("colr", b"prof", icc))
    if crop:
        own.append(box("clap", struct.pack(">IIIIiIiI", *(v for n in (*crop, 0, 0) for v in (n, 1)))))
    own += [box(k, bytes([v])) for k, v in TURNS[turn]]

    items = [(kind, c[1], b"") for c in codes]
    primary = 1
    maps = []
    if tile:
        grid = struct.pack(">BBBBHH", 0, 0, rows - 1, columns - 1, w, h)
        maps = [(i + 1, [0x81, 2, 3]) for i in range(len(items))]
        items.append(("grid", grid, b""))
        primary = len(items)
        properties = shared + own
        maps.append((primary, [4 + i for i in range(len(own))]))
    else:
        properties = shared[:1] + own
        maps.append((1, [0x81] + [2 + i for i in range(len(own))]))
    refs = b""
    if tile:
        numbers = range(1, primary)
        refs += box("dimg", struct.pack(f">HH{len(numbers)}H", primary, len(numbers), *numbers))
    for name, data, mime in (("Exif", exif and b"\0\0\0\6" + exif, b""), ("mime", xmp, b"application/rdf+xml\0")):
        if data:
            items.append((name, data, mime))
            refs += box("cdsc", struct.pack(">HHH", len(items), 1, primary))

    entries = [
        full("infe", struct.pack(">HH", i + 1, 0), k.encode(), b"\0", mime, version=2, flags=int(k != "grid" and i + 1 < primary))
        for i, (k, _, mime) in enumerate(items)
    ]
    ipma = b"".join(struct.pack(">HB", i, len(p)) + bytes(p) for i, p in maps)
    head = box("ftyp", b"heic", bytes(4), b"mif1heic")

    def meta(start):
        places, at = b"", start
        for i, (_, data, _) in enumerate(items):
            places += struct.pack(">HHHII", i + 1, 0, 1, at, len(data))
            at += len(data)
        return full(
            "meta",
            full("hdlr", bytes(4), b"pict", bytes(13)),
            full("pitm", struct.pack(">H", primary)),
            full("iloc", b"\x44\0", struct.pack(">H", len(items)), places),
            full("iinf", struct.pack(">H", len(items)), *entries),
            full("iref", refs) if refs else b"",
            box("iprp", box("ipco", *properties), full("ipma", struct.pack(">I", len(maps)), ipma)),
        )

    start = len(head) + len(meta(0)) + 8
    return head + meta(start) + box("mdat", *(data for _, data, _ in items))
