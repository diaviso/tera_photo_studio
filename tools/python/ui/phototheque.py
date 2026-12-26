"""Essais de la photothèque : trier, ranger, retrouver, sauvegarder, et tenir dix mille photos."""

import contextlib
import shutil
import sqlite3
import time
from pathlib import Path

from gestes import enlarge_all, fresh, idle, import_folder, overflow, prints, ready
from pilot import wait
from sources import COPIES, DIFFERENT, library, many

ROOT = Path(__file__).resolve().parents[3]


def counts(app):
    """Ce que dit la colonne de gauche, par nom : « Retenues » → « 3 »."""
    script = """return Object.fromEntries([...document.querySelectorAll('.place')].map((e) =>
        [e.querySelector('.place-open .ellipsis').textContent, e.querySelector('.count')?.textContent ?? '']))"""
    return app.js(script)


def expect(app, **wanted):
    """Attend ces nombres dans la colonne de gauche. « À_vérifier » se lit « À vérifier »."""
    wanted = {name.replace("_", " "): str(n) for name, n in wanted.items()}
    seen = {}

    def right():
        seen.update(counts(app))
        return all(seen.get(name) == n for name, n in wanted.items())

    try:
        wait("nombres", right, 10)
    except AssertionError:
        raise AssertionError(f"attendu {wanted}, vu {seen}") from None


def visit(app, name):
    """Ouvre un lieu de la colonne de gauche par son nom."""
    script = """const e = [...document.querySelectorAll('.place-open')].find((e) =>
        e.querySelector('.ellipsis').textContent === arguments[0]);
        document.querySelector('[data-vise]')?.removeAttribute('data-vise'); e?.setAttribute('data-vise', '1'); return !!e"""
    wait(f"lieu « {name} »", lambda: app.js(script, name))
    app.click("[data-vise]")
    time.sleep(0.3)


def shown(app, n):
    """Attend n photos dans la liste affichée."""
    text = lambda: (app.text('[data-id="photo-count"]') or "").split("\u00a0photo")[0].split(" photo")[0]  # noqa: E731
    try:
        wait("photos affichées", lambda: "".join(c for c in text() if c.isdigit()) == str(n), 10)
    except AssertionError:
        raise AssertionError(f"attendu {n} photos, vu « {text()} »") from None


def names(app):
    return app.js("return [...document.querySelectorAll('.grid .name')].map(e => e.textContent)")


def look_for(app, text, n):
    """Cherche avec Ctrl+F, puis revient aux photos."""
    app.press("f", "ctrl")
    app.ask("POST", f"{app.session}/element/{app.find('[data-id=search]')}/value", {"text": text})
    shown(app, n)
    found = names(app)
    app.press("enter")
    return found


def column(app):
    """Montre la colonne de gauche, repliée sur une petite fenêtre."""
    if app.js("return getComputedStyle(document.querySelector('.browse')).display === 'none'"):
        app.click('[data-id="browse-toggle"]')
        time.sleep(0.3)


def clear(app):
    app.click('[data-id="clear-filters"]')


def tile(n):
    """La n-ième vignette, à partir de 1."""
    return f'.tile[aria-posinset="{n}"]'


def announced(app, part):
    wait(f"annonce « {part} »", lambda: part in (app.js("return document.querySelector('.toasts')?.textContent") or ""), 10)


def take_back(app):
    """Le bouton « Annuler » du dernier message : les plus anciens annulent autre chose."""
    app.click('.toasts > :last-child [data-id="toast-action"]')


