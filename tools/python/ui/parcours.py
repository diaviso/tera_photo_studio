"""Essaie la vraie application de bout en bout, comme un utilisateur.

python -I tools/python/ui/parcours.py <programme.exe> <msedgedriver.exe> <dossier de travail> <essai>…

Essais : `une`, `lot:100`, `lot:500`, `coupure`, `annuler`, `fermer`, `deux`, `affichage`,
`scenes` (moments importants, deux thèmes), `captures:fr` et `captures:en` (tailles d'écran), et ceux de la
photothèque : `tri`, `doublons`, `introuvables`, `reglages`, `stockage`, `sauvegardes`, `ecrans`, `ancien`, `grand` ;
et ceux de la retouche : `retouche`, `cadre`, `zones`, `reparer`, `pipette`, `brut`, `apercu`, `styles`,
`accorder`, `assistant`, `enchainements`, `ia`, `modeles` ; et celui des lots : `lots`.
Accessibilité : `acces` (noms, clavier) et `acces-grand` (grand texte, 200 %, animations).
Services externes, extension et vitesse : `externes`.
Variantes, collage choisi, légendes et épreuve à l'écran : `variantes`, `epreuve`.
Images de synthèse seulement. Le bilan de chaque essai est ajouté à `bilan.json`.
"""

import contextlib
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
from acces import ACCESS
from externes import OUTSIDE
from flows import FLOWS
from gestes import enlarge_all, fresh, idle, import_folder, overflow, prints, ready
from lots import LOTS
from modeles import MODELS
from personnes import PEOPLE
from phototheque import KNOWN
from pilot import App, children, wait, window_text, windows
from retouche import RETOUCH
from scenery import SRGB, scene
from styles import STYLES
from variantes import VARIANTS

GPS = 0x8825


def photos(folder, count, width=1200, height=800):
    if folder.exists() and len(list(folder.glob("*.jpg"))) == count:
        return folder
    folder.mkdir(parents=True, exist_ok=True)
    for i in range(count):
        exif = Image.Exif()
        exif[0x010F] = "Appareil fictif"
        exif[GPS] = {1: "N", 2: (48.0, 51.0, 24.0), 3: "E", 4: (2.0, 21.0, 3.0)}
        scene(i, width, height).save(folder / f"photo-{i + 1:03}.jpg", quality=90, exif=exif, icc_profile=SRGB)
    return folder


def look(app):
    """Moyenne et contraste de ce que montre la visionneuse."""
    return app.js(
        """const c = document.querySelector('.stage canvas'), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
        let s = 0, q = 0, n = 0, seen = 0;
        for (let i = 0; i < d.length; i += 4 * 37) { if (d[i + 3]) seen++; s += d[i + 1]; q += d[i + 1] ** 2; n++; }
        return [s / n, Math.sqrt(q / n - (s / n) ** 2), seen / n]"""
    )


def check_export(file, size, gps):
    with Image.open(file) as image:
        image.load()
        assert image.size == size, image.size
        assert image.info.get("icc_profile"), "profil de couleur absent"
        assert (GPS in image.getexif()) == gps, "position GPS"


