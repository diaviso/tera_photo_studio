"""Essais de la retouche : régler, revenir, recadrer, peindre, développer un RAW, exporter, et mesurer l'aperçu."""

import time

from gestes import fresh, idle, prints, ready
from PIL import Image, ImageChops, ImageDraw, ImageStat
from pilot import wait
from scenery import SRGB, scene

#: Temps entre un geste sur un curseur et la photo redessinée, une fois tous les autres gestes finis.
LATENCY = """const [css, count] = arguments, slider = document.querySelector(css), pen = CanvasRenderingContext2D.prototype;
const off = OffscreenCanvasRenderingContext2D.prototype, put = off.putImageData, draw = pen.drawImage;
const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
let asked = false, arrived = false, seen = null;
// Seule compte une image demandée après le geste : la fin du geste précédent peut arriver entre-temps.
const send = window.fetch;
window.fetch = function (to, ...more) { if (String(to).includes('preview_request')) asked = true; return send.call(this, to, ...more); };
off.putImageData = function (...a) { arrived ||= asked; return put.apply(this, a); };
pen.drawImage = function (...a) { draw.apply(this, a); if (arrived && this.canvas.closest('.stage')) seen?.(performance.now()); };
const move = (v) => { set.call(slider, v); slider.dispatchEvent(new Event('input', { bubbles: true })); };
const rest = (ms) => new Promise((r) => setTimeout(r, ms)), low = Number(slider.min), high = Number(slider.max), times = [];
return (async () => {
  try {
    for (let i = 0; i < count; i++) {
      asked = arrived = false;
      const from = performance.now(), shown = new Promise((r) => { seen = r; });
      move(low + ((high - low) * ((i * 7) % 20)) / 20);
      times.push((await Promise.race([shown, rest(5000).then(() => from + 5000)])) - from);
      seen = null;
      await rest(200); // le temps que l'image d'ensemble finisse derrière
    }
    const drag = [];
    seen = (at) => { drag.push(at); asked = arrived = false; };
    const begun = performance.now();
    for (let i = 0; performance.now() - begun < 3000; i++) {
      move(low + (high - low) * (0.5 + Math.sin(i / 25) / 2));
      await new Promise(requestAnimationFrame);
    }
    seen = null;
    return { times, drag: drag.map((at) => at - begun) };
  } finally { off.putImageData = put; pen.drawImage = draw; window.fetch = send; }
})()"""


def pictures(folder, count, width, height):
    if not folder.exists() or len(list(folder.iterdir())) != count:
        folder.mkdir(parents=True, exist_ok=True)
        for i in range(count):
            scene(i + 40, width, height).save(folder / f"vue-{i + 1}.jpg", quality=93, icc_profile=SRGB)
    return folder


def opened(app, source, count):
    """Importe et ouvre la première photo dans le Studio."""
    app.press("o", "ctrl", "shift")
    app.choose(source, folder=True)
    wait("photos", lambda: app.js("return document.querySelectorAll('.tile').length") == count, 60)
    idle(app, 200)
    app.click(".tile")
    app.click('[data-id="open-studio"]')
    ready(app)
    # Le message de fin d'import cacherait le bas de la photo.
    if app.exists(".toast button"):
        app.js("for (const b of document.querySelectorAll('.toast button:last-child')) b.click()")


def dial(app, name, text):
    """Tape une valeur, comme au clavier, et attend qu'elle soit enregistrée."""
    app.type(f'.dial:has([data-id="{name}"]) .dial-value', text)
    app.press("enter")
    saved(app)


def saved(app):
    time.sleep(0.9)
    wait("enregistré", lambda: app.exists('[data-id="saved"][data-busy="false"]'), 10)
    ready(app)


def level(app, name):
    return float(app.js("return document.querySelector(arguments[0]).value", f'[data-id="{name}"]'))


def light(app, box=(0, 0, 1, 1)):
    """Luminosité moyenne d'une partie de la photo telle qu'elle est affichée."""
    return app.js(
        """const c = document.querySelector('.stage canvas'), [l, t, r, b] = arguments[0];
        const x = Math.round(l * c.width), y = Math.round(t * c.height);
        const d = c.getContext('2d').getImageData(x, y, Math.round((r - l) * c.width), Math.round((b - t) * c.height)).data;
        let s = 0, n = 0;
        for (let i = 0; i < d.length; i += 4 * 11) if (d[i + 3] && d[i] + d[i + 1] + d[i + 2]) { s += d[i + 1]; n++; }
        return s / Math.max(n, 1)""",
        box,
    )


