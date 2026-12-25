/** Enchaînements : voir ce qui sera fait, l'essayer sur ses photos, le composer. */

import type {
  GraphIssue,
  JobSummary,
  Node,
  SimulatedPhoto,
  SimulatedStep,
  Workflow,
  WorkflowEntry,
} from "@teraphoto/contracts";
import { type KeyboardEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { call, errorKey } from "../api.ts";
import { allFinished, reloadJobs } from "../data.ts";
import {
  type Added,
  addFile,
  BOX,
  condition,
  connect,
  find,
  inputs,
  insert,
  layout,
  possible,
  removable,
  remove,
  setParams,
  sources,
  split,
} from "../flows/graph.ts";
import {
  addFlows,
  commandName,
  type Draft,
  draft,
  edit,
  flowName,
  flows,
  flowText,
  giveFlow,
  idOf,
  readFlows,
  removeFlow,
  rework,
  save,
  shown,
  stepBack,
} from "../flows/session.ts";
import { codeKey, type Key, type Translate, useText } from "../i18n.ts";
import { Icon, type IconName } from "../icons.tsx";
import { remember, selection } from "../library.ts";
import { go, opened, openPhoto } from "../nav.ts";
import { fail } from "../notices.ts";
import { chooseFolder, destination } from "../panels/export.tsx";
import { Dial } from "../retouch/dial.tsx";
import { flush } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { readStyles, styleName, styles } from "../style/session.ts";
import {
  Button,
  Confirm,
  Empty,
  Field,
  IconButton,
  MenuButton,
  Segments,
  Select,
  Thumb,
  Toggle,
  useReply,
} from "../ui.tsx";

const ICONS: Record<Node["type"], IconName> = {
  INPUT: "original",
  PROBE: "info",
  DECODE: "folder",
  RAW_DEVELOP: "develop",
  ANALYZE: "analyze",
  PROTECT: "shield",
  COLOR: "smart",
  CLASSIC_DENOISE: "blurry",
  MASK_EDIT: "brush",
  REMOVE: "trash",
  RESAMPLE: "upscale",
  MODEL_ENHANCE: "star",
  RESTORE: "undo",
  COMPOSE: "compare",
  QC: "check",
  REVIEW: "people",
  EXPORT: "export",
  BRANCH: "split",
};
const EDGES: [string, string][] = [
  ["3840", "4K"],
  ["7680", "8K"],
  ["15360", "16K"],
];
const PROFILES = ["web-jpeg", "same-size-jpeg", "print-tiff", "archive-png", "share-webp"];
const METRICS = [
  "noise_level",
  "sharpness",
  "mean_luma",
  "clipped_highlights",
  "clipped_shadows",
  "long_edge_px",
] as const;
/** Mesures dites en pour cent à l'écran. */
const WHOLE = "long_edge_px";
const MOST = 50;
/** Photos de l'essai réel. */
const SAMPLE = 3;

const kindName = (t: Translate, n: Node) => t(`step.${n.type}` as Key);

/** Ce que fait l'étape, en quelques mots. */
function said(t: Translate, n: Node): string {
  switch (n.type) {
    case "COLOR": {
      const item = styles.get()?.find((i) => i.preset.id === n.params.preset);
      return item ? styleName(t, item) : t("step.own_settings");
    }
    case "CLASSIC_DENOISE":
      return t("step.denoise_of", { n: Math.round(n.params.luma * 100) });
    case "RESAMPLE":
    case "MODEL_ENHANCE": {
      const d = n.params.dimension;
      return d.mode === "long_edge" ? t("step.edge", { n: d.pixels }) : t("step.other_size");
    }
    case "EXPORT":
      return t(`profile.${n.params.profile}` as Key);
    case "BRANCH":
      return t("step.if", {
        metric: t(`metric.${n.params.metric}` as Key),
        op: { lt: "<", le: "≤", gt: ">", ge: "≥" }[n.params.op],
        value: measure(t, n.params.metric, n.params.value),
      });
    default:
      return t(`step.${n.type}_text` as Key);
  }
}

function measure(t: Translate, metric: string, v: number): string {
  if (metric === WHOLE) return `${Math.round(v)} px`;
  return `${(v * 100).toLocaleString(t.language, { maximumFractionDigits: 1 })} %`;
}

function reasonOf(t: Translate, s: SimulatedStep): string | null {
  if (s.metric) {
    const read = s.value == null ? t("step.unknown") : measure(t, s.metric, s.value);
    return `${t(`metric.${s.metric}` as Key)} : ${read}`;
  }
  return s.reason ? t.message(s.reason) : null;
}

function Drawing(props: {
  w: Workflow;
  at: string | null;
  onPick: (id: string | null) => void;
  steps: Map<string, SimulatedStep>;
  issues: GraphIssue[];
}) {
  const t = useText();
  const { w, at, steps, issues } = props;
  const [zoom, setZoom] = useState(1);
  const place = useMemo(() => layout(w), [w]);
  const by = new Map(place.boxes.map((b) => [b.id, b]));
  const hurt = new Set(issues.map((i) => i.node ?? edgeEnd(w, i)));
  const box = useRef<HTMLDivElement>(null);
  const onKey = (e: KeyboardEvent) => {
    const from = at && by.get(at);
    const [dx, dy] =
      { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }[e.key] ?? [];
    if (!from || dx === undefined || dy === undefined) return;
    e.preventDefault();
    const ahead = place.boxes
      .map((b) => ({ b, x: b.x - from.x, y: b.y - from.y }))
      .filter((c) => (dy ? c.y * dy > 0 : c.y === 0 && c.x * dx > 0))
      .sort((a, b) => Math.hypot(a.x, a.y * 3) - Math.hypot(b.x, b.y * 3))[0];
    if (!ahead) return;
    props.onPick(ahead.b.id);
    box.current?.querySelector<HTMLElement>(`[data-node="${ahead.b.id}"]`)?.focus();
  };
  return (
    <div className="flow-stage">
      <div className="flow-zoom">
        <IconButton
          label={t("studio.zoom_out")}
          icon="minus"
          disabled={zoom <= 0.5}
          onClick={() => setZoom((z) => Math.max(0.5, z - 0.25))}
        />
        <span>{Math.round(zoom * 100)} %</span>
        <IconButton
          label={t("studio.zoom_in")}
          icon="plus"
          disabled={zoom >= 1.5}
          onClick={() => setZoom((z) => Math.min(1.5, z + 0.25))}
        />
      </div>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: les flèches passent d'une étape à l'autre. */}
      <div className="flow-scroll" ref={box} onKeyDown={onKey}>
        <div
          className="flow-drawing"
          style={{ width: place.width * zoom, height: place.height * zoom }}
        >
          <div style={{ width: place.width, height: place.height, transform: `scale(${zoom})` }}>
            <svg width={place.width} height={place.height} aria-hidden="true">
              {w.edges.map((e) => {
                const [from, port] = split(e.from);
                const [to, entry] = split(e.to);
                const [a, b] = [by.get(from), by.get(to)];
                if (!a || !b) return null;
                const [x1, y1] = [a.x + BOX.width / 2, a.y + BOX.height];
                const [x2, y2] = [b.x + BOX.width / 2, b.y];
                const bend = Math.max(24, (y2 - y1) / 2);
                return (
                  <path
                    key={`${e.from} ${e.to}`}
                    d={`M${x1} ${y1}C${x1} ${y1 + bend} ${x2} ${y2 - bend} ${x2} ${y2}`}
                    data-carries={port === "image" && entry !== "reference"}
                    data-near={from === at || to === at}
                  />
                );
              })}
            </svg>
            {place.boxes.map((b) => {
              const n = find(w, b.id);
              if (!n) return null;
              const step = steps.get(b.id);
              return (
                <button
                  type="button"
                  key={b.id}
                  className="flow-node"
                  style={{ left: b.x, top: b.y, width: BOX.width, height: BOX.height }}
                  data-node={b.id}
                  data-kind={n.type}
                  data-state={step?.state}
                  data-hurt={hurt.has(b.id)}
                  aria-pressed={at === b.id}
                  onClick={() => props.onPick(at === b.id ? null : b.id)}
                >
                  <span className="badge-icon">
                    <Icon name={ICONS[n.type]} />
                  </span>
                  <span>
                    <strong className="ellipsis">{kindName(t, n)}</strong>
                    <small className="ellipsis">{(step && reasonOf(t, step)) ?? said(t, n)}</small>
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}

function edgeEnd(w: Workflow, i: GraphIssue): string | null {
  const edge = i.edge == null ? undefined : w.edges[i.edge];
  return edge ? split(edge.to)[0] : null;
}

/** La même chose en liste : pour le lecteur d'écran, ou par goût. */
function Listed(props: {
  w: Workflow;
  at: string | null;
  onPick: (id: string) => void;
  steps: Map<string, SimulatedStep>;
}) {
  const t = useText();
  const order = layout(props.w).boxes;
  return (
    <ol className="flow-list">
      {order.map(({ id }) => {
        const n = find(props.w, id);
        const step = props.steps.get(id);
        return (
          n && (
            <li key={id}>
              <button
                type="button"
                data-state={step?.state}
                data-kind={n.type}
                aria-pressed={props.at === id}
                onClick={() => props.onPick(id)}
              >
                <span className="badge-icon">
                  <Icon name={ICONS[n.type]} />
                </span>
                <span>
                  <strong>{kindName(t, n)}</strong>
                  <small>{said(t, n)}</small>
                  {step && step.state !== "runs" && (
                    <small>
                      {t(`stepstate.${step.state}` as Key)}
                      {reasonOf(t, step) && ` · ${reasonOf(t, step)}`}
                    </small>
                  )}
                </span>
              </button>
            </li>
          )
        );
      })}
    </ol>
  );
}

function Params({ w, node }: { w: Workflow; node: Node }) {
  const t = useText();
  const all = useStore(styles);
  const put = (params: object) => rework(setParams(w, node.id, params));
  switch (node.type) {
    case "COLOR":
      return (
        <Select
          id="step-style"
          label={t("style.title")}
          value={node.params.preset ?? ""}
          options={(all ?? []).map((i) => [i.preset.id, styleName(t, i)])}
          onChange={(preset) => put({ ...node.params, preset })}
        />
      );
    case "CLASSIC_DENOISE":
      return (
        <>
          {(["luma", "chroma"] as const).map((k) => (
            <Dial
              key={k}
              label={t(`step.${k}`)}
              value={Math.round(node.params[k] * 100)}
              range={{ min: 0, max: 100 }}
              onChange={(n) => put({ ...node.params, [k]: n / 100 })}
            />
          ))}
        </>
      );
    case "RESAMPLE": {
      const { dimension, upscaleOnly } = node.params;
      return (
        <>
          <Segments
            label={t("step.long_edge")}
            value={dimension.mode === "long_edge" ? String(dimension.pixels) : ""}
            options={EDGES.map(([value, label]) => ({ value, label }))}
            onChange={(v) =>
              put({ ...node.params, dimension: { mode: "long_edge", pixels: Number(v) } })
            }
          />
          <Toggle
            label={t("step.upscale_only")}
            checked={upscaleOnly}
            onChange={(on) => put({ ...node.params, upscaleOnly: on })}
          />
        </>
      );
    }
    case "MODEL_ENHANCE":
      return (
        <Select
          label={t("step.if_missing")}
          value={node.params.ifUnavailable}
          options={[
            ["skip", t("step.skip")],
            ["fail", t("step.fail")],
          ]}
          onChange={(ifUnavailable) => put({ ...node.params, ifUnavailable })}
        />
      );
    case "EXPORT":
      return (
        <Select
          id="step-profile"
          label={t("step.file_kind")}
          value={node.params.profile}
          options={PROFILES.map((p) => [p, t(`profile.${p}` as Key)])}
          onChange={(profile) => put({ profile })}
        />
      );
    case "BRANCH": {
      const { metric, op, value } = node.params;
      const pixels = metric === WHOLE;
      return (
        <>
          <Select
            label={t("step.measure")}
            value={metric}
            options={METRICS.map((m) => [m, t(`metric.${m}` as Key)])}
            onChange={(m) => put({ metric: m, op, value: m === WHOLE ? 3840 : 0.1 })}
          />
          <Select
            label={t("step.compare")}
            value={op}
            options={[
              ["ge", t("step.at_least")],
              ["lt", t("step.less_than")],
            ]}
            onChange={(o) => put({ metric, op: o, value })}
          />
          <Dial
            key={metric}
            label={t("step.threshold")}
            value={pixels ? value : value * 100}
            range={pixels ? { min: 500, max: 16000 } : { min: 0, max: 100 }}
            step={pixels ? 100 : 0.1}
            onChange={(n) => put({ metric, op, value: pixels ? n : n / 100 })}
          />
        </>
      );
    }
    default:
      return null;
  }
}

function Inspector({ now, issues }: { now: Draft; issues: GraphIssue[] }) {
  const t = useText();
  const { workflow: w, at } = now;
  const node = at === null ? undefined : find(w, at);
  const id = useId();
  if (!node)
    return (
      <div className="flow-side">
        <Field label={t("flow.name")}>
          {(field) => (
            <input
              id={field}
              className="input"
              data-id="flow-name"
              maxLength={80}
              value={now.name}
              onChange={(e) => draft.set({ ...now, name: e.target.value })}
            />
          )}
        </Field>
        <Field label={t("flow.description")}>
          {(field) => (
            <textarea
              id={field}
              className="input"
              rows={3}
              maxLength={200}
              value={now.description}
              onChange={(e) => draft.set({ ...now, description: e.target.value })}
            />
          )}
        </Field>
        <p className="note">{t("flow.pick_step")}</p>
      </div>
    );
  const from = (port: string) => {
    const [other, out] = split(port);
    const source = find(w, other);
    const name = source ? kindName(t, source) : other;
    return source?.type === "BRANCH" ? `${name} : ${t(`answer.${out}` as Key)}` : name;
  };
  const own = issues.filter((i) => (i.node ?? edgeEnd(w, i)) === node.id);
  const gate = condition(w, node.id);
  return (
    <div className="flow-side" data-id="step-panel">
      <h2>
        <span className="badge-icon" data-kind={node.type}>
          <Icon name={ICONS[node.type]} />
        </span>
        {kindName(t, node)}
      </h2>
      <p className="note">{t(`step.${node.type}_text` as Key)}</p>
      {own.map((i) => (
        <p className="note" data-tone="warning" key={`${i.fault} ${i.port}`}>
          {t(`fault.${i.fault}` as Key)}
        </p>
      ))}
      <Params w={w} node={node} />
      <div className="row wrap">
        {possible(w, node.id).map((kind: Added) => (
          <Button
            key={kind}
            icon="plus"
            id={`add-${kind}`}
            onClick={() => {
              const done = insert(w, node.id, kind);
              rework(done.w, done.id);
            }}
          >
            {t(`step.${kind}` as Key)}
          </Button>
        ))}
        {gate && (
          <Button icon="split" id="add-condition" onClick={() => rework(gate.w, gate.id)}>
            {t("step.add_condition")}
          </Button>
        )}
        {node.type === "QC" && (
          <Button
            icon="plus"
            id="add-file"
            onClick={() => {
              const done = addFile(w, "web-jpeg");
              rework(done.w, done.id);
            }}
          >
            {t("step.add_file")}
          </Button>
        )}
        {removable(w, node.id) && (
          <Button
            kind="quiet"
            icon="trash"
            id="remove-step"
            onClick={() => rework(remove(w, node.id), null)}
          >
            {t("step.remove")}
          </Button>
        )}
      </div>
      <details>
        <summary>{t("step.links")}</summary>
        {inputs(w, node.id).map(({ port, from: now }) => {
          // `approved` se remplit de deux côtés : le contrôle, ou l'avis de l'utilisateur.
          if (port === "approved" || now.length > 1)
            return (
              <p className="note" key={port}>
                {t(`port.${port}` as Key)} : {now.map(from).join(", ")}
              </p>
            );
          return (
            <Select
              key={port}
              id={`${id}-${port}`}
              label={t(`port.${port}` as Key)}
              value={now[0] ?? ""}
              options={[
                ["", t(port === "when" ? "step.always" : "step.unlinked")],
                ...sources(w, node.id, port).map((s): [string, string] => [s, from(s)]),
              ]}
              onChange={(s) => rework(connect(w, `${node.id}.${port}`, s || null))}
            />
          );
        })}
      </details>
    </div>
  );
}

/** Photos de l'essai : celles choisies dans la bibliothèque, sinon celle du Studio. */
function useTargets(): string[] {
  const chosen = useStore(selection);
  const open = useStore(opened);
  return chosen.size > 0 ? [...chosen] : open ? [open] : [];
}

function Trial(props: {
  photos: SimulatedPhoto[];
  at: number;
  onPick: (rank: number) => void;
  more: number;
}) {
  const t = useText();
  const photo = props.photos[props.at];
  if (!photo) return null;
  return (
    <div className="flow-trial" data-id="flow-trial">
      <ul>
        {props.photos.map((p, i) => (
          <li key={p.assetId}>
            <button
              type="button"
              aria-pressed={i === props.at}
              aria-label={t("flow.show_photo", { n: i + 1 })}
              data-refused={!!p.refused}
              onClick={() => props.onPick(i)}
            >
              <Thumb assetId={p.assetId} />
            </button>
          </li>
        ))}
      </ul>
      <p aria-live="polite">
        {photo.refused ? (
          t.message(photo.refused)
        ) : (
          <>
            <strong>{photo.size && t.pixels(photo.size)}</strong>
            {photo.check.changes.length > 0 &&
              ` · ${t.count("flow.limited", photo.check.changes.length)}`}
          </>
        )}
        {props.more > 0 && ` · ${t("flow.first_only", { n: MOST })}`}
      </p>
    </div>
  );
}

/** Lancer l'enchaînement affiché. Une version non enregistrée ne se lance pas. */
/** Quelques photos réparties dans la sélection ; d'autres à chaque demande. */
export function sampleOf(ids: string[], turn: number): string[] {
  const size = Math.min(SAMPLE, ids.length);
  const step = ids.length / size;
  const at = (i: number) => (Math.floor(i * step) + turn) % ids.length;
  return [...new Set(Array.from({ length: size }, (_, i) => ids[at(i)] ?? ""))];
}

/** Les vraies photos de l'essai, à comparer avant de lancer le reste. */
function Sample({ jobs }: { jobs: JobSummary[] }) {
  const t = useText();
  return (
    <ul className="flow-sample" data-id="flow-sample">
      {jobs.map((j) => (
        <li key={j.jobId} data-state={j.state}>
          <button type="button" onClick={() => j.assetId && openPhoto(j.assetId)}>
            <Thumb assetId={j.assetId ?? ""} />
            <span>
              {j.state === "failed" ? t(codeKey(j.errorCode)) : t(`flow.sample_${j.state}` as Key)}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

function Launch({ entry, targets }: { entry: WorkflowEntry; targets: string[] }) {
  const t = useText();
  const folder = useStore(destination);
  const [busy, setBusy] = useState<"sample" | "run" | null>(null);
  const [tried, setTried] = useState<{ key: string; turn: number; jobs: JobSummary[] } | null>(
    null,
  );
  const { workflowId, version } = entry.workflow;
  const ask = (assetIds = targets, folderGrantId = folder?.grantId ?? null) =>
    call("batch.plan", {
      assetIds,
      workflow: { workflowId, version },
      dimension: null,
      upscaleOnly: true,
      folderGrantId,
    });
  const what = `${workflowId} ${version} ${targets.join()}`;
  const plan = useReply(`${folder?.grantId} ${what}`, () => ask(), 250);
  const sample = tried?.key === what ? tried : null;
  const start = async (made: { planId: string; planHash: string; jobCount: number }) => {
    const { planId, planHash, jobCount } = made;
    const begun = await call("batch.start", { planId, planHash, consentIds: [] });
    remember(begun.changeId, jobCount, t.count("flow.started", jobCount));
    void reloadJobs().catch(fail);
    return begun.jobIds;
  };
  const trySome = async () => {
    setBusy("sample");
    try {
      await flush();
      const turn = sample ? sample.turn + 1 : 0;
      const jobs = await allFinished(await start(await ask(sampleOf(targets, turn), null)));
      setTried({ key: what, turn, jobs });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  const run = async () => {
    setBusy("run");
    try {
      // Les dernières retouches d'abord : le plan part de ce que l'on voit.
      await flush();
      await start(await ask());
      go("jobs");
    } catch (e) {
      if (errorKey(e) === "errors.grant_expired") destination.set(null);
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  return (
    <div className="flow-launch">
      {targets.length > 1 && (
        <Button
          icon="compare"
          id="flow-sample"
          busy={busy === "sample"}
          disabled={!plan.data || busy !== null}
          onClick={trySome}
        >
          {t(sample ? "flow.sample_more" : "flow.sample")}
        </Button>
      )}
      <Button icon="folder" id="flow-folder" onClick={chooseFolder}>
        {folder ? folder.name : t("export.choose")}
      </Button>
      <Button
        kind="primary"
        hue="upscale"
        icon="flows"
        id="flow-run"
        busy={busy === "run"}
        disabled={!plan.data || !folder || busy !== null}
        onClick={run}
      >
        {t.count("flow.run", targets.length)}
      </Button>
      <p className="note" data-id="flow-plan" aria-live="polite">
        {!folder && t("flow.folder_first")}
        {plan.data?.durationMs
          ? t("activity.left", { time: t.duration(plan.data.durationMs) })
          : null}
        {plan.data?.warnings.map((w) => (
          <span key={w.messageKey} data-tone="warning">
            {t.count(
              w.messageKey.startsWith("enhance.") ? "enhance.classic_for" : "plan.skipped",
              w.count,
              { reason: t.message(w.messageKey) },
            )}
          </span>
        ))}
        {plan.error && <span data-tone="warning">{t.message(plan.error)}</span>}
      </p>
      {sample && <Sample jobs={sample.jobs} />}
    </div>
  );
}

function Gallery({ items }: { items: WorkflowEntry[] }) {
  const t = useText();
  const chosen = useStore(shown);
  const group = (title: string, list: WorkflowEntry[]) =>
    list.length > 0 && (
      <section>
        <h2>{title}</h2>
        <ul>
          {list.map((e) => (
            <li key={idOf(e)}>
              <button
                type="button"
                data-flow={idOf(e)}
                aria-pressed={chosen === idOf(e)}
                onClick={() => shown.set(idOf(e))}
              >
                <strong className="ellipsis">{flowName(t, e)}</strong>
                <small>{flowText(t, e)}</small>
                {e.command && <kbd>/{commandName(e.command)}</kbd>}
              </button>
            </li>
          ))}
        </ul>
      </section>
    );
  return (
    <nav className="flow-gallery" aria-label={t("nav.flows")}>
      {group(
        t("flow.mine"),
        items.filter((e) => !e.shipped),
      )}
      {group(
        t("flow.shipped"),
        items.filter((e) => e.shipped),
      )}
    </nav>
  );
}

export function Flows() {
  const t = useText();
  const items = useStore(flows);
  const chosen = useStore(shown);
  const now = useStore(draft);
  const targets = useTargets();
  const [asList, setAsList] = useState(false);
  const [looked, setLooked] = useState<string | null>(null);
  const [photo, setPhoto] = useState(0);
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    readFlows().catch(fail);
    if (!styles.get()) void readStyles();
  }, []);
  const entry = items?.find((e) => idOf(e) === chosen) ?? items?.[0];
  const w = now?.workflow ?? entry?.workflow;
  const text = w && JSON.stringify(w);
  const checked = useReply(now && text ? text : null, () => {
    if (!w) throw new Error("rien à contrôler");
    return call("workflow.validate", { workflow: w });
  });
  const issues = checked.data?.issues ?? [];
  const sound = !now || (checked.data !== null && issues.length === 0);
  const few = targets.slice(0, MOST);
  const trial = useReply(
    text && sound && few.length > 0 ? `${text} ${few.join()}` : null,
    () => {
      if (!w) throw new Error("rien à essayer");
      return call("workflow.simulate", { workflow: w, assetIds: few });
    },
    250,
  );
  if (!items || !entry || !w) return <div className="flows" aria-busy="true" />;
  const photos = trial.data?.photos ?? [];
  const seen = photos[Math.min(photo, photos.length - 1)];
  const steps = new Map((seen?.steps ?? []).map((s) => [s.node, s]));
  const at = now ? now.at : looked;
  const pick = (id: string | null) => (now ? draft.set({ ...now, at: id }) : setLooked(id));
  const whole = issues.filter((i) => i.node == null && i.edge == null);
  return (
    <div className="flows" data-editing={!!now}>
      {!now && <Gallery items={items} />}
      <div className="main">
        <header className="toolbar">
          <div className="heading">
            <h1 className="ellipsis" data-id="flow-title">
              {now ? now.name : flowName(t, entry)}
            </h1>
            <span className="muted ellipsis">
              {now
                ? issues.length > 0
                  ? t.count("flow.issues", issues.length)
                  : t("flow.sound")
                : flowText(t, entry)}
            </span>
          </div>
          <span className="spring" />
          <Segments
            label={t("flow.shape")}
            value={asList ? "list" : "drawing"}
            options={[
              { value: "drawing", label: t("flow.drawing") },
              { value: "list", label: t("flow.list") },
            ]}
            onChange={(v) => setAsList(v === "list")}
          />
          {now ? (
            <>
              <IconButton label={t("palette.undo")} icon="undo" onClick={stepBack} />
              <Button id="flow-cancel" onClick={() => draft.set(null)}>
                {t("dialog.cancel")}
              </Button>
              <Button
                kind="primary"
                icon="check"
                id="flow-save"
                disabled={!sound || now.name.trim() === ""}
                onClick={() => void save()}
              >
                {t("flow.save")}
              </Button>
            </>
          ) : (
            <>
              <Button icon="edit" id="flow-edit" onClick={() => edit(entry)}>
                {t(entry.shipped ? "flow.edit_copy" : "flow.edit")}
              </Button>
              <MenuButton
                label={t("style.actions", { name: flowName(t, entry) })}
                icon="more"
                items={[
                  {
                    id: "flow-import",
                    label: t("flow.import"),
                    icon: "import",
                    run: () => void addFlows(),
                  },
                  {
                    id: "flow-export",
                    label: t("flow.export"),
                    icon: "export",
                    run: () => void giveFlow(entry),
                  },
                  ...(entry.shipped
                    ? []
                    : [
                        null,
                        {
                          id: "flow-delete",
                          label: t("flow.delete"),
                          icon: "trash" as const,
                          danger: true,
                          run: () => setLeaving(true),
                        },
                      ]),
                ]}
              />
            </>
          )}
        </header>
        {whole.map((i) => (
          <p className="note padded" data-tone="warning" key={i.fault}>
            {t(`fault.${i.fault}` as Key)}
          </p>
        ))}
        {asList ? (
          <Listed w={w} at={at} onPick={pick} steps={steps} />
        ) : (
          <Drawing w={w} at={at} onPick={pick} steps={steps} issues={issues} />
        )}
        <footer className="flow-foot">
          {targets.length === 0 ? (
            <Empty icon="library" title={t("flow.no_photo")} text={t("flow.no_photo_text")} />
          ) : (
            <Trial
              photos={photos}
              at={Math.min(photo, Math.max(0, photos.length - 1))}
              onPick={setPhoto}
              more={targets.length - few.length}
            />
          )}
          {targets.length > 0 && !now && <Launch entry={entry} targets={targets} />}
        </footer>
      </div>
      {now && <Inspector now={now} issues={issues} />}
      {leaving && (
        <Confirm
          title={t("style.delete_title", { name: flowName(t, entry) })}
          text={t("flow.delete_text")}
          action={t("flow.delete")}
          onConfirm={() => void removeFlow(entry)}
          onClose={() => setLeaving(false)}
        />
      )}
    </div>
  );
}
