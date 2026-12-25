import type { JobKind } from "@teraphoto/contracts";
import { en } from "./en.ts";
import { fr } from "./fr.ts";
import type { Status } from "./model.ts";
import { useStore, value } from "./store.ts";

export type Key = keyof typeof fr;
export type Language = "fr" | "en";
type Values = Record<string, string | number>;
interface Size {
  width: number;
  height: number;
}
type Counts = Pick<Status, "succeeded" | "skipped" | "cancelled" | "failed"> & { review?: number };

const TEXTS: Record<Language, Record<Key, string>> = { fr, en };

export const language = value<Language>("fr");

export function isKey(key: string): key is Key {
  return Object.hasOwn(fr, key);
}

/** Raison d'un travail en échec. */
export function codeKey(code: string | null | undefined): Key {
  const key = `code.${code}`;
  return isKey(key) ? key : "code.other";
}

export function text(lang: Language, key: Key, values: Values = {}): string {
  return TEXTS[lang][key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const found = values[name];
    if (found === undefined) return whole;
    return typeof found === "number" ? found.toLocaleString(lang) : found;
  });
}

/** Un import ajoute, une analyse mesure, une recherche retrouve. */
const REPORT: Partial<Record<JobKind, Partial<Record<keyof Counts, Key>>>> = {
  import: { succeeded: "report.added", skipped: "report.known", failed: "report.refused" },
  analyze: { succeeded: "report.analyzed" },
  people: { succeeded: "report.looked" },
  relink: { succeeded: "report.found", failed: "report.not_found" },
};

export interface Translate {
  (key: Key, values?: Values): string;
  /** Clé envoyée par le cœur : un texte existe toujours. */
  message(key: string): string;
  /** Nom d'un réglage de la recette, tel que le cœur l'envoie : `recipe.hsl.blue.hue`. */
  setting(key: string): string;
  /** « 1 photo » ou « 12 photos » : la forme au singulier porte le suffixe `_one`. */
  count(key: Key, n: number, values?: Values): string;
  pixels(size: Size): string;
  /** « 6 Mpx » : l'ordre de grandeur. */
  megapixels(size: Size): string;
  /** Taille imprimée à 300 points par pouce. */
  print(size: Size): string;
  /** « 28 réussis, 2 annulés » : seulement ce qui existe. */
  report(kind: JobKind, counts: Counts): string;
  date(text: string): string;
  duration(ms: number): string;
  bytes(n: number): string;
  language: Language;
}

export function translator(lang: Language): Translate {
  const t = ((key, values) => text(lang, key, values)) as Translate;
  t.language = lang;
  t.message = (key) => t(isKey(key) ? key : "errors.unknown");
  t.setting = (key) => {
    if (isKey(key)) return t(key);
    const [first = "", second = "", third = ""] = key.split(".").slice(1);
    const say = (k: string) => (isKey(k) ? t(k) : null);
    if (first === "hsl") {
      const names = [say(`hue.${second}`), say(`recipe.hsl.${third}`)];
      if (names.every(Boolean)) return names.join(" · ");
    }
    if (first === "split_tone") {
      const names = [say(`recipe.${second}`), say(`recipe.hsl.${third}`)];
      return [t("recipe.split_tone"), ...names.filter(Boolean)].join(" · ");
    }
    if (first === "masks") {
      const names = [t("recipe.masks"), say(`recipe.${second}`)];
      return names.filter(Boolean).join(" · ");
    }
    return say(`recipe.${first}`) ?? t("recipe.other");
  };
  t.count = (key, n, values) => {
    const one = `${key}_one`;
    // « 0 photo » en français, « 0 photos » en anglais.
    const single = t.language === "fr" ? n < 2 : n === 1;
    return t(single && isKey(one) ? one : key, { n, ...values });
  };
  t.pixels = ({ width, height }) => t("unit.pixels", { w: width, h: height });
  t.megapixels = ({ width, height }) => {
    const n = (width * height) / 1e6;
    return t("unit.megapixels", {
      n: n < 10 ? Math.max(Math.round(n * 10) / 10, 0.1) : Math.round(n),
    });
  };
  t.print = ({ width, height }) => {
    const cm = (n: number) => {
      const long = (n / 300) * 2.54;
      return long < 10 ? Math.round(long * 10) / 10 : Math.round(long);
    };
    return t("unit.cm", { w: cm(width), h: cm(height) });
  };
  t.report = (kind, counts) => {
    const words = REPORT[kind] ?? {};
    const parts: [Key, number][] = [
      [words.succeeded ?? "report.done", counts.succeeded],
      ["report.review", counts.review ?? 0],
      [words.skipped ?? "report.skipped", counts.skipped],
      ["report.cancelled", counts.cancelled],
      [words.failed ?? "report.failed", counts.failed],
    ];
    const found = parts.filter(([, n]) => n > 0).map(([key, n]) => t.count(key, n));
    return found.join(", ") || t("report.nothing");
  };
  t.date = (text) => {
    // L'heure de l'appareil n'a pas de fuseau : elle s'affiche telle quelle.
    const at = new Date(text);
    return Number.isNaN(at.getTime())
      ? text
      : at.toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" });
  };
  t.duration = (ms) => {
    if (ms < 1000) return t("unit.under_second");
    if (ms < 90_000) return t("unit.seconds", { n: Math.round(ms / 1000) });
    if (ms < 5_400_000) return t("unit.minutes", { n: Math.round(ms / 60_000) });
    return t("unit.hours", { n: Math.round(ms / 360_000) / 10 });
  };
  t.bytes = (n) => {
    const round = (v: number) => (v < 10 ? Math.round(v * 10) / 10 : Math.round(v));
    if (n < 1024 ** 2) return t("unit.kilobytes", { n: Math.ceil(n / 1024) });
    if (n < 1024 ** 3) return t("unit.megabytes", { n: round(n / 1024 ** 2) });
    return t("unit.gigabytes", { n: round(n / 1024 ** 3) });
  };
  return t;
}

const translators = { fr: translator("fr"), en: translator("en") };

export function useText(): Translate {
  return translators[useStore(language)];
}

/** Hors d'un composant : messages passagers. */
export function current(): Translate {
  return translators[language.get()];
}