def sorting(start, work, report):
    """Cent fichiers : tri au clavier et à la souris, albums, projets, recherche, retrait, annulation."""
    source = library(work / "sources/phototheque")
    before = prints(source)
    data = fresh(work, "tri")
    with start(data) as app:
        app.resize(1440, 900)
        begun = time.monotonic()
        import_folder(app, source, DIFFERENT, 60)
        report["import_s"] = round(time.monotonic() - begun, 1)
        expect(app, Toutes_les_photos=DIFFERENT, Dernier_import=DIFFERENT, Copies_exactes=COPIES, Retenues=0)
        expect(app, Ressemblantes=1, Rafales=1)
        report["a_verifier"] = counts(app)["À vérifier"]

        # Clavier : étoiles, choix, passage à la suivante.
        app.click(tile(1))
        for key in ("4", "p", "right", "2", "x", "right", "5"):
            app.press(key)
        expect(app, Retenues=1, Écartées=1)
        app.click('[data-id="filter"]')
        app.click('[data-id="filters"] [data-id="star-4"]')
        shown(app, 2)
        clear(app)
        shown(app, DIFFERENT)

        # Souris : une étoile sur la vignette, sans changer de sélection.
        app.click(tile(5))
        app.point(("pointerMove", tile(6)))
        app.click(f'{tile(6)} [data-id="star-3"]')
        app.click('[data-id="filters"] [data-id="star-3"]')
        shown(app, 3)
        clear(app)

        # Plusieurs photos d'un coup, puis Ctrl+Z : tout revient comme avant.
        app.click(tile(1))
        app.press("a", "ctrl")
        wait("tout choisi", lambda: (app.text('[data-id="selected-count"]') or "").startswith(str(DIFFERENT)))
        app.press("x")
        expect(app, Écartées=DIFFERENT, Retenues=0)
        app.press("z", "ctrl")
        expect(app, Écartées=1, Retenues=1)

        # Étiquette et note.
        app.click(tile(1))
        app.type('[data-id="add-tag"]', "Été à la mer")
        app.press("enter")
        expect(app, Été_à_la_mer=1)
        app.type('[data-id="note"]', "À imprimer pour Aïssatou")
        app.click(tile(2))
        time.sleep(0.4)
        assert look_for(app, "aissatou", 1), "la note se cherche sans accents"
        clear(app)

        # Recherche par nom, dans toutes les écritures.
        for text, n in (("ete plage", 5), ("日本", 5), ("نخلة", 5), ("крым", 5), ("a'b#c%d", 5), ("mariage", 35), ("rien du tout", 0)):
            look_for(app, text, n)
            clear(app)
        shown(app, DIFFERENT)

        # Albums : création, dépôt à la souris, album qui se remplit seul.
        app.click('[data-id="new-album"]')
        app.ask("POST", f"{app.session}/element/{app.find('[data-id=album-name]')}/value", {"text": "Voyage"})
        app.press("enter")
        expect(app, Voyage=0)
        app.click(tile(1))
        app.press("right", "shift")
        app.press("right", "shift")
        wait("trois choisies", lambda: (app.text('[data-id="selected-count"]') or "").startswith("3"))
        app.drag(tile(2), '[data-drop^="album:"]')
        expect(app, Voyage=3)
        app.drag(tile(8), '[data-drop="rejected"]')
        expect(app, Écartées=2)
        app.click('[data-id="filter-blurry"]')
        app.click('[data-id="save-search"]')
        app.ask("POST", f"{app.session}/element/{app.find('[data-id=smart-name]')}/value", {"text": "Peut-être ratées"})
        app.press("enter")
        wait("album ouvert", lambda: app.text('[data-id="place"]') == "Peut-être ratées")
        report["album_dynamique"] = counts(app)["Peut-être ratées"]

        # Projet : ses photos à lui, sans copie.
        app.click('[data-id="project"]')
        app.click('[data-id="new-project"]')
        app.ask("POST", f"{app.session}/element/{app.find('[data-id=project-name]')}/value", {"text": "Mariage d'Awa"})
        app.press("enter")
        expect(app, Toutes_les_photos=0)
        app.click('[data-id="project"]')
        app.click_text('[role="menu"] button', "Tous les projets")
        expect(app, Toutes_les_photos=DIFFERENT)
        look_for(app, "mariage", 35)
        app.press("a", "ctrl")
        wait("35 choisies", lambda: (app.text('[data-id="selected-count"]') or "").startswith("35"))
        app.click('[data-id="add-to"]')
        app.click_text('[role="menu"] button', "Projet : Mariage d'Awa".replace(" :", "\u00a0:"))
        announced(app, "Mariage d'Awa")
        app.click('[data-id="project"]')
        app.click_text('[role="menu"] button', "Mariage d'Awa")
        expect(app, Toutes_les_photos=35)
        app.click('[data-id="project"]')
        app.click_text('[role="menu"] button', "Tous les projets")

        # Retirer, annuler, remettre, effacer du catalogue après confirmation.
        shown(app, DIFFERENT)
        app.click(tile(4))
        app.press("delete")
        expect(app, Toutes_les_photos=DIFFERENT - 1, Retirées=1)
        take_back(app)
        expect(app, Toutes_les_photos=DIFFERENT)
        app.click(tile(4))
        first = app.text(".grid [aria-selected=true] .name")
        app.press("delete")
        # La suivante est choisie toute seule : on trie sans quitter le clavier.
        wait("suivante", lambda: (app.text(".grid [aria-selected=true] .name") or first) != first, 5)
        app.press("delete")
        expect(app, Retirées=2)
        visit(app, "Retirées")
        app.click(tile(1))
        app.click('[data-id="restore"]')
        expect(app, Retirées=1)
        app.click(tile(1))
        app.click('[data-id="purge"]')
        app.screenshot(work / "captures/confirmer-effacement.png")
        app.click('[data-id="confirm"]')
        expect(app, Toutes_les_photos=DIFFERENT - 1)
        report["debordements"] = overflow(app)
        kept = counts(app)
    with start(data) as app:  # tout est encore là à la réouverture
        expect(app, **{name.replace(" ", "_"): n for name, n in kept.items() if name != "Retirées"})
        visit(app, "Voyage")
        shown(app, 3)
    assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


