/** Photothèque : ce que l'on regarde, ce qui est choisi, ce que l'on en fait. Le cœur fait foi. */

import type {
  AssetFlag,
  AssetQuery,
  AssetSummary,
  ChangeReceipt,
  Cohort,
  Collection,
  DuplicateKind,
  LibraryOverview,
  Project,
  SpreadSource,
} from "@teraphoto/contracts";
import { call, noteThumbnails } from "./api.ts";
import { current, type Key } from "./i18n.ts";
import { kept } from "./nav.ts";
import { fail, toast } from "./notices.ts";
import { settings } from "./settings.ts";
import { value } from "./store.ts";

/** Une demande où chaque critère est écrit, même vide. */
export type Query = { [K in keyof Required<AssetQuery>]: Exclude<AssetQuery[K], undefined> };

export const EVERYTHING: Query = {
  view: "all",
  projectId: null,
  collectionId: null,
  folderId: null,
  text: "",
  tagIds: [],
  minRating: 0,
  flags: [],
  signals: [],
  mediaType: null,
};

export const query = kept<Query>("query", EVERYTHING);
/** Groupes de photos semblables, à la place de la grille. */
export type GroupKind = DuplicateKind | "scenes";
export const groups = kept<GroupKind | null>("groups", null);

export interface Listing {
  /** Demande à laquelle ces photos répondent. */
  key: string;
  total: number;
  /** Photos lues, par rang. Les autres se lisent quand on y vient. */
  items: ReadonlyMap<number, AssetSummary>;
  loaded: boolean;
}

export const listing = value<Listing>({ key: "", total: 0, items: new Map(), loaded: false });
export const overview = value<LibraryOverview | null>(null);
export const projects = value<Project[]>([]);
/** Croît quand le catalogue change : les fiches affichées se relisent. */
export const revision = value(0);

export const selection = value<ReadonlySet<string>>(new Set());
export const focus = value(0);
let anchor = 0;

const PAGE = 100;
/** Plus grand nombre de photos accepté par une commande. */
export const MOST = 10_000;
let generation = 0;
let seen = { from: 0, to: 0 };
const asked = new Set<number>();

function demand() {
  const { sort, descending } = settings.get().library;
  return { query: query.get(), sort, descending };
}

async function page(n: number) {
  return call("asset.list", { ...demand(), offset: n * PAGE, limit: PAGE });
}

/** Relit ce qui est à l'écran ; le reste se relira quand on y viendra. */
export async function reloadPhotos(): Promise<void> {
  generation += 1;
  const mine = generation;
  const key = JSON.stringify(demand());
  const same = key === listing.get().key;
  const first = same ? Math.floor(seen.from / PAGE) : 0;
  const last = same ? Math.max(first, Math.floor(Math.max(seen.to - 1, 0) / PAGE)) : 0;
  const pages = Array.from({ length: last - first + 1 }, (_, i) => first + i);
  const got = await Promise.all(pages.map(page));
  if (mine !== generation) return;
  const items = new Map<number, AssetSummary>();
  got.forEach((g, i) => {
    g.items.forEach((a, j) => {
      items.set((first + i) * PAGE + j, a);
    });
  });
  noteThumbnails(items.values());
  asked.clear();
  for (const p of pages) asked.add(p);
  listing.set({ key, total: got[0]?.total ?? 0, items, loaded: true });
}

/** Demande les photos de ces rangs, si elles ne sont pas déjà là. */
export function need(from: number, to: number): void {
  seen = { from, to };
  const mine = generation;
  const end = Math.min(to, listing.get().total);
  for (let p = Math.floor(from / PAGE); p * PAGE < end; p++) {
    if (asked.has(p)) continue;
    asked.add(p);
    page(p)
      .then((got) => {
        if (mine !== generation) return;
        noteThumbnails(got.items);
        listing.update((l) => {
          const items = new Map(l.items);
          got.items.forEach((a, i) => {
            items.set(p * PAGE + i, a);
          });
          return { ...l, total: got.total, items };
        });
      })
      .catch((e) => {
        asked.delete(p);
        fail(e);
      });
  }
}

