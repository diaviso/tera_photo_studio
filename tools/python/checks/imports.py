"""Vérifie que les programmes livrés trouveront toutes leurs bibliothèques sur un PC neuf.

python -I tools/python/checks/imports.py <dossier>
"""

import struct
import sys
from pathlib import Path

#: Bibliothèques présentes dans tout Windows 10 ou 11, sans rien installer.
WINDOWS = set(
    """advapi32 bcrypt bcryptprimitives combase comctl32 comdlg32 credui crypt32 d3d12 dbghelp dwmapi dxgi gdi32 imm32 kernel32 msimg32
    ntdll ole32 oleaut32 propsys rpcrt4 secur32 setupapi shell32 shlwapi user32 userenv uxtheme version winhttp winmm ws2_32""".split()
)
#: Chargées seulement à la demande : leur absence n'empêche pas le programme de démarrer.
OPTIONAL = {"directml"}


def table(data, directory):
    """Noms des bibliothèques d'une table d'import (1) ou d'import différé (13)."""
    start = struct.unpack_from("<I", data, 0x3C)[0]
    if data[start : start + 4] != b"PE\0\0":
        raise ValueError("ce n'est pas un programme Windows")
    sections, optional = struct.unpack_from("<H", data, start + 6)[0], struct.unpack_from("<H", data, start + 20)[0]
    header = start + 24
    if struct.unpack_from("<H", data, header)[0] != 0x20B:
        raise ValueError("ce programme n'est pas en 64 bits")
    address = struct.unpack_from("<I", data, header + 112 + 8 * directory)[0]
    places = [struct.unpack_from("<IIII", data, header + optional + 40 * i + 8) for i in range(sections)]

    def at(where):
        for size, virtual, raw_size, raw in places:
            if virtual <= where < virtual + max(size, raw_size):
                return where - virtual + raw
        raise ValueError("adresse hors du fichier")

    step, name = (20, 12) if directory == 1 else (32, 4)
    here = at(address) if address else None
    while here is not None:
        found = struct.unpack_from("<I", data, here + name)[0]
        if not found:
            return
        text = at(found)
        yield data[text : data.index(0, text)].decode("ascii").lower().removesuffix(".dll")
        here += step


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    folder = Path(sys.argv[1])
    files = sorted(f for f in folder.iterdir() if f.suffix.lower() in {".exe", ".dll"})
    shipped = {f.stem.lower() for f in files}
    missing = []
    for file in files:
        data = file.read_bytes()
        for directory in (1, 13):
            for library in table(data, directory):
                system = library.startswith(("api-ms-win-", "ext-ms-")) or library in WINDOWS
                late = directory == 13 and library in OPTIONAL
                if not (system or late or library in shipped):
                    missing.append(f"{file.name} a besoin de {library}.dll, absente d'un PC neuf")
    if missing or not files:
        sys.exit("\n".join(missing) or "aucun programme dans ce dossier")
    print(f"{len(files)} programmes : toutes leurs bibliothèques sont livrées ou présentes dans Windows")


if __name__ == "__main__":
    main()
