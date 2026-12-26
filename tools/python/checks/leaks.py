"""Cherche ce qui ne doit jamais entrer dans le dépôt : secrets, données
personnelles, photos, modèles.

    python -I tools/python/checks/leaks.py              fichiers actuels
    python -I tools/python/checks/leaks.py --history    et tout l'historique Git

Affiche l'endroit et la règle, jamais la valeur trouvée.
"""

import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
MAX_BYTES = 1_000_000

# Fragments assemblés pour que ce fichier ne se signale pas lui-même.
RULES = {
    "clé privée": r"-----BEGIN (?:[A-Z]+ )*PRIVATE" + r" KEY-----",
    "clé AWS": r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b",
    "jeton GitHub": r"\b(?:gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{60,})",
    "clé d'un service d'IA": r"\b(?:sk-[A-Za-z0-9_-]{20,}|hf_[A-Za-z0-9]{30,}|r8_[A-Za-z0-9]{30,})",
    "clé Google": r"\bAIza[0-9A-Za-z_-]{35}\b",
    "jeton Slack": r"\bxox[abprs]-[0-9A-Za-z-]{10,}",
    "jeton signé": r"\beyJ[A-Za-z0-9_-]{15,}\.eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}",
    "mot de passe en clair": r"(?i)(?:password|passwd|secret|api[_-]?key|access[_-]?token)[\"']?\s*[:=]\s*[\"'][^\"'\s<>{}$]{10,}[\"']",
    "adresse électronique": r"\b[A-Za-z0-9._%+-]+@(?!example\.(?:com|org)\b)"
    r"[A-Za-z0-9-]+\.(?:[A-Za-z0-9-]+\.)*(?:com|org|net|fr|io|dev|eu|sn)\b",
    "dossier personnel Windows": r"(?i)\b[A-Z]:[\\/]{1,4}Users[\\/]{1,4}(?!Public\b|quelqu-un\b|prenom\.nom\b|<)[\w.-]+",
}
RULES = {name: re.compile(pattern) for name, pattern in RULES.items()}

# Un binaire n'entre que s'il est attendu à cet endroit.
BINARY_OK = re.compile(r"^(?:fixtures/images/|archives/[^/]+\.zip$|.+/icons/[^/]+\.(?:png|ico)$)")
FORBIDDEN = re.compile(
    r"(?i)\.(?:onnx|pth?|ckpt|safetensors|gguf|cr[23]|nef|arw|raf|orf|rw2|pef|dng|hei[cf]|pfx|p12|key|pem|sqlite\d?|db|env)$"
)
# Seules photos HEIC admises : celles que le générateur calcule, à l'octet près.
HEIC_OK = re.compile(r"^fixtures/images/heic/[a-z0-9-]+\.heic$")


def git(*args, data=None):
    return subprocess.run(["git", *args], cwd=ROOT, input=data, capture_output=True, check=True).stdout


def personal_words():
    """Nom de session et identité Git : lus sur la machine, jamais écrits ici."""
    words = {os.environ.get("USERNAME", ""), os.environ.get("USERPROFILE", "").replace("\\", "/").split("/")[-1]}
    for key in ("user.name", "user.email"):
        r = subprocess.run(["git", "config", key], cwd=ROOT, capture_output=True, text=True, encoding="utf8")
        words.add(r.stdout.strip())
    words = [re.escape(w) for w in words if len(w) >= 4 and w.lower() not in {"user", "admin", "runner"}]
    return re.compile(r"(?i)\b(?:" + "|".join(words) + r")\b") if words else None


def scan(name, data, personal, known):
    """Rend les règles enfreintes par un fichier."""
    calculated = HEIC_OK.match(name) and (known is None or known.get(name) == hashlib.sha256(data).hexdigest())
    if FORBIDDEN.search(name) and not calculated:
        yield 0, "type de fichier interdit dans le dépôt"
    if b"\0" in data[:8000] or name.startswith("fixtures/images/"):
        if not BINARY_OK.match(name):
            yield 0, "fichier binaire à un endroit inattendu"
        elif known is not None and name.startswith("fixtures/images/") and name not in known:
            yield 0, "image absente du manifeste : origine inconnue"
        return
    if len(data) > MAX_BYTES:
        yield 0, f"fichier de {len(data) // 1000} ko"
    text = data.decode("utf8", "replace")
    for rule, pattern in [*RULES.items(), ("nom ou adresse de la personne", personal)]:
        for m in pattern.finditer(text) if pattern else ():
            yield text.count("\n", 0, m.start()) + 1, rule


def current():
    names = git("ls-files", "-co", "--exclude-standard", "-z").decode("utf8").split("\0")
    for name in filter(None, names):
        path = ROOT / name
        if path.is_file():
            yield name, path.read_bytes()


def history():
    lines = git("rev-list", "--objects", "--branches", "--tags", "--remotes").decode("utf8").splitlines()
    objects = [line.split(" ", 1) for line in lines if " " in line]
    out = git("cat-file", "--batch", data="".join(o[0] + "\n" for o in objects).encode())
    at = 0
    for sha, name in objects:
        end = out.index(b"\n", at)
        kind, size = out[at:end].split()[1:]
        data = out[end + 1 : end + 1 + int(size)]
        at = end + 2 + int(size)
        if kind == b"blob":
            yield f"{name} ({sha[:8]})", name, data


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    personal = personal_words()
    manifest = json.loads((ROOT / "fixtures/manifest.json").read_text("utf8"))
    known = {f"fixtures/images/{e['path']}": e["sha256"] for e in manifest["files"]}
    found, count = [], 0
    for name, data in current():
        count += 1
        found += [f"{name}:{line} : {rule}" for line, rule in scan(name, data, personal, known)]
    if "--history" in sys.argv:
        for label, name, data in history():
            count += 1
            found += [f"historique, {label}:{line} : {rule}" for line, rule in scan(name, data, personal, None)]
    print("\n".join(found) or f"{count} fichiers contrôlés, rien à signaler")
    sys.exit(bool(found))


if __name__ == "__main__":
    main()
