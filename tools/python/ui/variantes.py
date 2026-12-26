"""Essais des variantes, du collage choisi, des légendes et de l'épreuve à l'écran."""

import time

from gestes import fresh, overflow, prints, ready
from PIL import Image, ImageStat
from pilot import wait
from retouche import dial, export, level, light, opened, pictures, saved, tab
from styles import tick

XMP = """<?xpacket begin='' id='W5M0MpCehiHzreSzNTczkc9d'?>
<x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'>
<rdf:Description rdf:about='' xmlns:dc='http://purl.org/dc/elements/1.1/'>
<dc:title><rdf:Alt><rdf:li xml:lang='x-default'>Le port et la mer</rdf:li></rdf:Alt></dc:title>
<dc:creator><rdf:Seq><rdf:li>Autrice d'essai</rdf:li></rdf:Seq></dc:creator>
<dc:subject><rdf:Bag><rdf:li>port</rdf:li><rdf:li>été</rdf:li></rdf:Bag></dc:subject>
</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>"""


def vivid(folder):
    """Une photo légendée, aux couleurs plus vives que ce qu'un fichier sRGB peut garder une fois poussées."""
    folder.mkdir(parents=True, exist_ok=True)
    file = folder / "vive.jpg"
    if not file.exists():
        image = Image.new("RGB", (900, 600), (40, 90, 160))
        image.paste((250, 20, 30), (0, 0, 300, 600))
        image.paste((20, 240, 40), (300, 0, 600, 600))
        image.save(file, quality=95, xmp=XMP.encode())
    return folder


def variants(start, work, report):
    """Deux retouches d'une même photo ne se mélangent jamais ; on colle ce que l'on choisit."""
    source = pictures(work / "sources/retouche-3", 3, 1500, 1000)
    before, out = prints(source), fresh(work, "sorties-variantes")
    out.mkdir(parents=True)
    shots = work / "captures/variantes"
    shots.mkdir(parents=True, exist_ok=True)
    data = fresh(work, "variantes")

    def names(app):
        return app.js("return [...document.querySelectorAll('[data-id=\"variants\"] .zone-open')].map((e) => e.textContent)")

    def switch(app, name):
        app.click_text('[data-id="variants"] .zone-open', name)
        wait(name, lambda: app.text('[data-id="variants"] [data-current="true"] .zone-open') == name, 10)
        saved(app)

    def show(app, group):
        if not app.exists(f'[data-id="group-{group}"][data-open="true"]'):
            app.click(f'[data-id="toggle-{group}"]')
            time.sleep(0.4)

    with start(data) as app:
        opened(app, source, 3)
        dial(app, "dial-exposure_ev", "0,6")
        bright = light(app)
        show(app, "variants")
        app.click('[data-id="variant-new"]')
        app.type('[data-id="variant-name"]', "En sombre")
        app.press("enter")
        wait("deux variantes", lambda: len(names(app)) == 2, 10)
        report["variantes"] = names(app)
        saved(app)
        dial(app, "dial-exposure_ev", "-0,6")
        dark = light(app)
        report["lumiere"] = [round(bright, 1), round(dark, 1)]
        assert dark < bright * 0.8, report
        app.screenshot(shots / "variantes.png")
        report["debordements"] = overflow(app)
        first = next(n for n in names(app) if n != "En sombre")
        switch(app, first)
        assert level(app, "dial-exposure_ev") == 0.6, "la première retouche a changé"
        # Une étape qui a un nom se retrouve seule.
        show(app, "history")
        app.click('[data-id="history"] li:first-child .button.square')
        app.type('[data-id="step-name"]', "Version claire")
        app.press("enter")
        wait("nom gardé", lambda: "Version claire" in (app.text('[data-id="history"]') or ""), 10)
        tick(app, '[data-id="history-named"]')
        steps = lambda: app.js("return document.querySelectorAll('[data-id=\"history\"] li').length")  # noqa: E731
        wait("une seule étape nommée", lambda: steps() == 1, 10)
        # Coller sans la lumière : la couleur suit, la lumière reste.
        dial(app, "dial-saturation", "-20")
        app.click('[data-id="retouch-copy"]')
        app.press("pagedown")
        time.sleep(0.8)
        ready(app)
        app.click('[data-id="retouch-paste"]')
        tick(app, '[data-id="paste-light"]')
        app.screenshot(shots / "coller.png")
        report["debordements"] += overflow(app)
        app.click('[data-id="paste-run"]')
        wait("couleur collée", lambda: level(app, "dial-saturation") == -20, 10)
        saved(app)
        assert level(app, "dial-exposure_ev") == 0, "la lumière a été collée sans être demandée"
    with start(data) as app:  # tout est gardé après une fermeture
        wait("photos", lambda: app.exists(".tile"))
        app.click(".tile")
        app.click('[data-id="open-studio"]')
        ready(app)
        show(app, "variants")
        wait("variantes gardées", lambda: len(names(app)) == 2, 10)
        switch(app, "En sombre")
        assert level(app, "dial-exposure_ev") == -0.6, "variante perdue à la fermeture"
        file = export(app, out, "png", first=True)
    with Image.open(file) as image, Image.open(source / "vue-1.jpg") as plain:
        gap = ImageStat.Stat(image.convert("L")).mean[0] - ImageStat.Stat(plain.convert("L")).mean[0]
    report["export_plus_sombre_de"] = round(-gap, 1)
    assert gap < -5, "l'export n'est pas celui de la variante ouverte"
    assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


