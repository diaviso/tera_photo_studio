"""Essais d'accessibilité : noms lus à voix haute, clavier, retour du clavier, grand texte, 200 %, animations."""

import time

from gestes import fresh, import_folder, overflow, ready
from pilot import wait
from retouche import pictures

SECTIONS = ("display", "library", "storage", "export", "backup", "privacy", "keyboard", "updates", "about")
TABS = ("retouch", "crop", "zones", "repair", "people", "enlarge", "export", "info")
F10 = "\ue03a"

# Ce que Tab doit pouvoir atteindre : visible, actif, une seule case par groupe de choix.
ACTIVE = """const seen = new Set();
return [...document.querySelectorAll('a[href], button, input, select, textarea, summary, [tabindex]')].filter((e) => {
  const s = getComputedStyle(e);
  if (e.disabled || e.tabIndex < 0 || e.closest('[inert]') || s.visibility === 'hidden' || !e.getClientRects().length) return false;
  if (e.type !== 'radio') return true;
  if (e.name && seen.has(e.name)) return false;
  const group = [...document.getElementsByName(e.name)];
  if (!e.checked && group.some((r) => r.checked)) return false;
  seen.add(e.name);
  return true;
})"""
TELL = "const e = arguments[0]; return `${e.tagName.toLowerCase()} ${e.dataset.id ?? e.className} ${e.textContent.trim().slice(0, 30)}`"
FOCUS = "const e = document.activeElement; return e === document.body ? null : e.dataset.id ?? e.className"


def goto(app, screen, part=None):
    app.click(f'[data-id="nav-{screen}"]')
    if part:
        app.click(f'[data-id="{"section" if screen == "settings" else "tab"}-{part}"]')
    if screen == "studio":
        ready(app)
    time.sleep(0.3)


def places():
    whole = [(s, None) for s in ("library", "jobs", "flows", "help")]
    return whole + [("settings", s) for s in SECTIONS] + [("studio", t) for t in TABS]


def nameless(app):
    """Éléments actifs que l'arbre d'accessibilité du navigateur laisse sans nom."""
    bad = []
    for element in app.js(ACTIVE):
        path = f"{app.session}/element/{next(iter(element.values()))}"
        if not app.ask("GET", path + "/computedlabel").strip():
            bad.append(f"{app.ask('GET', path + '/computedrole')} : {app.js(TELL, element)}")
    return bad


def unreached(app):
    """Parcourt l'écran avec Tab : rend ce qui n'est jamais atteint, ou l'endroit d'où l'on ne sort plus."""
    wanted = app.js(ACTIVE.replace("return [...", "window.wanted = [...") + "; window.met = new Set(); return window.wanted.length")
    app.js("document.activeElement?.blur()")
    still = 0
    for _ in range(wanted * 2 + 10):
        app.press("tab")
        # Un groupe de choix est atteint par n'importe laquelle de ses cases.
        same, left = app.js(
            """const e = document.activeElement, same = e === window.last && e !== document.body;
            window.last = e; window.met.add(e); if (e.name) window.met.add(e.name);
            return [same, window.wanted.filter((w) => w.isConnected && !window.met.has(w) && !(w.name && window.met.has(w.name))).length]"""
        )
        still = still + 1 if same else 0
        if still > 2:
            return ["piège : " + app.js(TELL, app.js("return document.activeElement"))]
        if not left:
            return []
    script = "return window.wanted.filter((w) => w.isConnected && !window.met.has(w) && !(w.name && window.met.has(w.name)))"
    return ["jamais atteint : " + app.js(TELL, e) for e in app.js(script)]


def prepared(app, source):
    app.resize(1280, 800)
    import_folder(app, source, 3, 60)
    app.click(".tile")
    app.click('[data-id="open-studio"]')
    ready(app)