def twins(start, work, report):
    """Ressemblantes, rafale, copies : comparer, choisir la meilleure, écarter, dire non."""
    source = library(work / "sources/phototheque")
    before = prints(source)
    data = fresh(work, "doublons")
    with start(data) as app:
        app.resize(1440, 900)
        import_folder(app, source, DIFFERENT, 60)
        app.click('[data-id="group-similar"]')
        wait("ressemblantes", lambda: app.js("return document.querySelectorAll('[data-id=group] .twin').length") == 3)
        first = app.text('[data-id="group"] .twin .name')
        assert first == "phare.jpg", f"la plus grande et la moins compressée doit être en tête, vu {first}"
        app.click('[data-id="group-series"]')
        wait("rafale", lambda: app.js("return document.querySelectorAll('[data-id=group] .twin').length") == 6)
        best = app.text('[data-id="group"] .twin .name')
        assert best == "rafale-3.jpg", f"la plus nette doit être en tête, vu {best}"
        app.click('[data-id="compare-group"]')
        wait("quatre images", lambda: app.js("return document.querySelectorAll('.survey-photo[data-ready=true]').length") == 4)
        app.press("2")
        expect_flag = "return document.querySelectorAll('[data-id=candidate][data-flag=picked]').length"
        wait("deuxième retenue", lambda: app.js(expect_flag) == 1)
        app.press("escape")
        app.press("z", "ctrl")
        expect(app, Retenues=0)
        app.click('[data-id="keep-best"]')
        expect(app, Retenues=1, Écartées=5)
        take_back(app)
        expect(app, Retenues=0, Écartées=0)
        app.click('[data-id="remove-others"]')
        expect(app, Toutes_les_photos=DIFFERENT - 5, Rafales=0)
        take_back(app)
        expect(app, Toutes_les_photos=DIFFERENT, Rafales=1)
        app.click('[data-id="group-similar"]')
        app.click('[data-id="dismiss"]')
        expect(app, Ressemblantes=0)
        app.click('[data-id="group-copies"]')
        wait("copies", lambda: app.js("return document.querySelectorAll('[data-id=group]').length") == COPIES)
        report["endroits"] = app.text('[data-id="group"] .places')
    with start(data) as app:
        expect(app, Ressemblantes=0, Rafales=1, Copies_exactes=COPIES)
    assert prints(source) == before, "original modifié"


