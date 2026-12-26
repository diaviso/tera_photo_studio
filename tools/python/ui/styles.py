"""Essais des styles, de l'assistant et des scènes : voir, doser, garder, échanger, accorder une série."""

import datetime
import json
import time

from gestes import fresh, overflow, prints
from PIL import Image, ImageEnhance, ImageStat
from pilot import wait
from retouche import dial, level, light, opened, pictures, saved
from scenery import SRGB, scene
from sources import taken

SHIPPED = 16


def tick(app, css):
    """Coche un choix dès qu'il est à l'écran ; la vraie case est cachée sous son dessin."""
    wait(f"{css} présent", lambda: app.exists(css), 10)
    app.js("document.querySelector(arguments[0]).click()", css)


def styles(start, work, report):
    source = pictures(work / "sources/retouche-3", 3, 1500, 1000)
    before, out = prints(source), fresh(work, "sorties-styles")
    out.mkdir(parents=True)
    shots = work / "captures/styles"
    shots.mkdir(parents=True, exist_ok=True)

    def edited(app):
        return app.js("return document.querySelectorAll('.tile [data-edited]').length")

    def said(app, words):
        wait(words, lambda: words in (app.js("return document.querySelector('.toasts')?.textContent") or "").replace("\xa0", " "), 10)

    def action(app, style, name):
        app.click(f'[data-style="{style}"] [aria-haspopup]')
        app.click(f'[data-id="{name}"]')

    with start(fresh(work, "styles")) as app:
        opened(app, source, 3)
        begun = time.monotonic()
        drawn = lambda: app.js("return document.querySelectorAll('.style canvas').length")  # noqa: E731
        wait("styles montrés sur la photo", lambda: drawn() == SHIPPED, 60)
        report["douze_styles_s"] = round(time.monotonic() - begun, 1)
        # Douze images calculées, toutes différentes.
        looks = app.js(
            "return [...document.querySelectorAll('.style canvas')].map((c) => c.toDataURL().length + c.toDataURL().slice(-400))"
        )
        assert len(set(looks)) == SHIPPED, len(set(looks))
        app.screenshot(shots / "studio.png")

        dial(app, "dial-tint", "10")
        plain = light(app)
        app.click('[data-style="studio-01"] .style')
        saved(app)
        report["lumiere"] = [round(plain, 1), round(light(app), 1)]
        assert level(app, "dial-exposure_ev") == 0.1 and level(app, "dial-tint") == 10, "style mal appliqué"
        # Le dosage repart toujours des réglages d'avant le style.
        for typed, highlights in (("50", -4), ("0", 0), ("100", -8)):
            dial(app, "style-dose", typed)
            assert level(app, "dial-highlights") == highlights, (typed, level(app, "dial-highlights"))
        app.click('[data-style="mono-01"] .style')
        saved(app)
        assert level(app, "dial-exposure_ev") == 0 and level(app, "dial-contrast") == 8, "les styles s'ajoutent entre eux"
        app.press("z", "ctrl")
        saved(app)
        assert level(app, "dial-exposure_ev") == 0.1, "Ctrl+Z ne revient pas au style d'avant"

        app.click('[data-id="style-save"]')
        app.type('[data-id="style-name"]', "Mes cérémonies")
        app.press("enter")
        wait("style gardé", lambda: app.js("return document.querySelectorAll('.style').length") == SHIPPED + 1, 10)
        own = app.js("return [...document.querySelectorAll('[data-style^=\"style-\"]')].map((e) => e.dataset.style)")[0]
        action(app, own, "style-export")
        app.choose(out, folder=True)
        (file,) = wait("fichier écrit", lambda: list(out.glob("*.terapreset")), 10)
        kept = json.loads(file.read_text("utf8"))
        assert kept["parameters"]["tint"] == 10 and kept["policy"] == "inherit", kept
        action(app, own, "style-delete")
        app.click('[data-id="confirm"]')
        wait("style supprimé", lambda: app.js("return document.querySelectorAll('.style').length") == SHIPPED, 10)
        app.click('[data-id="style-import"]')
        app.choose(file)
        wait("style revenu", lambda: app.exists(f'[data-style="{own}"]'), 10)
        action(app, own, "style-favorite")
        wait("favori en tête", lambda: app.js("return document.querySelector('[data-style]').dataset.style") == own, 10)

        # Toute la série, d'un geste ; l'annulation rend à chaque photo ce qu'elle avait.
        app.click('[data-id="nav-library"]')
        wait("grille", lambda: app.exists(".tile"))
        wait("une retouchée", lambda: edited(app) == 1, 10)
        app.press("a", "ctrl")
        tick(app, '.side input[value="style"]')
        wait("styles du report", lambda: drawn() == SHIPPED + 1, 60)
        app.click('[data-style="warm-01"] .style')
        time.sleep(0.4)
        app.screenshot(shots / "serie.png")
        report["debordements"] = overflow(app)
        app.click('[data-id="spread-run"]')
        said(app, "3 photos retouchées")
        wait("trois retouchées", lambda: edited(app) == 3, 10)
        app.press("z", "ctrl")
        wait("série rendue", lambda: edited(app) == 1, 10)
        tick(app, '.side input[value="photo"]')
        wait("modèles", lambda: app.js("return document.querySelectorAll('.models input').length") == 3, 10)
        time.sleep(0.4)
        app.screenshot(shots / "modele.png")
        report["debordements"] += overflow(app)
        app.click('[data-id="spread-run"]')
        said(app, "2 photos")
        assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


