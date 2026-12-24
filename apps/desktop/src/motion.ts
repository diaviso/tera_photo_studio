/** Mouvements : courts, interruptibles, absents si l'utilisateur préfère le calme. */

import { flushSync } from "react-dom";
import { value } from "./store.ts";

export type Motion = "full" | "less";
export const motion = value<Motion>("full");
const calmWindows = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");

/** Choix de l'utilisateur, ou réglage de Windows. */
export function still(): boolean {
  return motion.get() === "less" || (calmWindows?.matches ?? false);
}

/** Change d'écran en fondu ; les éléments communs glissent à leur nouvelle place. */
export function transition(change: () => void): void {
  if (still() || document.hidden) change();
  else document.startViewTransition(() => flushSync(change));
}

/** Avance de 0 à 1 pendant `ms`. Rend de quoi arrêter. */
export function animate(ms: number, frame: (k: number) => void, end?: () => void): () => void {
  let next = 0;
  let began: number | null = null;
  const step = (now: number) => {
    began ??= now;
    const k = Math.min((now - began) / ms, 1);
    frame(k);
    if (k < 1) next = requestAnimationFrame(step);
    else end?.();
  };
  next = requestAnimationFrame(step);
  return () => cancelAnimationFrame(next);
}

export const easeOut = (k: number) => 1 - (1 - k) ** 3;
export const easeInOut = (k: number) => (k < 0.5 ? 4 * k ** 3 : 1 - (2 - 2 * k) ** 3 / 2);
