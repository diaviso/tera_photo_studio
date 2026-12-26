"""Écrit la liste des composants livrés (CycloneDX 1.6) et le manifeste d'une version.

python -I tools/python/checks/sbom.py <installateur.exe> <dossier des fichiers livrés>

Les composants viennent du recensement de notices.py : la liste et les licences affichées dans
l'application ne peuvent pas se contredire.
"""

import base64
import hashlib
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(Path(__file__).parent))
import notices  # noqa: E402

SPDX = re.compile(r"^[A-Za-z0-9.+() -]+$")


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def git(*arguments):
    return subprocess.run(["git", *arguments], cwd=ROOT, check=True, capture_output=True, encoding="utf8").stdout.strip()


def number(path, pattern):
    found = re.search(pattern, (ROOT / path).read_text("utf8"), re.MULTILINE | re.DOTALL)
    if not found:
        raise SystemExit(f"introuvable dans {path} : {pattern}")
    return found


def component(kind, name, version, licence, url, purl=None, hashes=()):
    licence = " ".join((licence or "").replace("/", " OR ").split())
    known = SPDX.match(licence) and "Microsoft" not in licence
    made = {"type": kind, "bom-ref": purl or f"{name}@{version}", "name": name, "version": version}
    made["licenses"] = [{"expression": licence}] if known else [{"license": {"name": licence or "voir le texte"}}]
    if hashes:
        made["hashes"] = [{"alg": alg, "content": content} for alg, content in hashes]
    if purl:
        made["purl"] = purl
    if url:
        made["externalReferences"] = [{"type": "website", "url": url}]
    return made


def components():
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text("utf8"))
    sums = {(p["name"], p["version"]): p.get("checksum") for p in lock["package"]}
    for name, version, licence, url, _ in notices.rust():
        found = sums.get((name, version))
        yield component("library", name, version, licence, url, f"pkg:cargo/{name}@{quote(version)}", [("SHA-256", found)] if found else ())
    pnpm = (ROOT / "pnpm-lock.yaml").read_text("utf8")
    for name, versions, licence, url, _ in notices.javascript():
        for version in versions.split(", "):
            found = re.search(
                rf"^  '?{re.escape(name)}@{re.escape(version)}'?:\n    resolution: \{{integrity: sha512-([^}}, ]+)", pnpm, re.MULTILINE
            )
            hashes = [("SHA-512", base64.b64decode(found[1]).hex())] if found else ()
            yield component("library", name, version, licence, url, f"pkg:npm/{quote(name)}@{quote(version)}", hashes)
    for name, version, licence, url, _ in notices.native():
        yield component("machine-learning-model" if name.startswith("Modèle") else "library", name, version, licence, url)


def runtime():
    """Bibliothèques Visual C++ copiées par build.ps1 ; leurs empreintes sont dans le manifeste."""
    url = "https://learn.microsoft.com/visualstudio/releases/2022/redistribution"
    made = component("library", "Microsoft Visual C++ Runtime", "14", "Microsoft Visual Studio", url)
    return [made]


def shipped(folder):
    return {f.relative_to(folder).as_posix(): digest(f) for f in sorted(folder.rglob("*")) if f.is_file() and f.name != ".gitignore"}


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    setup, folder = Path(sys.argv[1]), Path(sys.argv[2])
    version = json.loads((ROOT / "apps/desktop/src-tauri/tauri.conf.json").read_text("utf8"))["version"]
    unique = {c["bom-ref"]: c for c in [*components(), *runtime()]}
    listed = [unique[key] for key in sorted(unique)]
    product = {"type": "application", "bom-ref": "teraphoto-studio", "name": "TeraPhoto Studio", "version": version}
    bom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {"timestamp": git("show", "-s", "--format=%cI", "HEAD"), "component": product},
        "components": listed,
        "dependencies": [{"ref": "teraphoto-studio", "dependsOn": [c["bom-ref"] for c in listed]}],
    }
    bom_file = setup.with_name(f"TeraPhoto-Studio-{version}-composants.cdx.json")
    bom_file.write_text(json.dumps(bom, ensure_ascii=False, indent=1) + "\n", "utf8", newline="\n")

    migrations = number("crates/core/src/db.rs", r"const MIGRATIONS[^=]*= &?\[(.*?)\n\];")[1]
    manifest = {
        "version": version,
        "target": notices.TARGET,
        "commit": git("rev-parse", "HEAD"),
        "modified_since_commit": bool(git("status", "--porcelain")),
        "toolchain": number("rust-toolchain.toml", r'^channel = "([^"]+)"')[1],
        "protocol": int(number("crates/protocol/src/lib.rs", r"PROTOCOL_VERSION: u32 = (\d+);")[1]),
        "db_schema": len(re.findall(r"include_str!", migrations)),
        "requires": "Windows 11 64 bits (x64), WebView2",
        # Lu dans le fichier : une version non signée ne peut pas se dire signée.
        "signature": signature(setup),
        "files": {setup.name: digest(setup), bom_file.name: digest(bom_file)},
        "embedded": shipped(folder),
        "documents": ["CHANGELOG.md", "KNOWN_LIMITATIONS.md", "guides/GUIDE_FR.md"],
    }
    for name in manifest["documents"]:
        if not (ROOT / name).is_file():
            raise SystemExit(f"document absent : {name}")
    out = setup.with_name(f"TeraPhoto-Studio-{version}-manifeste.json")
    out.write_text(json.dumps(manifest, ensure_ascii=False, indent=1) + "\n", "utf8", newline="\n")
    unhashed = sum("hashes" not in c for c in listed)
    print(f"{len(listed)} composants ({unhashed} sans empreinte), {len(manifest['embedded'])} fichiers livrés, {manifest['signature']}")


def signature(setup):
    """Présence d'une signature Authenticode, d'après l'en-tête du programme. Sa validité se contrôle avec Windows."""
    data = setup.read_bytes()[:4096]
    head = int.from_bytes(data[0x3C:0x40], "little") + 24
    directory = head + (112 if data[head : head + 2] == b"\x0b\x02" else 96) + 4 * 8
    return "signé" if int.from_bytes(data[directory + 4 : directory + 8], "little") else "non signé"


if __name__ == "__main__":
    main()