def lost(start, work, report):
    """Un dossier déplacé et renommé : les photos se retrouvent par leur contenu, jamais par leur nom."""
    model = library(work / "sources/phototheque")
    source = work / "sources/deplace"
    moved = work / "sources/ailleurs"
    for folder in (source, moved):
        shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(model / "Mariage", source / "Mariage")
    data = fresh(work, "introuvables")
    with start(data) as app:
        import_folder(app, source, 35, 60)
        app.click(tile(1))
        app.press("5")
        time.sleep(0.4)
    (moved / "Rangées").mkdir(parents=True)
    files = sorted((source / "Mariage").rglob("*.jpg"))
    for i, file in enumerate(files[1:]):  # autres noms, autre dossier
        file.rename(moved / "Rangées" / f"photo {i}.jpg")
    # Même nom que la première, autre contenu : elle ne doit pas être acceptée.
    shutil.copy2(moved / "Rangées/photo 0.jpg", moved / files[0].name)
    files[0].unlink()
    before = prints(moved)
    with start(data) as app:
        app.resize(1440, 900)
        expect(app, Introuvables=35)
        visit(app, "Introuvables")
        app.screenshot(work / "captures/introuvables.png")
        app.click('[data-id="relink-all"]')
        app.choose(moved, folder=True)
        idle(app, 200)
        expect(app, Introuvables=1)
        report["annonce"] = app.js("return document.querySelector('.toasts')?.textContent")
        visit(app, "Toutes les photos")
        app.click(tile(2))
        app.click('[data-id="open-studio"]')
        ready(app)
    assert prints(moved) == before, "original modifié"


def preferences(start, work, report):
    """Chaque réglage survit à la fermeture ; les valeurs d'origine se remettent."""
    data = fresh(work, "reglages")

    def section(app, name):
        app.click('[data-id="nav-settings"]')
        app.click(f'[data-id="section-{name}"]')
        time.sleep(0.3)

    root = "return [document.documentElement.dataset.theme, document.documentElement.lang]"
    with start(data) as app:
        section(app, "display")
        app.click('input[value="light"]')
        app.click('input[value="en"]')
        app.click('input[value="expert"]')
        wait("anglais clair", lambda: app.js(root) == ["light", "en"])
        section(app, "library")
        app.click('[data-id="subfolders"]')
        app.click('input[value="list"]')
        time.sleep(0.5)
    with start(data) as app:
        assert app.js(root) == ["light", "en"], app.js(root)
        section(app, "library")
        assert app.js("return document.querySelector('[data-id=subfolders]').getAttribute('aria-checked')") == "false"
        assert app.js("return document.querySelector('input[value=list]').checked")
        app.click('[data-id="reset"]')
        wait("grille", lambda: app.js("return document.querySelector('input[value=grid]').checked"), 10)
        assert app.js(root) == ["light", "en"], "seule la section affichée est remise à zéro"
        section(app, "display")
        app.click('[data-id="reset"]')
        wait("valeurs d'origine", lambda: app.js(root) == ["dark", "fr"], 10)


def iphone(start, work, report):
    """Photos HEIC : ouvertes si Windows a ses extensions, sinon l'application dit laquelle installer."""
    source = work / "sources/iphone"
    shutil.rmtree(source, ignore_errors=True)
    source.mkdir(parents=True)
    known = [f"turn-{n}" for n in range(1, 9)] + ["p3", "p3-10bit"]
    for name in [*known, "cropped"]:
        shutil.copy(ROOT / f"fixtures/images/heic/{name}.heic", source)
    before = prints(source)
    with start(fresh(work, "iphone")) as app:
        app.click('[data-id="nav-settings"]')
        app.click('[data-id="section-about"]')
        box = """const e = [...document.querySelectorAll('.formats li')].find((e) => e.textContent.startsWith('HEIC'));
            e?.scrollIntoView({block: 'center'}); return e && [e.dataset.ready, e.textContent]"""
        wait("formats", lambda: app.js(box))
        ready, text = app.js(box)
        report["reglages"] = text
        app.screenshot(work / "iphone-reglages.png")
        app.press("o", "ctrl", "shift")
        app.choose(source, folder=True)
        app.click('[data-id="nav-jobs"]')
        refused = 1 if ready == "true" else len(known) + 1
        notes = "return [...document.querySelectorAll('.notes li')].map((e) => e.textContent)"
        wait("remarques de l'import", lambda: len(app.js(notes)) == refused, 60)
        said = {line.split(" : ")[0].strip(): line for line in app.js(notes)}
        report["import"] = sorted({line.split(" : ", 1)[1] for line in said.values()})
        assert "particulière" in said["cropped.heic"], said
        app.js("document.querySelector('details').open = true")
        app.screenshot(work / "iphone-travaux.png")
        if ready == "true":
            app.click('[data-id="nav-library"]')
            shown(app, len(known))
            app.screenshot(work / "iphone-bibliotheque.png")
        else:
            assert said["p3.heic"].split(" : ", 1)[1] in text, (text, said)
            report["non_controle"] = "la lecture des photos : il manque une extension à Windows"
    assert prints(source) == before, "original modifié"


