/** Travaux et événements du cœur. Le cœur fait foi : tout se relit. */

import type {
  EventMessage,
  JobKind,
  JobProgress,
  JobSummary,
  ModelStateChanged,
} from "@teraphoto/contracts";
import { call, onEvent } from "./api.ts";
import { codeKey, current, type Key } from "./i18n.ts";
import { overview, query, reloadOverview, reloadPhotos, revision } from "./library.ts";
import { isOver, status } from "./model.ts";
import { go, opened, screen } from "./nav.ts";
import { fail, toast } from "./notices.ts";
import { openMemory, previewFailed, previewReady } from "./preview.ts";
import { reloadServices, sentAt } from "./services.ts";
import { settings } from "./settings.ts";
import { value } from "./store.ts";

/** Du plus récent au plus ancien. */
export const jobs = value<JobSummary[]>([]);
/** Faux tant que la liste n'a pas été lue : « aucun travail » serait un mensonge. */
export const jobsRead = value(false);
export const progress = value<ReadonlyMap<string, JobProgress>>(new Map());

const PAGE = 200;
let jobCursor: string | null = null;
export const moreJobs = value(false);

const see = { label: "toast.see", run: () => go("jobs") } as const;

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

/** Attend la fin de travaux lancés depuis un panneau ; rend leur dernier état. */
export function allFinished(jobIds: string[]): Promise<JobSummary[]> {
  const wanted = new Set(jobIds);
  return new Promise((resolve) => {
    const look = () => {
      const mine = jobs.get().filter((j) => wanted.has(j.jobId));
      if (mine.length < wanted.size || !mine.every(isOver)) return;
      stop();
      resolve(mine);
    };
    const stop = jobs.subscribe(look);
    void reloadJobs().then(look).catch(fail);
  });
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
    if (ended && job.kind === "remote") {
      sentAt.update((n) => n + 1);
      void reloadServices().catch(fail);
    }
    if (ended && job.kind === "import") announceImport(job);
    else if (ended && job.kind === "analyze") announceAnalysis(job);
    else if (ended && job.kind === "people") announcePeople(job);
    else if (ended && job.kind === "relink") announceSearch(job);
    else if (ended && job.state !== "cancelled") announceEnd(job);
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
    toast(t.count("toast.import_notes", report.items.length), tone, see);
  }
}

/** L'analyse d'après import se fait en silence ; celle que l'on demande s'annonce. */
export const awaited = new Set<string>();

function announceAnalysis(job: JobSummary): void {
  if (!awaited.delete(job.jobId) || job.state === "cancelled") return;
  const t = current();
  const found = overview.get()?.counts.toCheck ?? 0;
  toast(t.count("toast.analyzed", job.report?.succeeded ?? 0), "good");
  if (found > 0) toast(t.count("toast.to_check", found));
}

/** La recherche d'après import se tait aussi, sauf si elle n'a pas pu se faire. */
function announcePeople(job: JobSummary): void {
  const asked = awaited.delete(job.jobId);
  const t = current();
  if (job.state === "failed") toast(t(codeKey(job.errorCode)), "bad", see);
  else if (asked && job.state === "completed")
    toast(t.count("toast.looked", job.report?.succeeded ?? 0), "good");
}

function announceSearch(job: JobSummary): void {
  const { report } = job;
  if (!report || job.state === "cancelled") return;
  const t = current();
  if (report.succeeded > 0) toast(t.count("toast.found", report.succeeded), "good", see);
  else toast(t("toast.not_found"), "info", see);
}

/** Exports dont le résultat s'affiche déjà sous les yeux de l'utilisateur. */
export const watched = new Set<string>();

const FAILED: Partial<Record<JobKind, Key>> = { develop: "toast.develop_failed" };

