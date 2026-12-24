"""Petits profils ICC v2 à matrice, écrits ici : aucun profil tiers à redistribuer."""

import struct

import numpy as np

D50 = np.array([0.9642, 1.0, 0.8249])
BRADFORD = np.array([[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]])

# (primaires xy, blanc xy, gamma) ; « srgb » désigne la courbe par morceaux de sRGB.
SPACES = {
    "srgb": ([(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)], (0.3127, 0.3290), "srgb"),
    "display-p3": ([(0.680, 0.320), (0.265, 0.690), (0.150, 0.060)], (0.3127, 0.3290), "srgb"),
    "adobe-rgb": ([(0.64, 0.33), (0.21, 0.71), (0.15, 0.06)], (0.3127, 0.3290), 563 / 256),
    "prophoto": ([(0.7347, 0.2653), (0.1596, 0.8404), (0.0366, 0.0001)], (0.3457, 0.3585), 1.8),
}


def _xyz(xy):
    x, y = xy
    return np.array([x / y, 1.0, (1 - x - y) / y])


def matrix(space):
    """Matrice RGB linéaire -> XYZ D50, arrondie comme dans le profil (s15Fixed16)."""
    prim, white, _ = SPACES[space]
    p = np.array([_xyz(c) for c in prim]).T
    w = _xyz(white)
    m = p * np.linalg.solve(p, w)
    cone = (BRADFORD @ D50) / (BRADFORD @ w)
    m = np.linalg.inv(BRADFORD) @ np.diag(cone) @ BRADFORD @ m
    return np.round(m * 65536) / 65536


def encode(space, linear):
    """Linéaire [0, 1] -> valeur codée [0, 1]."""
    g = SPACES[space][2]
    v = np.clip(linear, 0, 1)
    if g == "srgb":
        return np.where(v <= 0.0031308, 12.92 * v, 1.055 * v ** (1 / 2.4) - 0.055)
    return v ** (1 / g)


def decode(space, value):
    g = SPACES[space][2]
    if g == "srgb":
        return np.where(value <= 0.04045, value / 12.92, ((value + 0.055) / 1.055) ** 2.4)
    return value**g


def _s15(v):
    return struct.pack(">i", int(round(v * 65536)))


def _curve(space):
    g = SPACES[space][2]
    if g == "srgb":
        table = np.round(decode(space, np.linspace(0, 1, 4096)) * 65535).astype(">u2")
        return b"curv\0\0\0\0" + struct.pack(">I", 4096) + table.tobytes()
    return b"curv\0\0\0\0" + struct.pack(">IH", 1, int(round(g * 256)))


def profile(space):
    name = f"TeraPhoto test {space}".encode("ascii")
    desc = b"desc\0\0\0\0" + struct.pack(">I", len(name) + 1) + name + b"\0" + b"\0" * (4 + 4 + 2 + 1 + 67)
    m = matrix(space)
    xyz = lambda v: b"XYZ \0\0\0\0" + b"".join(_s15(c) for c in v)  # noqa: E731
    curve = _curve(space)
    tags = [
        (b"desc", desc),
        (b"cprt", b"text\0\0\0\0TeraPhoto Studio, profil de test\0"),
        (b"wtpt", xyz(D50)),
        (b"rXYZ", xyz(m[:, 0])),
        (b"gXYZ", xyz(m[:, 1])),
        (b"bXYZ", xyz(m[:, 2])),
        (b"rTRC", curve),
        (b"gTRC", None),
        (b"bTRC", None),
    ]
    offset, body, table, last = 128 + 4 + 12 * len(tags), b"", b"", None
    for sig, data in tags:
        if data is not None:
            data += b"\0" * (-len(data) % 4)
            last = (offset + len(body), len(data))
            body += data
        table += sig + struct.pack(">II", *last)
    head = struct.pack(">I4sI4s4s4s", offset + len(body), b"\0\0\0\0", 0x02400000, b"mntr", b"RGB ", b"XYZ ")
    head += struct.pack(">6H", 2026, 12, 24, 0, 0, 0) + b"acsp" + b"\0" * 28
    head += b"".join(_s15(c) for c in D50) + b"\0" * 48
    assert len(head) == 128
    return head + struct.pack(">I", len(tags)) + table + body
