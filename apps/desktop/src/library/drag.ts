/** Glisser des photos vers un album, un projet ou une étiquette. */

import type { PointerEvent } from "react";
import { inAlbum, inProject, mark, overview, projects, remove, tag } from "../library.ts";
import { value } from "../store.ts";

/** Un tremblement de la main n'est pas un geste. */
const START = 6;

interface Drag {
  ids: string[];
  x: number;
  y: number;
  /** Cible sous le pointeur. */
  over: string | null;
}

export const drag = value<Drag | null>(null);

function drop({ ids, over }: Drag): void {
  const [kind, id] = over?.split(":") ?? [];
  if (kind === "album") {
    const album = overview.get()?.collections.find((c) => c.collectionId === id);
    if (album) inAlbum(ids, album, true);
  } else if (kind === "project") {
    const project = projects.get().find((p) => p.projectId === id);
    if (project) inProject(ids, project, true);
  } else if (kind === "tag") {
    const found = overview.get()?.tags.find((t) => t.tagId === id);
    if (found) tag(ids, found.name);
  } else if (kind === "picked" || kind === "rejected") mark(ids, kind);
  else if (kind === "removed") void remove(ids);
}

/** Suit le pointeur depuis une vignette. Les photos ne sont lues qu'au départ du geste. */
export function grab(e: PointerEvent, photos: () => string[]): void {
  if (e.button !== 0 || e.pointerType === "touch") return;
  const from = { x: e.clientX, y: e.clientY };
  const move = (m: globalThis.PointerEvent) => {
    const now = drag.get();
    if (!now && Math.hypot(m.clientX - from.x, m.clientY - from.y) < START) return;
    const under = document.elementFromPoint(m.clientX, m.clientY)?.closest("[data-drop]");
    drag.set({
      ids: now?.ids ?? photos(),
      x: m.clientX,
      y: m.clientY,
      over: under?.getAttribute("data-drop") ?? null,
    });
  };
  const stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("keydown", cancel, true);
    window.removeEventListener("blur", stop);
    drag.set(null);
  };
  const end = () => {
    const last = drag.get();
    stop();
    if (!last) return;
    // Le clic qui suit le geste ne doit pas changer la sélection.
    const swallow = (c: Event) => c.stopPropagation();
    window.addEventListener("click", swallow, true);
    setTimeout(() => window.removeEventListener("click", swallow, true), 0);
    drop(last);
  };
  const cancel = (k: KeyboardEvent) => {
    if (k.key !== "Escape" || !drag.get()) return;
    k.stopPropagation();
    stop();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("keydown", cancel, true);
  window.addEventListener("blur", stop);
}
