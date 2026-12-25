"""Essai des enchaînements : les lire, les essayer sur ses photos, les composer, les échanger."""

import json
import time

from gestes import fresh, overflow, prints
from pilot import wait
from retouche import opened, pictures

SHIPPED = 11


def flows(start, work, report):
    source = pictures(work / "sources/retouche-3", 3, 1500, 1000)
    before, out = prints(source), fresh(work, "sorties-flows")
    out.mkdir(parents=True)
    shots = work / "captures/flows"
    shots.mkdir(parents=True, exist_ok=True)

    def listed(app):
        return app.js("return document.querySelectorAll('.flow-gallery button').length")

    def nodes(app):
        return app.js("return [...document.querySelectorAll('.flow-node')].map((e) => e.dataset.kind)")

    def states(app):
        return app.js(
            "return Object.fromEntries([...document.querySelectorAll('.flow-node')].map((e) => [e.dataset.node, e.dataset.state]))"
        )

    def pick(app, node):
        app.js("document.querySelector(arguments[0]).scrollIntoView({block: 'center'})", f'[data-node="{node}"]')
        app.click(f'[data-node="{node}"]')

    def sound(app):
        wait("prêt à garder", lambda: app.js("return !document.querySelector('[data-id=\"flow-save\"]').disabled"), 10)

    with start(fresh(work, "flows")) as app:
        opened(app, source, 3)
        # La commande rapide ouvre l'enchaînement ; elle ne lance rien.
        app.press("k", "ctrl")
        app.type('[data-id="palette"]', "/4K")
        app.press("enter")
        wait("galerie", lambda: listed(app) == SHIPPED, 10)
        assert app.js("return document.querySelector('[data-flow=\"4k-upgrade\"]').ariaPressed") == "true"
        wait("étapes essayées", lambda: states(app).get("detail") == "unavailable", 20)
        now = states(app)
        assert sum(s == "runs" for s in now.values()) >= 8, now
        time.sleep(0.4)
        app.screenshot(shots / "galerie.png")
        report["debordements"] = overflow(app)

        # Chaque enchaînement livré se dessine et s'essaie.
        for flow in app.js("return [...document.querySelectorAll('[data-flow]')].map((e) => e.dataset.flow)"):
            app.js("document.querySelector(arguments[0]).click()", f'[data-flow="{flow}"]')
            wait(f"{flow} essayé", lambda: all(states(app).values()), 20)
            report[flow] = states(app)
        app.click('[data-flow="4k-upgrade"]')

        # Lancé pour de vrai : une retouche, un fichier, et tout s'annule.
        app.click('[data-flow="identity-lock"]')
        assert app.js("return document.querySelector('[data-id=\"flow-run\"]').disabled"), "lancement sans dossier"
        app.click('[data-id="flow-folder"]')
        app.choose(out, folder=True)
        wait("plan prêt", lambda: app.js("return !document.querySelector('[data-id=\"flow-run\"]').disabled"), 20)
        app.screenshot(shots / "lancer.png")
        app.click('[data-id="flow-run"]')
        wait("fichier écrit", lambda: any(p.suffix == ".jpg" for p in out.iterdir()), 60)
        report["fichiers"] = sorted(p.name for p in out.iterdir())
        app.click('[data-id="nav-flows"]')
        app.click('[data-flow="4k-upgrade"]')

        app.click('[data-id="flow-edit"]')
        sound(app)
        count = len(nodes(app))
        pick(app, "detail")
        app.click('[data-id="remove-step"]')
        wait("IA et dosage retirés", lambda: len(nodes(app)) == count - 2, 5)
        sound(app)
        pick(app, "look")
        app.click('[data-id="add-CLASSIC_DENOISE"]')
        wait("débruitage ajouté", lambda: "CLASSIC_DENOISE" in nodes(app), 5)
        app.click('[data-id="add-condition"]')
        wait("condition ajoutée", lambda: "BRANCH" in nodes(app), 5)
        sound(app)
        wait("condition jugée", lambda: states(app).get("clean") in ("runs", "skipped"), 20)
        time.sleep(0.4)
        app.screenshot(shots / "edition.png")
        report["debordements"] += overflow(app)
        # Un second clic quitte l'étape : le panneau montre le nom.
        pick(app, "if")
        wait("nom modifiable", lambda: app.exists('[data-id="flow-name"]'), 5)
        app.type('[data-id="flow-name"]', "Ma recette 4K")
        app.click('[data-id="flow-save"]')
        wait("enchaînement gardé", lambda: listed(app) == SHIPPED + 1, 10)

        app.click(".toolbar [aria-haspopup]")
        app.click('[data-id="flow-export"]')
        app.choose(out, folder=True)
        (file,) = wait("fichier écrit", lambda: list(out.glob("*.teraflow")), 10)
        kept = json.loads(file.read_text("utf8"))
        assert kept["name"] == "Ma recette 4K", kept["name"]
        app.click(".toolbar [aria-haspopup]")
        app.click('[data-id="flow-delete"]')
        app.click('[data-id="confirm"]')
        wait("enchaînement supprimé", lambda: listed(app) == SHIPPED, 10)
        app.click(".toolbar [aria-haspopup]")
        app.click('[data-id="flow-import"]')
        app.choose(file)
        wait("enchaînement revenu", lambda: listed(app) == SHIPPED + 1, 10)

        # Un fichier abîmé est refusé, sans rien ajouter.
        broken = out / "abime.teraflow"
        broken.write_text(json.dumps({**kept, "workflow": {**kept["workflow"], "edges": []}}), "utf8")
        app.click(".toolbar [aria-haspopup]")
        app.click('[data-id="flow-import"]')
        app.choose(broken)
        wait("refus dit", lambda: "valable" in (app.js("return document.querySelector('.toasts')?.textContent") or ""), 10)
        assert listed(app) == SHIPPED + 1

        app.js("document.querySelector('.segments input[value=\"list\"]').click()")
        wait("liste", lambda: app.js("return document.querySelectorAll('.flow-list li').length") > 8, 5)
        time.sleep(0.4)
        app.screenshot(shots / "liste.png")
        report["debordements"] += overflow(app)
        assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


FLOWS = {"enchainements": flows}