def one(start, work, report):
    """Une photo : importer, agrandir, comparer, exporter, au clavier et à la souris."""
    source = photos(work / "sources/une", 1, 1500, 1000)
    before = prints(source)
    out = fresh(work, "sorties-une")
    out.mkdir(parents=True)
    with start(fresh(work, "une")) as app:
        report["ouverture_s"] = app.started_in
        app.screenshot(work / "captures/1-accueil.png")
        app.click('[data-id="import"]')
        app.choose(source / "photo-001.jpg")
        wait("photo", lambda: app.exists(".tile"))
        idle(app, 200)
        app.click(".tile")
        app.click('[data-id="open-studio"]')
        ready(app)
        report["original"] = look(app)
        app.click('[data-id="tab-enlarge"]')
        assert report["original"][1] > 10, "aperçu uniforme"
        size = wait("taille prévue", lambda: (app.text('[data-id="plan-size"]') or "…").replace("…", "").replace("–", ""))
        report["taille_prevue"] = size
        begun = time.monotonic()
        app.click('[data-id="enlarge-start"]')
        wait("résultat", lambda: app.exists(".divider"), 60)
        report["agrandissement_s"] = round(time.monotonic() - begun, 2)
        ready(app)
        wait("contrôle", lambda: app.exists('[data-id="guard"]'))
        report["controle"] = app.text('[data-id="guard"]')
        time.sleep(1.6)  # la séparation balaie l'image, puis revient au milieu
        app.screenshot(work / "captures/2-comparer.png")
        app.press("1")
        time.sleep(0.8)
        report["zoom"] = app.text('[data-id="zoom"]')
        report["detail"] = look(app)
        app.screenshot(work / "captures/3-taille-reelle.png")
        app.press("p")
        time.sleep(0.6)
        app.press("p")
        time.sleep(0.6)
        report["resultat"] = look(app)
        app.click('[data-id="to-export"]')
        app.click('[data-id="export-folder"]')
        app.choose(out, folder=True)
        for _ in range(2):  # le second export ne remplace pas le premier
            app.click('[data-id="export-start"]')
            wait("export commencé", lambda: not app.exists('[data-id="export-done"]'), 10, 0.02)
            wait("export", lambda: app.exists('[data-id="export-done"]'), 60)
        app.screenshot(work / "captures/4-exporte.png")
    files = sorted(out.iterdir())
    report["fichiers"] = [f.name for f in files]
    assert len(files) == 2, files
    for f in files:
        check_export(f, (3000, 2000), gps=False)
    assert prints(source) == before, "original modifié"


def batch(count):
    def run(start, work, report):
        source = photos(work / f"sources/lot-{count}", count)
        before = prints(source)
        out = fresh(work, f"sorties-{count}")
        out.mkdir(parents=True)
        with start(fresh(work, f"lot-{count}")) as app:
            begun = time.monotonic()
            import_folder(app, source, count, 120 + count)
            report["import_s"] = round(time.monotonic() - begun, 1)
            app.click(".tile")
            app.press("a", "ctrl")
            wait("sélection", lambda: (app.text('[data-id="selected-count"]') or "").startswith(str(count)))
            app.screenshot(work / f"captures/lot-{count}-bibliotheque.png")
            begun = time.monotonic()
            enlarge_all(app)
            wait("lot", lambda: app.exists('[data-id="job"][data-active="true"]'))
            time.sleep(3)
            report["etat_en_cours"] = app.text('[data-id="job-state"]')
            app.screenshot(work / f"captures/lot-{count}-travaux.png")
            idle(app, 60 + count * 5)
            report["agrandissement_s"] = round(time.monotonic() - begun, 1)
            report["bilan"] = app.text('[data-id="job-state"]')
            app.click('[data-id="export-results"]')
            app.click('[data-id="export-folder"]')
            app.choose(out, folder=True)
            begun = time.monotonic()
            app.click('[data-id="export-start"]')
            wait("export", lambda: app.exists('[data-id="export-done"]'), 60 + count * 5, 0.3)
            report["export_s"] = round(time.monotonic() - begun, 1)
            report["bilan_export"] = app.text('[data-id="export-done"]')
            app.screenshot(work / f"captures/lot-{count}-exporte.png")
        files = sorted(out.iterdir())
        assert len(files) == count, len(files)
        for f in files:
            check_export(f, (2400, 1600), gps=False)
        assert prints(source) == before, "original modifié"

    return run


def cut(start, work, report):
    """Coupure brutale au milieu d'un lot, puis reprise jusqu'au bout."""
    source = photos(work / "sources/lot-30", 30)
    before = prints(source)
    data = fresh(work, "coupure")
    app = start(data)
    import_folder(app, source, 30, 60)
    app.click(".tile")
    app.press("a", "ctrl")
    wait("sélection", lambda: (app.text('[data-id="selected-count"]') or "").startswith("30"))
    enlarge_all(app)
    states = []
    working = '[data-id="job"][data-active="true"] [data-id="job-state"]'
    for _ in range(3):
        wait("lot en cours", lambda app=app: app.exists('[data-id="job"][data-active="true"]'))
        time.sleep(0.7)
        # Entre deux photos, la ligne disparaît un instant.
        with contextlib.suppress(AssertionError):
            wait("lot encore en cours", lambda app=app: app.text(working), 1, 0.05)
        states.append(app.text(working))
        app.kill()
        time.sleep(1)
        app = start(data)
        app.click('[data-id="nav-jobs"]')
    report["avant_chaque_coupure"] = states
    assert all(states), "une coupure est tombée après la fin du lot : elle ne prouve rien"
    with app:
        wait("reprise", lambda: app.exists(".rail .badge"), 10)
        idle(app, 200)
        wait("résultats du lot", lambda: app.exists('[data-id="export-results"]'), 10)
        report["bilan"] = app.text('[data-id="job"][data-kind="upscale"] [data-id="job-state"]')
        assert "30" in app.text('[data-id="export-results"]'), app.text('[data-id="export-results"]')
    assert prints(source) == before, "original modifié"