def names_and_keys(start, work, report):
    """Tout élément actif a un nom, et Tab le trouve sans rester prisonnier ; un réglage coupe les lettres."""
    source = pictures(work / "sources/acces", 3, 1200, 800)
    problems = []
    with start(fresh(work, "acces")) as app:
        prepared(app, source)
        for screen, part in places():
            goto(app, screen, part)
            where = part or screen
            problems += [f"{where} : sans nom, {p}" for p in nameless(app)]
            problems += [f"{where} : {p}" for p in unreached(app)]
        report["problemes"] = problems

        # Une boîte rend le clavier au bouton qui l'a ouverte, et ne le laisse pas partir derrière.
        goto(app, "settings", "privacy")
        app.click('[data-id="diagnostic-clear"]')
        wait("question", lambda: app.exists("dialog[open]"))
        for _ in range(6):
            app.press("tab")
            inside = app.js("const e = document.activeElement; return e === document.body || !!e.closest('dialog')")
            assert inside, "le clavier sort de la boîte"
        app.press("escape")
        wait("boîte fermée", lambda: not app.exists("dialog[open]"))
        assert app.js(FOCUS) == "diagnostic-clear", app.js(FOCUS)

        # Un menu ouvert au clavier se ferme avec Échap ou Tab, et rend le clavier à la grille.
        goto(app, "library")
        for leave in ("escape", "tab"):
            app.click(".tile")
            app.press(F10, "shift")
            wait("menu", lambda: app.exists('[role="menu"]'))
            app.press("end")
            app.press("home")
            first = app.js("return document.activeElement === document.querySelector('[role=menu] button:enabled')")
            assert first, "Origine : premier choix"
            app.press(leave)
            wait("menu fermé", lambda: not app.exists('[role="menu"]'))
            assert app.js("return document.activeElement.getAttribute('role')") == "listbox", app.js(FOCUS)

        # Un changement d'écran fait depuis l'écran lui-même garde un point de départ au clavier.
        app.press("enter")
        ready(app)
        assert app.js(FOCUS), "le clavier n'est plus nulle part"

        # Les raccourcis d'une seule touche se coupent.
        goto(app, "settings", "keyboard")
        app.click('[data-id="letters"]')
        goto(app, "library")
        app.click(".tile")
        app.press("5")
        time.sleep(0.8)
        stars = "return document.querySelector('.tile[aria-selected=true]').getAttribute('aria-label')"
        quiet = app.js(stars)
        goto(app, "settings", "keyboard")
        app.click('[data-id="letters"]')
        goto(app, "library")
        app.click(".tile")
        app.press("5")
        wait("étoiles", lambda: app.js(stars) != quiet, 5)
        report["photo_lue"] = app.js(stars)
    assert not problems, problems


def large(start, work, report):
    """Rien ne sort de la page à 200 %, ni avec le plus grand texte ; aucune animation si l'on n'en veut pas."""
    source = pictures(work / "sources/acces", 3, 1200, 800)
    data = fresh(work, "acces-grand")
    shots = work / "captures/acces"
    shots.mkdir(parents=True, exist_ok=True)
    problems = []

    def tour(app, name):
        for screen, part in places():
            goto(app, screen, part)
            app.screenshot(shots / f"{name}-{part or screen}.png")
            problems.extend(f"{name}, {part or screen} : {p}" for p in overflow(app))

    with start(data) as app:
        prepared(app, source)
        goto(app, "settings", "display")
        before = app.js("return devicePixelRatio")
        app.click('[data-group="text-size"] input[value="largest"]')
        # La fenêtre limite l'agrandissement : la page ne descend jamais sous 860 sur 500.
        wait("texte agrandi", lambda: app.js("return devicePixelRatio") > before, 5)
        width, height = app.js("return [innerWidth, innerHeight]")
        report["grand_texte"] = [width, height, app.js("return devicePixelRatio") / before]
        assert width >= 855 and height >= 495, report
        tour(app, "grand")
        goto(app, "settings", "display")
        app.click('[data-group="motion"] input[value="less"]')
        for screen, _ in places()[:4]:
            app.click(f'[data-id="nav-{screen}"]')
            moving = app.js(
                """return document.getAnimations().filter((a) => a.playState === 'running'
                  && (a.effect?.getComputedTiming().duration ?? 0) > 50).map((a) => a.animationName ?? a.transitionProperty)"""
            )
            if moving:
                problems.append(f"mouvement sur {screen} : {moving}")
        goto(app, "settings", "display")
        app.click('[data-group="text-size"] input[value="usual"]')
        wait("texte habituel", lambda: abs(app.js("return devicePixelRatio") - before) < 0.01, 5)
    with start(data, scale=2) as app:
        wait("photos", lambda: app.exists(".tile"))
        report["200_pour_cent"] = app.resize(860, 500)
        app.click(".tile")
        app.click('[data-id="open-studio"]')
        ready(app)
        tour(app, "200")
    report["problemes"] = problems
    assert not problems, problems


ACCESS = {"acces": names_and_keys, "acces-grand": large}