def shown(app):
    """Bords de la photo dans la surface d'affichage, en fractions."""
    return app.js(
        """const c = document.querySelector('.stage canvas'), w = c.width, h = c.height;
        const d = c.getContext('2d').getImageData(0, 0, w, h).data;
        let l = w, t = h, r = 0, b = 0;
        for (let y = 0; y < h; y += 2) for (let x = 0; x < w; x += 2) if (d[(y * w + x) * 4 + 3] > 200) {
          l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); b = Math.max(b, y);
        }
        return [l / w, t / h, r / w, b / h]"""
    )


def tab(app, name):
    app.click(f'[data-id="tab-{name}"]')
    time.sleep(0.5)


def pick(app, value):
    """Choisit un bouton radio du panneau : le clic part sur l'étiquette, comme avec la souris."""
    app.js("document.querySelector(arguments[0]).click()", f'.side input[value="{value}"]')
    time.sleep(0.4)


def export(app, out, form, first=False):
    """Exporte la photo ouverte et rend le fichier écrit."""
    tab(app, "export")
    pick(app, form)
    if first:
        app.click('[data-id="export-folder"]')
        app.choose(out, folder=True)
        time.sleep(0.3)
    known = set(out.iterdir())
    app.click('[data-id="export-start"]')
    wait("export commencé", lambda: set(out.iterdir()) - known, 90)
    wait("reçu", lambda: app.exists('[data-id="export-done"]') and not list(out.glob(".*")), 60)
    (made,) = (f for f in set(out.iterdir()) - known if f.suffix != ".json")  # sans le rapport de provenance
    return made


def editing(start, work, report):
    """Régler, annuler, refaire, copier sur une autre photo, rouvrir, exporter en quatre formats."""
    source = pictures(work / "sources/retouche-3", 3, 1500, 1000)
    before, data = prints(source), fresh(work, "retouche")
    out = fresh(work, "sorties-retouche")
    out.mkdir(parents=True)
    with start(data) as app:
        opened(app, source, 3)
        plain = light(app)
        dial(app, "dial-exposure_ev", "0,8")
        brighter = light(app)
        report["lumiere"] = [round(plain, 1), round(brighter, 1)]
        assert brighter > plain * 1.15, report
        # Bouton de la souris relâché hors de la fenêtre : l'enregistrement se fait quand même.
        app.js("dispatchEvent(new PointerEvent('pointerdown'))")
        app.js("const s = document.querySelector('[data-id=\"dial-tint\"]'); s.focus()")
        app.press("right")
        app.press("left")
        saved(app)
        dial(app, "dial-saturation", "-20")
        app.press("z", "ctrl")
        saved(app)
        assert level(app, "dial-saturation") == 0, "Ctrl+Z"
        assert level(app, "dial-exposure_ev") == 0.8, "Ctrl+Z ne revient que d'une étape"
        app.press("y", "ctrl")
        saved(app)
        assert level(app, "dial-saturation") == -20, "Ctrl+Y"
        # La protection des visages borne ce que l'on tape.
        dial(app, "dial-contrast", "90")
        report["contraste_borne"] = level(app, "dial-contrast")
        assert report["contraste_borne"] < 90, "la protection ne borne plus le contraste"
        app.click('[data-id="retouch-copy"]')
        app.press("pagedown")
        time.sleep(0.8)
        ready(app)
        assert level(app, "dial-exposure_ev") == 0, "la deuxième photo doit être intacte"
        app.click('[data-id="retouch-paste"]')
        app.click('[data-id="paste-run"]')
        wait("collé", lambda: level(app, "dial-exposure_ev") == 0.8, 10)
        saved(app)
        assert level(app, "dial-exposure_ev") == 0.8, "réglages collés"
        # Copiés d'une photo sans personne, les réglages trop forts sont réduits, et l'écran dit lesquels.
        app.nobody()
        time.sleep(0.6)
        dial(app, "dial-contrast", "90")
        assert level(app, "dial-contrast") == 90, "« personne » n'ouvre plus le contraste"
        app.click('[data-id="retouch-copy"]')
        app.press("pagedown")
        time.sleep(0.8)
        ready(app)
        app.click('[data-id="retouch-paste"]')
        app.click('[data-id="paste-run"]')
        said = lambda: app.js("return document.querySelector('.toasts')?.textContent") or ""  # noqa: E731
        wait(
            "réduction annoncée",
            lambda: "aux limites de la protection\u00a0: Contraste" in said() or "aux limites de la protection : Contraste" in said(),
            10,
        )
        saved(app)
        assert level(app, "dial-contrast") == report["contraste_borne"], "réglage collé sans être borné"
        app.click('[data-id="nav-library"]')
        wait("photos retouchées", lambda: app.js("return document.querySelectorAll('.tile [data-edited]').length") == 3, 10)
    with start(data) as app:  # tout est gardé après une fermeture
        wait("photos", lambda: app.exists(".tile"))
        app.click(".tile")
        app.click('[data-id="open-studio"]')
        ready(app)
        assert level(app, "dial-exposure_ev") == 0.8, "retouche perdue à la fermeture"
        files = [export(app, out, form, first=form == "png") for form in ("png", "jpeg", "tiff", "webp")]
    seen = []
    for file in files:
        with Image.open(file) as image:
            assert image.size == (1500, 1000), (file.name, image.size)
            assert image.info.get("icc_profile"), f"{file.name} : profil absent"
            seen.append(image.convert("RGB"))
        report[file.suffix] = file.stat().st_size
    for other, file in zip(seen[1:], files[1:], strict=True):  # la même photo dans chaque format
        gap = max(ImageStat.Stat(ImageChops.difference(seen[0], other)).mean)
        assert gap < 2, f"{file.name} s'écarte de {gap}"
    assert prints(source) == before, "original modifié"


