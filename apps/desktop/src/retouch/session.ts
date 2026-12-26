/** Retouche en cours : ce que l'on voit, ce que le cœur a gardé, et comment revenir. */

import type {
  Adjustments,
  CoverageAnswer,
  CoverageConfirmResponse,
  HeadZone,
  IdentityMode,
  RecipeChange,
  RecipeCheck,
  RecipePart,
  RecipeState,
  VariantChangeResponse,
} from "@teraphoto/contracts";
import { call } from "../api.ts";
import { current } from "../i18n.ts";
import { revision, spread } from "../library.ts";
import { fail, toast } from "../notices.ts";
import { useStore, value } from "../store.ts";

export interface Session {
  assetId: string;
  /** Recette enregistrée, avec les bornes de cette photo. */
  saved: RecipeState;
  /** Recette telle que les curseurs la montrent. */
  draft: Adjustments;
  /** Dernière recette vérifiée par le cœur, et le cadre qu'elle donne. */
  seen: Adjustments;
  check: RecipeCheck;
  past: Adjustments[];
  future: Adjustments[];
  /** Le brouillon vient d'un retour en arrière : il ne compte pas pour une étape. */
  turned: boolean;
}

export const session = value<Session | null>(null);
/** Enregistrement en cours : l'écran le montre. */
export const saving = value(false);
/** Étape copiée : ce que devient la photo ensuite ne change pas la copie. */
type Copied =
  | { assetId: string; revisionId: string }
  /** Suggestion d'un serveur d'outils : ni cadre, ni zones, ni réparations. */
  | { adjustments: Adjustments };

export const copied = value<Copied | null>(null);
/** Ce qui n'a de sens que sur sa propre photo. */
const PLACED: RecipePart[] = ["frame", "masks", "repairs"];
/** On choisit quels réglages coller. */
export const pasting = value(false);

export function useSession(): Session | null {
  return useStore(session);
}

const STEPS = 100;

function dirty(s: Session): boolean {
  return s.draft !== s.saved.snapshot.adjustments;
}

/** Change la photo ouverte, sauf si une autre l'a déjà remplacée. */
function update(assetId: string, change: (s: Session) => Session): void {
  const s = session.get();
  if (s?.assetId === assetId) session.set(change(s));
}

export async function openRecipe(assetId: string): Promise<void> {
  if (session.get()?.assetId === assetId) return;
  await flush();
  session.set(null);
  opening = assetId;
  try {
    const saved = await call("recipe.get", { assetId });
    if (opening === assetId) session.set(start(assetId, saved));
  } catch (e) {
    fail(e);
  }
}
let opening: string | null = null;

function start(assetId: string, saved: RecipeState): Session {
  const now = saved.snapshot.adjustments;
  const { check } = saved;
  return { assetId, saved, draft: now, seen: now, check, past: [], future: [], turned: false };
}

export async function closeRecipe(): Promise<void> {
  opening = null;
  await flush();
  session.set(null);
}

/** Relit la recette : elle a pu changer depuis la bibliothèque. */
async function refresh(): Promise<void> {
  const s = session.get();
  if (!s || dirty(s) || saving.get()) return;
  const saved = await call("recipe.get", { assetId: s.assetId });
  update(s.assetId, (now) => {
    if (dirty(now) || now.saved.snapshot.revisionId !== s.saved.snapshot.revisionId) return now;
    const same = saved.snapshot.revisionId === now.saved.snapshot.revisionId;
    if (!same) return start(s.assetId, saved);
    const kept = { ...saved, snapshot: now.saved.snapshot };
    return { ...now, saved: kept };
  });
}
revision.subscribe(() => void refresh().catch(() => {}));

/** Change la recette montrée. Elle s'enregistre à la fin du geste. */
export function adjust(change: (a: Adjustments) => Adjustments): void {
  const s = session.get();
  if (!s) return;
  session.set({ ...s, draft: change(s.draft), turned: false });
  void verify();
  saveSoon();
}

let checking = false;
/** Le cœur dit ce qui est permis et le cadre obtenu ; seul le dernier état compte. */
async function verify(): Promise<void> {
  if (checking) return;
  checking = true;
  try {
    for (;;) {
      const s = session.get();
      if (!s || s.seen === s.draft) break;
      const { assetId, draft } = s;
      const check = await call("recipe.validate", { assetId, adjustments: draft });
      update(assetId, (now) => ({ ...now, seen: draft, check }));
    }
  } catch (e) {
    fail(e);
    const s = session.get();
    if (s) session.set(start(s.assetId, s.saved));
  } finally {
    checking = false;
  }
}

