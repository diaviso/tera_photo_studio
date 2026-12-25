"""Essais des personnes : trouvées, montrées à la main, mises en doute, et les trois modes de protection."""

import json
import time

from gestes import fresh, idle, overflow, prints, ready
from pilot import wait
from retouche import dial, export, saved, tab

#: Dessinées par `cargo run -p tp-ai-worker --example portraits -- <ce dossier>`.
SOURCE = "sources/personnes-4"
KEEP, NOBODY = "Garder la protection", "Il n'y a personne"


def state(app):
    return app.js("return document.querySelector('[data-id=\"people-state\"]')?.dataset.look")


def becomes(app, look, seconds=15):
    wait(f"état « {look} »", lambda: state(app) == look, seconds)
    time.sleep(0.4)


def imported(app, source):
    app.press("o", "ctrl", "shift")
    app.choose(source, folder=True)
    wait("photos", lambda: app.js("return document.querySelectorAll('.tile').length") == 3, 60)
    idle(app, 200)


def show(app, name, panel="people"):
    """Ouvre cette photo dans le Studio, sur ce panneau."""
    app.click('[data-id="nav-library"]')
    wait("photos", lambda: app.exists(".tile"))
    time.sleep(0.4)
    app.js("[...document.querySelectorAll('.tile')].find((e) => e.textContent.includes(arguments[0])).click()", name)
    app.click('[data-id="open-studio"]')
    ready(app)
    tab(app, panel)
    ready(app)


def veiled(app, x, y):
    """Le voile couvre-t-il ce point, donné en fractions de la photo ?"""
    script = """const c = document.querySelector('[data-id="zones"]');
        if (!c) return 0;
        const [x, y] = arguments;
        return c.getContext('2d').getImageData(Math.floor(x * c.width), Math.floor(y * c.height), 1, 1).data[3]"""
    return app.js(script, x, y) > 60


def on_photo(app, *points):
    """Ces points, donnés en fractions de la photo entière, à l'écran."""
    x, y, w, h = app.js(
        "const r = document.querySelector('[data-id=\"zones\"]').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]"
    )
    return [(x + w * u, y + h * v) for u, v in points]


def people(start, work, report):
    """Trouver, montrer, confirmer, nier : l'écran et le cœur disent la même chose, et Entrée ne lève rien."""
    source = work / SOURCE
    assert source.is_dir(), "photos absentes : cargo run -p tp-ai-worker --example portraits"
    before, data = prints(source), fresh(work, "personnes")
    with start(data) as app:
        imported(app, source)
        # Une seule personne, nette : rien à demander.
        show(app, "4-seul")
        becomes(app, "reliable")
        assert veiled(app, 0.45, 0.4) and not veiled(app, 0.02, 0.97)
        # Dès deux personnes, l'utilisateur vérifie. Têtes couvertes, coins libres.
        show(app, "1-deux")
        becomes(app, "doubt")
        app.click('[data-id="confirm-zones"]')
        becomes(app, "zones")
        heads = [(0.30, 0.36), (0.656, 0.375)]
        assert all(veiled(app, *h) for h in heads), "une tête n'est pas couverte"
        assert not veiled(app, 0.02, 0.97) and not veiled(app, 0.98, 0.03), "le voile couvre toute la photo"
        app.screenshot(work / "captures/personnes.png")
        problems = overflow(app)
        assert not problems, problems

        # Entrée, dans la boîte de Windows, garde la protection.
        app.click('[data-id="confirm-nobody"]')
        app.accept_default()
        time.sleep(0.8)
        assert state(app) == "zones", "la touche Entrée a levé la protection"
        app.click('[data-id="confirm-nobody"]')
        app.answer(KEEP)
        time.sleep(0.8)
        assert state(app) == "zones"
        app.click('[data-id="confirm-nobody"]')
        app.answer(NOBODY)
        becomes(app, "nobody")
        assert not app.exists('[data-id="zones"]'), "des zones restent dessinées"
        app.click('[data-id="forget-answer"]')
        becomes(app, "doubt")
        app.click('[data-id="confirm-zones"]')
        becomes(app, "zones")

        # Une tête de plus s'enregistre d'elle-même.
        spot = (0.88, 0.2)
        assert not veiled(app, *spot)
        app.click('[data-id="add-head"]')
        first, middle, last = on_photo(app, (0.84, 0.12), (0.87, 0.2), (0.92, 0.28))
        app.point(("pointerMove", first), ("pointerDown",), ("pointerMove", middle), ("pointerMove", last), ("pointerUp",))
        wait("tête ajoutée protégée", lambda: veiled(app, *spot), 15)
        assert all(veiled(app, *h) for h in heads), "la tête ajoutée a remplacé les autres"
        app.screenshot(work / "captures/personnes-ajout.png")

        # Un cadre qui coupe une tête le dit ; un cadre qui l'évite se tait.
        tab(app, "crop")
        assert not app.text('[data-id="cuts"]'), "alerte sans raison"
        x, y, w, h = app.js(
            "const r = document.querySelector('[data-id=crop-box]').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]"
        )
        app.point(
            ("pointerMove", (x + w, y + h)),
            ("pointerDown",),
            ("pointerMove", (x + w * 0.8, y + h * 0.9)),
            ("pointerMove", (x + w * 0.65, y + h * 0.85)),
            ("pointerUp",),
        )
        saved(app)
        report["cadre"] = app.text('[data-id="cuts"]')
        assert report["cadre"], "le cadre coupe une tête sans le dire"
        app.click('[data-id="crop-reset"]')
        saved(app)
        assert not app.text('[data-id="cuts"]')

        # Au clavier, la photo suivante prend la place de l'ancienne, zones comprises.
        tab(app, "people")
        app.press("pageup")
        becomes(app, "doubt")
        app.press("pagedown")
        becomes(app, "zones")
        assert veiled(app, *spot)

        # Une foule met en doute : tout reste protégé jusqu'à la réponse.
        show(app, "2-foule")
        becomes(app, "doubt")
        app.click('[data-id="confirm-zones"]')
        becomes(app, "zones")

        # Personne en vue : la bibliothèque les rassemble.
        app.click('[data-id="nav-library"]')
        app.click('[data-id="view-nobody_seen"]')
        wait("vue", lambda: app.js("return document.querySelectorAll('.tile').length") == 1, 10)
        assert "3-vide" in app.text(".tile")
        app.screenshot(work / "captures/personnes-vue.png")
        app.click('[data-id="nobody-all"]')
        wait("vue vidée", lambda: not app.exists(".tile"), 10)
        app.click('[data-id="view-all"]')
        show(app, "3-vide")
        becomes(app, "nobody")
    with start(data) as app:  # les réponses survivent à la fermeture
        wait("photos", lambda: app.exists(".tile"))
        for name, look in (("1-deux", "zones"), ("2-foule", "zones"), ("3-vide", "nobody"), ("4-seul", "reliable")):
            show(app, name)
            report[name] = state(app)
            assert report[name] == look, report
        show(app, "1-deux")
        assert veiled(app, *spot), "tête ajoutée oubliée"
    assert prints(source) == before, "original modifié"