def shoot(image, file, at, camera="X1"):
    image.save(file, quality=95, icc_profile=SRGB, exif=taken(at, camera))


def tinted(image, red, blue):
    """La même scène sous une autre lumière."""
    r, g, b = image.split()
    return Image.merge("RGB", (r.point(lambda v: min(255, round(v * red))), g, b.point(lambda v: min(255, round(v * blue)))))


def tone(app, name, shot):
    """Couleur moyenne d'une vignette telle qu'elle est affichée : lumière, puis rouge moins bleu."""
    box = app.js(
        """const twin = [...document.querySelectorAll('.twin')].find((e) =>
          e.querySelector('.tile-photo').getAttribute('aria-label').includes(arguments[0]));
        twin.scrollIntoView({block: 'nearest'});
        const r = twin.querySelector('img').getBoundingClientRect(), k = devicePixelRatio;
        return [r.left, r.top, r.right, r.top + r.height * 0.7].map((v) => Math.round(v * k))""",
        name,
    )
    app.screenshot(shot)
    red, green, blue = ImageStat.Stat(Image.open(shot).convert("RGB").crop(box)).mean
    return (red + green + blue) / 3, red - blue


def cohorts(start, work, report):
    """Une série de quatre lumières s'accorde sur sa référence ; séparer, réunir, annuler."""
    source = work / "sources/scenes"
    day = datetime.datetime(2026, 7, 14, 10, 0)
    if not source.exists():
        source.mkdir(parents=True)
        wide = scene(700, 1300, 900)
        views = [wide.crop((i * 40, i * 20, 1000 + i * 40, 700 + i * 20)) for i in range(4)]
        shoot(views[0], source / "reference.jpg", day)
        shoot(ImageEnhance.Brightness(views[1]).enhance(0.62), source / "sombre.jpg", day + datetime.timedelta(minutes=1))
        shoot(tinted(views[2], 1.12, 0.78), source / "chaude.jpg", day + datetime.timedelta(minutes=2))
        shoot(tinted(views[3], 0.86, 1.1), source / "froide.jpg", day + datetime.timedelta(minutes=3))
        for i in range(2):  # une autre scène, deux heures plus tard
            shoot(scene(710, 1000, 700), source / f"plus-tard-{i + 1}.jpg", day + datetime.timedelta(hours=2, minutes=i))
    before = prints(source)
    shots = work / "captures/styles"
    shots.mkdir(parents=True, exist_ok=True)
    count = lambda: app.js("return document.querySelectorAll('[data-id=\"scene\"]').length")  # noqa: E731
    names = ["sombre", "chaude", "froide"]
    probe = shots / "vignette.png"
    with start(fresh(work, "scenes-serie")) as app:
        opened(app, source, 6)
        app.click('[data-id="nav-library"]')
        app.click('[data-id="group-scenes"]')
        wait("deux scènes", lambda: count() == 2, 20)
        time.sleep(0.8)
        app.screenshot(shots / "scenes.png")
        report["debordements"] = overflow(app)
        # La référence proposée est peut-être une autre photo saine : on choisit la nôtre.
        first = "[...document.querySelectorAll('[data-id=\"scene\"]')].at(-1)"
        app.js(f"{first}.querySelector('[aria-label$=\"reference.jpg\"][aria-haspopup]').click()")
        time.sleep(0.3)
        if app.js("return document.querySelector('[data-id=\"scene-refer\"]').disabled"):
            app.press("escape")
        else:
            app.click('[data-id="scene-refer"]')
        wait("référence", lambda: app.js(f"return {first}.querySelector('[data-best=\"true\"]').textContent.includes('reference')"), 10)
        base = tone(app, "reference", probe)
        was = {n: tone(app, n, probe) for n in names}
        app.js(f"{first}.querySelector('[data-id=\"scene-match\"]').click()")
        wait("trois accordées", lambda: "3 photos" in (app.js("return document.querySelector('.toasts')?.textContent") or ""), 10)
        time.sleep(8)  # les vignettes se refont quand la main s'arrête
        now = {n: tone(app, n, probe) for n in names}
        far = lambda t: round(abs(t[0] - base[0]) + abs(t[1] - base[1]), 1)  # noqa: E731
        report["ecarts"] = {n: [far(was[n]), far(now[n])] for n in names}
        app.screenshot(shots / "scenes-accordees.png")
        assert all(b < a * 0.7 for a, b in report["ecarts"].values()), report["ecarts"]
        # Mettre une photo à part, réunir les deux scènes, tout annuler.
        app.press("z", "ctrl")
        time.sleep(0.6)
        app.js(f"{first}.querySelector('.tile-photo[aria-label$=\"froide.jpg\"]').click()")
        app.js(f"{first}.querySelector('[data-id=\"scene-split\"]').click()")
        wait("photo seule", lambda: app.js(f"return {first}.querySelectorAll('.twin').length") == 3, 10)
        app.press("z", "ctrl")
        wait("photo revenue", lambda: app.js(f"return {first}.querySelectorAll('.twin').length") == 4, 10)
        app.click('[data-id="scene-merge"]')
        wait("scènes réunies", lambda: count() == 1, 10)
        app.press("z", "ctrl")
        wait("scènes rendues", lambda: count() == 2, 10)
        assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