let held = false;
/** Dernier signe du pointeur pendant un geste. */
let moved = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
/** Relâché hors de la fenêtre, le bouton ne prévient pas : ce silence vaut la fin du geste. */
const SILENCE = 3000;

const listen = (name: string, run: () => void) => globalThis.addEventListener?.(name, run, true);
listen("pointerdown", () => {
  held = true;
  moved = performance.now();
});
listen("pointermove", () => {
  moved = performance.now();
});
for (const end of ["pointerup", "pointercancel", "blur"])
  listen(end, () => {
    held = false;
    const s = session.get();
    if (s && dirty(s)) saveSoon(150);
  });

function saveSoon(wait = 700): void {
  clearTimeout(timer);
  timer = setTimeout(() => {
    // Un geste n'est qu'une étape : on attend que le bouton soit relâché.
    if (held && performance.now() - moved < SILENCE) saveSoon();
    else void flush();
  }, wait);
}

let writing: Promise<void> | null = null;

/** Enregistre ce qui ne l'est pas encore. */
export function flush(): Promise<void> {
  clearTimeout(timer);
  writing ??= write().finally(() => {
    writing = null;
    saving.set(false);
  });
  return writing;
}

async function write(): Promise<void> {
  for (;;) {
    const s = session.get();
    if (!s || !dirty(s)) return;
    const { assetId, draft } = s;
    const before = s.saved.snapshot;
    saving.set(true);
    let saved: RecipeState;
    try {
      const expectedRevisionId = before.revisionId;
      saved = await call("recipe.commit", { assetId, expectedRevisionId, adjustments: draft });
    } catch (e) {
      fail(e);
      // Le cœur fait foi : on repart de ce qu'il a gardé.
      const kept = await call("recipe.get", { assetId }).catch(() => s.saved);
      update(assetId, () => start(assetId, kept));
      return;
    }
    update(assetId, (now) => {
      const fresh = saved.snapshot.adjustments;
      const moved = saved.snapshot.revisionId !== before.revisionId;
      const step = moved && !s.turned;
      const past = step ? [...now.past, before.adjustments].slice(-STEPS) : now.past;
      const next = { ...now, saved, past, future: step ? [] : now.future };
      if (now.draft !== draft) return next;
      return { ...next, draft: fresh, seen: fresh, check: saved.check, turned: false };
    });
  }
}

/** Revient d'une étape, ou en refait une. Faux s'il n'y en a pas. */
export function turn(by: -1 | 1): boolean {
  const s = session.get();
  if (!s) return false;
  // Un geste pas encore enregistré compte déjà pour une étape.
  const past = dirty(s) && !s.turned ? [...s.past, s.saved.snapshot.adjustments] : s.past;
  const [from, to] = by < 0 ? [past, s.future] : [s.future, past];
  const target = from.at(-1);
  if (!target) return false;
  const left = from.slice(0, -1);
  const added = [...to, s.draft];
  session.set({
    ...s,
    draft: target,
    turned: true,
    past: by < 0 ? left : added,
    future: by < 0 ? added : left,
  });
  void verify();
  void flush();
  return true;
}

/** Revient à une étape de l'historique. */
export async function restore(revisionId: string): Promise<void> {
  await flush();
  const s = session.get();
  if (!s) return;
  try {
    const { assetId } = s;
    const now = s.saved.snapshot;
    const saved = await call("recipe.restore", {
      assetId,
      revisionId,
      expectedRevisionId: now.revisionId,
    });
    const past = [...s.past, now.adjustments].slice(-STEPS);
    update(assetId, () => ({ ...start(assetId, saved), past }));
  } catch (e) {
    fail(e);
  }
}

/** L'utilisateur dit qui est sur ces photos. La retouche ouverte suit ses nouvelles bornes. */
export async function confirmCoverage(
  assetIds: string[],
  answer: CoverageAnswer,
  added: HeadZone[] = [],
): Promise<CoverageConfirmResponse> {
  await flush();
  const done = await call("coverage.confirm", { assetIds, answer, added });
  const s = session.get();
  if (s && assetIds.includes(s.assetId)) {
    const saved = await call("recipe.get", { assetId: s.assetId });
    update(s.assetId, () => ({ ...start(s.assetId, saved), past: s.past }));
  }
  return done;
}

