"""Prépare le dossier à remettre à la personne qui reçoit l'application (ADR-25).

python -I tools/python/handover.py <dossier de l'installateur> <dossier à créer>

Écrit l'installateur, son empreinte et des pages qui s'ouvrent dans n'importe quel navigateur.
"""

import hashlib
import html
import json
import re
import shutil
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PAGES = {
    "Commencer ici.html": "guides/remise/COMMENCER_ICI.md",
    "Conditions.html": "guides/remise/CONDITIONS.md",
    "Guide.html": "guides/GUIDE_FR.md",
    "Guide (English).html": "guides/GUIDE_EN.md",
    "Limites connues.html": "KNOWN_LIMITATIONS.md",
}
# Les liens entre documents deviennent des liens entre pages ; les autres redeviennent du texte.
LINKS = {
    "Guide.html": "Guide.html",
    "CONDITIONS.md": "Conditions.html",
    "GUIDE_FR.md": "Guide.html",
    "GUIDE_EN.md": "Guide (English).html",
    "../KNOWN_LIMITATIONS.md": "Limites connues.html",
    "CONFIDENTIALITE.md": "Commencer ici.html#confidentialité",
}
STYLE = """
:root{color-scheme:light dark}
body{font:17px/1.6 "Segoe UI",sans-serif;max-width:46rem;margin:0 auto;padding:2rem 1.25rem 5rem;
color:#1b2430;background:#fff}
h1{font-size:2rem;line-height:1.2}h2{margin-top:2.6rem;padding-top:1rem;border-top:1px solid #d5dbe3}
h3{margin-top:1.8rem}a{color:#0b5cad}li{margin:.3rem 0}
code{background:#eef1f5;padding:.1em .3em;border-radius:4px;overflow-wrap:anywhere}
table{border-collapse:collapse;width:100%;margin:1rem 0}
th,td{text-align:left;vertical-align:top;padding:.5rem .7rem;border:1px solid #d5dbe3}
th{background:#eef1f5}
@media(prefers-color-scheme:dark){body{color:#e3e8ef;background:#12161c}a{color:#7db7f5}
h2,th,td{border-color:#36404d}code,th{background:#212832}}
"""


def anchor(title):
    kept = re.sub(r"[^\w\- ]", "", title.lower())
    return kept.replace(" ", "-")


def link(found):
    text, target = found[1], html.unescape(found[2])
    if not target.startswith(("#", "https://")):
        target = LINKS.get(target)
    return f'<a href="{html.escape(target)}">{text}</a>' if target else text


def inline(text):
    codes = []
    text = text.replace("« ", "«\u00a0").replace(" »", "\u00a0»")

    def keep(found):
        codes.append(f"<code>{found[1]}</code>")
        return f"\0{len(codes) - 1}\0"

    text = re.sub(r"`([^`]+)`", keep, html.escape(text, quote=False))
    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", link, text)
    text = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<!\w)\*(?!\s)(.+?)(?<!\s)\*(?!\w)", r"<em>\1</em>", text)
    return re.sub("\0(\\d+)\0", lambda m: codes[int(m[1])], text)


def table(lines):
    rows = [[c.strip() for c in line.strip().strip("|").split("|")] for line in lines]
    head = "".join(f"<th>{inline(c)}</th>" for c in rows[0])
    body = ("".join(f"<td>{inline(c)}</td>" for c in row) for row in rows[2:])
    return f"<table><tr>{head}</tr>" + "".join(f"<tr>{b}</tr>" for b in body) + "</table>"


def page(text, language):
    """Le Markdown employé par nos guides ; toute autre forme arrête la fabrication."""
    out, title = [], ""
    for block in re.split(r"\n\s*\n", text.replace("\r\n", "\n").strip()):
        lines = block.split("\n")
        while lines:
            first = lines[0]
            if heading := re.match(r"(#{1,3}) (.+)", first):
                level, name = len(heading[1]), heading[2]
                title = title or name
                out.append(f'<h{level} id="{anchor(name)}">{inline(name)}</h{level}>')
                lines = lines[1:]
                continue
            kind = r"\|" if first[0] == "|" else r"- " if first[:2] == "- " else r"\d+\. "
            taken = []
            while lines and re.match(kind, lines[0]):
                taken.append(lines.pop(0))
            if not taken:
                if first[0] in " >#`":
                    raise SystemExit(f"forme inconnue : {first[:60]}")
                taken = []
                while lines and not re.match(r"[#|]|- |\d+\. ", lines[0]):
                    taken.append(lines.pop(0))
                out.append(f"<p>{inline(' '.join(taken))}</p>")
            elif kind == r"\|":
                out.append(table(taken))
            else:
                items = "".join(f"<li>{inline(re.sub(kind, '', t, count=1))}</li>" for t in taken)
                tag = "ul" if kind == "- " else "ol"
                out.append(f"<{tag}>{items}</{tag}>")
    head = f'<meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>{title}'
    return f'<!doctype html><html lang="{language}"><head>{head}</title><style>{STYLE}</style></head><body>' + (
        "\n".join(out) + "</body></html>\n"
    )


def main():
    source, target = Path(sys.argv[1]), Path(sys.argv[2])
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["workspace"]["package"]["version"]
    installer = source / f"TeraPhoto-Studio-{version}-installateur.exe"
    manifest = source / f"TeraPhoto-Studio-{version}-manifeste.json"
    expected = json.loads(manifest.read_text("utf8"))["files"][installer.name]
    target.mkdir(parents=True, exist_ok=True)
    copied = shutil.copy2(installer, target)
    with open(copied, "rb") as file:
        if hashlib.file_digest(file, "sha256").hexdigest() != expected:
            raise SystemExit("l'installateur ne correspond pas à son manifeste")
    (target / f"{installer.name}.sha256").write_text(f"{expected}  {installer.name}\n", "utf8")
    for name, path in PAGES.items():
        (target / name).write_text(page((ROOT / path).read_text("utf8"), "en" if "English" in name else "fr"), "utf8")
    for file in sorted(target.iterdir()):
        print(f"{file.stat().st_size:>10}  {file.name}")


if __name__ == "__main__":
    main()
