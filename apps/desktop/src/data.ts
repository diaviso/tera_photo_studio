/** Photos et travaux connus de la fenêtre. Le cœur fait foi : tout se relit. */

import type { AssetSummary, EventMessage, JobProgress, JobSummary } from "@teraphoto/contracts";
import { call, errorKey, onEvent } from "./api.ts";
import { current } from "./i18n.ts";
import { isOver, status } from "./model.ts";
import { transition } from "./motion.ts";
import { openMemory, previewFailed, previewReady } from "./preview.ts";
import { value } from "./store.ts";

export type Screen = "library" | "studio" | "jobs" | "settings";
export type Tone = "good" | "info" | "bad";
export interface Toast {
  id: number;
  text: string;
  tone: Tone;
  /** Écran où l'on en apprend plus. */
  to: Screen | null;
}

/** L'écran et la photo ouverte survivent à un rechargement de la page. */
const kept = globalThis.sessionStorage;
export const screen = value<Screen>((kept?.getItem("screen") as Screen | null) ?? "library");
export type Tab = "enlarge" | "export" | "info";
export const tab = value<Tab>("enlarge");
export const photos = value<{ items: AssetSummary[]; total: number; loaded: boolean }>({
  items: [],
  total: 0,
  loaded: false,
});
export const selection = value<ReadonlySet<string>>(new Set());
export const opened = value<string | null>(kept?.getItem("opened") ?? null);
screen.subscribe(() => kept?.setItem("screen", screen.get()));
opened.subscribe(() => kept?.setItem("opened", opened.get() ?? ""));
/** Du plus récent au plus ancien. */
export const jobs = value<JobSummary[]>([]);
/** Faux tant que la liste n'a pas été lue : « aucun travail » serait un mensonge. */
export const jobsRead = value(false);
export const progress = value<ReadonlyMap<string, JobProgress>>(new Map());
export const toasts = value<Toast[]>([]);

const PAGE = 200;
let toastNumber = 0;
let cursor: string | null = null;
let jobCursor: string | null = null;
export const moreJobs = value(false);

/** Le message se ferme seul, sauf une erreur : l'écran s'en charge, et attend sous la souris. */
export function toast(message: string, tone: Tone = "info", to: Screen | null = null): void {
  toastNumber += 1;
  const id = toastNumber;
  toasts.update((all) => [...all.slice(-3), { id, text: message, tone, to }]);
}

export function closeToast(id: number): void {
  toasts.update((all) => all.filter((t) => t.id !== id));
}

export function fail(error: unknown): void {
  toast(current().message(errorKey(error)), "bad");
}

export function go(to: Screen): void {
  if (screen.get() !== to) transition(() => screen.set(to));
}

async function page(from: string | null) {
  return call("asset.list", { projectId: null, cursor: from, limit: PAGE });
}

/** Relit autant de photos qu'il y en avait d'affichées. */
export async function reloadPhotos(): Promise<void> {
  const wanted = Math.max(photos.get().items.length, 1);
  const items: AssetSummary[] = [];
  let from: string | null = null;
  let total = 0;
  do {
    const got = await page(from);
    items.push(...got.items);
    total = got.total;
    from = got.nextCursor ?? null;
  } while (from && items.length < wanted);
  cursor = from;
  photos.set({ items, total, loaded: true });
}

let loading = false;
export async function morePhotos(): Promise<void> {
  if (loading || !cursor) return;
  loading = true;
  try {
    const got = await page(cursor);
    cursor = got.nextCursor ?? null;
    photos.update((p) => {
      const known = new Set(p.items.map((a) => a.assetId));
      const fresh = got.items.filter((a) => !known.has(a.assetId));
      return { items: [...p.items, ...fresh], total: got.total, loaded: true };
    });
  } catch (e) {
    fail(e);
  } finally {
    loading = false;
  }
}

/** Toutes les photos, pour « Tout sélectionner ». */
export async function everyPhoto(): Promise<string[]> {
  while (cursor) await morePhotos();
  return photos.get().items.map((a) => a.assetId);
}

export function putJob(job: JobSummary): void {
  jobs.update((all) => {
    const at = all.findIndex((j) => j.jobId === job.jobId);
    if (at < 0 && job.batchId) {
      reloadJobsSoon();
      return all;
    }
    if (at < 0) return [job, ...all];
    // Deux réponses peuvent se croiser : la plus récente l'emporte.
    if ((all[at]?.version ?? 0) > job.version) return all;
    return all.with(at, job);
  });
  if (isOver(job)) {
    progress.update((all) => {
      const next = new Map(all);
      next.delete(job.jobId);
      return next;
    });
  }
}

const ANY = { batchId: null, assetId: null, states: [], limit: PAGE };

/** Une page de travaux, prolongée jusqu'à la fin du lot entamé. */
async function jobPage(from: string | null): Promise<JobSummary[]> {
  const items: JobSummary[] = [];
  let next: string | null = from;
  for (let pages = 0; pages < 25; pages++) {
    const got = await call("queue.list", { ...ANY, cursor: next });
    items.push(...got.items);
    next = got.nextCursor ?? null;
    if (!next || !items.at(-1)?.batchId) break;
  }
  jobCursor = next;
  moreJobs.set(next !== null);
  return items;
}

