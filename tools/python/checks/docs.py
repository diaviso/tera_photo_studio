"""Contrôle les documents : liens, exemples JSON, tableaux, registre.

python -I tools/python/checks/docs.py
"""

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
STATES = {"NOT_STARTED", "IN_PROGRESS", "PARTIAL", "VERIFIED", "BLOCKED"}
problems = []


def slug(title):
    """Ancre produite par GitHub pour un titre."""
    text = re.sub(r"[`*]|\[([^]]*)\]\([^)]*\)", r"\1", title.strip().lower())
    return re.sub(r"[^\w\- ]", "", text).replace(" ", "-")


def documents():
    for folder in ("", "docs", "ADR", "guides", "tools/essais_p0", "fixtures", "contracts"):
        yield from sorted((ROOT / folder).glob("*.md"))


def check(path, text):
    name = path.relative_to(ROOT).as_posix()

    def report(at, what):
        problems.append(f"{name}:{text.count(chr(10), 0, at) + 1} : {what}")

    if "\r" in text:
        report(0, "fins de ligne Windows")
    fences = [m.start() for m in re.finditer(r"^(?:```|~~~)", text, re.M)]
    if len(fences) % 2:
        report(fences[-1], "bloc de code non fermé")
    prose = re.sub(r"^(```|~~~).*?^\1", lambda m: re.sub(r"[^\n]", " ", m[0]), text, flags=re.M | re.S)
    for m in re.finditer(r"\]\((?!https?:|mailto:)([^)\s]+)\)", prose):
        target, _, anchor = m[1].partition("#")
        file = (path.parent / target).resolve() if target else path
        if not file.is_relative_to(ROOT) or not file.exists():
            report(m.start(), f"lien mort : {m[1]}")
        elif anchor and file.suffix == ".md":
            titles = re.findall(r"^#+ (.+)$", file.read_text("utf8"), re.M)
            if anchor not in map(slug, titles):
                report(m.start(), f"titre introuvable : {m[1]}")
    for m in re.finditer(r"^```json\n(.*?)^```", text, re.M | re.S):
        try:
            json.loads(m[1])
        except ValueError as e:
            report(m.start(), f"JSON invalide : {e}")
    for m in re.finditer(r"(?:^\|.*\n?)+", prose, re.M):
        widths = {len(re.findall(r"(?<!\\)\|", row)) for row in m[0].strip().split("\n")}
        if len(widths) > 1:
            report(m.start(), f"tableau irrégulier : {sorted(widths)} séparateurs")


def register(text):
    """Chaque ligne du registre a un état connu, et un état prouvé cite sa preuve."""
    seen = set()
    for row in re.findall(r"^\| ((?:F|E|T)\d+) (\|.*)$", text, re.M):
        cells = [c.strip() for c in row[1].strip("|").split("|")]
        state = next((c for c in cells if c in STATES), None)
        if row[0] in seen:
            problems.append(f"IMPLEMENTATION_STATUS.md : {row[0]} en double")
        seen.add(row[0])
        if state is None:
            problems.append(f"IMPLEMENTATION_STATUS.md : {row[0]} sans état reconnu")
        elif state == "VERIFIED" and cells[cells.index(state) + 1] in ("-", ""):
            problems.append(f"IMPLEMENTATION_STATUS.md : {row[0]} déclaré vérifié sans preuve")
    if len(seen) < 40:
        problems.append(f"IMPLEMENTATION_STATUS.md : {len(seen)} lignes reconnues seulement")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    files = list(documents())
    for path in files:
        check(path, path.read_bytes().decode("utf8"))
    register((ROOT / "IMPLEMENTATION_STATUS.md").read_text("utf8"))
    index = (ROOT / "ADR/README.md").read_text("utf8")
    for adr in sorted((ROOT / "ADR").glob("ADR-*.md")):
        if f"({adr.name})" not in index:
            problems.append(f"ADR/README.md : {adr.name} absent du tableau")
    print("\n".join(problems) or f"{len(files)} documents sans problème")
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
