import type { ExportSummary, JobSummary, RenditionSpec } from "@teraphoto/contracts";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { call, errorKey } from "../api.ts";
import { fail, finished, jobs, progress, refreshJob, watched } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { still } from "../motion.ts";
import { useStore, value } from "../store.ts";
import { Button, Done, Field, Panel, Segments, Steps } from "../ui.tsx";

interface Choices {
  format: "jpeg" | "png";
  quality: number;
  color: "srgb" | "display_p3";
  depth: 8 | 16;
  metadata: "without_gps" | "none" | "all";
  collision: "rename" | "skip";
}

const USUAL: Choices = {
  format: "jpeg",
  quality: 92,
  color: "srgb",
  depth: 8,
  metadata: "without_gps",
  collision: "rename",
};
const SAVED = "export";

function saved(): Choices {
  try {
    const found = JSON.parse(localStorage.getItem(SAVED) ?? "{}");
    const choices = { ...USUAL };
    const valid: Record<string, readonly unknown[]> = {
      format: ["jpeg", "png"],
      color: ["srgb", "display_p3"],
      depth: [8, 16],
      metadata: ["without_gps", "none", "all"],
      collision: ["rename", "skip"],
    };
    for (const [name, allowed] of Object.entries(valid)) {
      if (allowed.includes(found[name])) Object.assign(choices, { [name]: found[name] });
    }
    const q = found.quality;
    if (Number.isInteger(q) && q >= 60 && q <= 100) choices.quality = q;
    return choices;
  } catch {
    return USUAL;
  }
}

const choices = value<Choices>(saved());
/** Dossier choisi, valable tant que l'application reste ouverte. */
const destination = value<{ grantId: string; name: string } | null>(null);

function Select<T extends string | number>(props: {
  label: string;
  value: T;
  options: [T, Key][];
  onChange: (value: T) => void;
}) {
  const t = useText();
  return (
    <Field label={props.label}>
      {(id) => (
        <select
          id={id}
          className="input"
          value={props.value}
          onChange={(e) => {
            const chosen = props.options.find(([v]) => String(v) === e.target.value);
            if (chosen) props.onChange(chosen[0]);
          }}
        >
          {props.options.map(([v, key]) => (
            <option key={v} value={v}>
              {t(key)}
            </option>
          ))}
        </select>
      )}
    </Field>
  );
}

