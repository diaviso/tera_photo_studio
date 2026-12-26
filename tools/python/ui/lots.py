"""Essai des lots : pause, reprise, bilan, essai sur trois photos, formats exacts, filigrane, planche-contact."""

import csv
import time

from gestes import enlarge_all, fresh, idle, import_folder, overflow, prints
from phototheque import counts
from PIL import Image
from pilot import wait
from retouche import pictures

COUNT = 24


def everything(app):
    app.click('[data-id="nav-library"]')
    app.click(".tile")
    app.press("a", "ctrl")
    wait("sélection", lambda: (app.text('[data-id="selected-count"]') or "").startswith(str(COUNT)))


def lots(start, work, report):
    source = pictures(work / f"sources/lots-{COUNT}", COUNT, 3000, 2000)
    before, out = prints(source), fresh(work, "sorties-lots")
    out.mkdir(parents=True)
    shots = work / "captures/lots"
    shots.mkdir(parents=True, exist_ok=True)
    data = fresh(work, "lots")

    with start(data) as app:
        import_folder(app, source, COUNT, 200)
        everything(app)

        # Pause : plus rien n'avance ; reprise : tout se termine.
        enlarge_all(app)
        wait("lot en cours", lambda: app.exists('[data-id="job"][data-active="true"]'), 30)
        app.click('[data-id="job-pause"]')
        wait("lot en pause", lambda: app.exists('[data-id="job"][data-held="true"]'), 60)
        held = app.text('[data-id="job-state"]')
        time.sleep(4)
        assert app.text('[data-id="job-state"]') == held, "le lot avance pendant la pause"
        report["pause"] = held
        app.screenshot(shots / "pause.png")
        report["debordements"] = overflow(app)

    # Fermée en pause, rouverte : la pause tient.
    with start(data) as app:
        app.click('[data-id="nav-jobs"]')
        wait("pause gardée", lambda: app.exists('[data-id="job"][data-held="true"]'), 20)
        app.click('[data-id="job-resume"]')
        idle(app, 300)
        report["bilan"] = app.text('[data-id="job-state"]')

        # Le bilan, à l'écran puis dans un tableau.
        app.click('[data-id="job-report"]')
        wait("bilan", lambda: app.exists('[data-id="batch-report"] dl'), 20)
        app.screenshot(shots / "bilan.png")
        report["debordements"] += overflow(app)
        app.click('[data-id="report-csv"]')
        app.choose(out, folder=True)
        (table,) = wait("tableau écrit", lambda: list(out.glob("*.csv")), 20)
        text = table.read_text("utf-8-sig")
        rows = list(csv.reader(text.splitlines(), csv.Sniffer().sniff(text.splitlines()[0], ";,")))
        assert len(rows) >= COUNT + 1, rows[:3]
        assert not any(cell[:1] in "=+@" for row in rows for cell in row if cell), "formule possible"
        table.unlink()

        # Un filigrane demande de savoir s'il y a quelqu'un : une seule réponse pour toutes, sauf
        # pour celles où le modèle garde un doute.
        app.click('[data-id="nav-library"]')
        app.click('[data-id="view-nobody_seen"]')
        wait("sans personne", lambda: app.exists(".tile"), 10)
        app.click('[data-id="nobody-all"]')
        wait("réponse donnée", lambda: counts(app).get("Sans personne") != str(COUNT), 20)
        time.sleep(1)
        doubt = int(counts(app).get("Sans personne") or 0)
        report["doute"] = doubt
        assert doubt < COUNT, "aucune réponse enregistrée"
        app.click('[data-id="view-all"]')
        app.click('[data-id="nav-jobs"]')

        # Export en format exact, avec un filigrane écrit ici.
        app.click('[data-id="export-results"]')
        app.click('.side input[value="print"]')
        app.click('.side input[value="pad_white"]')
        app.click('[data-id="mark-new"]')
        app.type('[data-id="mark-text"]', "© Essai")
        app.click('[data-id="mark-save"]')
        wait("filigrane choisi", lambda: not app.exists('[data-id="mark-editor"]'), 20)
        app.click('[data-id="export-folder"]')
        app.choose(out, folder=True)
        app.screenshot(shots / "filigrane.png")
        report["debordements"] += overflow(app)
        app.click('[data-id="export-start"]')
        wait("export", lambda: app.exists('[data-id="export-done"]'), 300, 0.3)
        report["export"] = app.text('[data-id="export-done"]')
        report["laissees"] = app.text('[data-id="export-left"]') if doubt else ""
        assert not doubt or str(doubt) in report["laissees"], report["laissees"]
        app.screenshot(shots / "laissees.png")
        report["debordements"] += overflow(app)

        # Planche-contact.
        everything(app)
        app.click('.side input[value="sheet"]')
        app.type('[data-id="sheet-title"]', "Essai de planche")
        app.click('[data-id="sheet-start"]')
        wait("planche", lambda: app.exists('[data-id="sheet-done"]'), 200, 0.3)
        app.screenshot(shots / "planche.png")
        report["debordements"] += overflow(app)

        # Essai réel sur trois photos : des résultats, aucun fichier.
        files = sorted(out.iterdir())
        app.click('[data-id="nav-flows"]')
        app.click('[data-flow="institutional-photography"]')
        wait("plan prêt", lambda: app.js("return !document.querySelector('[data-id=\"flow-sample\"]').disabled"), 30)
        app.click('[data-id="flow-sample"]')
        wait("essai fini", lambda: app.js("return document.querySelectorAll('.flow-sample li').length") == 3, 120)
        app.screenshot(shots / "essai.png")
        report["debordements"] += overflow(app)
        assert sorted(out.iterdir()) == files, "un essai a écrit un fichier"

    pages = [f for f in files if "lanche" in f.name or "heet" in f.name]
    images = [f for f in files if f not in pages]
    report["fichiers"], report["pages"] = len(images), [f.name for f in pages]
    assert len(images) == COUNT - report["doute"], len(images)
    assert len(pages) == 2, pages
    for f in images:
        with Image.open(f) as image:
            assert image.size == (1772, 1181), image.size
            image.load()
    with Image.open(pages[0]) as page:
        assert page.size == (2480, 3508), page.size
        assert max(page.convert("L").resize((60, 85)).getextrema()) > 240
    assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


LOTS = {"lots": lots}
