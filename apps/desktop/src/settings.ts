/** Réglages : le cœur les garde, la fenêtre les applique aussitôt. */

import type { Settings, SettingsUpdateRequest } from "@teraphoto/contracts";
import { appearance, call } from "./api.ts";
import { language } from "./i18n.ts";
import { motion } from "./motion.ts";
import { fail } from "./notices.ts";
import { useStore, value } from "./store.ts";

type Section = Exclude<keyof Settings, "welcomed">;
export type Theme = Settings["display"]["theme"];
/** Fond derrière la photo : toujours neutre, pour ne pas fausser les couleurs. */
export type Backdrop = Settings["display"]["backdrop"];
export type TextSize = NonNullable<Settings["display"]["textSize"]>;
export type TileSize = Settings["library"]["tileSize"];

const NOTHING: SettingsUpdateRequest = {
  welcomed: null,
  display: null,
  library: null,
  resources: null,
  export: null,
  backup: null,
};

/** Agrandissement de toute la page. La fenêtre le limite à ce qu'elle peut montrer. */
const ZOOM: Record<TextSize, number> = { usual: 1, large: 1.15, larger: 1.3, largest: 1.5 };

/** Remplacés par ceux du cœur avant le premier affichage. */
export const settings = value<Settings>({
  welcomed: true,
  display: {
    theme: "dark",
    language: "auto",
    motion: "full",
    backdrop: "black",
    detail: "simple",
    textSize: "usual",
    letters: true,
  },
  library: {
    layout: "grid",
    tileSize: "medium",
    sort: "imported",
    descending: true,
    subfolders: true,
  },
  resources: { storeLimitBytes: null, engineMemoryBytes: null, processorOnly: false },
  export: {
    format: "jpeg",
    quality: 92,
    color: { kind: "srgb" },
    bitDepth: 8,
    metadata: "without_gps",
    collision: "rename",
  },
  backup: { daily: true, keep: 7 },
});

export function useSettings(): Settings {
  return useStore(settings);
}

const dirty = new Set<Section | "welcomed">();
let sending = false;

/** Un curseur que l'on fait glisser n'envoie que sa dernière position. */
async function send(): Promise<void> {
  if (sending) return;
  sending = true;
  try {
    while (dirty.size > 0) {
      const all = settings.get();
      const parts = [...dirty].map((name) => [name, all[name]]);
      dirty.clear();
      await call("settings.update", { ...NOTHING, ...Object.fromEntries(parts) });
    }
  } catch (e) {
    fail(e);
    settings.set(await call("settings.get", {}).catch(() => settings.get()));
  } finally {
    sending = false;
  }
}

export function change<S extends Section>(section: S, part: Partial<Settings[S]>): void {
  settings.update((all) => ({ ...all, [section]: { ...all[section], ...part } }));
  dirty.add(section);
  void send();
}

export function welcomed(done: boolean): void {
  settings.update((all) => ({ ...all, welcomed: done }));
  dirty.add("welcomed");
  void send();
}

export async function reset(section: Section): Promise<void> {
  try {
    settings.set(await call("settings.reset", { sections: [section] }));
  } catch (e) {
    fail(e);
  }
}

/** La version 0.1 gardait ces choix dans la page : ils passent une fois dans le catalogue. */
function inherited(now: Settings): Settings | null {
  const old = globalThis.localStorage;
  const names = ["theme", "backdrop", "tiles", "motion", "language", "export"];
  if (now.welcomed || !names.some((n) => old.getItem(n) !== null)) return null;
  const word = <T extends string>(name: string, allowed: readonly T[], usual: T): T =>
    allowed.find((a) => a === old.getItem(name)) ?? usual;
  const { display, library } = now;
  const next: Settings = {
    ...now,
    display: {
      ...display,
      theme: word("theme", ["auto", "dark", "light"], display.theme),
      language: word("language", ["fr", "en"], display.language),
      motion: word("motion", ["full", "less"], display.motion),
      backdrop: word("backdrop", ["black", "grey", "white"], display.backdrop),
    },
    library: {
      ...library,
      tileSize: word("tiles", ["small", "medium", "large"], library.tileSize),
    },
  };
  for (const n of names) old.removeItem(n);
  return next;
}

export async function loadSettings(): Promise<void> {
  const root = document.documentElement;
  const [found, system] = await Promise.all([
    call("settings.get", {}).catch(() => settings.get()),
    call("system.capabilities", {}).catch(() => null),
  ]);
  const old = inherited(found);
  settings.set(old ?? found);
  if (old) {
    dirty.add("display").add("library");
    void send();
  }

  const light = matchMedia("(prefers-color-scheme: light)");
  const paint = () => {
    const { theme } = settings.get().display;
    root.dataset.theme = theme === "auto" ? (light.matches ? "light" : "dark") : theme;
  };
  let shown = "";
  const dress = () => {
    const { theme, textSize } = settings.get().display;
    appearance(theme === "auto" ? null : theme === "dark", ZOOM[textSize ?? "usual"])
      .then(paint)
      .catch(() => {});
  };
  let later = 0;
  window.addEventListener("resize", () => {
    if ((settings.get().display.textSize ?? "usual") === "usual") return;
    clearTimeout(later);
    later = window.setTimeout(dress, 150);
  });
  const apply = () => {
    const { display } = settings.get();
    paint();
    const look = `${display.theme} ${display.textSize}`;
    if (look !== shown) {
      shown = look;
      dress();
    }
    motion.set(display.motion);
    root.dataset.motion = display.motion;
    language.set(
      display.language === "auto" ? (system?.locale === "en" ? "en" : "fr") : display.language,
    );
    root.lang = language.get();
  };
  apply();
  light.addEventListener("change", paint);
  settings.subscribe(apply);
}
