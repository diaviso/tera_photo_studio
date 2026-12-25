"""Compare des conversions ONNX au modèle de Google, sur des images calculées.

python -I tools/models/compare.py <original.tflite> <conversion.onnx>... [--durees]

Sort avec le code 1 si une conversion s'écarte trop de l'original.
"""

import statistics
import sys
import time
from pathlib import Path

import numpy as np
import onnxruntime as ort
from ai_edge_litert.interpreter import Interpreter, OpResolverType

# Écart accepté sur une valeur rendue par un modèle.
LIMIT = 5e-4
SKINS = [(232, 190, 165), (205, 150, 115), (150, 100, 70), (95, 62, 45)]


def google(path: str, threads: int, plain: bool = False):
    """Le fichier de Google dans le moteur de Google, avec ou sans son accélérateur."""
    how = OpResolverType.AUTO
    if plain:
        how = OpResolverType.BUILTIN_WITHOUT_DEFAULT_DELEGATES
    engine = Interpreter(path, num_threads=threads, experimental_op_resolver_type=how)
    engine.allocate_tensors()
    (entry,) = engine.get_input_details()
    exits = [e["index"] for e in engine.get_output_details()]

    def run(image):
        engine.set_tensor(entry["index"], image)
        engine.invoke()
        return [engine.get_tensor(e) for e in exits]

    return run, entry["shape"][1]


def converted(path: str, threads: int):
    """Une conversion dans ONNX Runtime, réglé comme dans l'application."""
    options = ort.SessionOptions()
    options.intra_op_num_threads = threads
    options.inter_op_num_threads = 1
    options.enable_mem_pattern = False
    options.use_deterministic_compute = True
    options.log_severity_level = 3
    engine = ort.InferenceSession(path, options, ["CPUExecutionProvider"])
    (entry,) = engine.get_inputs()
    names = [e.name for e in engine.get_outputs()]
    return (lambda image: engine.run(names, {entry.name: image})), names


def face(side: int, x: float, y: float, height: float, skin: int) -> np.ndarray:
    """Un visage dessiné. Distances comptées en hauteurs de visage."""
    v, u = np.mgrid[:side, :side] + 0.5
    u, v = (u - x * side) / (height * side), (v - y * side) / (height * side)
    image = np.full((side, side, 3), 185.0) - 25 * (u + v)[..., None]

    def oval(cx, cy, rx, ry, colour, part=1.0, soft=0.12):
        away = np.hypot((u - cx) / rx, (v - cy) / ry)
        part = part * np.clip((1 + soft - away) / (2 * soft), 0, 1)[..., None]
        image[:] = image * (1 - part) + np.asarray(colour, float) * part

    tone = np.array(SKINS[skin])
    oval(0, 1.75, 1.05, 1.1, (70, 85, 120))
    oval(0, 0.62, 0.22, 0.3, tone * 0.8)
    oval(0, -0.12, 0.5, 0.62, (40, 29, 23))
    depth = np.sqrt(np.clip(1 - (u / 0.39) ** 2 - (v / 0.52) ** 2, 0, 1))[..., None]
    oval(0, 0, 0.38, 0.51, tone * (0.6 + 0.45 * depth), soft=0.04)
    for s in (-1, 1):
        oval(s * 0.165, -0.075, 0.115, 0.075, tone * 0.45, 0.35, 0.5)
        oval(s * 0.165, -0.06, 0.078, 0.034, (236, 232, 228))
        oval(s * 0.165, -0.06, 0.034, 0.034, (30, 22, 18))
        oval(s * 0.165, -0.16, 0.1, 0.016, (40, 29, 23), 0.9, 0.4)
        oval(s * 0.03, 0.143, 0.016, 0.01, (45, 22, 18), 0.85, 0.5)
    oval(0.045, 0.05, 0.022, 0.1, tone * 0.5, 0.35, 0.6)
    oval(0, 0.255, 0.115, 0.036, (178, 82, 80), 0.85, 0.25)
    oval(0, 0.252, 0.1, 0.007, (80, 28, 30), 0.9, 0.5)
    return image


