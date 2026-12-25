"""Paysages de synthèse : aucune vraie photo dans les essais."""

import random

from PIL import Image, ImageCms, ImageDraw, ImageFilter

SRGB = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()


def scene(seed, width, height):
    """Paysage inventé : ciel, collines, arbres. Assez détaillé pour juger un agrandissement."""
    r = random.Random(seed)
    image = Image.new("RGB", (width, height))
    draw = ImageDraw.Draw(image)
    top, bottom = [r.randint(40, 120) for _ in range(3)], [r.randint(150, 240) for _ in range(3)]
    for y in range(height):
        k = y / height
        draw.line([(0, y), (width, y)], fill=tuple(round(a + (b - a) * k) for a, b in zip(top, bottom, strict=True)))
    x, y, s = width * r.uniform(0.2, 0.8), height * r.uniform(0.1, 0.3), height * 0.06
    draw.ellipse([x - s, y - s, x + s, y + s], fill=(255, 236, 190))
    for layer in range(4):
        base, shade = height * (0.45 + layer * 0.13), 130 - layer * 28
        points, level = [], base
        for px in range(0, width + 1, max(2, width // 160)):
            level += r.uniform(-1, 1) * height * 0.012
            points.append((px, level))
        colour = (shade - r.randint(0, 25), shade + r.randint(0, 25), shade - r.randint(10, 40))
        draw.polygon([(0, height), *points, (width, height)], fill=colour)
        for px, py in points[:: max(1, 6 - layer)]:
            tall = height * r.uniform(0.02, 0.05) * (layer + 1) / 2
            leaf = tuple(max(0, c - r.randint(10, 40)) for c in colour)
            draw.polygon([(px, py - tall), (px - tall / 4, py), (px + tall / 4, py)], fill=leaf)
    grain = Image.effect_noise((width, height), 14).convert("RGB")
    return Image.blend(image, grain, 0.05).filter(ImageFilter.GaussianBlur(0.4))