/** Demande un autre mode pour la photo ouverte. Rend les réglages ramenés à ses bornes. */
export async function switchMode(mode: IdentityMode): Promise<RecipeChange[]> {
  await flush();
  const s = session.get();
  if (!s) return [];
  const { assetId } = s;
  const expectedRevisionId = s.saved.snapshot.revisionId;
  const { state, changes } = await call("identity.setMode", { assetId, mode, expectedRevisionId });
  update(assetId, () => ({ ...start(assetId, state), past: s.past }));
  return changes;
}

/** Réglages que la protection réduirait, par leur nom. Vide : tout est gardé tel quel. */
export async function reduced(assetId: string, adjustments: Adjustments): Promise<string[]> {
  const { changes } = await call("recipe.validate", { assetId, adjustments });
  return [...new Set(changes.map((c) => current().setting(c.key)))];
}

/** Copie la retouche de la photo ouverte. */
export async function copyHere(): Promise<void> {
  await flush();
  const s = session.get();
  if (!s) return;
  copied.set({ assetId: s.assetId, revisionId: s.saved.snapshot.revisionId });
  toast(current()("retouch.copied"), "good");
}

/** Colle ces réglages-là sur ces photos. Le cœur le fait, et dit ce que la protection réduit. */
export async function pasteOn(assetIds: string[], parts: RecipePart[]): Promise<void> {
  const clip = copied.get();
  if (!clip) return;
  await flush();
  const before = session.get();
  if ("adjustments" in clip) {
    const kept = parts.filter((p) => !PLACED.includes(p));
    if (kept.length === 0) return;
    await spread(assetIds, { kind: "settings", adjustments: clip.adjustments, parts: kept });
  } else await spread(assetIds, { kind: "photo", ...clip, parts });
  if (!before || !assetIds.includes(before.assetId)) return;
  const { assetId } = before;
  const { revisionId, adjustments } = before.saved.snapshot;
  try {
    const saved = await call("recipe.get", { assetId });
    if (saved.snapshot.revisionId === revisionId) return;
    // Ctrl+Z revient à ce que la photo était avant le collage.
    const past = [...before.past, adjustments].slice(-STEPS);
    update(assetId, (now) => (dirty(now) ? now : { ...start(assetId, saved), past }));
  } catch (e) {
    fail(e);
  }
}

/** Dit quels réglages la protection a ramenés à ses bornes. */
function sayReduced(changes: RecipeChange[]): void {
  const t = current();
  const names = [...new Set(changes.map((c) => t.setting(c.key)))];
  if (names.length > 0) toast(t("toast.reduced", { names: names.join(", ") }));
}

async function swap(
  ask: (assetId: string, expectedRevisionId: string) => Promise<VariantChangeResponse>,
  keep: boolean,
): Promise<void> {
  await flush();
  const s = session.get();
  if (!s) return;
  const { assetId } = s;
  const { applied, state, changes } = await ask(assetId, s.saved.snapshot.revisionId);
  // Refusé dans la boîte de Windows : rien n'a changé.
  if (!applied) return;
  update(assetId, () => ({ ...start(assetId, state), past: keep ? s.past : [] }));
  sayReduced(changes);
}

/** Commence une variante avec la retouche que l'on voit. */
export function createVariant(name: string): Promise<void> {
  return swap(
    (assetId, expectedRevisionId) => call("variant.create", { assetId, name, expectedRevisionId }),
    true,
  );
}

/** Ouvre une autre variante. Un mode moins protecteur se confirme dans Windows. */
export function openVariant(variantId: string): Promise<void> {
  return swap(
    (assetId, expectedRevisionId) =>
      call("variant.select", { assetId, variantId, expectedRevisionId }),
    false,
  );
}

/** Dit qu'il n'y a personne sur ces photos ; celles où quelqu'un a été vu restent protégées. */
export async function nobodyOn(assetIds: string[]): Promise<void> {
  const t = current();
  try {
    const { count, skipped } = await confirmCoverage(assetIds, "nobody");
    if (count > 0) toast(t.count("toast.nobody", count), "good");
    if (skipped > 0) toast(t.count("toast.someone_seen", skipped));
  } catch (e) {
    fail(e);
  }
}
