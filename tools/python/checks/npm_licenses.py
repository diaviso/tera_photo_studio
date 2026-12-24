"""Refuse une dépendance JavaScript dont la licence n'est pas dans la liste.

pnpm licenses list --json --recursive | python -I tools/python/checks/npm_licenses.py
"""

import json
import sys

ALLOWED = {"MIT", "ISC", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD", "BlueOak-1.0.0", "PSF-2.0", "Python-2.0"}
# MPL-2.0, outil de construction de l'interface : jamais livré (ADR-14).
EXCEPTIONS = {"lightningcss", "lightningcss-win32-x64-msvc"}


def allowed(licence):
    """« A OR B » laisse le choix : une seule licence admise suffit."""
    return any(part.strip(" ()") in ALLOWED for part in licence.split(" OR "))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    data = json.loads(sys.stdin.buffer.read().decode("utf8"))
    count = sum(len(v) for v in data.values())
    wrong = [f"{p['name']} : {name}" for name, v in data.items() if not allowed(name) for p in v if p["name"] not in EXCEPTIONS]
    if not count:
        wrong.append("aucune dépendance lue")
    print("\n".join(wrong) or f"{count} dépendances, licences admises : {', '.join(sorted(data))}")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
