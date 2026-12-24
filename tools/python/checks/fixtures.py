"""Vérifie que les images de test sont exactement celles du manifeste. Sans dépendance.

python -I tools/python/checks/fixtures.py
"""

import hashlib
import json
import sys
from pathlib import Path

BASE = Path(__file__).resolve().parents[3] / "fixtures"


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    known = {e["path"]: e for e in json.loads((BASE / "manifest.json").read_text("utf8"))["files"]}
    images = BASE / "images"
    found = {p.relative_to(images).as_posix(): p for p in images.rglob("*") if p.is_file()}
    wrong = [f"{n} : absent du manifeste" for n in found.keys() - known.keys()]
    wrong += [f"{n} : fichier manquant" for n in known.keys() - found.keys()]
    for name in known.keys() & found.keys():
        if hashlib.sha256(found[name].read_bytes()).hexdigest() != known[name]["sha256"]:
            wrong.append(f"{name} : contenu modifié")
    print("\n".join(sorted(wrong)) or f"{len(known)} images conformes")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