export function ExportPanel(props: { artifactIds: string[]; onEnlarge?: () => void }) {
  const { artifactIds, onEnlarge } = props;
  const t = useText();
  const c = useStore(choices);
  const folder = useStore(destination);
  const [job, setJob] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [done, setDone] = useState<{ job: JobSummary; file: ExportSummary | null } | null>(null);
  const outcome = useRef<HTMLDivElement>(null);
  const known = useStore(jobs).find((j) => j.jobId === job);
  const step = useStore(progress).get(job ?? "");

  // Tant que ce panneau est ouvert, il annonce lui-même la fin de son export.
  useEffect(() => {
    if (!job) return;
    watched.add(job);
    return () => {
      watched.delete(job);
    };
  }, [job]);

  const change = (part: Partial<Choices>) => {
    choices.update((all) => ({ ...all, ...part }));
    localStorage.setItem(SAVED, JSON.stringify(choices.get()));
  };

  const choose = async () => {
    try {
      const { grants } = await call("picker.open", { purpose: "export_folder", multiple: false });
      const grant = grants[0];
      if (grant) destination.set({ grantId: grant.grantId, name: grant.displayName });
    } catch (e) {
      fail(e);
    }
  };

  const start = async () => {
    if (!folder) return;
    const jpeg = c.format === "jpeg";
    const rendition: RenditionSpec = {
      dimension: null,
      upscaleOnly: true,
      format: c.format,
      bitDepth: jpeg ? 8 : c.depth,
      quality: jpeg ? c.quality : null,
      color: { kind: c.color },
      metadata: c.metadata,
      watermarkId: null,
    };
    setStarting(true);
    setDone(null);
    try {
      const plan = await call("export.plan", {
        artifactIds,
        renditions: [rendition],
        destinationGrantId: folder.grantId,
        nameTemplate: "{stem}_{width}x{height}",
      });
      const { planId, planHash } = plan;
      const started = await call("export.start", { planId, planHash, collision: c.collision });
      setJob(started.jobId);
      setStarting(false);
      await refreshJob(started.jobId);
      const end = await finished(started.jobId);
      const list = { jobId: started.jobId, cursor: null, limit: 200 };
      const files = (await call("export.list", list)).items;
      setDone({ job: end, file: files.find((f) => f.state === "published") ?? null });
    } catch (e) {
      if (errorKey(e) === "errors.grant_expired") destination.set(null);
      fail(e);
    } finally {
      setStarting(false);
      setJob(null);
    }
  };

  const reveal = async (exportId: string) => {
    try {
      await call("export.reveal", { exportId });
    } catch (e) {
      fail(e);
    }
  };

  // La suite s'affiche sous le bouton : elle vient à l'écran d'elle-même.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `job` et `done` signalent la suite.
  useEffect(() => {
    outcome.current?.scrollIntoView({ block: "nearest", behavior: still() ? "auto" : "smooth" });
  }, [job, done]);

  const busy = starting || job !== null;
  const many = artifactIds.length > 1;
  const report = done?.job.report;
  return (
    <Panel title={t("export.title")} id="export" icon="export" hue="export">
      {artifactIds.length === 0 ? (
        <>
          <p className="note">{t("export.need_result")}</p>
          {onEnlarge && (
            <Button icon="upscale" onClick={onEnlarge}>
              {t("export.go_enlarge")}
            </Button>
          )}
        </>
      ) : (
        <>
          <Segments
            label={t("export.format")}
            value={c.format}
            onChange={(format) => change({ format })}
            options={[
              { value: "jpeg", label: "JPEG" },
              { value: "png", label: "PNG" },
            ]}
          />
          {c.format === "jpeg" ? (
            <Field
              label={
                <>
                  {t("export.quality")} <output>{c.quality}</output>
                </>
              }
            >
              {(id) => (
                <>
                  <input
                    id={id}
                    type="range"
                    min={60}
                    max={100}
                    value={c.quality}
                    style={{ "--part": (c.quality - 60) / 40 } as CSSProperties}
                    onChange={(e) => change({ quality: Number(e.target.value) })}
                  />
                  <span className="ends">
                    <span>{t("export.lighter")}</span>
                    <span>{t("export.finer")}</span>
                  </span>
                </>
              )}
            </Field>
          ) : (
            <Select
              label={t("export.depth")}
              value={c.depth}
              onChange={(depth) => change({ depth })}
              options={[
                [8, "export.depth8"],
                [16, "export.depth16"],
              ]}
            />
          )}
          <Select
            label={t("export.color")}
            value={c.color}
            onChange={(color) => change({ color })}
            options={[
              ["srgb", "export.srgb"],
              ["display_p3", "export.p3"],
            ]}
          />
          <Select
            label={t("export.metadata")}
            value={c.metadata}
            onChange={(metadata) => change({ metadata })}
            options={[
              ["without_gps", "export.meta_without_gps"],
              ["none", "export.meta_none"],
              ["all", "export.meta_all"],
            ]}
          />
          <Select
            label={t("export.existing")}
            value={c.collision}
            onChange={(collision) => change({ collision })}
            options={[
              ["rename", "export.rename"],
              ["skip", "export.skip"],
            ]}
          />
          <div className="field">
            <span className="label">{t("export.folder")}</span>
            <div className="row">
              {folder && <strong className="ellipsis">{folder.name}</strong>}
              <Button icon="folder" id="export-folder" onClick={choose}>
                {folder ? t("export.change") : t("export.choose")}
              </Button>
            </div>
          </div>
          <Button
            kind="primary"
            hue="export"
            icon="export"
            id="export-start"
            onClick={start}
            busy={busy}
            disabled={!folder}
          >
            {many ? t("export.start_many", { n: artifactIds.length }) : t("export.start")}
          </Button>
          <div ref={outcome} className="outcome">
            {job && (
              <div aria-live="polite">
                <Steps
                  kind="export"
                  phase={step?.phase ?? null}
                  part={step?.done != null && step.total ? step.done / step.total : null}
                />
                {many && (
                  <p className="note" data-id="export-count">
                    {t("jobs.progress", {
                      done: known?.report?.succeeded ?? 0,
                      total: artifactIds.length,
                    })}
                  </p>
                )}
              </div>
            )}
            {done && report && (
              <div className="receipt" role="status" data-id="export-done">
                {report.succeeded > 0 && (
                  <div className="row">
                    <Done hue="export" />
                    <p>
                      <strong>
                        {t(many ? "export.done_many" : "export.done", { n: report.succeeded })}
                      </strong>
                      {!many && done.file && (
                        <span className="muted file-name">{done.file.fileName}</span>
                      )}
                    </p>
                  </div>
                )}
                {(report.skipped > 0 || report.failed > 0) && (
                  <p>{t.report("export", { ...report, cancelled: 0 })}</p>
                )}
                {report.items.slice(0, 5).map((i) => (
                  <p className="note warning" key={i.name}>
                    {i.name} : {t.message(i.reasonKey)}
                  </p>
                ))}
                {done.file && (
                  <Button icon="folder" onClick={() => reveal(done.file?.exportId ?? "")}>
                    {t("export.reveal")}
                  </Button>
                )}
              </div>
            )}
          </div>
          <p className="note">{t("export.never_replaces")}</p>
        </>
      )}
    </Panel>
  );
}
