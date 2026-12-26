"""Essai des services externes : fermés d'office, ouverts seulement par Windows ; extension ; vitesse mesurée."""

import hashlib
import json
import zipfile

from gestes import fresh, overflow
from pilot import wait
from styles import tick


def plug(file):
    """Une extension d'une seule table de couleurs, qui ne change rien."""
    lines = [f"{i >> 2 & 1} {i >> 1 & 1} {i & 1}" for i in range(8)]
    table = ("LUT_3D_SIZE 2\n" + "\n".join(lines) + "\n").encode()
    part = {"path": "tables/neutre.cube", "kind": "table", "sha256": hashlib.sha256(table).hexdigest(), "sizeBytes": len(table)}
    manifest = {
        "schemaVersion": 1,
        "extensionId": "atelier",
        "version": 1,
        "name": "Atelier d'essai",
        "author": "Essai",
        "license": "CC0-1.0",
        "description": "",
        "compatibleAppVersion": 1,
        "parts": [part],
    }
    with zipfile.ZipFile(file, "w") as z:
        z.writestr("manifest.json", json.dumps(manifest))
        z.writestr(part["path"], table)


def outside(start, work, report):
    source = work / "sources/extension"
    source.mkdir(parents=True, exist_ok=True)
    plug(source / "atelier.teraplug")
    shots = work / "captures/externes"
    shots.mkdir(parents=True, exist_ok=True)
    report["debordements"] = []

    def local(app):
        return app.js("return document.querySelector('[data-id=\"local-only\"]').checked")

    def section(app, name):
        app.click('[data-id="nav-settings"]')
        app.click(f'[data-id="section-{name}"]')

    def seen(app, name):
        app.screenshot(shots / f"{name}.png")
        report["debordements"] += overflow(app)

    with start(fresh(work, "externes")) as app:
        section(app, "services")
        wait("interrupteur", lambda: app.exists('[data-id="local-only"]'), 10)
        assert local(app), "l'application neuve n'est pas en local uniquement"
        assert not app.exists('[data-id="budget-save"]'), "budget offert alors que tout est fermé"
        seen(app, "ferme")
        # Entrée répond « Rester en local » : la réponse prudente est celle d'office.
        tick(app, '[data-id="local-only"]')
        app.accept_default()
        assert local(app), "la réponse d'office ouvre les services"
        tick(app, '[data-id="local-only"]')
        app.answer("Autoriser")
        wait("services ouverts", lambda: not local(app), 10)
        wait("budget", lambda: app.exists('[data-id="budget-save"]'), 10)
        seen(app, "ouvert")
        report["cout_du_mois"] = app.text('[data-id="month-costs"]')
        # Refermer ne demande rien.
        tick(app, '[data-id="local-only"]')
        wait("services refermés", lambda: local(app), 10)

        section(app, "extensions")
        app.click('[data-id="extension-add"]')
        app.choose(source / "atelier.teraplug")
        wait("contenu montré", lambda: app.exists('[data-id="extension-install"]'), 10)
        seen(app, "extension-lue")
        assert not app.exists('[data-extension="atelier"]'), "installée avant l'accord"
        app.click('[data-id="extension-install"]')
        wait("extension installée", lambda: app.exists('[data-extension="atelier"]'), 10)
        seen(app, "extension")
        app.click_text('[data-extension="atelier"] button', "Retirer")
        app.click('[data-id="confirm"]')
        wait("extension retirée", lambda: not app.exists('[data-extension="atelier"]'), 10)

        section(app, "models")
        app.click('[data-id="speed-start"]')
        rows = wait(
            "mesures", lambda: app.js("return [...document.querySelectorAll('[data-id=\"speed\"] dd')].map((e) => e.textContent)"), 180
        )
        report["vitesse"] = [r.replace("\xa0", " ") for r in rows]
        seen(app, "vitesse")
        assert not report["debordements"], report["debordements"]


OUTSIDE = {"externes": outside}