export async function reloadJobs(): Promise<void> {
  jobs.set(await jobPage(null));
  jobsRead.set(true);
}

export async function olderJobs(): Promise<void> {
  if (!jobCursor) return;
  const items = await jobPage(jobCursor);
  const known = new Set(jobs.get().map((j) => j.jobId));
  jobs.update((all) => [...all, ...items.filter((j) => !known.has(j.jobId))]);
}

/** Attend la fin d'un travail lancé depuis un panneau. */
export function finished(jobId: string): Promise<JobSummary> {
  return new Promise((resolve) => {
    const look = () => {
      const job = jobs.get().find((j) => j.jobId === jobId);
      if (job && isOver(job)) {
        stop();
        resolve(job);
      }
    };
    const stop = jobs.subscribe(look);
    void refreshJob(jobId).then(look);
  });
}

export async function refreshJob(jobId: string): Promise<void> {
  try {
    const job = await call("queue.get", { jobId });
    const before = jobs.get().find((j) => j.jobId === jobId);
    putJob(job);
    const ended = isOver(job) && !(before && isOver(before));
    if (ended && job.kind === "import") announceImport(job);
    else if (ended && job.state !== "cancelled") announceEnd(job);
    if (job.state === "completed" && job.kind === "upscale" && job.artifact) {
      const { size } = job.artifact;
      photos.update((p) => ({
        ...p,
        items: p.items.map((a) => (a.assetId === job.assetId ? { ...a, enlargedTo: size } : a)),
      }));
    }
  } catch (e) {
    fail(e);
  }
}

function announceImport(job: JobSummary): void {
  const t = current();
  const report = job.report;
  if (!report || job.state === "cancelled") return;
  if (report.succeeded > 0) toast(t.count("toast.imported", report.succeeded), "good");
  else if (job.state === "completed") toast(t("toast.nothing_new"));
  if (report.items.length > 0) {
    const tone = job.state === "failed" ? "bad" : "info";
    toast(t.count("toast.import_notes", report.items.length), tone, "jobs");
  }
}

/** Exports dont le résultat s'affiche déjà sous les yeux de l'utilisateur. */
export const watched = new Set<string>();

/** Un travail se termine alors qu'on regarde ailleurs : le dire, une fois par lot. */
function announceEnd(job: JobSummary): void {
  const t = current();
  const here = screen.get();
  if (here === "jobs" || watched.has(job.jobId)) return;
  const mates = job.batchId ? jobs.get().filter((j) => j.batchId === job.batchId) : [job];
  if (!mates.every(isOver)) return;
  const now = status({ id: job.jobId, jobs: mates }, new Map());
  const tone = now.failed > 0 ? "bad" : "good";
  const report = t.report(job.kind, now);
  if (job.kind === "export") toast(t("toast.export", { report }), tone, "jobs");
  else if (mates.length > 1) toast(t("toast.batch", { n: mates.length, report }), tone, "jobs");
  else if (here !== "studio" || opened.get() !== job.assetId)
    toast(t(now.failed > 0 ? "toast.enlarge_failed" : "toast.enlarged"), tone, "jobs");
}

/** Regroupe les demandes rapprochées : un import de 500 photos ne relit pas 500 fois. */
function calm(run: () => Promise<void>): () => void {
  let waiting = false;
  return () => {
    if (waiting) return;
    waiting = true;
    setTimeout(() => {
      waiting = false;
      run().catch(fail);
    }, 250);
  };
}

const reloadPhotosSoon = calm(reloadPhotos);
const reloadJobsSoon = calm(reloadJobs);

let sequence = 0;
function receive(message: EventMessage): void {
  const lost = sequence > 0 && message.seq !== sequence + 1;
  sequence = message.seq;
  const { event, payload } = message.body;
  switch (event) {
    case "job.progress":
      progress.update((all) => new Map(all).set(payload.jobId, payload));
      break;
    case "job.state":
      void refreshJob(payload.jobId);
      break;
    case "catalog.changed":
      reloadPhotosSoon();
      break;
    case "preview.ready":
      previewReady(payload);
      break;
    case "preview.error":
      previewFailed(payload);
      break;
    case "storage.warning": {
      const t = current();
      toast(t("toast.storage", { n: t.bytes(payload.requiredBytes) }), "bad");
      break;
    }
  }
  if (lost) {
    toast(current()("toast.lost"));
    reloadPhotosSoon();
    reloadJobsSoon();
  }
}

export async function start(): Promise<void> {
  onEvent(receive);
  void openMemory();
  await Promise.all([reloadPhotos(), reloadJobs()]).catch(fail);
}

export async function importFrom(purpose: "import_files" | "import_folder"): Promise<void> {
  try {
    const { grants } = await call("picker.open", { purpose, multiple: true });
    if (grants.length === 0) return;
    const grantIds = grants.map((g) => g.grantId);
    const recursive = purpose === "import_folder";
    const { jobId } = await call("asset.import", { grantIds, projectId: null, recursive });
    await refreshJob(jobId);
  } catch (e) {
    fail(e);
  }
}

/** Ouvre une photo : sa vignette grandit jusqu'au Studio. */
export function openPhoto(assetId: string): void {
  opened.set(assetId);
  go("studio");
}
