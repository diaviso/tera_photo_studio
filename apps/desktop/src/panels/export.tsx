import type { ExportSummary, JobSummary, RenditionSpec } from "@teraphoto/contracts";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { call, errorKey } from "../api.ts";
import { finished, jobs, progress, refreshJob, watched } from "../data.ts";
import { useText } from "../i18n.ts";
import { still } from "../motion.ts";
import { fail } from "../notices.ts";
import { change, useSettings } from "../settings.ts";
import { useStore, value } from "../store.ts";
import { Button, Done, Field, Panel, Segments, Select, Steps } from "../ui.tsx";

/** Dossier choisi, valable tant que l'application reste ouverte. */
const destination = value<{ grantId: string; name: string } | null>(null);

/** Format et options, retenus d'un export à l'autre. Les mêmes choix sont dans les réglages. */
export function ExportChoices() {
  const t = useText();
  const c = useSettings().export;
  const set = (part: Partial<typeof c>) => change("export", part);
  return (
    <>
      <Segments
        label={t("export.format")}
        value={c.format}
        onChange={(format) => set({ format })}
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
                onChange={(e) => set({ quality: Number(e.target.value) })}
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
          value={c.bitDepth}
          onChange={(bitDepth) => set({ bitDepth })}
          options={[
            [8, t("export.depth8")],
            [16, t("export.depth16")],
          ]}
        />
      )}
      <Select
        label={t("export.color")}
        value={c.color.kind === "display_p3" ? "display_p3" : "srgb"}
        onChange={(kind) => set({ color: { kind } })}
        options={[
          ["srgb", t("export.srgb")],
          ["display_p3", t("export.p3")],
        ]}
      />
      <Select
        label={t("export.metadata")}
        value={c.metadata}
        onChange={(metadata) => set({ metadata })}
        options={[
          ["without_gps", t("export.meta_without_gps")],
          ["none", t("export.meta_none")],
          ["all", t("export.meta_all")],
        ]}
      />
      <Select
        label={t("export.existing")}
        value={c.collision}
        onChange={(collision) => set({ collision })}
        options={[
          ["rename", t("export.rename")],
          ["skip", t("export.skip")],
        ]}
      />
    </>
  );
}

export function ExportPanel(props: { artifactIds: string[]; onEnlarge?: () => void }) {
  const { artifactIds, onEnlarge } = props;
  const t = useText();
  const c = useSettings().export;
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
      bitDepth: jpeg ? 8 : c.bitDepth,
      quality: jpeg ? c.quality : null,
      color: c.color,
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
          <ExportChoices />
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