/** Rang d'une photo dans la liste, ou -1 si elle n'y est pas. */
export async function rankOf(assetId: string): Promise<number> {
  for (const [rank, a] of listing.get().items) if (a.assetId === assetId) return rank;
  for (let offset = 0; offset < listing.get().total; offset += MOST) {
    const { assetIds } = await call("asset.select", { ...demand(), offset, limit: MOST });
    const at = assetIds.indexOf(assetId);
    if (at >= 0) return offset + at;
  }
  return -1;
}

export async function reloadOverview(): Promise<void> {
  const { projectId } = query.get();
  const [found, list] = await Promise.all([
    call("library.overview", { projectId }),
    call("project.list", { archived: false }),
  ]);
  if (projectId !== query.get().projectId) return;
  overview.set(found);
  projects.set(list.items);
}

/** Regarder ailleurs : la sélection ne suit pas, on ne range jamais ce que l'on ne voit pas. */
export function show(part: Partial<Query>): void {
  const before = query.get();
  groups.set(null);
  query.set({ ...before, ...part });
  if (part.projectId !== undefined && part.projectId !== before.projectId)
    void reloadOverview().catch(fail);
  selection.set(new Set());
  focus.set(0);
  anchor = 0;
  void reloadPhotos().catch(fail);
}

/** Change de lieu : les critères de recherche repartent de zéro, le projet reste. */
export function visit(place: Partial<Query>): void {
  show({ ...EVERYTHING, projectId: query.get().projectId, ...place });
}

export function visitGroups(kind: GroupKind): void {
  selection.set(new Set());
  groups.set(kind);
}

/** Critères ajoutés au lieu que l'on regarde. */
export function narrowed(q: Query): boolean {
  return (
    q.text.trim() !== "" ||
    q.minRating > 0 ||
    q.flags.length > 0 ||
    q.signals.length > 0 ||
    q.mediaType !== null
  );
}

// ── Choisir ──────────────────────────────────────────────────────────────────────────────

async function between(a: number, b: number): Promise<string[]> {
  const [from, to] = [Math.min(a, b), Math.max(a, b)];
  const { items } = listing.get();
  const ids: string[] = [];
  for (let i = from; i <= to; i++) {
    const id = items.get(i)?.assetId;
    if (!id) {
      const limit = Math.min(to - from + 1, MOST);
      return (await call("asset.select", { ...demand(), offset: from, limit })).assetIds;
    }
    ids.push(id);
  }
  return ids;
}

export async function pick(index: number, mode: "one" | "toggle" | "range"): Promise<void> {
  focus.set(index);
  if (mode === "range") {
    selection.set(new Set(await between(anchor, index)));
    return;
  }
  anchor = index;
  const id = listing.get().items.get(index)?.assetId;
  if (!id) return;
  if (mode === "one") selection.set(new Set([id]));
  else
    selection.update((all) => {
      const next = new Set(all);
      if (!next.delete(id)) next.add(id);
      return next;
    });
}

/** « Tout choisir » en route : une action demandée entre-temps l'attend. */
let choosing: Promise<void> | null = null;

export function selectAll(): Promise<void> {
  const now = chooseAll().finally(() => {
    if (choosing === now) choosing = null;
  });
  choosing = now;
  return now;
}

/** Agit sur la sélection telle que l'utilisateur vient de la demander. */
export function withSelection(act: (ids: string[]) => void): void {
  const run = () => act([...selection.get()]);
  if (choosing) void choosing.then(run);
  else run();
}

async function chooseAll(): Promise<void> {
  try {
    const got = await call("asset.select", { ...demand(), offset: 0, limit: MOST });
    selection.set(new Set(got.assetIds));
    if (got.total > MOST) toast(current()("library.first_only", { n: MOST }));
  } catch (e) {
    fail(e);
  }
}

