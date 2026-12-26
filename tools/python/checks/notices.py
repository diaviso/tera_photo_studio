"""Rassemble les licences des bibliothèques livrées dans l'application.

python -I tools/python/checks/notices.py <sortie.txt>
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TARGET = "x86_64-pc-windows-msvc"
NAMES = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)", re.IGNORECASE)
#: Lecteur RAW, compilé à part par scripts/libraw.ps1. LibRaw laisse choisir sa licence : CDDL-1.0 ici (ADR-03).
NATIVE = [
    ("LibRaw", "0.22.2", "CDDL-1.0", "https://github.com/LibRaw/LibRaw", ["COPYRIGHT", "LICENSE.CDDL"]),
    ("libjpeg-turbo", "3.2.2", "IJG AND BSD-3-Clause", "https://github.com/libjpeg-turbo/libjpeg-turbo", ["LICENSE.md", "README.ijg"]),
    ("zlib", "1.3.2", "Zlib", "https://github.com/madler/zlib", ["LICENSE"]),
]
#: Lecteur HEIC, compilé à part par scripts/heic.ps1 (ADR-26). Ce fichier contient aussi le texte de la GPL, que la LGPL complète.
HEIC = ("libde265", "1.1.3", "LGPL-3.0-or-later", "https://github.com/strukturag/libde265/tree/v1.1.3", ["COPYING"])
#: Moteur de calcul et modèles de la recherche des personnes (scripts/modeles.ps1).
ENGINE = (
    "ONNX Runtime",
    "1.24.4",
    "MIT",
    "https://github.com/microsoft/onnxruntime",
    ["onnxruntime-licence.txt", "onnxruntime-notices.txt"],
)
#: Fait travailler la puce graphique. Les conditions de Microsoft permettent de la livrer dans une application Windows.
GRAPHICS = (
    "DirectML",
    "1.15.4",
    "Microsoft DirectML",
    "https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4",
    ["directml-licence.txt", "directml-notices.txt"],
)
MODELS = [
    ("Modèle BlazeFace pleine portée, MediaPipe, © Google", "1", "https://ai.google.dev/edge/mediapipe/solutions/vision/face_detector"),
    (
        "Modèle de segmentation selfie multiclasse, MediaPipe, © Google",
        "1",
        "https://ai.google.dev/edge/mediapipe/solutions/vision/image_segmenter",
    ),
    ("Modèle YOLOX-S, © Megvii, via OpenCV Zoo", "2022nov", "https://github.com/opencv/opencv_zoo"),
]
REPLACE = (
    "  Fichier « tp-heic.dll », à côté du programme : vous pouvez la modifier et la remplacer par une autre version 1.x. / "
    "“tp-heic.dll”, next to the program: you may modify it and replace it with another 1.x version."
)
OPEN = "Le code source de cette bibliothèque, utilisée sans modification, est public : "


def run(tool, *arguments):
    return subprocess.run([shutil.which(tool), *arguments], cwd=ROOT, check=True, capture_output=True, encoding="utf8").stdout


def rust():
    """Bibliothèques réellement liées à l'application et à ses deux moteurs."""
    chosen = [part for name in ("teraphoto-studio", "tp-image-worker", "tp-ai-worker") for part in ("--package", name)]
    tree = run(
        "cargo", "tree", "--locked", "--offline", *chosen, "--target", TARGET, "--edges", "normal", "--prefix", "none", "--format", "{p}"
    )
    linked = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    data = json.loads(run("cargo", "metadata", "--locked", "--offline", "--format-version", "1", "--filter-platform", TARGET))
    for p in data["packages"]:
        if p["source"] and (p["name"], "v" + p["version"]) in linked:
            yield p["name"], p["version"], p["license"], p["repository"], Path(p["manifest_path"]).parent


def javascript():
    data = json.loads(run("pnpm", "licenses", "list", "--prod", "--json", "--recursive"))
    for licence, packages in data.items():
        for p in packages:
            yield p["name"], ", ".join(p["versions"]), licence, p.get("homepage"), Path(p["paths"][0])


def native():
    for name, version, licence, url, files in NATIVE:
        yield name, version, licence, url, [ROOT / ".local/libraw/sources" / name / f for f in files]
    name, version, licence, url, files = HEIC
    yield name, version, licence, url, [ROOT / ".local/libde265/sources/libde265" / f for f in files]
    for name, version, licence, url, files in (ENGINE, GRAPHICS):
        yield name, version, licence, url, [ROOT / ".local/modeles" / f for f in files]
    for name, version, url in MODELS:
        yield name, version, "Apache-2.0", url, [ROOT / "tools/models/apache-2.0.txt"]
    # Agrandissement (ADR-19) : MIT, avec la mention demandée par son auteur.
    yield (
        "Modèles PULSE 2x et 4x, © Philip Hofmann",
        "2a9a259",
        "MIT",
        "https://huggingface.co/Phips/PULSE",
        [ROOT / "tools/models/pulse.txt"],
    )


def texts(place):
    files = place if isinstance(place, list) else [f for f in place.iterdir() if f.is_file() and NAMES.match(f.name)]
    return ["\n".join(line.rstrip() for line in f.read_text("utf8", "replace").splitlines()).strip() for f in sorted(files)]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    every = [*rust(), *javascript(), *native()]
    found = sorted({(n, v, li or "voir le texte", u or "") for n, v, li, u, _ in every})
    where: dict[str, list[str]] = {}
    without = []
    for name, version, _, _, place in every:
        own = texts(place)
        if not own:
            without.append(f"{name} {version}")
        for text in own:
            where.setdefault(text, []).append(f"{name} {version}")
    lines = ["TeraPhoto Studio — bibliothèques libres utilisées / open-source libraries", ""]
    for name, version, licence, url in found:
        lines.append(f"- {name} {version} — {licence}")
        if any(name in licence for name in ("MPL", "CDDL", "LGPL")):
            lines.append(f"  {OPEN}{url}")
        if "LGPL" in licence:
            lines.append(REPLACE)
    for text, users in sorted(where.items(), key=lambda e: e[1]):
        lines += ["", "=" * 78, ", ".join(sorted(set(users))), "=" * 78, "", text]
    out = Path(sys.argv[1])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", "utf8", newline="\r\n")
    print(f"{len(found)} bibliothèques, {len(where)} textes ; sans texte dans leur paquet : {len(without)}")
    print(", ".join(sorted(without)))


if __name__ == "__main__":
    main()