def assistant(start, work, report):
    """Une photo sombre et jaune : dite telle, corrigée d'un clic, jamais sans clic. Une bonne photo : rien."""
    source = work / "sources/assistant"
    day = datetime.datetime(2026, 7, 14, 10, 0)
    if not source.exists():
        source.mkdir(parents=True)
        view = scene(720, 1000, 700)
        dull = ImageEnhance.Brightness(view).enhance(0.4)
        shoot(dull, source / "1-sombre.jpg", day)
        shoot(view, source / "2-normale.jpg", day - datetime.timedelta(hours=1))
        report["lumiere_source"] = [round(ImageStat.Stat(i.convert("L")).mean[0]) for i in (dull, view)]
    before = prints(source)
    shots = work / "captures/styles"
    shots.mkdir(parents=True, exist_ok=True)
    seen = lambda: app.js("return [...document.querySelectorAll('[data-suggestion]')].map((e) => e.dataset.suggestion)")  # noqa: E731
    with start(fresh(work, "assistant")) as app:
        opened(app, source, 2)
        wait("mesures dites", lambda: app.exists('[data-id="suggestions"], [data-id="assistant-fine"]'), 20)
        app.js("[...document.querySelectorAll('.filmstrip button')].find((b) => b.getAttribute('aria-label')?.includes('sombre')).click()")
        wait("photo sombre reconnue", lambda: "dark" in seen(), 10)
        report["vu"] = seen()
        plain = light(app)
        assert level(app, "dial-exposure_ev") == 0, "l'assistant a agi sans clic"
        app.screenshot(shots / "assistant.png")
        app.js("document.querySelector('[data-suggestion=\"dark\"] button').click()")
        saved(app)
        report["lumiere"] = [round(plain, 1), round(light(app), 1)]
        assert level(app, "dial-exposure_ev") > 0 and report["lumiere"][1] > plain * 1.1, report["lumiere"]
        app.js("document.querySelector('[data-suggestion=\"dark\"] button').click()")
        saved(app)
        assert level(app, "dial-exposure_ev") == 0, "suggestion mal retirée"
        report["debordements"] = overflow(app)
        assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


STYLES = {"styles": styles, "accorder": cohorts, "assistant": assistant}
