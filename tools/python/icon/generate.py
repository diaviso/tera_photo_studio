"""Dessine l'icône de l'application : une petite image qui grandit, sans perdre sa forme.

Trois carrés de tailles 1, 2 et 4 montent en diagonale ; les couleurs sont celles du
document 02. Usage : python -I tools/python/icon/generate.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

FOLDER = Path(__file__).resolve().parents[3] / "apps/desktop/src-tauri/icons"
SCALE = 8
# Sur une grille de 32 : x, y, côté, rayon, couleur.
SQUARES = [
    (5.0, 23.0, 4.0, 1.0, "#90B9FF"),
    (8.5, 14.5, 7.0, 1.6, "#80E4D5"),
    (14.0, 5.0, 13.0, 2.6, "#F2F5F8"),
]


def draw(size: int) -> Image.Image:
    unit = size * SCALE / 32
    image = Image.new("RGBA", (size * SCALE, size * SCALE), (0, 0, 0, 0))
    pen = ImageDraw.Draw(image)
    edge = size * SCALE - 1
    pen.rounded_rectangle((0, 0, edge, edge), 7 * unit, fill="#141920")
    for x, y, side, radius, colour in SQUARES:
        box = (x * unit, y * unit, (x + side) * unit, (y + side) * unit)
        pen.rounded_rectangle(box, radius * unit, fill=colour)
    return image.resize((size, size), Image.Resampling.LANCZOS)


def main() -> None:
    FOLDER.mkdir(parents=True, exist_ok=True)
    draw(256).save(FOLDER / "icon.png", optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]
    images = [draw(s) for s in sizes]
    images[-1].save(
        FOLDER / "icon.ico",
        sizes=[(s, s) for s in sizes],
        append_images=images[:-1],
    )


if __name__ == "__main__":
    main()