def storage(start, work, report):
    """Images de travail sur un autre dossier : on agrandit là-bas, puis on revient."""
    source = library(work / "sources/phototheque") / "Retouches"
    other = work / "donnees/ailleurs-travail"
    shutil.rmtree(other, ignore_errors=True)
    other.mkdir(parents=True)
    with start(fresh(work, "stockage")) as app:
        import_folder(app, source, 3, 30)

        def storage_section():
            app.click('[data-id="nav-settings"]')
            app.click('[data-id="section-storage"]')

        def reopened(action):
            """Changer de dossier rouvre le cœur : la page se recharge."""
            app.js("window.avant = true")
            action()
            wait("réouverture", lambda: app.js("return !window.avant && !!document.querySelector('.rail')"), 20)

        storage_section()

        def elsewhere():
            app.click('[data-id="move-work"]')
            app.choose(other, folder=True)

        reopened(elsewhere)
        wait("autre dossier", lambda: other.name in (app.text('[data-id="work-folder"]') or ""), 20)
        app.click('[data-id="nav-library"]')
        app.click(tile(1))
        app.press("a", "ctrl")
        enlarge_all(app)
        wait("travail", lambda: app.exists('[data-id="job"]'))
        idle(app, 200)
        there = sum(f.stat().st_size for f in other.rglob("*") if f.is_file())
        report["octets_la_bas"] = there
        assert there > 1_000_000, "les résultats doivent être dans le dossier choisi"
        assert app.exists('[data-id="export-results"]')
        storage_section()
        reopened(lambda: app.click('[data-id="usual-work"]'))
        wait("dossier d'origine", lambda: app.text('[data-id="work-folder"]') == "Dossier de l'application", 20)
        app.click('[data-id="nav-library"]')
        expect(app, Agrandies=3)
        app.click(tile(1))
        app.click('[data-id="open-studio"]')
        ready(app)
        app.click('[data-id="tab-enlarge"]')
        time.sleep(0.5)
        report["resultat_garde"] = app.exists(".divider")