def framing(start, work, report):
    """Carré, redressement, quart de tour, cadre tiré à la souris : la taille annoncée est celle du fichier."""
    source = pictures(work / "sources/cadre-1", 1, 1500, 1000)
    before, out = prints(source), fresh(work, "sorties-cadre")
    out.mkdir(parents=True)

    def size(app):
        return tuple(
            int(n.replace("\u202f", "").replace("\xa0", "")) for n in app.text('[data-id="crop-size"]').replace(" pixels", "").split(" × ")
        )

    with start(fresh(work, "cadre")) as app:
        opened(app, source, 1)
        tab(app, "crop")
        assert size(app) == (1500, 1000), size(app)
        app.click('[data-id="turn-right"]')
        saved(app)
        assert size(app) == (1000, 1500), size(app)
        app.click('[data-id="turn-left"]')
        saved(app)
        app.click('[data-id="mirror"]')
        saved(app)
        box = app.js("const r = document.querySelector('[data-id=crop-box]').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]")
        x, y, w, h = box
        # Le coin en bas à droite, tiré vers l'intérieur.
        app.point(
            ("pointerMove", (x + w, y + h)),
            ("pointerDown",),
            ("pointerMove", (x + w * 0.9, y + h * 0.8)),
            ("pointerMove", (x + w * 0.8, y + h * 0.7)),
            ("pointerUp",),
        )
        saved(app)
        dragged = report["cadre_tire"] = size(app)
        assert abs(dragged[0] - 1200) < 25 and abs(dragged[1] - 700) < 25, dragged
        app.js("document.querySelector('[data-id=\"shape-1:1\"]').click()")
        saved(app)
        assert size(app)[0] == size(app)[1], size(app)
        dial(app, "dial-tilt", "3")
        final = report["cadre_final"] = size(app)
        app.screenshot(work / "captures/cadre.png")
        file = export(app, out, "png", first=True)
        with Image.open(file) as image:
            assert image.size == final, (image.size, final)
        tab(app, "crop")
        app.click('[data-id="crop-reset"]')
        saved(app)
        assert size(app) == (1500, 1000), size(app)
    assert prints(source) == before, "original modifié"


