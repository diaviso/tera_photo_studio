/** Messages passagers, en bas de l'écran. */

import { errorKey } from "./api.ts";
import { current, type Key } from "./i18n.ts";
import { value } from "./store.ts";

export type Tone = "good" | "info" | "bad";
export interface Toast {
  id: number;
  text: string;
  tone: Tone;
  /** Suite proposée : « Voir », « Annuler ». */
  action: { label: Key; run: () => void } | null;
}

export const toasts = value<Toast[]>([]);
let number = 0;

/** Le message se ferme seul, sauf une erreur : l'écran s'en charge, et attend sous la souris. */
export function toast(message: string, tone: Tone = "info", action: Toast["action"] = null): void {
  number += 1;
  const id = number;
  toasts.update((all) => [...all.slice(-3), { id, text: message, tone, action }]);
}

export function closeToast(id: number): void {
  toasts.update((all) => all.filter((t) => t.id !== id));
}

export function fail(error: unknown): void {
  toast(current().message(errorKey(error)), "bad");
}