def modes(start, work, report):
    """Documentaire, Strict, Pro : ce que chacun permet, l'avis demandé, et la provenance."""
    source = work / SOURCE
    before, out = prints(source), fresh(work, "sorties-modes")
    out.mkdir(parents=True)
    chosen = lambda app: app.js("return document.querySelector('.modes input:checked').dataset.id")  # noqa: E731
    with start(fresh(work, "modes")) as app:
        imported(app, source)
        show(app, "1-deux")
        becomes(app, "doubt")
        app.click('[data-id="confirm-zones"]')
        becomes(app, "zones")
        assert chosen(app) == "mode-strict", "Strict doit être le mode de départ"
        # Plus protecteur : sans question.
        app.click('[data-id="mode-documentary"]')
        wait("Documentaire", lambda: chosen(app) == "mode-documentary", 10)
        app.click('[data-id="mode-strict"]')
        app.accept_default()
        time.sleep(0.8)
        assert chosen(app) == "mode-documentary", "la touche Entrée a affaibli la protection"
        app.click('[data-id="mode-strict"]')
        app.answer("Changer de mode")
        wait("Strict", lambda: chosen(app) == "mode-strict", 10)
        app.click('[data-id="mode-pro"]')
        app.answer("Changer de mode")
        wait("Pro", lambda: chosen(app) == "mode-pro", 10)

        # Un visage nettement éclairci : le résultat attend un avis.
        a, b, c = on_photo(app, (0.27, 0.36), (0.30, 0.38), (0.33, 0.36))
        tab(app, "zones")
        app.click('[data-id="zone-brush"]')
        app.point(("pointerMove", a), ("pointerDown",), ("pointerMove", b), ("pointerMove", c), ("pointerUp",))
        saved(app)
        dial(app, "local-exposure_ev", "0,5")
        tab(app, "enlarge")
        app.click('[data-id="enlarge-start"]')
        verdict = lambda: app.js("return document.querySelector('[data-id=\"guard\"]')?.dataset.verdict")  # noqa: E731
        wait("avis demandé", lambda: verdict() == "REVIEW", 90)
        time.sleep(1)
        app.js("document.querySelector('[data-id=\"guard\"]').scrollIntoView({ block: 'end' })")
        time.sleep(0.4)
        app.screenshot(work / "captures/avis.png")
        problems = overflow(app)
        assert not problems, problems
        app.click('[data-id="nav-jobs"]')
        time.sleep(0.6)
        assert app.exists('[data-id="review-results"]'), "les travaux ne disent pas qu'un résultat attend"
        app.screenshot(work / "captures/avis-travaux.png")
        app.click('[data-id="nav-studio"]')
        wait("avis encore demandé", lambda: app.exists('[data-id="review-accept"]'), 15)
        app.click('[data-id="review-accept"]')
        app.accept_default()
        time.sleep(1)
        assert app.exists('[data-id="review-accept"]'), "la touche Entrée a accepté le résultat"
        app.click('[data-id="review-accept"]')
        app.answer("Accepter ce résultat")
        wait("résultat accepté", lambda: not app.exists('[data-id="review-accept"]'), 15)
        app.click('[data-id="provenance"] summary')
        wait("provenance", lambda: len(app.text('[data-id="provenance"]') or "") > 80, 10)
        report["provenance"] = app.text('[data-id="provenance"]')[:200]

        # Le fichier de provenance accompagne la photo, sans dire où elle était rangée.
        tab(app, "export")
        app.click('[data-id="export-provenance"]')
        time.sleep(0.4)
        show(app, "3-vide", "export")
        made = export(app, out, "png", first=True)
        text = (out / f"{made.name}.provenance.json").read_text("utf8")
        json.loads(text)
        assert str(source.parent).replace("\\", "\\\\") not in text and "personnes-3" not in text, "la provenance dit où était la photo"
        report["fichiers"] = sorted(f.name for f in out.iterdir())
    assert prints(source) == before, "original modifié"


PEOPLE = {"personnes": people, "modes": modes}