export function selectNone(): void {
  selection.set(new Set());
}

// ── Ranger ───────────────────────────────────────────────────────────────────────────────

/** Rangements que l'on peut annuler, du plus ancien au plus récent. */
const undos: { changes: string[]; text: string }[] = [];
export const undoable = value(false);

export async function undo(which = undos.at(-1)): Promise<void> {
  const at = which ? undos.indexOf(which) : -1;
  if (!which || at < 0) return;
  undos.splice(at, 1);
  undoable.set(undos.length > 0);
  try {
    for (const changeId of which.changes.toReversed()) await call("library.undo", { changeId });
    toast(current()("did.undone", { what: which.text }));
  } catch (e) {
    fail(e);
  }
}

/** Retient de quoi annuler ; l'annonce seulement si le résultat ne se voit pas tout seul. */
function done(receipts: ChangeReceipt[], text: string, loud: boolean): void {
  const changes = receipts.flatMap((r) => (r.changeId ? [r.changeId] : []));
  const entry = { changes, text };
  if (changes.length > 0) {
    undos.push(entry);
    undos.splice(0, undos.length - 50);
    undoable.set(true);
  }
  if (!loud || receipts.every((r) => r.changed === 0)) return;
  const back = { label: "toast.undo" as Key, run: () => void undo(entry) };
  toast(text, "good", changes.length > 0 ? back : null);
}

/** Un changement fait ailleurs qu'ici, qui s'annule comme les autres. */
export function remember(changeId: string | null | undefined, changed: number, text: string): void {
  done([{ changeId: changeId ?? null, changed }], text, true);
}

/** L'écran répond tout de suite ; le cœur confirme. */
function patch(ids: string[], part: Partial<AssetSummary>): void {
  const wanted = new Set(ids);
  listing.update((l) => {
    const items = new Map(l.items);
    for (const [rank, a] of items) if (wanted.has(a.assetId)) items.set(rank, { ...a, ...part });
    return { ...l, items };
  });
}

async function arrange(
  run: () => Promise<ChangeReceipt>,
  say: (n: number) => string,
  loud = true,
): Promise<boolean> {
  try {
    const receipt = await run();
    done([receipt], say(receipt.changed), loud);
    return true;
  } catch (e) {
    fail(e);
    void reloadPhotos().catch(fail);
    return false;
  }
}

/** Donne un style ou une retouche à ces photos, d'un geste que l'on annule d'un geste. */
export async function spread(assetIds: string[], source: SpreadSource): Promise<void> {
  if (assetIds.length === 0) return;
  const t = current();
  try {
    const got = await call("recipe.spread", { source, assetIds });
    done([got], t.count("did.spread", got.changed), true);
    if (got.changed === 0 && got.refused === 0) toast(t("spread.nothing"));
    if (got.limited > 0) {
      const names = [...new Set(got.reduced.map((key) => t.setting(key)))].join(", ");
      const one = assetIds.length === 1;
      toast(one ? t("toast.reduced", { names }) : t.count("toast.limited", got.limited, { names }));
    }
    if (got.refused > 0) toast(t.count("spread.refused", got.refused));
  } catch (e) {
    fail(e);
  }
}

const KEEP = { rating: null, flag: null, note: null };

export function rate(ids: string[], rating: number): void {
  if (ids.length === 0) return;
  patch(ids, { rating });
  const say = (n: number) =>
    rating ? current().count("did.rated", n, { stars: rating }) : current().count("did.unrated", n);
  void arrange(
    () => call("asset.annotate", { ...KEEP, assetIds: ids, rating }),
    say,
    ids.length > 1,
  );
}

const FLAGGED: Record<AssetFlag, Key> = {
  picked: "did.picked",
  rejected: "did.rejected",
  unmarked: "did.unmarked",
};

