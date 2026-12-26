/** Où l'on est dans l'application. Survit à un rechargement de la page. */

import { transition } from "./motion.ts";
import { type Value, value } from "./store.ts";

const memory = globalThis.sessionStorage;

/** Valeur retenue tant que la fenêtre reste ouverte. */
export function kept<T>(name: string, initial: T): Value<T> {
  let found = initial;
  try {
    found = JSON.parse(memory?.getItem(name) ?? "null") ?? initial;
  } catch {}
  const store = value<T>(found);
  store.subscribe(() => memory?.setItem(name, JSON.stringify(store.get())));
  return store;
}

export type Screen = "library" | "studio" | "flows" | "jobs" | "settings" | "help";
export const screen = kept<Screen>("screen", "library");
export type Tab =
  "retouch" | "crop" | "zones" | "repair" | "people" | "enlarge" | "export" | "info";
/** Nombre de scènes trouvées, tant que leur page est ouverte. */
export const sceneCount = value(0);

export const tab = value<Tab>("retouch");
/** Photo ouverte dans le Studio. */
export const opened = kept<string | null>("opened", null);
export type Section =
  | "display"
  | "library"
  | "models"
  | "storage"
  | "export"
  | "backup"
  | "services"
  | "extensions"
  | "privacy"
  | "keyboard"
  | "updates"
  | "about";
export const section = kept<Section>("section", "display");
/** Liste des commandes, Ctrl+K. */
export const palette = value(false);

export function go(to: Screen): void {
  if (screen.get() !== to) transition(() => screen.set(to));
}

export function goSettings(to: Section): void {
  section.set(to);
  go("settings");
}

/** Ouvre une photo : sa vignette grandit jusqu'au Studio. */
export function openPhoto(assetId: string): void {
  opened.set(assetId);
  go("studio");
}