def backups(start, work, report):
    """Sauvegarder ici et ailleurs, vérifier, et refuser une copie abîmée."""
    source = library(work / "sources/phototheque") / "Retouches"
    outside = work / "donnees/disque-externe"
    shutil.rmtree(outside, ignore_errors=True)
    outside.mkdir(parents=True)
    with start(fresh(work, "sauvegardes")) as app:
        import_folder(app, source, 3, 30)
        app.click('[data-id="nav-settings"]')
        app.click('[data-id="section-backup"]')
        app.click('[data-id="backup-now"]')
        wait("copie", lambda: app.exists('[data-id="backup-item"]'))
        app.click('[data-id="backup-elsewhere"]')
        app.choose(outside, folder=True)
        copy = wait("copie ailleurs", lambda: next(outside.iterdir(), None), 20)
        wait("copie complète", lambda: not app.exists('[aria-busy="true"]'), 20)
        copy = next(outside.iterdir())
        report["copie"] = sorted(f.name for f in copy.rglob("*") if f.is_file())

        def verdict(folder):
            app.click_text("button", "Vérifier une autre sauvegarde")
            app.choose(folder, folder=True)
            wait("fin du contrôle", lambda: not app.exists('[aria-busy="true"]'), 20)
            return wait("verdict", lambda: app.text('[data-id="backup-verified"]'), 20)

        report["saine"] = verdict(copy)
        assert app.exists('[data-id="backup-verified"].good'), report
        database = next(f for f in copy.rglob("*") if f.suffix == ".sqlite")
        raw = bytearray(database.read_bytes())
        raw[len(raw) // 2] ^= 0xFF
        database.write_bytes(raw)
        time.sleep(0.5)
        verdict(copy)
        wait("copie refusée", lambda: app.exists('[data-id="backup-verified"].bad'), 10)
        report["abimee"] = app.text('[data-id="backup-verified"]')


def older(start, work, report):
    """Ouvre un vrai catalogue de la version 0.1, laissé par son essai `fermer` : 30 photos, 30 agrandissements."""
    kept = work / "catalogue-0.1"
    assert kept.is_dir(), f"copier d'abord ici le dossier de données d'un essai de la version 0.1 : {kept}"
    data = work / "donnees/ancien"
    shutil.rmtree(data, ignore_errors=True)
    shutil.copytree(kept, data)
    with start(data) as app:
        report["ouverture_s"] = app.started_in
        app.resize(1440, 900)
        # Les anciennes photos sont analysées sans rien demander.
        idle(app, 200)
        expect(app, Toutes_les_photos=30, Agrandies=30, Retenues=0)
        shown(app, 30)
        app.click(tile(1))
        app.press("5")
        app.press("p")
        expect(app, Retenues=1)
        app.click('[data-id="open-studio"]')
        ready(app)
        app.click('[data-id="tab-enlarge"]')
        wait("résultat proposé", lambda: app.exists('[data-id="to-export"]'), 10)
        app.click('[data-id="to-export"]')
        wait("export proposé", lambda: app.exists('[data-id="export"]'), 10)
        assert app.exists('[data-id="export"]'), "l'agrandissement de la version 0.1 ne se propose plus à l'export"
        app.click('[data-id="nav-settings"]')
        app.click('[data-id="section-library"]')
        wait("photos analysées", lambda: "0 photo n'est pas" in app.text(".settings"))
        app.click('[data-id="section-backup"]')
        wait("sauvegarde d'avant la mise à jour", lambda: "Avant une mise à jour" in app.text('[data-id="backup-item"]'))
        report["sauvegarde"] = app.text('[data-id="backup-item"]').replace("\n", " ")
    with start(data) as app:
        expect(app, Toutes_les_photos=30, Agrandies=30, Retenues=1)


RANGED = (
    "assets",
    "asset_locations",
    "folders",
    "collections",
    "collection_assets",
    "projects",
    "project_assets",
    "tags",
    "asset_tags",
    "diagnostics",
    "settings",
)


def content(data, columns=None):
    """Tout le rangement gardé dans un catalogue, table par table. Lecture seule."""
    file = data / "catalog/catalog.sqlite"
    with contextlib.closing(sqlite3.connect(f"file:{file.as_posix()}?mode=ro", uri=True)) as base:
        columns = columns or {t: [c[1] for c in base.execute(f"PRAGMA table_info({t})")] for t in RANGED}
        # Noms de tables fixes, noms de colonnes lus dans le catalogue lui-même.
        read = lambda table, names: base.execute(f"SELECT {', '.join(names)} FROM {table}")  # noqa: E731, S608
        rows = {t: sorted(read(t, c), key=repr) for t, c in columns.items()}
    return columns, rows


def newer(start, work, report):
    """Reprend un vrai catalogue de la version 0.2, laissé par son essai `tri` : étoiles, albums, projet, étiquettes."""
    kept = work / "catalogue-0.2"
    assert kept.is_dir(), f"copier d'abord ici le dossier de données d'un essai de la version 0.2 : {kept}"
    data = work / "donnees/ancien-0.2"
    shutil.rmtree(data, ignore_errors=True)
    shutil.copytree(kept, data)
    columns, before = content(data)
    ranged = {"Toutes_les_photos": DIFFERENT - 1, "Retenues": 1, "Écartées": 2, "Voyage": 3, "Peut-être_ratées": 6}
    with start(data) as app:
        report["ouverture_s"] = app.started_in
        app.resize(1440, 900)
        idle(app, 200)
        expect(app, **ranged)
        visit(app, "Voyage")
        shown(app, 3)
        app.click('[data-id="project"]')
        app.click_text('[role="menu"] button', "Mariage d'Awa")
        expect(app, Toutes_les_photos=35)
    # La mise à jour n'a rien perdu ni changé, dans aucune ligne. Les mesures de qualité, elles, sont refaites.
    after = content(data, columns)[1]
    first = [name.lower() for name in columns["diagnostics"]].index("asset_id")
    for rows in (before, after):
        rows["diagnostics"] = sorted(row[first] for row in rows["diagnostics"])
    changed = [t for t in RANGED if before[t] != after[t]]
    assert not changed, {t: list(set(before[t]) ^ set(after[t]))[:4] for t in changed}
    report["lignes_comparees"] = sum(map(len, before.values()))
    # Une photo de la 0.2 se retouche, et tout est encore là ensuite.
    with start(data) as app:
        app.resize(1440, 900)
        expect(app, **ranged)
        app.click(tile(1))
        app.click('[data-id="open-studio"]')
        ready(app)
        app.type('.dial:has([data-id="dial-exposure_ev"]) .dial-value', "0,5")
        app.press("enter")
        time.sleep(0.9)
        wait("retouche enregistrée", lambda: app.exists('[data-id="saved"][data-busy="false"]'), 10)
        app.click('[data-id="nav-settings"]')
        app.click('[data-id="section-backup"]')
        wait("sauvegarde d'avant la mise à jour", lambda: "Avant une mise à jour" in app.text(".settings"))
    with start(data) as app:
        expect(app, **ranged)


def large(start, work, report):
    """Dix mille photos : ouverture, recherche, défilement. L'import n'a lieu que la première fois."""
    source = many(work / "sources/dix-mille", 10_000)
    data = work / "donnees/grand"
    if not data.exists():
        with start(data) as app:
            begun = time.monotonic()
            app.press("o", "ctrl", "shift")
            app.choose(source, folder=True)
            wait("dix mille photos", lambda: counts(app).get("Toutes les photos", "").replace("\u202f", "") == "10000", 900, 1)
            idle(app, 300)
            report["import_s"] = round(time.monotonic() - begun, 1)
    with start(data) as app:
        report["ouverture_s"] = app.started_in
        wait("photos", lambda: app.exists(".tile"))
        report["elements_affiches"] = app.js("return document.querySelectorAll('.tile').length")
        # Temps vu par l'utilisateur, de la dernière lettre aux photos trouvées, pause de frappe comprise.
        script = """const [text, done] = arguments; const box = document.querySelector('[data-id=search]');
            const before = document.querySelector('[data-id=photo-count]').textContent;
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(box, text);
            const t = performance.now(); box.dispatchEvent(new Event('input', { bubbles: true }));
            const look = () => { const now = document.querySelector('[data-id=photo-count]').textContent;
              if (now !== before) done([Math.round(performance.now() - t), now]);
              else if (performance.now() - t > 5000) done([5000, now]); else setTimeout(look, 4); }; look();"""

        def ask(text):
            return app.ask("POST", app.session + "/execute/async", {"script": script, "args": [text]})

        searches = {}
        for text in ("photo 0999", "photo 1", "2015", "jpg", "zzz", ""):
            searches[text or "(tout)"] = ask(text)
        report["recherches_ms"] = searches
        app.click(tile(1))
        begun = time.monotonic()
        app.press("end")
        wait("dernière photo", lambda: app.exists('.tile[aria-posinset="10000"] img'), 5, 0.02)
        report["aller_a_la_fin_s"] = round(time.monotonic() - begun, 2)
        app.press("home")
        # Fluidité : durée de chaque image pendant un long défilement.
        scroll = """const done = arguments[0], g = document.querySelector('.grid'); const times = []; let last = performance.now();
            const step = () => { const now = performance.now(); times.push(now - last); last = now; g.scrollTop += 120;
              if (times.length < 180) requestAnimationFrame(step);
              else { times.sort((a, b) => a - b); done([times[90], times[171]].map(Math.round)); } }; requestAnimationFrame(step);"""
        report["defilement_ms_mediane_et_95e"] = app.ask("POST", app.session + "/execute/async", {"script": scroll, "args": []})
        begun = time.monotonic()
        app.press("a", "ctrl")
        wait("tout choisi", lambda: "10" in (app.text('[data-id="selected-count"]') or ""), 10, 0.02)
        report["tout_choisir_s"] = round(time.monotonic() - begun, 2)
        app.click(".grid")
        app.press("a", "ctrl")
        # Un essai interrompu peut avoir laissé des photos retenues.
        app.press("u")
        expect(app, Retenues=0)
        begun = time.monotonic()
        app.press("p")
        expect(app, Retenues="10\u202f000")
        report["retenir_tout_s"] = round(time.monotonic() - begun, 2)
        app.press("z", "ctrl")
        expect(app, Retenues=0)
    assert report["ouverture_s"] < 3, report["ouverture_s"]
    assert max(ms for ms, _ in searches.values()) < 300 + 140, searches


SECTIONS = ("display", "library", "storage", "export", "backup", "privacy", "keyboard", "about")


def screens(start, work, report):
    """Tous les écrans de la photothèque, du plus petit au plus grand, dans les deux langues."""
    source = library(work / "sources/phototheque")
    data = fresh(work, "ecrans")
    folder = work / "captures/ecrans"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    problems = []

    def tour(app, name):
        def shoot(what):
            time.sleep(0.35)
            app.screenshot(folder / f"{name}-{what}.png")
            problems.extend(f"{name}-{what} : {p}" for p in overflow(app))

        app.click('[data-id="nav-library"]')
        column(app)
        shoot("colonne")
        for kind in ("similar", "series", "copies"):
            column(app)
            app.click(f'[data-id="group-{kind}"]')
            shoot(kind)
        app.click('[data-id="group-series"]')
        app.click('[data-id="compare-group"]')
        wait("comparaison", lambda: app.exists('.survey-photo[data-ready="true"]'))
        shoot("comparer")
        app.click('[data-id="survey-close"]')
        column(app)
        app.click('[data-id="view-to_check"]')
        app.click('[data-id="filter"]')
        app.click('[data-id="filter-blurry"]')
        app.click('.tile, .line[role="option"]')
        shoot("filtres")
        app.click('input[value="list"]')
        shoot("liste")
        app.click('input[value="grid"]')
        clear(app)
        app.click('[data-id="filter"]')
        app.press("k", "ctrl")
        shoot("palette")
        app.press("escape")
        app.click('[data-id="nav-help"]')
        shoot("aide")
        for section in SECTIONS:
            app.click('[data-id="nav-settings"]')
            app.click(f'[data-id="section-{section}"]')
            shoot(f"reglages-{section}")

    for scale, sizes in ((None, [(1024, 600), (1280, 720), (1920, 1080)]), (2, [(860, 500)])):
        with start(data, scale=scale) as app:
            if scale is None:
                import_folder(app, source, DIFFERENT, 60)
            for n, size in enumerate(sizes):
                app.resize(*size)
                app.click('[data-id="nav-settings"]')
                app.click('[data-id="section-display"]')
                app.click(f'input[value="{("en", "fr")[n % 2]}"]')
                app.click(f'input[value="{("light", "dark")[n % 2]}"]')
                tour(app, f"{size[0]}x{size[1]}{'-200' if scale else ''}")
    report["captures"] = len(list(folder.iterdir()))
    report["debordements"] = problems
    assert not problems, problems


KNOWN = {
    "ecrans": screens,
    "ancien": older,
    "ancien-0.2": newer,
    "tri": sorting,
    "doublons": twins,
    "introuvables": lost,
    "reglages": preferences,
    "iphone": iphone,
    "stockage": storage,
    "sauvegardes": backups,
    "grand": large,
}
