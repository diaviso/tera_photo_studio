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
MPL = "Le code source de cette bibliothèque, utilisée sans modification, est public : "


def run(tool, *arguments):
    return subprocess.run([shutil.which(tool), *arguments], cwd=ROOT, check=True, capture_output=True, encoding="utf8").stdout


def rust():
    """Bibliothèques réellement liées à l'application et au moteur photo."""
    chosen = ("--package", "teraphoto-studio", "--package", "tp-image-worker")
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


def texts(folder):
    files = [f for f in folder.iterdir() if f.is_file() and NAMES.match(f.name)]
    return ["\n".join(line.rstrip() for line in f.read_text("utf8", "replace").splitlines()).strip() for f in sorted(files)]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    every = [*rust(), *javascript()]
    found = sorted({(n, v, li or "voir le texte", u or "") for n, v, li, u, _ in every})
    where: dict[str, list[str]] = {}
    without = []
    for name, version, _, _, folder in every:
        own = texts(folder)
        if not own:
            without.append(f"{name} {version}")
        for text in own:
            where.setdefault(text, []).append(f"{name} {version}")
    lines = ["TeraPhoto Studio — bibliothèques libres utilisées / open-source libraries", ""]
    for name, version, licence, url in found:
        lines.append(f"- {name} {version} — {licence}")
        if "MPL" in licence:
            lines.append(f"  {MPL}{url}")
    for text, users in sorted(where.items(), key=lambda e: e[1]):
        lines += ["", "=" * 78, ", ".join(sorted(set(users))), "=" * 78, "", text]
    out = Path(sys.argv[1])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(lines) + "\n", "utf8", newline="\r\n")
    print(f"{len(found)} bibliothèques, {len(where)} textes ; sans texte dans leur paquet : {len(without)}")
    print(", ".join(sorted(without)))


if __name__ == "__main__":
    main()
