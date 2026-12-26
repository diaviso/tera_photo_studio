import type { JobSummary, QueueScope } from "@teraphoto/contracts";
import { memo, useRef, useState } from "react";
import { call } from "../api.ts";
import { jobs, jobsRead, moreJobs, olderJobs, progress, putJob } from "../data.ts";
import { codeKey, type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { counted, type Group, group, isOver, Pace, status } from "../model.ts";
import { goSettings, openPhoto, tab } from "../nav.ts";
import { fail } from "../notices.ts";
import { ExportPanel } from "../panels/export.tsx";
import { useStore } from "../store.ts";
import { Bar, Button, Done, Empty, IconButton, PhotoName, Ring, Segments, Steps } from "../ui.tsx";
import { BatchFacts } from "./batch_report.tsx";

const STATES: string[] = [
  "queued",
  "running",
  "qc",
  "completed",
  "needs_review",
  "cancel_requested",
  "pause_requested",
  "paused",
  "cancelled",
  "retry_wait",
  "failed",
  "needs_reconciliation",
];

/** Un envoi payant ne se relance pas : seul un ennui d'ici se rattrape. */
const OURS = ["INTERNAL", "OUT_OF_SPACE", "ENGINE_UNAVAILABLE", "RATE_LIMIT"];
const redoable = (j: JobSummary) =>
  j.kind === "remote"
    ? j.state === "failed" && OURS.includes(j.errorCode ?? "")
    : j.state === "failed" || j.state === "cancelled";

function stateKey(state: string): Key {
  return STATES.includes(state) ? (`state.${state}` as Key) : "state.other";
}

async function change(kind: "queue.cancel" | "queue.retry", job: JobSummary): Promise<void> {
  const request = { jobId: job.jobId, expectedVersion: job.version };
  try {
    putJob(await call(kind, request));
  } catch {
    // L'état a pu avancer entre l'affichage et le clic : un seul nouvel essai.
    const now = await call("queue.get", { jobId: job.jobId });
    putJob(now);
    if (kind === "queue.cancel" && isOver(now)) return;
    putJob(await call(kind, { ...request, expectedVersion: now.version }));
  }
}

async function changeAll(kind: "queue.cancel" | "queue.retry", list: JobSummary[]) {
  try {
    // Les derniers d'abord : aucun nouveau travail ne démarre pendant l'annulation.
    for (const job of list) await change(kind, job);
  } catch (e) {
    fail(e);
  }
}

/** Demandes au cœur, qui annonce lui-même chaque travail changé. */
async function ask(request: () => Promise<unknown>): Promise<void> {
  try {
    await request();
  } catch (e) {
    fail(e);
  }
}

function scopeOf({ jobs: [first] }: Group): QueueScope {
  if (first?.batchId) return { kind: "batch", batchId: first.batchId };
  return { kind: "job", jobId: first?.jobId ?? "", expectedVersion: first?.version ?? 0 };
}

/** Une case par photo, dans l'ordre : on voit le lot se remplir. */
const Mosaic = memo(function Mosaic({ states, label }: { states: string; label: string }) {
  return (
    <div className="mosaic" role="img" aria-label={label}>
      {states.split(" ").map((s, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: la place dans le lot est l'identité.
        <i key={i} data-state={s} />
      ))}
    </div>
  );
});

function Card(props: { group: Group; crowded: boolean; onExport: (ids: string[]) => void }) {
  const t = useText();
  const steps = useStore(progress);
  const pace = useRef(new Pace());
  const [open, setOpen] = useState(false);
  const list = props.group.jobs;
  const first = list[0];
  if (!first) return null;
  const now = status(props.group, steps);
  const scope = scopeOf(props.group);
  const waits = (j: JobSummary) => j.state === "queued" || j.state === "retry_wait";
  const paused = list.some((j) => j.state === "paused" || j.state === "pause_requested");
  const held = paused && !list.some((j) => waits(j) || ["running", "qc"].includes(j.state));
  const pausable = !counted(first.kind) || first.kind === "import";
  const batch = list.length > 1;
  const { kind, active, running } = now;
  const step = running ? steps.get(running.jobId) : undefined;
  const inside = step?.done != null && step.total ? step.done / step.total : null;
  const left = held
    ? null
    : batch
      ? active && pace.current.left(now.over, now.total, Date.now())
      : (step?.etaMs ?? null);
  const cancellable = list.filter((j) => !isOver(j) && j.state !== "cancel_requested");
  const redo = list.filter(redoable);
  const failures = list.filter((j) => j.state === "failed");
  const results = list.flatMap((j) =>
    j.state === "completed" && j.artifact ? [j.artifact.artifactId] : [],
  );
  const took =
    Math.max(...list.map((j) => Date.parse(j.updatedAt))) -
    Math.min(...list.map((j) => Date.parse(j.createdAt)));
  /** Résultats à regarder, le plus ancien d'abord. */
  const waiting = list.filter((j) => j.state === "needs_review").toReversed();
  const good = !active && now.failed === 0 && now.cancelled === 0 && now.review === 0;
  const { report } = first;
  const state = held
    ? t("jobs.held", { done: now.over, total: now.total })
    : active
      ? batch
        ? t("jobs.progress", { done: now.over, total: now.total })
        : t(stateKey(first.state))
      : batch || report
        ? t.report(kind, now)
        : t(stateKey(first.state));
  return (
    <li
      className="card"
      data-id="job"
      data-kind={kind}
      data-hue={kind}
      data-active={active && !held}
      data-held={held}
      data-good={good}
    >
      <div className="card-mark">
        {active ? (
          <Ring part={now.part} hue={kind}>
            {now.part === null ? <Icon name={kind} /> : `${Math.floor(now.part * 100)}`}
          </Ring>
        ) : good ? (
          <Done hue={kind} />
        ) : (
          <span
            className="badge-icon large"
            data-bad={now.failed > 0}
            data-waiting={now.review > 0}
          >
            <Icon
              name={
                now.failed > 0 || first.state === "needs_reconciliation"
                  ? "warning"
                  : now.review > 0
                    ? "people"
                    : kind
              }
            />
          </span>
        )}
      </div>
      <div className="card-body">
        <div className="row">
          <h2>
            {batch ? t("jobs.batch", { n: list.length }) : t(`jobs.${kind}`)}
            {!batch && first.assetId && (
              <button
                type="button"
                className="link ellipsis"
                onClick={() => openPhoto(first.assetId ?? "")}
              >
                <PhotoName assetId={first.assetId} />
              </button>
            )}
          </h2>
          <span className="spring" />
          <time className="muted" dateTime={first.createdAt}>
            {new Date(first.createdAt).toLocaleString(t.language, {
              dateStyle: "short",
              timeStyle: "short",
            })}
          </time>
        </div>
        <p className="muted">
          <span data-id="job-state">{state}</span>
          {!active && now.succeeded > 0 && ` · ${t("jobs.took", { time: t.duration(took) })}`}
          {active && left ? ` · ${t("activity.left", { time: t.duration(left) })}` : ""}
        </p>
        {active && (
          <>
            <Bar part={now.part} label={t(`jobs.${kind}`)} />
            {/* Toujours là : entre deux photos, les boutons du dessous ne bougent pas. */}
            {!counted(kind) && <Steps kind={kind} phase={now.phase} part={inside} />}
            {batch && (
              <p className="note ellipsis job-photo">
                {running?.assetId && <PhotoName assetId={running.assetId} />}
              </p>
            )}
          </>
        )}
        {batch && (
          <Mosaic
            label={t("jobs.mosaic")}
            states={list
              .toReversed()
              .map((j) =>
                isOver(j) || j.state === "paused" ? j.state : steps.has(j.jobId) ? "now" : "next",
              )
              .join(" ")}
          />
        )}
        {!batch &&
          ["failed", "needs_reconciliation"].includes(first.state) &&
          !report?.items.length && <p className="problem">{t(codeKey(first.errorCode))}</p>}
        {report && report.items.length > 0 && (
          <details>
            <summary>{t("jobs.notes", { n: report.items.length })}</summary>
            <ul className="notes">
              {report.items.map((i, n) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: liste figée, noms parfois répétés.
                <li key={n}>
                  <strong>{i.name}</strong> : {t.message(i.reasonKey)}
                </li>
              ))}
            </ul>
          </details>
        )}
        {batch && failures.length > 0 && (
          <details>
            <summary>{t("jobs.notes", { n: failures.length })}</summary>
            <ul className="notes">
              {failures.slice(0, 200).map((j) => (
                <li key={j.jobId}>
                  <strong>
                    <PhotoName assetId={j.assetId ?? null} />
                  </strong>
                  {" : "}
                  {t(codeKey(j.errorCode))}
                </li>
              ))}
            </ul>
          </details>
        )}
        {open && first.batchId && (
          <BatchFacts batchId={first.batchId} version={list.reduce((n, j) => n + j.version, 0)} />
        )}
        <div className="row actions">
          {paused ? (
            <Button
              icon="play"
              id="job-resume"
              onClick={() => ask(() => call("queue.resume", { scope }))}
            >
              {t("jobs.resume")}
            </Button>
          ) : (
            pausable &&
            cancellable.length > 0 && (
              <Button
                icon="pause"
                id="job-pause"
                onClick={() => ask(() => call("queue.pause", { scope }))}
              >
                {t("jobs.pause")}
              </Button>
            )
          )}
          {list.some(waits) && props.crowded && (
            <Button
              icon="up"
              id="job-first"
              onClick={() => ask(() => call("queue.reprioritize", { scope, first: true }))}
            >
              {t("jobs.first")}
            </Button>
          )}
          {!active && batch && first.batchId && (
            <Button icon="info" id="job-report" onClick={() => setOpen(!open)}>
              {t(open ? "jobs.report_close" : "jobs.report")}
            </Button>
          )}
          {cancellable.length > 0 && (
            <Button
              id="job-cancel"
              icon="close"
              onClick={() => changeAll("queue.cancel", cancellable)}
            >
              {t("jobs.cancel")}
            </Button>
          )}
          {!active && redo.length > 0 && (
            <Button id="job-retry" onClick={() => changeAll("queue.retry", redo)}>
              {t("jobs.retry")}
            </Button>
          )}
          {first.state === "needs_reconciliation" && (
            <Button id="job-look" icon="remote" onClick={() => goSettings("services")}>
              {t("jobs.look_there")}
            </Button>
          )}
          {waiting[0]?.assetId && (
            <Button
              id="review-results"
              icon="shield"
              onClick={() => {
                tab.set("enlarge");
                openPhoto(waiting[0]?.assetId ?? "");
              }}
            >
              {waiting.length > 1 ? t("jobs.review_many", { n: waiting.length }) : t("jobs.review")}
            </Button>
          )}
          {!active && results.length > 0 && (
            <Button
              id="export-results"
              icon="export"
              hue="export"
              onClick={() => props.onExport(results)}
            >
              {t.count("jobs.export_results", results.length)}
            </Button>
          )}
        </div>
      </div>
    </li>
  );
}