def areas(start, work, report):
    """Zones : interdites tant qu'une personne peut être là, puis dégradé, pinceau, et retour de la protection."""
    source = pictures(work / "sources/zones-1", 1, 1500, 1000)
    with start(fresh(work, "zones")) as app:
        opened(app, source, 1)
        tab(app, "zones")
        assert not app.exists('[data-id="zone-linear"]'), "zones offertes sur une photo protégée"
        high, low = (0.3, 0.12, 0.7, 0.3), (0.3, 0.75, 0.7, 0.9)
        plain = [light(app, high), light(app, low)]
        app.nobody()
        app.click('[data-id="zone-linear"]')
        dial(app, "local-exposure_ev", "-1,5")
        dark = [light(app, high), light(app, low)]
        report["degrade"] = [round(n, 1) for n in (*plain, *dark)]
        assert dark[0] < plain[0] * 0.8, "le haut doit s'assombrir"
        assert abs(dark[1] - plain[1]) < 3, "le bas ne doit pas bouger"
        app.click('[data-id="zone-brush"]')
        x, y, w, h = app.js("const r = document.querySelector('.stage').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]")
        app.point(
            ("pointerMove", (x + w * 0.35, y + h * 0.82)),
            ("pointerDown",),
            ("pointerMove", (x + w * 0.5, y + h * 0.82)),
            ("pointerMove", (x + w * 0.65, y + h * 0.82)),
            ("pointerUp",),
        )
        saved(app)
        painted = light(app, (0.4, 0.8, 0.6, 0.84))
        dial(app, "local-exposure_ev", "2")
        report["pinceau"] = [round(painted, 1), round(light(app, (0.4, 0.8, 0.6, 0.84)), 1)]
        assert report["pinceau"][1] > painted * 1.2, "le pinceau n'éclaircit pas"
        app.screenshot(work / "captures/zones.png")
        # Photo tournée : le trait part avec elle, et un nouveau trait agit là où il est peint.
        left, top, right, bottom = shown(app)
        trace = [((x - left) / (right - left), (y - top) / (bottom - top)) for x, y in ((0.4, 0.8), (0.6, 0.84))]
        tab(app, "crop")
        app.click('[data-id="turn-right"]')
        saved(app)
        tab(app, "zones")
        time.sleep(1)
        left, top, right, bottom = shown(app)
        assert (right - left) * w < (bottom - top) * h, "la photo n'est pas tournée"

        def stage(px, py):
            return left + px * (right - left), top + py * (bottom - top)

        (x0, y0), (x1, y1) = stage(1 - trace[1][1], trace[0][0]), stage(1 - trace[0][1], trace[1][0])
        followed = light(app, (x0, y0, x1, y1))
        (a, b), (c, d) = stage(0.68, 0.45), stage(0.76, 0.55)
        spot = (a, b, c, d)
        before = light(app, spot)
        app.click('[data-id="zone-brush"]')
        points = [stage(0.72, v) for v in (0.4, 0.5, 0.6)]
        app.point(
            ("pointerMove", (x + points[0][0] * w, y + points[0][1] * h)),
            ("pointerDown",),
            *(("pointerMove", (x + px * w, y + py * h)) for px, py in points[1:]),
            ("pointerUp",),
        )
        saved(app)
        dial(app, "local-exposure_ev", "2")
        report["tournee"] = [round(n, 1) for n in (followed, before, light(app, spot))]
        app.screenshot(work / "captures/zones-tournee.png")
        assert abs(followed - report["pinceau"][1]) < 12, "la zone n'a pas suivi la photo"
        assert report["tournee"][2] > before * 1.15, "le trait agit ailleurs que là où il est peint"
        tab(app, "crop")
        app.click('[data-id="turn-left"]')
        saved(app)
        tab(app, "retouch")
        app.click('[data-id="protect"]')
        saved(app)
        tab(app, "zones")
        assert not app.exists('[data-id="zone-linear"]'), "la protection doit retirer les zones"
        back = light(app, high)
        report["protegee"] = round(back, 1)
        assert abs(back - plain[0]) < 3, "la photo protégée doit revenir sans zones"


