/** Personnes de la photo ouverte : ce que le cœur en sait, et les têtes montrées à la main. */

import type { CoverageAnswer, CoverageItem, HeadZone, IdentityMode } from "@teraphoto/contracts";
import { call } from "../api.ts";
import { awaited, refreshJob } from "../data.ts";
import { current } from "../i18n.ts";
import { revision } from "../library.ts";
import { fail, toast } from "../notices.ts";
import { confirmCoverage, switchMode } from "../retouch/session.ts";
import { value } from "../store.ts";
import { type Cells, decoded } from "./zones.ts";

export interface People {
  assetId: string;
  item: CoverageItem;
  /** Zones trouvées ou confirmées, à dessiner sur la photo. */
  zones: Cells | null;
  /** Têtes que le cœur a gardées. */
  kept: HeadZone[];
  /** Têtes à l'écran. */
  heads: HeadZone[];
}

export const people = value<People | null>(null);
/** Voile coloré sur les zones protégées. */
export const veil = value(true);
/** Une réponse est en route vers le cœur. */
export const answering = value(false);

/** Têtes montrées mais pas encore confirmées, gardées si l'on passe à une autre photo. */
const drafts = new Map<string, HeadZone[]>();
let opening: string | null = null;

export function pending(p: People): boolean {
  return p.heads !== p.kept;
}

/** Ici, une tête de plus ne fait que protéger davantage : elle s'enregistre toute seule. */
export function direct(p: People): boolean {
  const { state } = p.item;
  return state === "RELIABLE" || (state === "CONFIRMED" && p.zones !== null);
}

export async function openPeople(assetId: string): Promise<void> {
  opening = assetId;
  if (people.get()?.assetId !== assetId) people.set(null);
  await read(assetId);
}

export async function closePeople(): Promise<void> {
  const leaving = opening;
  opening = null;
  await save();
  // Entre-temps, la photo suivante a pu s'ouvrir : ne pas la refermer.
  if (opening === null && people.get()?.assetId === leaving) people.set(null);
}

async function read(assetId: string): Promise<void> {
  const [{ items }, zones] = await Promise.all([
    call("coverage.get", { assetIds: [assetId] }),
    call("coverage.zones", { assetId }),
  ]);
  const item = items[0];
  if (opening !== assetId || !item) return;
  const before = people.get();
  const now = before?.assetId === assetId && pending(before) ? before.heads : drafts.get(assetId);
  const kept = zones.added;
  const map = zones.map ? decoded(zones.map) : null;
  people.set({ assetId, item, zones: map, kept, heads: now ?? kept });
}

revision.subscribe(() => {
  if (opening && !answering.get()) read(opening).catch(() => {});
});

let timer: ReturnType<typeof setTimeout> | undefined;

/** Change les têtes à l'écran. */
export function place(heads: HeadZone[]): void {
  const p = people.get();
  if (!p) return;
  people.set({ ...p, heads });
  drafts.set(p.assetId, heads);
  clearTimeout(timer);
  if (direct(p)) timer = setTimeout(() => void save(), 600);
}

/** Enregistre les têtes ajoutées, là où elles ne font que protéger davantage. */
async function save(): Promise<void> {
  clearTimeout(timer);
  const p = people.get();
  if (p && pending(p) && direct(p)) await answer("zones");
}

/** L'utilisateur dit ce qu'il y a sur la photo ouverte. */
export async function answer(kind: CoverageAnswer): Promise<void> {
  const p = people.get();
  if (!p || answering.get()) return;
  clearTimeout(timer);
  const { assetId, heads } = p;
  answering.set(true);
  try {
    const done = await confirmCoverage([assetId], kind, kind === "zones" ? heads : []);
    // Refusé dans la boîte de Windows : rien n'a changé.
    if (done.count > 0) {
      // Une tête déplacée pendant la réponse n'est pas perdue.
      if (people.get()?.heads === heads || kind !== "zones") forget(assetId);
      if (done.limited > 0) toast(current()("protection.limited"));
    }
    await read(assetId);
  } catch (e) {
    fail(e);
  } finally {
    answering.set(false);
  }
  // Une tête a pu bouger pendant la réponse.
  const now = people.get();
  if (now?.assetId === assetId && kind === "zones" && pending(now) && direct(now)) place(now.heads);
}

function forget(assetId: string): void {
  drafts.delete(assetId);
  const p = people.get();
  if (p?.assetId === assetId) people.set({ ...p, heads: p.kept });
}

/** Regarde ces photos de nouveau. Rend le travail commencé. */
export async function search(assetIds: string[]): Promise<string | null> {
  try {
    const { jobId = null } = await call("coverage.search", { assetIds });
    if (jobId) {
      awaited.add(jobId);
      await refreshJob(jobId);
    }
    return jobId;
  } catch (e) {
    fail(e);
    return null;
  }
}

/** Demande un autre mode de protection. Un mode moins protecteur se confirme dans Windows. */
export async function chooseMode(mode: IdentityMode): Promise<void> {
  if (answering.get()) return;
  answering.set(true);
  try {
    const t = current();
    const changes = await switchMode(mode);
    const names = [...new Set(changes.map((c) => t.setting(c.key)))];
    if (names.length > 0) toast(t("toast.reduced", { names: names.join(", ") }));
  } catch (e) {
    fail(e);
  } finally {
    answering.set(false);
  }
}