def proof(start, work, report):
    """La légende se lit, devient des étiquettes et suit l'export ; l'épreuve montre sans rien changer."""
    source = vivid(work / "sources/vive-1")
    before, out = prints(source), fresh(work, "sorties-epreuve")
    out.mkdir(parents=True)
    shots = work / "captures/variantes"
    shots.mkdir(parents=True, exist_ok=True)
    with start(fresh(work, "epreuve")) as app:
        app.press("o", "ctrl", "shift")
        app.choose(source, folder=True)
        wait("photo", lambda: app.exists(".tile"), 30)
        app.click(".tile")
        legend = wait("légende", lambda: app.text('[data-id="legend"]'), 20)
        report["legende"] = " ".join(legend.split())
        for words in ("Le port et la mer", "Autrice d'essai", "été"):
            assert words in legend, legend
        app.click('[data-id="legend-tags"]')
        app.screenshot(shots / "legende.png")
        app.click('[data-id="nav-library"]')
        opened_at = time.monotonic()
        app.click(".tile")
        app.click('[data-id="open-studio"]')
        ready(app)
        report["ouverture_s"] = round(time.monotonic() - opened_at, 1)
        tab(app, "zones")
        app.nobody()
        tab(app, "retouch")
        dial(app, "dial-saturation", "60")
        plain = light(app)
        tab(app, "export")
        tick(app, '[data-id="proof-on"]')
        tick(app, '[data-id="proof-alert"]')
        magenta = lambda: app.js(  # noqa: E731
            """const c = document.querySelector('.stage canvas'), d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
            let n = 0, all = 0;
            for (let i = 0; i < d.length; i += 44) if (d[i + 3] > 200) { all++; n += d[i] > 230 && d[i + 1] < 30 && d[i + 2] > 200; }
            return Math.round((1000 * n) / all) / 10"""
        )
        report["couleurs_perdues_pct"] = wait("couleurs perdues peintes", magenta, 20)
        app.screenshot(shots / "epreuve.png")
        report["debordements"] = overflow(app)
        tick(app, '[data-id="proof-on"]')
        time.sleep(1)
        ready(app)
        assert abs(light(app) - plain) < 1, "l'épreuve a laissé une trace"
        assert magenta() == 0, "le magenta reste après l'épreuve"
        file = export(app, out, "jpeg", first=True)
    with Image.open(file) as image:
        packet = image.info.get("xmp") or b""
        report["legende_exportee"] = b"Le port et la mer" in packet
        magentas = sum(1 for r, g, b in image.convert("RGB").resize((90, 60)).getdata() if r > 230 and g < 30 and b > 200)
    assert magentas == 0, "le magenta de l'épreuve est dans le fichier"
    assert not report["debordements"], report["debordements"]
    assert prints(source) == before, "original modifié"


VARIANTS = {"variantes": variants, "epreuve": proof}