def cancel(start, work, report):
    """Annuler un lot, puis le relancer."""
    source = photos(work / "sources/lot-30", 30)
    with start(fresh(work, "annuler")) as app:
        import_folder(app, source, 30, 60)
        app.click(".tile")
        app.press("a", "ctrl")
        wait("sélection", lambda: (app.text('[data-id="selected-count"]') or "").startswith("30"))
        enlarge_all(app)
        wait("lot en cours", lambda: app.exists('[data-id="job"][data-active="true"]'))
        time.sleep(2)
        begun = time.monotonic()
        app.click('[data-id="job"][data-active="true"] .actions .button')
        idle(app, 200)
        report["annulation_s"] = round(time.monotonic() - begun, 2)
        report["bilan_annule"] = app.text('[data-id="job"][data-kind="upscale"] [data-id="job-state"]')
        app.screenshot(work / "captures/lot-annule.png")
        app.click('[data-id="job"][data-kind="upscale"] .actions .button')
        wait("relance", lambda: app.exists(".rail .badge"))
        idle(app, 200)
        report["bilan_relance"] = app.text('[data-id="job"][data-kind="upscale"] [data-id="job-state"]')
        assert "30" in (app.text('[data-id="export-results"]') or ""), report


def closing(start, work, report):
    """Fermer pendant un travail : question, puis reprise à l'ouverture suivante."""
    source = photos(work / "sources/lot-30", 30)
    data = fresh(work, "fermer")
    with start(data) as app:
        import_folder(app, source, 30, 60)
        app.click(".tile")
        app.press("a", "ctrl")
        wait("sélection", lambda: (app.text('[data-id="selected-count"]') or "").startswith("30"))
        enlarge_all(app)
        wait("lot en cours", lambda: app.exists('[data-id="job"][data-active="true"]'))
        app.ask_to_close()
        app.answer("Continuer")
        time.sleep(1)
        assert app.running()
        app.ask_to_close()
        begun = time.monotonic()
        app.answer("Fermer")
        wait("fermeture", lambda: not app.running(), 20)
        report["fermeture_s"] = round(time.monotonic() - begun, 2)
    time.sleep(1)
    with start(data) as app:
        idle(app, 200)
        app.click('[data-id="nav-jobs"]')
        report["bilan"] = app.text('[data-id="job"][data-kind="upscale"] [data-id="job-state"]')
        assert "30" in (app.text('[data-id="export-results"]') or ""), report


def shutdown(start, work, report):
    """Windows ferme toutes les fenêtres, même techniques : le programme doit sortir pour de bon."""
    with start(fresh(work, "arret")) as app:
        begun = time.monotonic()
        app.close_every_window()
        wait("sortie", lambda: not app.running(), 10)
        report["sortie_s"] = round(time.monotonic() - begun, 2)


def twice(start, work, report):
    """Une seconde ouverture ramène la première, sans rien ouvrir d'autre."""
    data = fresh(work, "deux")
    with start(data) as app:
        begun = time.monotonic()
        second = subprocess.Popen([app.program, f"--data-dir={app.data}"])
        # Sur un bureau qui n'est pas à l'écran, rien ne passe devant : l'application le dit alors dans une boîte.
        wait("réponse", lambda: second.poll() is not None or windows(second.pid, "#32770"), 20)
        report["premier_plan"] = second.poll() is not None
        if not report["premier_plan"]:
            box = windows(second.pid, "#32770")[0][0]
            report["dit"] = " ".join(window_text(e) for e in children(box, "Static")).strip()
            assert "déjà ouvert" in report["dit"], report["dit"]
            second.kill()
            second.wait()
        report["duree_s"] = round(time.monotonic() - begun, 2)
        same = windows(title="TeraPhoto Studio")
        report["fenetres"] = len([w for w in same if w[1] == app.pid])
        assert not report["premier_plan"] or second.returncode == 0
        assert app.exists(".rail")