type Filter = "all" | "active" | "over";

export function Jobs() {
  const t = useText();
  const more = useStore(moreJobs);
  const all = group(useStore(jobs), more);
  const [filter, setFilter] = useState<Filter>("all");
  const [exporting, setExporting] = useState<string[] | null>(null);
  const read = useStore(jobsRead);
  if (all.length === 0 && !read) return <div aria-busy="true" />;
  if (all.length === 0)
    return <Empty icon="jobs" title={t("jobs.empty")} text={t("jobs.empty_text")} />;
  const working = all.filter((g) => !g.jobs.every(isOver));
  const asleep = (j: JobSummary) => isOver(j) || j.state === "paused";
  const sleeping = working.length > 0 && working.every((g) => g.jobs.every(asleep));
  const groups = all.filter(
    (g) => filter === "all" || g.jobs.every(isOver) === (filter === "over"),
  );
  return (
    <div className={exporting ? "with-panel" : "with-panel alone"}>
      <div className="main scroll">
        <header className="toolbar">
          <h1>{t("nav.jobs")}</h1>
          <span className="spring" />
          {working.length > 1 && (
            <Button
              icon={sleeping ? "play" : "pause"}
              id="jobs-pause-all"
              onClick={() =>
                ask(() =>
                  call(sleeping ? "queue.resume" : "queue.pause", { scope: { kind: "all" } }),
                )
              }
            >
              {t(sleeping ? "jobs.resume_all" : "jobs.pause_all")}
            </Button>
          )}
          <Segments<Filter>
            label={t("jobs.filter")}
            value={filter}
            onChange={setFilter}
            options={[
              { value: "all", label: t("jobs.all") },
              { value: "active", label: t("jobs.active") },
              { value: "over", label: t("jobs.over") },
            ]}
          />
        </header>
        {groups.length === 0 && <p className="note padded">{t("jobs.none_here")}</p>}
        <ul className="job-list" aria-label={t("jobs.list")}>
          {groups.map((g) => (
            <Card key={g.id} group={g} crowded={working.length > 1} onExport={setExporting} />
          ))}
        </ul>
        {more && (
          <div className="padded">
            <Button onClick={() => olderJobs().catch(fail)}>{t("jobs.more")}</Button>
          </div>
        )}
      </div>
      {exporting && (
        <aside className="side">
          <div className="row end">
            <IconButton
              label={t("jobs.close_panel")}
              icon="close"
              onClick={() => setExporting(null)}
            />
          </div>
          <div className="side-body">
            <ExportPanel key={exporting.join()} artifactIds={exporting} />
          </div>
        </aside>
      )}
    </div>
  );
}