export function mark(ids: string[], flag: AssetFlag): void {
  if (ids.length === 0) return;
  patch(ids, { flag });
  const say = (n: number) => current().count(FLAGGED[flag], n);
  void arrange(() => call("asset.annotate", { ...KEEP, assetIds: ids, flag }), say, ids.length > 1);
}

export function write(ids: string[], note: string): void {
  const say = (n: number) => current().count("did.noted", n);
  void arrange(() => call("asset.annotate", { ...KEEP, assetIds: ids, note }), say, ids.length > 1);
}

/** Plusieurs étiquettes d'un coup. Au-delà de 32, le cœur les prend en plusieurs fois. */
export async function tagAll(ids: string[], names: string[]): Promise<void> {
  const say = () => current().count("did.tagged_all", names.length);
  for (let i = 0; i < names.length; i += 32) {
    const add = names.slice(i, i + 32);
    const last = i + 32 >= names.length;
    if (!(await arrange(() => call("asset.tags", { assetIds: ids, add, remove: [] }), say, last)))
      return;
  }
}

export function tag(ids: string[], name: string): void {
  const say = (n: number) => current().count("did.tagged", n, { name });
  void arrange(() => call("asset.tags", { assetIds: ids, add: [name], remove: [] }), say);
}

export function untag(ids: string[], tagId: string, name: string): void {
  const say = (n: number) => current().count("did.untagged", n, { name });
  void arrange(() => call("asset.tags", { assetIds: ids, add: [], remove: [tagId] }), say);
}

export function inAlbum(ids: string[], album: Collection, member: boolean): void {
  const { collectionId, name } = album;
  const say = (n: number) =>
    current().count(member ? "did.in_album" : "did.out_album", n, { name });
  void arrange(() => call("asset.collections", { assetIds: ids, collectionId, member }), say);
}

export function inProject(ids: string[], project: Project, member: boolean): void {
  const { projectId, name } = project;
  const say = (n: number) =>
    current().count(member ? "did.in_project" : "did.out_project", n, { name });
  void arrange(() => call("asset.projects", { assetIds: ids, projectId, member }), say);
}

export async function remove(ids: string[]): Promise<void> {
  if (ids.length === 0) return;
  const say = (n: number) => current().count("did.removed", n);
  const gone = new Set(ids);
  const ranks = [...listing.get().items].flatMap(([rank, a]) =>
    gone.has(a.assetId) ? [rank] : [],
  );
  if (!(await arrange(() => call("asset.remove", { assetIds: ids }), say))) return;
  unselect(ids);
  if (groups.get() || ranks.length === 0 || selection.get().size > 0) return;
  // La suivante prend la place : on trie sans relâcher le clavier.
  await reloadPhotos().catch(fail);
  const { total } = listing.get();
  if (total > 0 && selection.get().size === 0)
    await pick(Math.min(...ranks, total - 1), "one").catch(fail);
}

export async function restore(ids: string[]): Promise<void> {
  const say = (n: number) => current().count("did.restored", n);
  if (await arrange(() => call("asset.restore", { assetIds: ids }), say)) unselect(ids);
}

/** Définitif, dans le catalogue seulement. L'écran a demandé confirmation. */
export async function purge(ids: string[]): Promise<void> {
  const say = (n: number) => current().count("did.purged", n);
  if (await arrange(() => call("asset.purge", { assetIds: ids }), say)) unselect(ids);
}

/** Scène telle que l'écran la montre : le cœur refuse si elle a changé depuis. */
const shownScene = (s: Cohort) => ({
  projectId: query.get().projectId,
  cohortId: s.cohortId,
  expectedVersion: s.version,
});

export async function splitScene(s: Cohort, assetIds: string[]): Promise<void> {
  await arrange(
    () => call("cohort.split", { ...shownScene(s), assetIds }),
    () => current()("did.scene_split"),
  );
}

