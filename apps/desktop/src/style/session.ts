/** Style à l'essai : il part toujours des réglages d'avant lui, quel que soit le dosage. */

import type { Adjustments, Preset, PresetItem } from "@teraphoto/contracts";
import { call } from "../api.ts";
import { current, type Key, type Translate } from "../i18n.ts";
import { fail, toast } from "../notices.ts";
import { adjust, type Session, session } from "../retouch/session.ts";
import { value } from "../store.ts";

export const styles = value<PresetItem[] | null>(null);

export interface Trial {
  assetId: string;
  presetId: string;
  intensity: number;
  /** Réglages d'avant le style. */
  base: Adjustments;
  /** Retouche obtenue. Si la photo en a une autre, le style n'est plus à l'essai. */
  made: string;
  /** Réglages ramenés aux bornes de la protection. */
  reduced: string[];
  /** Réglages du style sans objet sur cette photo. */
  skipped: string[];
}

export const trial = value<Trial | null>(null);

export function trying(s: Session, t: Trial | null): Trial | null {
  return t?.assetId === s.assetId && t.made === JSON.stringify(s.draft) ? t : null;
}

export function readStyles(): void {
  if (styles.get()) return;
  call("preset.list", {})
    .then(({ items }) => styles.set(items))
    .catch(fail);
}

/** Les styles livrés sont traduits ; un style personnel garde le nom qu'on lui a donné. */
export function styleName(t: Translate, { preset, origin }: PresetItem): string {
  return origin === "builtin" ? t(`style.${preset.id}` as Key) : preset.name;
}

export function styleText(t: Translate, { preset, origin }: PresetItem): string {
  return origin === "builtin" ? t(`style.${preset.id}_text` as Key) : (preset.description ?? "");
}

let next: { presetId: string; intensity: number } | null = null;
let running = false;

/** Met un style, ou change son dosage. Seule la dernière demande compte. */
export async function wear(presetId: string, intensity: number): Promise<void> {
  next = { presetId, intensity };
  // Le curseur suit la main sans attendre le cœur.
  trial.update((t) => (t?.presetId === presetId ? { ...t, intensity } : t));
  if (running) return;
  running = true;
  try {
    while (next) {
      const wanted: { presetId: string; intensity: number } = next;
      next = null;
      const s = session.get();
      if (!s) return;
      const { assetId, draft } = s;
      const base = trying(s, trial.get())?.base ?? draft;
      const got = await call("preset.apply", { assetId, adjustments: base, ...wanted });
      // La photo ou ses réglages ont changé pendant l'essai : ils passent avant.
      const now = session.get();
      if (now?.assetId !== assetId || JSON.stringify(now.draft) !== JSON.stringify(draft)) return;
      const { adjustments, changes } = got.check;
      const name = current().setting;
      trial.set({
        assetId,
        ...wanted,
        base,
        made: JSON.stringify(adjustments),
        reduced: [...new Set(changes.map((c) => name(c.key)))],
        skipped: got.skipped.map(name),
      });
      adjust(() => adjustments);
    }
  } catch (e) {
    fail(e);
  } finally {
    running = false;
    next = null;
  }
}

/** Retire le style à l'essai et rend les réglages d'avant. */
export function takeOff(): void {
  const s = session.get();
  const now = s && trying(s, trial.get());
  if (!now) return;
  trial.set(null);
  adjust(() => now.base);
}

async function change(ask: () => Promise<{ items: PresetItem[] }>): Promise<boolean> {
  try {
    styles.set((await ask()).items);
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

export async function keepStyle(
  adjustments: Adjustments,
  name: string,
  old: Preset | null = null,
): Promise<void> {
  const request = {
    presetId: old?.id ?? null,
    name,
    description: old?.description ?? "",
    adjustments,
  };
  if (await change(() => call("preset.save", request)))
    toast(current()("style.kept", { name }), "good");
}

export const favorite = (presetId: string, yes: boolean) =>
  change(() => call("preset.favorite", { presetId, favorite: yes }));

export const forget = (presetId: string) => change(() => call("preset.delete", { presetId }));

export async function addStyles(): Promise<void> {
  const t = current();
  try {
    const { grants } = await call("picker.open", { purpose: "styles", multiple: true });
    if (grants.length === 0) return;
    const got = await call("preset.import", { grantIds: grants.map((g) => g.grantId) });
    for (const r of got.refused) toast(`${r.name} : ${t.message(r.reasonKey)}`, "bad");
    if (got.items.length > 0) toast(t.count("style.added", got.items.length), "good");
    await change(() => call("preset.list", {}));
  } catch (e) {
    fail(e);
  }
}

export async function giveStyle(item: PresetItem): Promise<void> {
  const t = current();
  try {
    const { grants } = await call("picker.open", { purpose: "export_folder", multiple: false });
    const folder = grants[0];
    if (!folder) return;
    const presetId = item.preset.id;
    const done = await call("preset.export", { presetId, folderGrantId: folder.grantId });
    toast(t("style.given", { name: done.fileName }), "good");
    if (done.withoutTable) toast(t("style.without_table"));
  } catch (e) {
    fail(e);
  }
}
