"""Essais des styles : les voir sur sa photo, doser, garder le sien, l'échanger, le donner à une série."""

import json
import time

from gestes import fresh, overflow, prints
from pilot import wait
from retouche import dial, level, light, opened, pictures, saved

SHIPPED = 12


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
        assert edited(app) == 1, edited(app)
        app.press("a", "ctrl")
        app.js("document.querySelector(arguments[0]).click()", '.side input[value="style"]')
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
        app.js("document.querySelector(arguments[0]).click()", '.side input[value="photo"]')
        wait("modèles", lambda: app.js("return document.querySelectorAll('.models input').length") == 3, 10)
        time.sleep(0.4)
        app.screenshot(shots / "modele.png")
        report["debordements"] += overflow(app)
        app.click('[data-id="spread-run"]')
        said(app, "2 photos")
        assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


STYLES = {"styles": styles}