export async function mergeScenes(s: Cohort, other: Cohort): Promise<void> {
  const more = { otherId: other.cohortId, otherVersion: other.version };
  await arrange(
    () => call("cohort.merge", { ...shownScene(s), ...more }),
    () => current()("did.scene_merged"),
  );
}

export async function referTo(s: Cohort, assetId: string): Promise<void> {
  await arrange(
    () => call("cohort.setReference", { ...shownScene(s), assetId }),
    () => current()("did.scene_reference"),
  );
}

export async function dismiss(ids: string[]): Promise<void> {
  await arrange(
    () => call("duplicates.dismiss", { assetIds: ids }),
    () => current()("did.dismissed"),
  );
}

/** Retient la meilleure d'un groupe et écarte les autres : un seul geste, une seule annulation. */
export async function keepOnly(best: string, others: string[]): Promise<void> {
  try {
    const first = { ...KEEP, assetIds: [best], flag: "picked" as const };
    const rest = { ...KEEP, assetIds: others, flag: "rejected" as const };
    const receipts = [await call("asset.annotate", first), await call("asset.annotate", rest)];
    done(receipts, current().count("did.kept_only", others.length), true);
  } catch (e) {
    fail(e);
  }
}

function unselect(ids: string[]): void {
  const gone = new Set(ids);
  selection.update((all) => new Set([...all].filter((id) => !gone.has(id))));
}

export async function revealPhoto(assetId: string): Promise<void> {
  try {
    await call("asset.reveal", { assetId });
  } catch (e) {
    fail(e);
  }
}

// ── Albums et projets ────────────────────────────────────────────────────────────────────

/** Le cœur refuse un nom entouré d'espaces ou vide. */
export function cleanName(text: string): string | null {
  const name = text.trim().replace(/\s+/g, " ").slice(0, 120).trim();
  return name === "" ? null : name;
}

export async function createAlbum(
  name: string,
  criteria: AssetQuery | null,
  ids: string[] = [],
): Promise<Collection | null> {
  try {
    const { projectId } = query.get();
    const album = await call("collection.create", { name, projectId, query: criteria });
    await reloadOverview();
    if (ids.length > 0) inAlbum(ids, album, true);
    else toast(current()("did.album", { name }), "good");
    return album;
  } catch (e) {
    fail(e);
    return null;
  }
}

export async function changeAlbum(
  album: Collection,
  name: string,
  criteria: AssetQuery | null = null,
): Promise<void> {
  try {
    const { collectionId, version } = album;
    await call("collection.update", {
      collectionId,
      expectedVersion: version,
      name,
      query: criteria,
    });
    await Promise.all([reloadOverview(), reloadPhotos()]);
  } catch (e) {
    fail(e);
  }
}

export async function removeAlbum(album: Collection): Promise<void> {
  const { collectionId, version, name } = album;
  const request = { collectionId, expectedVersion: version };
  const gone = await arrange(
    () => call("collection.remove", request),
    () => current()("did.album_removed", { name }),
  );
  if (gone && query.get().collectionId === collectionId) visit({});
}

export async function createProject(name: string): Promise<void> {
  try {
    const { projectId } = await call("project.create", { name, note: "" });
    show({ ...EVERYTHING, projectId });
  } catch (e) {
    fail(e);
  }
}

export async function changeProject(project: Project, name: string): Promise<void> {
  try {
    const { projectId, version, note } = project;
    await call("project.update", { projectId, expectedVersion: version, name, note });
    await reloadOverview();
  } catch (e) {
    fail(e);
  }
}

export async function archiveProject(project: Project, archived: boolean): Promise<void> {
  try {
    const { projectId, version, name } = project;
    const now = await call("project.archive", { projectId, expectedVersion: version, archived });
    if (archived && query.get().projectId === projectId) show(EVERYTHING);
    else await reloadOverview();
    if (archived)
      toast(current()("did.archived", { name }), "good", {
        label: "toast.undo",
        run: () => void archiveProject(now, false),
      });
  } catch (e) {
    fail(e);
  }
}