def repairing(start, work, report):
    """Réparer : fermé tant qu'une personne peut être là ; une tache peinte disparaît, puis revient."""
    source = work / "sources/reparer-1"
    if not (source / "tache.png").exists():
        source.mkdir(parents=True, exist_ok=True)
        image = Image.new("RGB", (1500, 1000))
        pen = ImageDraw.Draw(image)
        for y in range(0, 1000, 4):
            pen.rectangle((0, y, 1500, y + 3), fill=(96 + y // 20 + (y // 4 % 2) * 10, 128, 150 - y // 25))
        pen.ellipse((735, 485, 765, 515), fill=(250, 250, 250))
        image.save(source / "tache.png")
    before = prints(source)
    with start(fresh(work, "reparer")) as app:
        opened(app, source, 1)
        tab(app, "repair")
        assert not app.exists('[data-id="repair-canvas"]'), "réparation offerte sur une photo protégée"
        app.nobody()
        wait("outil", lambda: app.exists('[data-id="repair-canvas"]'), 10)
        left, top, right, bottom = shown(app)
        cx, cy = (left + right) / 2, (top + bottom) / 2
        spot = (cx - 0.004, cy - 0.006, cx + 0.004, cy + 0.006)
        near = (cx + 0.04, cy - 0.006, cx + 0.05, cy + 0.006)
        dirty = light(app, spot)
        dial(app, "repair-size", "4")
        x, y, w, h = app.js("const r = document.querySelector('.stage').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]")
        app.point(("pointerMove", (x + cx * w, y + cy * h)), ("pointerDown",), ("pointerUp",))
        saved(app)
        clean, around = light(app, spot), light(app, near)
        report["tache"] = [round(n, 1) for n in (dirty, clean, around)]
        app.screenshot(work / "captures/reparer.png")
        assert dirty > around + 40, "la tache n'est pas à l'écran"
        assert abs(clean - around) < 8, "la tache se voit encore"
        app.click('[data-id="repair-1"]')
        wait("outil", lambda: app.exists('[data-id="repair-opacity"]'), 5)
        app.screenshot(work / "captures/reparer-choisie.png")
        app.click('[data-id="repair-clear"]')
        saved(app)
        assert abs(light(app, spot) - dirty) < 4, "la réparation retirée laisse une trace"
    assert prints(source) == before, "original modifié"


def picker(start, work, report):
    """Pipette : un mur gris sous une lampe chaude redevient gris, à la souris, puis au clavier."""
    source = work / "sources/pipette-1"
    if not (source / "mur.png").exists():
        source.mkdir(parents=True, exist_ok=True)
        image = scene(61, 1500, 1000)
        draw = ImageDraw.Draw(image)
        draw.rectangle([600, 400, 900, 600], fill=(196, 182, 160))
        draw.rectangle([100, 400, 400, 600], fill=(255, 255, 255))
        image.save(source / "mur.png", icc_profile=SRGB)
    before = prints(source)

    def cast(app):
        """Écart entre les trois couleurs au milieu du mur, tel qu'il est affiché."""
        r, g, b = app.js(
            """const c = document.querySelector('.stage canvas');
            return [...c.getContext('2d').getImageData(c.width >> 1, c.height >> 1, 1, 1).data].slice(0, 3)"""
        )
        return max(r, g, b) - min(r, g, b)

    def said(app):
        return app.js("return document.querySelector('.toasts')?.textContent") or ""

    def held(app):
        return app.exists('[data-id="white-picker"]')

    with start(fresh(work, "pipette")) as app:
        opened(app, source, 1)
        x, y, w, h = app.js("const r = document.querySelector('.stage').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]")
        middle, wide = (x + w / 2, y + h / 2), min(w, h * 1.5, 1500)
        report["mur"] = cast(app)
        assert report["mur"] > 25, report
        app.press("b")
        wait("pipette en main", lambda: held(app), 5)
        app.point(("pointerMove", (middle[0] + 20, middle[1])), ("pointerMove", middle))
        wait("loupe", lambda: app.exists('[data-id="white-lens"][data-shown="true"]'), 5)
        time.sleep(0.4)
        app.screenshot(work / "captures/pipette.png")
        # La consigne tient sur une ligne ou deux : elle ne cache pas la photo.
        high = app.js("return document.querySelector('.picker-help').getBoundingClientRect().height")
        assert 20 < high < 70, f"consigne de {high} pixels de haut"
        # Sur du blanc brûlé, l'écran explique et garde la pipette.
        app.point(("pointerMove", (middle[0] - wide / 3, middle[1])), ("pointerDown",), ("pointerUp",))
        wait("blanc refusé", lambda: "trop clair" in app.text(".picker-help"), 10)
        assert held(app), "la pipette ne doit pas se ranger après un refus"
        app.press("escape")
        wait("pipette rangée", lambda: not held(app), 5)
        assert level(app, "dial-temperature_shift") == 0, "Échap ne doit rien changer"
        # La protection borne la correction : l'écran le dit, ou le mur est déjà gris.
        app.click('[data-id="pick-white"]')
        app.point(("pointerMove", middle), ("pointerDown",), ("pointerUp",))
        wait("pipette rangée", lambda: not held(app), 10)
        saved(app)
        report["protege"] = [level(app, "dial-temperature_shift"), level(app, "dial-tint"), cast(app)]
        assert report["protege"][0] < 0, "la température doit se refroidir"
        assert report["protege"][2] < report["mur"], report
        assert report["protege"][2] <= 2 or "limites de la protection" in said(app), "réduction passée sous silence"
        app.press("z", "ctrl")
        saved(app)
        assert level(app, "dial-temperature_shift") == 0, "Ctrl+Z doit défaire la pipette d'un coup"
        app.nobody()
        time.sleep(0.6)
        # Au clavier : la loupe part du milieu de la photo.
        app.press("b")
        wait("pipette en main", lambda: held(app), 5)
        app.press("right")
        app.press("left")
        app.press("enter")
        wait("pipette rangée", lambda: not held(app), 10)
        saved(app)
        report["libre"] = [level(app, "dial-temperature_shift"), level(app, "dial-tint"), cast(app)]
        assert report["libre"][2] <= 2, "le mur doit être gris"
        app.screenshot(work / "captures/pipette-gris.png")
    assert prints(source) == before, "original modifié"


def raw(start, work, report):
    """De vrais fichiers RAW du domaine public, s'ils sont là : ouvrir, régler, exporter."""
    kept = work.parent / "raw"
    names = ("Leica_M8.dng", "Nikon_D2Xs.nef", "Canon_EOS_Kiss_F.cr2")
    assert all((kept / n).is_file() for n in names), f"lancer d'abord tools/libraw/fichiers.py vers {kept}"
    source, out = work / "sources/brut-3", fresh(work, "sorties-brut")
    source.mkdir(parents=True, exist_ok=True)
    out.mkdir(parents=True)
    for n in names:
        if not (source / n).exists():
            (source / n).write_bytes((kept / n).read_bytes())
    before = prints(source)
    with start(fresh(work, "brut")) as app:
        opened(app, source, 3)
        report["titre"] = app.text(".side-head h1")
        dial(app, "dial-exposure_ev", "0,5")
        app.screenshot(work / "captures/brut.png")
        file = export(app, out, "tiff", first=True)
        with Image.open(file) as image:
            depth = image.tag_v2[258]
            report["export"] = [file.name, image.size, depth]
            assert min(image.size) > 2000, image.size
            assert depth == (16, 16, 16), f"TIFF attendu en 16 bits par couleur, vu {depth}"
    assert prints(source) == before, "original modifié"


def latency(start, work, report):
    """Photo de 24 mégapixels : temps entre un curseur et la photo redessinée."""
    source = pictures(work / "sources/apercu-24", 1, 6000, 4000)
    with start(fresh(work, "apercu")) as app:
        app.resize(1440, 900)
        opened(app, source, 1)
        time.sleep(1)
        for name in ("exposure_ev", "shadows", "saturation"):
            seen = app.js(LATENCY, f'[data-id="dial-{name}"]', 25)
            times, drag = sorted(seen["times"]), seen["drag"]
            gaps = [b - a for a, b in zip(drag, drag[1:], strict=False)]
            report[name] = {
                "median_ms": round(times[len(times) // 2]),
                "p95_ms": round(times[int(len(times) * 0.95)]),
                "pire_ms": round(times[-1]),
                "images_par_seconde": round(len(drag) / 3, 1),
                "plus_long_trou_ms": round(max(gaps, default=3000)),
            }
        slow = {n: r["p95_ms"] for n, r in report.items() if r["p95_ms"] >= 150}
        assert not slow, f"aperçu trop lent : {slow}"


RETOUCH = {"retouche": editing, "cadre": framing, "zones": areas, "reparer": repairing, "pipette": picker, "brut": raw, "apercu": latency}
