/** Planche-contact : des pages A4 de petites photos, avec leur nom. */

import type { JobSummary } from "@teraphoto/contracts";
import { type CSSProperties, useState } from "react";
import { call, errorKey } from "../api.ts";
import { finished, jobs, progress, refreshJob, watched } from "../data.ts";
import { useText } from "../i18n.ts";
import { fail } from "../notices.ts";
import { flush } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Bar, Button, Done, Panel, Segments, Thumb, Toggle } from "../ui.tsx";
import { chooseFolder, destination } from "./export.tsx";

const GRIDS = [
  ["3x4", 3, 4],
  ["4x5", 4, 5],
  ["5x7", 5, 7],
  ["6x8", 6, 8],
] as const;
type Size = (typeof GRIDS)[number][0];

export function SheetPanel({ assetIds }: { assetIds: string[] }) {
  const t = useText();
  const folder = useStore(destination);
  const [title, setTitle] = useState("");
  const [size, setSize] = useState<Size>("4x5");
  const [landscape, setLandscape] = useState(false);
  const [names, setNames] = useState(true);
  const [job, setJob] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [done, setDone] = useState<JobSummary | null>(null);
  const known = useStore(jobs).find((j) => j.jobId === job);
  const step = useStore(progress).get(job ?? "");
  const [, a, b] = GRIDS.find(([k]) => k === size) ?? GRIDS[1];
  const [columns, rows] = landscape ? [b, a] : [a, b];
  const pages = Math.ceil(assetIds.length / (columns * rows));

  const start = async () => {
    if (!folder) return;
    setStarting(true);
    setDone(null);
    let id: string | null = null;
    try {
      await flush();
      const { jobId } = await call("sheet.start", {
        assetIds,
        spec: { title: title.trim(), landscape, columns, rows, names },
        destinationGrantId: folder.grantId,
      });
      id = jobId;
      watched.add(jobId);
      setJob(jobId);
      await refreshJob(jobId);
      setDone(await finished(jobId));
    } catch (e) {
      if (errorKey(e) === "errors.grant_expired") destination.set(null);
      fail(e);
    } finally {
      if (id) watched.delete(id);
      setStarting(false);
      setJob(null);
    }
  };

  const report = done?.report;
  return (
    <Panel title={t("sheet.title")} id="sheet" icon="library" hue="export">
      <p className="note">{t("sheet.text")}</p>
      <div
        className="sheet-look"
        data-wide={landscape}
        style={{ "--columns": columns, "--rows": rows } as CSSProperties}
        aria-hidden="true"
      >
        {assetIds.slice(0, columns * rows).map((id) => (
          <span key={id}>
            <Thumb assetId={id} />
          </span>
        ))}
      </div>
      <p className="size-now">
        <strong data-id="sheet-pages">{t.count("sheet.pages", pages)}</strong>
        <span className="muted">{t("sheet.paper")}</span>
      </p>
      <label className="field">
        <span className="label">{t("sheet.heading")}</span>
        <input
          className="input"
          data-id="sheet-title"
          value={title}
          maxLength={120}
          onChange={(e) => setTitle(e.target.value)}
        />
      </label>
      <Segments<Size>
        label={t("sheet.grid")}
        id="sheet-grid"
        value={size}
        onChange={setSize}
        options={GRIDS.map(([k, x, y]) => ({ value: k, label: `${x} × ${y}` }))}
      />
      <Toggle label={t("sheet.landscape")} checked={landscape} onChange={setLandscape} />
      <Toggle label={t("sheet.names")} checked={names} onChange={setNames} />
      <div className="field">
        <span className="label">{t("export.folder")}</span>
        <div className="row">
          {folder && <strong className="ellipsis">{folder.name}</strong>}
          <Button icon="folder" id="sheet-folder" onClick={chooseFolder}>
            {folder ? t("export.change") : t("export.choose")}
          </Button>
        </div>
      </div>
      <Button
        kind="primary"
        hue="export"
        icon="export"
        id="sheet-start"
        busy={starting}
        disabled={!folder || assetIds.length === 0}
        onClick={start}
      >
        {t("sheet.start")}
      </Button>
      {job && (
        <div aria-live="polite">
          <Bar
            part={step?.done != null && step.total ? step.done / step.total : null}
            label={t("sheet.title")}
          />
          <p className="note">
            {t("sheet.progress", { done: known?.report?.succeeded ?? 0, total: pages })}
          </p>
        </div>
      )}
      {done && (
        <div className="receipt" role="status" data-id="sheet-done">
          {done.state === "completed" && report && report.succeeded > 0 ? (
            <div className="row">
              <Done hue="export" />
              <strong>{t.count("sheet.done", report.succeeded)}</strong>
            </div>
          ) : (
            <p>{t("toast.sheet_failed")}</p>
          )}
          {report?.items.slice(0, 5).map((i) => (
            <p className="note warning" key={i.name}>
              {i.name} : {t.message(i.reasonKey)}
            </p>
          ))}
        </div>
      )}
    </Panel>
  );
}
