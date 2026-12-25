/** Travaux regroupés et résumés pour l'écran : purs calculs. */

import type { JobKind, JobPhase, JobProgress, JobSummary } from "@teraphoto/contracts";

export interface Group {
  id: string;
  jobs: JobSummary[];
}

/** `needs_reconciliation` : terminé pour nous, incertain chez le service. */
const OVER = ["completed", "needs_review", "cancelled", "failed", "needs_reconciliation"];

export function isOver(job: JobSummary): boolean {
  return OVER.includes(job.state);
}

/** Un lot tient sur une carte ; un lot coupé par la pagination attend la suite. */
export function group(all: JobSummary[], more = false): Group[] {
  const groups: Group[] = [];
  const known = new Map<string, Group>();
  for (const job of all) {
    const id = job.batchId ?? job.jobId;
    const found = known.get(id);
    if (found) found.jobs.push(job);
    else {
      const fresh = { id, jobs: [job] };
      known.set(id, fresh);
      groups.push(fresh);
    }
  }
  return more && groups.length > 1 && groups.at(-1)?.jobs[0]?.batchId
    ? groups.slice(0, -1)
    : groups;
}

/** Étapes réelles de chaque travail, dans l'ordre. */
export const PHASES: Record<JobKind, JobPhase[]> = {
  import: ["decode"],
  upscale: ["decode", "process", "check"],
  develop: ["decode", "process", "check"],
  export: ["encode", "check", "publish"],
  analyze: ["decode"],
  relink: ["prepare", "check"],
  people: ["process"],
  sheet: ["decode", "encode", "publish"],
  remote: ["send", "wait", "receive", "compose", "check"],
  benchmark: ["process"],
};

/** Travaux qui portent sur des photos à compter, et non sur une seule. */
export function counted(kind: JobKind): boolean {
  return ["import", "analyze", "people", "relink", "sheet"].includes(kind);
}

export interface Status {
  kind: JobKind;
  /** Photos ou fichiers du groupe. */
  total: number;
  over: number;
  active: boolean;
  running: JobSummary | null;
  phase: JobPhase | null;
  /** Avancement de l'ensemble, de 0 à 1 ; `null` s'il n'est pas mesurable. */
  part: number | null;
  succeeded: number;
  skipped: number;
  cancelled: number;
  failed: number;
  /** Résultats qui attendent l'avis de l'utilisateur. */
  review: number;
}

export function status(group: Group, steps: ReadonlyMap<string, JobProgress>): Status {
  const { jobs } = group;
  const first = jobs[0];
  const count = (state: string) => jobs.filter((j) => j.state === state).length;
  const left = jobs.filter((j) => !isOver(j));
  const running = left.find((j) => steps.has(j.jobId)) ?? left.at(-1) ?? null;
  const step = running ? steps.get(running.jobId) : undefined;
  const inside = step?.done != null && step.total ? Math.min(step.done / step.total, 1) : null;
  const kind = first?.kind ?? "import";
  const report = first?.report;
  let total = jobs.length;
  let over = total - left.length;
  let part = inside;
  if (jobs.length === 1 && counted(kind) && step?.total) {
    total = step.total;
    over = step.done ?? 0;
  } else if (jobs.length > 1) {
    part = (over + weight(kind, step?.phase, inside)) / total;
  } else if (kind === "upscale" || kind === "develop") {
    part = step ? weight(kind, step.phase, inside) : null;
  }
  const single = jobs.length === 1 && report;
  return {
    kind,
    total,
    over,
    active: left.length > 0,
    running,
    phase: step?.phase ?? null,
    part,
    succeeded: single ? report.succeeded : count("completed"),
    skipped: single ? report.skipped : 0,
    cancelled: count("cancelled"),
    failed: single ? report.failed : count("failed"),
    review: count("needs_review") + count("needs_reconciliation"),
  };
}

/** Part d'un travail déjà faite : ses étapes comptent autant l'une que l'autre. */
function weight(kind: JobKind, phase: JobPhase | undefined, inside: number | null): number {
  const phases = PHASES[kind];
  const at = phase ? phases.indexOf(phase) : -1;
  return at < 0 ? 0 : (at + (inside ?? 0)) / phases.length;
}

/** Temps restant d'un lot, d'après le rythme réellement observé. */
export class Pace {
  #start: { at: number; over: number } | null = null;

  left(over: number, total: number, now: number): number | null {
    if (!this.#start || over < this.#start.over) this.#start = { at: now, over };
    const done = over - this.#start.over;
    // Moins de trois photos mesurées : mieux vaut se taire.
    return done < 3 ? null : ((now - this.#start.at) / done) * (total - over);
  }
}
