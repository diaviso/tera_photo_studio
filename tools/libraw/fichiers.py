"""Fichiers RAW d'essai : domaine public (CC0), raw.pixls.us, empreintes connues.

    python -I tools/libraw/fichiers.py [dossier]      (par défaut .local/raw)
"""

import concurrent.futures
import hashlib
import json
import pathlib
import sys
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
LISTS = [HERE.parent / "essais_p0/e3" / n for n in ("raw_sources.json", "raw_sources2.json")]


def fetch(item: dict, folder: pathlib.Path) -> str:
    target = folder / item["fichier"]
    if target.exists() and hashlib.sha256(target.read_bytes()).hexdigest() == item["sha256"]:
        return f"{item['fichier']} : déjà là"
    url = urllib.parse.urlsplit(item["source"])
    if (url.scheme, url.netloc) != ("https", "raw.pixls.us"):
        return f"{item['fichier']} : source refusée"
    address = "https://raw.pixls.us" + urllib.parse.quote(url.path)
    request = urllib.request.Request(address, headers={"User-Agent": "generic-client"})
    with urllib.request.urlopen(request, timeout=240) as reply:
        data = reply.read()
    if hashlib.sha256(data).hexdigest() != item["sha256"]:
        return f"{item['fichier']} : EMPREINTE DIFFÉRENTE, fichier refusé"
    target.write_bytes(data)
    return f"{item['fichier']} : {len(data) / 1e6:.1f} Mo"


def main() -> None:
    default = HERE.parent.parent / ".local/raw"
    folder = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else default
    folder.mkdir(parents=True, exist_ok=True)
    items = [i for f in LISTS for i in json.loads(f.read_text("utf-8")) if i.get("sha256")]
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        for line in pool.map(lambda i: fetch(i, folder), items):
            print(line, flush=True)


if __name__ == "__main__":
    main()