def pictures(side: int) -> dict[str, np.ndarray]:
    """Images calculées, toujours les mêmes : valeurs de 0 à 255."""
    rng = np.random.default_rng(20261225)
    y, x = np.mgrid[:side, :side]
    grid = np.ones((side, side, 3))
    out = {
        "noir": 0 * grid,
        "blanc": 255 * grid,
        "gris": 128 * grid,
        "rouge": 255 * grid * (1, 0, 0),
        "vert": 255 * grid * (0, 1, 0),
        "bleu": 255 * grid * (0, 0, 1),
        "bruit": rng.uniform(0, 255, grid.shape),
        "bruit doux": rng.normal(128, 25, grid.shape),
        "bruit noir et blanc": 255 * grid * rng.integers(0, 2, (side, side, 1)),
        "taches": rng.uniform(0, 255, (8, 8, 3))
        .repeat(side // 8, 0)
        .repeat(side // 8, 1),
        "dégradé couché": 255 * grid * (x / (side - 1))[..., None],
        "dégradé debout": 255 * grid * (y / (side - 1))[..., None],
        "dégradé en couleurs": np.dstack([x, y, side - 1 - x]) * 255 / (side - 1),
        "dégradé rond": 255 - np.hypot(x - side / 2, y - side / 2)[..., None] * grid,
        "damier fin": 255 * grid * ((x + y) % 2)[..., None],
        "damier large": 255 * grid * ((x // 16 + y // 16) % 2)[..., None],
        "rayures": 255 * grid * (x // 4 % 2)[..., None],
        "deux moitiés": 255 * grid * (x < side / 2)[..., None],
        "disque": 255
        * grid
        * (np.hypot(x - side / 3, y - side / 2) < side / 5)[..., None],
    }
    boxes = 90 * grid
    for left, top, width, height in rng.integers(side // 10, side // 2, (12, 4)):
        boxes[top : top + height, left : left + width] = rng.uniform(0, 255, 3)
    out["rectangles"] = boxes
    places = [(0.5, 0.45, 0.5), (0.4, 0.5, 0.33), (0.6, 0.4, 0.2), (0.5, 0.5, 0.8)]
    for skin, place in enumerate(places):
        out[f"visage {skin + 1}"] = face(side, *place, skin)
    out["visage et bruit"] = out["visage 1"] + rng.normal(0, 20, grid.shape)
    return {n: np.clip(np.rint(v), 0, 255) for n, v in out.items()}


def meaning(name: str, values: np.ndarray) -> np.ndarray:
    """Ce que l'application tire d'une sortie : des parts de 0 à 1, ou des pixels."""
    if name == "scores":
        return 1 / (1 + np.exp(-values.astype(float)))
    if name == "Identity":
        parts = np.exp(values.astype(float) - values.max(-1, keepdims=True))
        return parts / parts.sum(-1, keepdims=True)
    return values


def gaps(original: str, versions: dict) -> bool:
    """Tableau des écarts. Rend `True` si toutes les conversions sont justes."""
    reference, side = google(original, 1)
    images = pictures(side)
    inputs = [
        ((v - 127.5) / 127.5).astype(np.float32)[np.newaxis] for v in images.values()
    ]
    wanted = [reference(i) for i in inputs]
    names = next(iter(versions.values()))[1]
    print(f"\n{Path(original).name}, {len(images)} images\n")
    print("| Version | Sortie | Écart maximal | Écart moyen | Une fois lu, au plus |")
    print("|---|---|---|---|---|")
    good = True
    plain = google(original, 1, plain=True)[0]
    for version, run in [
        ("Google sans accélérateur", plain),
        *((n, v[0]) for n, v in versions.items()),
    ]:
        found = [run(i) for i in inputs]
        for k, name in enumerate(names):
            pairs = [(f[k], w[k]) for f, w in zip(found, wanted, strict=True)]
            if any(f.shape != w.shape or not np.isfinite(f).all() for f, w in pairs):
                raise ValueError(f"{version} : sortie {name} illisible")
            apart = np.array([np.abs(f - w) for f, w in pairs])
            read = max(
                np.abs(meaning(name, f) - meaning(name, w)).max() for f, w in pairs
            )
            note = ""
            if name == "Identity":
                other = sum((f.argmax(-1) != w.argmax(-1)).sum() for f, w in pairs)
                note = f" ; {other} pixels sur {apart[..., 0].size} changent de classe"
            print(
                f"| {version} | {name} | {apart.max():.1e} | {apart.mean():.1e} "
                f"| {read:.1e}{note} |"
            )
            if run is not plain:
                good &= bool(apart.max() <= LIMIT)
    for k, name in enumerate(names):
        values = np.array([w[k] for w in wanted])
        print(f"\n{name} : valeurs de {values.min():.1f} à {values.max():.1f}", end="")
        if name == "scores":
            best = meaning(name, values).max((1, 2, 3))
            seen = [n for n, s in zip(images, best, strict=True) if s >= 0.3]
            print(f" ; visages vus : {', '.join(seen) or 'aucun'}", end="")
        if name == "Identity":
            print(f" ; classes vues : {np.unique(values.argmax(-1)).tolist()}", end="")
    print()
    return good


def durations(original: str, paths: dict) -> None:
    """Durée médiane d'une exécution, une version ouverte à la fois, en trois tours."""
    side = google(original, 1)[1]
    image = ((face(side, 0.5, 0.45, 0.5, 1) - 127.5) / 127.5).astype(np.float32)
    versions = {"Google": lambda threads: google(original, threads)[0]}
    for name, path in paths.items():
        versions[name] = lambda threads, path=path: converted(path, threads)[0]
    times = {}
    for _ in range(3):
        for threads in (1, 6):
            for name, start in versions.items():
                run, end = start(threads), 0.0
                for k in range(1000):
                    begin = time.perf_counter()
                    run(image[np.newaxis])
                    now = time.perf_counter()
                    # Les cinq premières exécutions échauffent le moteur.
                    if k == 5:
                        end = now + 1
                    if k >= 5:
                        times.setdefault((name, threads), []).append(now - begin)
                    if end and now > end:
                        break
    print("\n| Version | 1 fil | 6 fils |\n|---|---|---|")
    for name in versions:
        one, six = (1000 * statistics.median(times[name, t]) for t in (1, 6))
        print(f"| {name} | {one:.2f} ms | {six:.2f} ms |")


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    ort.disable_telemetry_events()
    words = [w for w in sys.argv[1:] if w != "--durees"]
    if len(words) < 2:
        sys.exit(__doc__)
    original, *paths = words
    # Dossier et nom : deux conversions portent parfois le même nom.
    paths = {"/".join(Path(p).parts[-2:]): p for p in paths}
    print(f"ONNX Runtime {ort.__version__}, processeur")
    good = gaps(original, {n: converted(p, 1) for n, p in paths.items()})
    if "--durees" in sys.argv:
        durations(original, paths)
    print(f"\n{'BON' if good else 'ÉCART TROP GRAND'}, limite {LIMIT}")
    sys.exit(not good)


if __name__ == "__main__":
    main()
