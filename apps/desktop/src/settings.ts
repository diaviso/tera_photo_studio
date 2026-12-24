/** Préférences d'affichage, gardées sur cet ordinateur. */

import { appearance, call } from "./api.ts";
import { type Language, language } from "./i18n.ts";
import { type Motion, motion } from "./motion.ts";
import { type Value, value } from "./store.ts";

export type Theme = "auto" | "dark" | "light";
export const theme = value<Theme>("dark");
/** Fond derrière la photo : toujours neutre, pour ne pas fausser les couleurs. */
export type Backdrop = "black" | "grey" | "white";
export const backdrop = value<Backdrop>("black");
export type TileSize = "small" | "medium" | "large";
export const tileSize = value<TileSize>("medium");

function keep<T extends string>(name: string, setting: Value<T>, allowed: readonly T[]): void {
  const found = localStorage.getItem(name) as T | null;
  if (found && allowed.includes(found)) setting.set(found);
  setting.subscribe(() => localStorage.setItem(name, setting.get()));
}

export async function loadSettings(): Promise<void> {
  const root = document.documentElement;
  keep("theme", theme, ["auto", "dark", "light"]);
  keep("backdrop", backdrop, ["black", "grey", "white"]);
  keep("tiles", tileSize, ["small", "medium", "large"]);
  keep<Motion>("motion", motion, ["full", "less"]);
  const known = localStorage.getItem("language") !== null;
  keep<Language>("language", language, ["fr", "en"]);

  const light = matchMedia("(prefers-color-scheme: light)");
  const paint = () => {
    const chosen = theme.get();
    root.dataset.theme = chosen === "auto" ? (light.matches ? "light" : "dark") : chosen;
  };
  const applyTheme = () => {
    const chosen = theme.get();
    paint();
    appearance(chosen === "auto" ? null : chosen === "dark")
      .then(paint)
      .catch(() => {});
  };
  const applyMotion = () => {
    root.dataset.motion = motion.get();
  };
  const applyLanguage = () => {
    root.lang = language.get();
  };
  applyTheme();
  applyMotion();
  light.addEventListener("change", paint);
  theme.subscribe(applyTheme);
  motion.subscribe(applyMotion);
  if (!known) {
    // Premier lancement : la langue de Windows.
    const found = await call("system.capabilities", {}).catch(() => null);
    language.set(found?.locale === "en" ? "en" : "fr");
  }
  applyLanguage();
  language.subscribe(applyLanguage);
}