/** Un travail se termine alors qu'on regarde ailleurs : le dire, une fois par lot. */
function announceEnd(job: JobSummary): void {
  const t = current();
  const here = screen.get();
  // La mesure s'affiche là où elle a été demandée.
  if (job.kind === "benchmark" || here === "jobs" || watched.has(job.jobId)) return;
  if (job.kind === "remote") {
    const lost = job.state === "needs_reconciliation";
    if (lost) toast(t("toast.remote_unknown"), "bad", see);
    else if (job.state === "failed") toast(t("toast.remote_failed"), "bad", see);
    else toast(t("toast.remote_done"), "good");
    return;
  }
  const mates = job.batchId ? jobs.get().filter((j) => j.batchId === job.batchId) : [job];
  if (!mates.every(isOver)) return;
  const now = status({ id: job.jobId, jobs: mates }, new Map());
  const tone = now.failed > 0 ? "bad" : now.review > 0 ? "info" : "good";
  // Une photo préparée pour l'export : c'est l'export qui s'annonce.
  if (job.kind === "develop" && now.failed === 0) return;
  const report = t.report(job.kind, now);
  if (job.kind === "export") toast(t("toast.export", { report }), tone, see);
  else if (mates.length > 1) toast(t("toast.batch", { n: mates.length, report }), tone, see);
  else if (now.review > 0) toast(t.count("toast.review_some", now.review), tone, see);
  else if (here !== "studio" || opened.get() !== job.assetId)
    toast(
      t(now.failed > 0 ? (FAILED[job.kind] ?? "toast.enlarge_failed") : "toast.enlarged"),
      tone,
      see,
    );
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

const reloadLibrarySoon = calm(async () => {
  revision.update((n) => n + 1);
  await Promise.all([reloadPhotos(), reloadOverview()]);
});
const reloadProjectsSoon = calm(reloadOverview);
const reloadJobsSoon = calm(reloadJobs);

/** Installations de modèles en cours : octets reçus, jamais un pourcentage estimé. */
export const downloads = value<ReadonlyMap<string, ModelStateChanged>>(new Map());
/** Change quand la liste des modèles est à relire. */
export const modelsAt = value(0);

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
      if (payload.scope === "projects") reloadProjectsSoon();
      else reloadLibrarySoon();
      break;
    case "preview.ready":
      previewReady(payload);
      break;
    case "preview.error":
      previewFailed(payload);
      break;
    case "model.state": {
      const { model } = payload;
      downloads.update((all) => new Map(all).set(`${model.modelId} ${model.release}`, payload));
      if (!["downloading", "queued"].includes(payload.state)) modelsAt.update((n) => n + 1);
      break;
    }
    case "storage.warning": {
      const t = current();
      toast(t("toast.storage", { n: t.bytes(payload.requiredBytes) }), "bad");
      break;
    }
  }
  if (lost) {
    toast(current()("toast.lost"));
    reloadLibrarySoon();
    reloadJobsSoon();
  }
}

export async function start(): Promise<void> {
  onEvent(receive);
  void openMemory();
  void reloadServices().catch(fail);
  // Un autre tri, choisi ici ou dans les réglages : la liste se relit.
  let sorted = JSON.stringify([settings.get().library.sort, settings.get().library.descending]);
  settings.subscribe(() => {
    const now = JSON.stringify([settings.get().library.sort, settings.get().library.descending]);
    if (now === sorted) return;
    sorted = now;
    void reloadPhotos().catch(fail);
  });
  await Promise.all([reloadPhotos(), reloadOverview(), reloadJobs()]).catch(fail);
}

export async function importFrom(purpose: "import_files" | "import_folder"): Promise<void> {
  try {
    const { grants } = await call("picker.open", { purpose, multiple: true });
    if (grants.length === 0) return;
    const { jobId } = await call("asset.import", {
      grantIds: grants.map((g) => g.grantId),
      projectId: query.get().projectId ?? null,
      recursive: purpose === "import_folder" && settings.get().library.subfolders,
    });
    await refreshJob(jobId);
  } catch (e) {
    fail(e);
  }
}

/** Cherche des originaux déplacés dans les dossiers que l'utilisateur désigne. */
export async function searchOriginals(assetIds: string[]): Promise<void> {
  try {
    const ask = { purpose: "search_folder", multiple: true } as const;
    const { grants } = await call("picker.open", ask);
    if (grants.length === 0) return;
    const grantIds = grants.map((g) => g.grantId);
    const { jobId } = await call("asset.relink", { grantIds, assetIds });
    await refreshJob(jobId);
  } catch (e) {
    fail(e);
  }
}

export async function analyze(assetIds: string[]): Promise<void> {
  try {
    const { jobId } = await call("asset.analyze", { assetIds });
    awaited.add(jobId);
    await refreshJob(jobId);
  } catch (e) {
    fail(e);
  }
}
