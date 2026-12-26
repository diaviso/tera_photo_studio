"""Gestes communs aux essais de l'application."""

import hashlib
import shutil
import time
from pathlib import Path

from pilot import wait


def prints(folder):
    """Empreinte et date de chaque original : rien ne doit bouger."""
    files = [p for p in Path(folder).rglob("*") if p.is_file()]
    return {str(p): (hashlib.sha256(p.read_bytes()).hexdigest(), p.stat().st_mtime_ns) for p in files}


def import_folder(app, folder, count, seconds):
    app.press("o", "ctrl", "shift")
    app.choose(folder, folder=True)
    app.click('[data-id="nav-library"]')
    wait("import", lambda: (app.text('[data-id="photo-count"]') or "").startswith(str(count)), seconds)
    # La recherche des personnes suit l'import : une seconde par photo au pire.
    idle(app, seconds + 2 * count)


def enlarge_all(app):
    """Le panneau d'une sélection multiple s'ouvre sur le tri : passer à l'agrandissement."""
    app.click('.side input[value="enlarge"]')
    app.click('[data-id="enlarge-start"]')


def idle(app, seconds):
    """Attend la fin de tous les travaux affichés dans le rail."""
    wait("fin des travaux", lambda: not app.exists(".rail .badge"), seconds, 0.3)


def fresh(work, name):
    data = work / "donnees" / name
    if data.exists():
        shutil.rmtree(data)
    return data


def ready(app):
    wait("aperçu", lambda: app.exists('[data-id="stage"][data-state="ready"]'))
    time.sleep(0.5)


def overflow(app):
    """Textes coupés ou éléments sortis de la fenêtre."""
    return app.js(
        """const bad = [];
        if (document.documentElement.scrollWidth > innerWidth) bad.push('page trop large');
        for (const e of document.querySelectorAll('button, label, h1, h2, dt, dd, legend, .side, .toolbar')) {
          const r = e.getBoundingClientRect(), s = getComputedStyle(e);
          if (!r.width || s.clipPath !== 'none' || e.closest('.rail, .twins, .flow-trial ul')) continue;
          const name = (e.textContent.trim() || e.getAttribute('aria-label') || e.className).slice(0, 40);
          if (r.right > innerWidth + 1 || r.left < -1) bad.push('hors écran : ' + name);
          if (e.scrollWidth > e.clientWidth + 1 && s.textOverflow !== 'ellipsis') bad.push('coupé : ' + name);
          const box = e.parentElement.closest('.segments > div, .flags, .choices, .card, .panel, .side');
          if (box && r.right > box.getBoundingClientRect().right + 1) bad.push('sort de son cadre : ' + name);
        }
        for (const e of document.querySelectorAll('body *'))
          if (e.clientWidth && e.scrollWidth > e.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(e).overflowX)
              && !e.closest('.filmstrip, .twins, .flow-trial ul'))
            bad.push('glisse de côté : ' + e.className);
        return bad"""
    )