def display(start, work, report):
    """Le programme d'affichage s'arrête net : la page revient seule, au même endroit."""
    source = photos(work / "sources/une", 1, 1500, 1000)
    with start(fresh(work, "affichage")) as app:
        app.click('[data-id="import"]')
        app.choose(source / "photo-001.jpg")
        wait("photo", lambda: app.exists(".tile"))
        idle(app, 200)
        app.click(".tile")
        app.click('[data-id="open-studio"]')
        ready(app)
        before = app.display_programs()
        assert before, "aucun programme d'affichage trouvé"
        app.stop(before)
        report["arretes"] = len(before)
        report["revenu"] = len(wait("retour de l'affichage", lambda: app.display_programs() - before, 20))
        time.sleep(3)
        assert app.running(), "application fermée"
        app.picture(work / "captures/affichage-revenu.png")


def scenes(start, work, report):
    """Moments importants : accueil, import, sélection, agrandissement, comparaison, export, lot."""
    source = photos(work / "sources/scenes-30", 30, 1500, 1000)
    folder = work / "captures/scenes"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    out = fresh(work, "sorties-scenes")
    out.mkdir(parents=True)
    problems = []
    with start(fresh(work, "scenes")) as app:
        app.resize(1440, 900)

        def shoot(name):
            app.screenshot(folder / f"{name}.png")
            problems.extend(f"{name} : {p}" for p in overflow(app))

        time.sleep(1)
        shoot("01-accueil")
        for name in ("jobs", "studio", "settings", "library"):  # le menu répond dès l'accueil
            app.click(f'[data-id="nav-{name}"]')
            wait(name, lambda name=name: app.exists(f'main[data-screen="{name}"]'), 3)
        app.press("o", "ctrl", "shift")
        app.choose(source, folder=True)
        wait("photos", lambda: app.exists(".tile"))
        shoot("02-import")
        idle(app, 200)
        shoot("03-bibliotheque")
        app.click(".tile")
        time.sleep(0.4)
        shoot("04-choisie")
        app.click('[data-id="open-studio"]')
        ready(app)
        shoot("05-studio")
        app.click('[data-id="tab-enlarge"]')
        app.js("document.querySelector('[data-id=\"factor-4\"]').click()")
        # Quatre fois une photo de 1 000 ou de 1 500 pixels.
        wait("taille", lambda: (app.text('[data-id="plan-size"]') or "").startswith(("4", "6")))
        app.click('[data-id="enlarge-start"]')
        wait("travail", lambda: app.exists('[data-id="working"]'), every=0.02)
        time.sleep(0.4)
        shoot("06-agrandissement")
        wait("résultat", lambda: app.exists('.stage[data-moving="true"][data-state="ready"]'), 60, 0.02)
        time.sleep(0.6)
        shoot("07-devoilement")
        time.sleep(1.5)
        shoot("08-comparer")
        app.click('input[value="side"]')
        ready(app)
        shoot("09-cote-a-cote")
        app.click('[data-id="to-export"]')
        app.click('[data-id="export-folder"]')
        app.choose(out, folder=True)
        time.sleep(0.3)
        shoot("10-export")
        app.click('[data-id="export-start"]')
        time.sleep(0.25)
        shoot("11-export-en-cours")
        wait("export", lambda: app.exists('[data-id="export-done"]'), 60)
        time.sleep(0.9)
        shoot("12-exporte")
        app.click('[data-id="nav-library"]')
        app.click(".tile")
        app.press("a", "ctrl")
        wait("sélection", lambda: (app.text('[data-id="selected-count"]') or "").startswith("30"))
        time.sleep(0.6)
        shoot("13-selection")
        enlarge_all(app)
        wait("lot", lambda: app.exists('[data-id="job"][data-active="true"]'))
        time.sleep(4)
        shoot("14-lot")
        app.click('[data-id="nav-library"]')
        time.sleep(1)
        shoot("15-bibliotheque-active")
        idle(app, 200)
        report["annonce"] = wait("annonce de fin", lambda: app.text(".toast"), 5)
        time.sleep(0.6)
        shoot("15b-annonce")
        app.click('[data-id="nav-jobs"]')
        time.sleep(0.8)
        shoot("16-termine")
        app.click('[data-id="nav-settings"]')
        time.sleep(0.8)
        shoot("17-reglages")
        app.click('input[value="light"]')
        for name in ("settings", "library", "studio", "jobs"):
            app.click(f'[data-id="nav-{name}"]')
            time.sleep(1.2)
            shoot(f"18-clair-{name}")
        app.click('[data-id="nav-settings"]')
        app.click('input[value="en"]')
        for name in ("settings", "library", "studio", "jobs"):
            app.click(f'[data-id="nav-{name}"]')
            time.sleep(1)
            shoot(f"19-anglais-{name}")
    report["debordements"] = problems
    assert not problems, problems


