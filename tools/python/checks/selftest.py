"""Prouve que les contrôles attrapent les erreurs : on en introduit exprès dans un
petit dépôt jetable, et chacune doit être signalée.

python -I tools/python/checks/selftest.py
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
JOIN = "".join  # Les faux secrets sont assemblés : ce fichier n'en contient aucun.
PNG = b"\x89PNG\r\n\x1a\n\0\0\0\0"

LEAKS = {
    "clé privée": JOIN(["-----BEGIN RSA PRIVATE", " KEY-----\nabc"]),
    "clé AWS": "id = " + JOIN(["AKIA", "ABCDEFGHIJKLMNOP"]),
    "jeton GitHub": JOIN(["ghp_", "a1B2" * 9]),
    "clé d'un service d'IA": JOIN(["sk-", "abcd1234" * 4]),
    "clé Google": JOIN(["AIza", "b" * 35]),
    "jeton Slack": JOIN(["xoxb-", "1234567890-abc"]),
    "jeton signé": JOIN(["eyJ", "a" * 20, ".eyJ", "b" * 20, ".", "c" * 20]),
    "mot de passe en clair": JOIN(["pass", 'word = "correct-cheval-pile"']),
    "adresse électronique": JOIN(["quelqu.un", "@", "domaine.fr"]),
    "dossier personnel Windows": JOIN(["C:\\Us", "ers\\jeanne\\photo.jpg"]),
    "nom ou adresse de la personne": "Rapport de testeuse",
}


def run(repo, script, *args):
    env = {**os.environ, "USERNAME": "testeuse", "USERPROFILE": "", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull}
    cmd = [sys.executable, "-I", str(repo / "tools/python/checks" / script), *args]
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf8", env=env)
    return r.returncode, r.stdout + r.stderr


def git(repo, *args):
    who = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "core.hooksPath="]
    subprocess.run(["git", *who, *args], cwd=repo, check=True, capture_output=True)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    failures, count = [], 0
    with tempfile.TemporaryDirectory() as tmp:
        repo = Path(tmp).resolve()
        shutil.copytree(HERE, repo / "tools/python/checks", ignore=shutil.ignore_patterns("__pycache__", "selftest.py"))
        rows = "".join(f"| F{i:02d} | x | NOT_STARTED | - | - |\n" for i in range(1, 42))
        adr = "| [01](ADR-01-a.md) | x |\n"
        digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        base = {
            "IMPLEMENTATION_STATUS.md": f"# R\n\n| ID | a | b | c | d |\n|---|---|---|---|---|\n{rows}",
            "ADR/README.md": f"# A\n\n| a | b |\n|---|---|\n{adr}",
            "ADR/ADR-01-a.md": "# Un titre précis\n\n[retour](README.md) et [titre](#un-titre-précis)\n",
            "fixtures/manifest.json": json.dumps({"files": [{"path": "a.bin", "sha256": digest}]}),
            "fixtures/images/a.bin": b"abc",
        }

        def write(files):
            for name, content in files.items():
                p = repo / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(content.encode() if isinstance(content, str) else content)

        def expect(what, script, changes, sign, *args):
            """Applique un défaut, attend l'échec et le mot `sign`, puis remet en état."""
            nonlocal count
            count += 1
            write(changes)
            code, text = run(repo, script, *args)
            if code == 0 or sign not in text:
                failures.append(f"{what} : non signalé ({code}, {text.strip()[:200]!r})")
            for name in changes:
                (repo / name).unlink()
            write({k: v for k, v in base.items() if k in changes})

        write(base)
        git(repo, "init", "-q")
        git(repo, "add", "-A")
        git(repo, "commit", "-q", "-m", "base")
        for script in ("docs.py", "leaks.py", "fixtures.py"):
            code, text = run(repo, script)
            count += 1
            if code:
                failures.append(f"{script} se plaint d'un dépôt sain : {text.strip()[:300]}")

        a, status = "ADR/ADR-01-a.md", "IMPLEMENTATION_STATUS.md"
        expect("lien mort", "docs.py", {a: "[x](absent.md)\n"}, "lien mort")
        expect("lien hors du dépôt", "docs.py", {a: "[x](../../autre.md)\n"}, "lien mort")
        expect("ancre absente", "docs.py", {a: "[x](README.md#rien)\n"}, "titre introuvable")
        expect("JSON invalide", "docs.py", {a: "```json\n{a:1}\n```\n"}, "JSON invalide")
        expect("bloc ouvert", "docs.py", {a: "```json\n{}\n"}, "non fermé")
        expect("tableau", "docs.py", {a: "| a | b |\n|---|---|\n| 1 |\n"}, "tableau irrégulier")
        expect("ADR oubliée", "docs.py", {"ADR/ADR-02-b.md": "# b\n"}, "absent du tableau")
        fake = base[status].replace("NOT_STARTED | - | - |", "VERIFIED | - | - |", 1)
        expect("preuve absente", "docs.py", {status: fake}, "sans preuve")
        expect("état inventé", "docs.py", {status: base[status].replace("NOT_STARTED", "FINI", 1)}, "sans état")

        for rule, text in LEAKS.items():
            expect(rule, "leaks.py", {"notes.txt": f"ligne 1\n{text}\n"}, f"notes.txt:2 : {rule}")
        expect("modèle", "leaks.py", {"m.onnx": b"x"}, "interdit")
        expect("photo", "leaks.py", {"docs/p.jpg": PNG}, "binaire")
        expect("image inconnue", "leaks.py", {"fixtures/images/b.png": PNG}, "origine inconnue")
        expect("gros fichier", "leaks.py", {"gros.txt": "a" * 1_100_000}, "ko")
        write({"vieux.txt": LEAKS["jeton GitHub"]})
        git(repo, "add", "-A")
        git(repo, "commit", "-q", "-m", "fuite")
        (repo / "vieux.txt").unlink()
        git(repo, "commit", "-q", "-a", "-m", "effacée")
        count += 1
        if run(repo, "leaks.py")[0] or not run(repo, "leaks.py", "--history")[0]:
            failures.append("secret effacé mais resté dans l'historique : non signalé")

        expect("image modifiée", "fixtures.py", {"fixtures/images/a.bin": b"abd"}, "contenu modifié")
        expect("image en trop", "fixtures.py", {"fixtures/images/c.bin": b"c"}, "absent du manifeste")
        # Git rend ses objets non modifiables : Windows refuserait de les effacer.
        for p in (repo / ".git").rglob("*"):
            p.chmod(0o700)
    print("\n".join(failures) or f"{count} erreurs volontaires et dépôts sains : tous bien jugés")
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()
