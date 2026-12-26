"""Essais de l'IA locale : agrandir avec du détail estimé, puis importer, essayer et retirer un modèle."""

import struct
import time

from gestes import fresh, overflow, prints
from pilot import wait
from retouche import opened, pictures, saved, tab
from styles import tick


def varint(n):
    out = bytearray()
    while n > 0x7F:
        out.append(n & 0x7F | 0x80)
        n >>= 7
    return bytes([*out, n])


def number(name, value):
    return varint(name << 3) + varint(value)


def field(name, inside):
    inside = inside.encode() if isinstance(inside, str) else inside
    return varint(name << 3 | 2) + varint(len(inside)) + inside


def twice():
    """Le plus petit modèle qui double une image : chaque point est répété."""

    def attribute(name, value):
        return field(5, field(1, name) + field(4, value) + number(20, 3))

    def value(name):
        sides = [number(1, 1), number(1, 3), field(2, "n"), field(2, "n")]
        shape = b"".join(field(1, s) for s in sides)
        return field(1, name) + field(2, field(1, number(1, 1) + field(2, shape)))

    ends = [("mode", "nearest"), ("coordinate_transformation_mode", "asymmetric"), ("nearest_mode", "floor")]
    node = b"".join(field(1, name) for name in ("x", "", "s")) + field(2, "y") + field(4, "Resize")
    node += b"".join(attribute(*pair) for pair in ends)
    scales = number(1, 4) + number(2, 1) + field(8, "s") + field(9, struct.pack("<4f", 1, 1, 2, 2))
    graph = field(1, node) + field(2, "essai") + field(5, scales) + field(11, value("x")) + field(12, value("y"))
    return number(1, 8) + field(7, graph) + field(8, number(2, 13))


def warned(app):
    return app.js("return [...document.querySelectorAll('.side .note.warning')].map((e) => e.textContent).join(' ')")


def grown(app, seconds=120):
    """Agrandit la photo ouverte et rend ce que l'application dit du résultat."""
    begun = time.monotonic()
    before = app.text('[data-id="guard"]')
    app.click('[data-id="enlarge-start"]')
    wait("travail commencé", lambda: app.exists('[data-id="working"]') or app.text('[data-id="guard"]') != before, 10, 0.02)
    wait("résultat", lambda: not app.exists('[data-id="working"]') and app.exists('[data-id="guard"]'), seconds)
    time.sleep(0.5)
    return app.text('[data-id="guard"]').replace("\xa0", " "), round(time.monotonic() - begun, 1)


def learnt(start, work, report):
    """Le détail par IA attend de savoir où sont les personnes, se dit estimé, et se passe de carte graphique."""
    source = pictures(work / "sources/ia-1", 1, 900, 600)
    before = prints(source)
    shots = work / "captures/ia"
    shots.mkdir(parents=True, exist_ok=True)
    with start(fresh(work, "ia")) as app:
        opened(app, source, 1)
        tab(app, "enlarge")
        tick(app, '[data-id="learnt"]')
        wait("raison dite", lambda: "où sont les personnes" in warned(app), 10)
        report["sans_reponse"], _ = grown(app)
        assert "détails estimés" not in report["sans_reponse"], "IA employée sans savoir où sont les personnes"
        tab(app, "zones")
        app.nobody()
        saved(app)
        tab(app, "enlarge")
        wait("plus de réserve", lambda: "où sont les personnes" not in warned(app), 10)
        report["par_ia"], report["par_ia_s"] = grown(app)
        app.screenshot(shots / "resultat.png")
        assert "détails estimés sur toute la photo" in report["par_ia"], report["par_ia"]
        assert "Aucune IA" not in report["par_ia"], "le rapport se contredit"
        tick(app, '[data-id="learnt-processor"]')
        report["sans_carte"], report["sans_carte_s"] = grown(app)
        assert "détails estimés sur toute la photo" in report["sans_carte"], report["sans_carte"]
        report["debordements"] = overflow(app)
        assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


def shelf(start, work, report):
    """Un modèle de l'utilisateur : refusé s'il n'en est pas un, essayé, employé, puis retiré."""
    source = pictures(work / "sources/ia-1", 1, 900, 600)
    files = work / "sources/modeles"
    files.mkdir(parents=True, exist_ok=True)
    good, bad = files / "Mon agrandisseur.onnx", files / "autre chose.onnx"
    good.write_bytes(twice())
    bad.write_bytes(b"\x80\x04\x95" + b"pas un modele" * 40)
    shots = work / "captures/ia"
    shots.mkdir(parents=True, exist_ok=True)

    def said():
        return app.js("return document.querySelector('.toasts')?.textContent ?? ''").replace("\xa0", " ")

    def cards():
        return app.js("return [...document.querySelectorAll('.model')].map((e) => [e.dataset.model, e.dataset.state])")

    def shown():
        app.click('[data-id="nav-settings"]')
        app.click('[data-id="section-models"]')
        wait("écran des modèles", lambda: app.exists('[data-id="model-import"]'), 10)

    with start(fresh(work, "modeles")) as app:
        opened(app, source, 1)
        tab(app, "zones")
        app.nobody()
        shown()
        report["catalogue_en_ligne"] = app.text('[data-id="catalog-closed"]')
        assert report["catalogue_en_ligne"], "le catalogue fermé ne dit pas pourquoi"
        app.click('[data-id="model-import"]')
        app.choose(bad)
        app.answer("Importer")
        wait("refus", lambda: [state for _, state in cards()] == ["failed"], 20)
        report["refus"] = app.text(".model .warning")
        assert "pas un modèle ONNX" in report["refus"], report["refus"]
        app.click('[data-id="model-cancel"]')
        wait("liste vide", lambda: cards() == [], 10)
        app.click('[data-id="model-import"]')
        app.choose(good)
        app.answer("Importer")
        wait("modèle prêt", lambda: [state for _, state in cards()] == ["ready"], 60)
        app.click('[data-id="model-test"]')
        wait("essai réussi", lambda: "répond bien" in said(), 60)
        app.screenshot(shots / "modeles.png")
        report["debordements"] = overflow(app)
        name = cards()[0][0]
        app.click('[data-id="nav-studio"]')
        tab(app, "enlarge")
        tick(app, '[data-id="learnt"]')
        wait("choix du modèle", lambda: app.exists('[data-id="learnt-model"]'), 10)
        app.js(
            """const e = document.querySelector('[data-id="learnt-model"]');
            Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(e, arguments[0]);
            e.dispatchEvent(new Event('change', {bubbles: true}))""",
            name,
        )
        report["avec_ce_modele"], _ = grown(app)
        assert "détails estimés" in report["avec_ce_modele"], report["avec_ce_modele"]
        shown()
        app.click('[data-id="model-remove"]')
        app.click('[data-id="confirm"]')
        wait("modèle retiré", lambda: cards() == [], 20)
        assert good.exists(), "le fichier de l'utilisateur a disparu"
        assert not report["debordements"], report["debordements"]


MODELS = {"ia": learnt, "modeles": shelf}