TABS = ("retouch", "crop", "zones", "repair", "people", "enlarge", "export", "info")


def captures(language):
    """Tous les écrans : quatre tailles, deux thèmes, et la fenêtre réglée à 200 %."""

    def run(start, work, report):
        source = photos(work / "sources/lot-30", 30)
        data = fresh(work, f"captures-{language}")
        folder = work / "captures/tailles" / language
        folder.mkdir(parents=True, exist_ok=True)
        problems = []
        for scale in (None, 2):
            with start(data, scale=scale) as app:
                if scale is None:
                    import_folder(app, source, 30, 60)
                    app.click('[data-id="nav-settings"]')
                    app.click(f'input[value="{language}"]')
                    app.click('[data-id="nav-library"]')
                    app.click(".tile")
                    app.click('[data-id="open-studio"]')
                    ready(app)
                    app.click('[data-id="tab-enlarge"]')
                    app.click('[data-id="enlarge-start"]')
                    wait("résultat", lambda app=app: app.exists(".divider"), 60)
                else:
                    wait("photos", lambda app=app: app.exists(".tile"))
                    app.click(".tile")
                    app.click('[data-id="open-studio"]')
                sizes = [(1024, 600), (1280, 720), (1440, 900), (1920, 1080)] if scale is None else [(860, 500)]
                for theme in ("dark", "light"):
                    app.click('[data-id="nav-settings"]')
                    app.click(f'input[value="{theme}"]')
                    for width, height in sizes:
                        report[f"{width}x{height}"] = app.resize(width, height)
                        shown = [("library", None), ("jobs", None), ("settings", None)]
                        for screen, tab in shown + [("studio", t) for t in TABS]:
                            app.click(f'[data-id="nav-{screen}"]')
                            if tab == TABS[0]:
                                ready(app)
                            if tab:
                                app.click(f'[data-id="tab-{tab}"]')
                            time.sleep(0.25)
                            name = f"{theme}-{width}x{height}{'-200' if scale else ''}-{tab or screen}"
                            app.screenshot(folder / f"{name}.png")
                            problems += [f"{name} : {p}" for p in overflow(app)]
        report["debordements"] = problems
        assert not problems, problems

    return run


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    program, driver, work, *wanted = sys.argv[1:]
    work = Path(work).resolve()
    (work / "captures").mkdir(parents=True, exist_ok=True)
    known = {"une": one, "coupure": cut, "annuler": cancel, "fermer": closing, "arret": shutdown, "deux": twice}
    known |= {"affichage": display, "scenes": scenes} | KNOWN | RETOUCH | PEOPLE
    known |= STYLES | FLOWS | LOTS | MODELS | OUTSIDE | ACCESS | VARIANTS
    made = {"lot": lambda n: batch(int(n)), "captures": lambda n: captures(n or "fr")}
    results = work / "bilan.json"
    failed = False
    for name in wanted:
        kind, _, count = name.partition(":")
        run = made[kind](count) if kind in made else known[kind]
        report, begun = {}, time.monotonic()
        try:
            run(lambda data, **more: App(program, driver, data, **more), work, report)
            report["etat"] = "BON"
        except (AssertionError, OSError) as error:
            report["etat"] = f"ÉCHEC : {error!r}"
            failed = True
        report["duree_totale_s"] = round(time.monotonic() - begun, 1)
        every = json.loads(results.read_text("utf8")) if results.exists() else {}
        every[name] = report
        results.write_text(json.dumps(every, ensure_ascii=False, indent=1), "utf8")
        print(name, json.dumps(report, ensure_ascii=False, indent=1), flush=True)
    sys.exit(failed)


if __name__ == "__main__":
    main()
