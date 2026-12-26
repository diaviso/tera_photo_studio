import type { DimensionSpec, JobSummary, PixelSize } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { jobs, modelsAt, progress, reloadJobs } from "../data.ts";
import { codeKey, useText } from "../i18n.ts";
import { isOver, status } from "../model.ts";
import { kept } from "../nav.ts";
import { fail } from "../notices.ts";
import { Dial } from "../retouch/dial.tsx";
import { flush, session, useSession } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Button, NumberField, Panel, Segments, Select, Steps, Toggle, useReply } from "../ui.tsx";

/** Détail appris : gardé d'une photo à l'autre. */
const learnt = kept<{
  on: boolean;
  strength: number;
  processorOnly: boolean;
  model: string | null;
}>("learnt", { on: false, strength: 100, processorOnly: false, model: null });

type Method = "scale" | "edge" | "box";
type Factor = 2 | 3 | 4 | 8;

const FACTORS: Factor[] = [2, 3, 4, 8];
const EDGES = [
  { value: 3840, label: "4K" },
  { value: 7680, label: "8K" },
  { value: 15360, label: "16K" },
];

/** Les deux tailles, à la même échelle : on voit ce que l'on gagne. */
function Sizes({ from, to }: { from: PixelSize; to: PixelSize | null }) {
  const t = useText();
  const after = to ?? from;
  const k = 100 / Math.max(after.width, after.height, from.width, from.height);
  const box = (s: PixelSize) => ({ width: `${s.width * k}%`, height: `${s.height * k}%` });
  return (
    <div className="sizes">
      <div className="sizes-drawing" aria-hidden="true">
        <span style={box(after)} />
        <span style={box(from)} />
      </div>
      <div>
        <strong data-id="plan-size">{to ? t.pixels(to) : "…"}</strong>
        <p className="note">
          {to && t("size.gain", { after: t.megapixels(to), before: t.megapixels(from) })}
        </p>
        <p className="note">{to && t("size.print_as", { size: t.print(to) })}</p>
      </div>
    </div>
  );
}

function Working({ job }: { job: JobSummary }) {
  const t = useText();
  const steps = useStore(progress);
  const now = status({ id: job.jobId, jobs: [job] }, steps);
  const step = steps.get(job.jobId);
  const inside = step?.done != null && step.total ? step.done / step.total : null;
  return (
    <div aria-live="polite" data-id="working">
      <Steps kind="upscale" phase={now.phase} part={inside} />
      <p className="note">
        {t("enlarge.working")}
        {step?.etaMs != null && ` · ${t("activity.left", { time: t.duration(step.etaMs) })}`}
      </p>
    </div>
  );
}

/** Agrandit une ou plusieurs photos. Le cœur annonce la taille exacte avant de lancer. */
export function EnlargePanel(props: {
  assetIds: string[];
  /** Taille de la photo, s'il n'y en a qu'une. */
  size?: PixelSize;
  onStarted?: (jobIds: string[]) => void;
}) {
  const t = useText();
  const [method, setMethod] = useState<Method>("scale");
  const [factor, setFactor] = useState<Factor>(2);
  const [edge, setEdge] = useState<number | null>(3840);
  const [width, setWidth] = useState<number | null>(3840);
  const [height, setHeight] = useState<number | null>(2160);
  const [busy, setBusy] = useState(false);
  const all = useStore(jobs);
  const ai = useStore(learnt);
  const shelf = useStore(modelsAt);
  const { assetIds, size } = props;
  const added = useReply(ai.on ? `added-${shelf}` : null, () => call("model.installed", {}));
  // Seuls les modèles ajoutés, prêts, et qui agrandissent vraiment.
  const others = (added.data?.items ?? []).filter(
    (m) => m.active && m.state === "ready" && m.scales.some((s) => s > 1),
  );
  const model = others.some((m) => m.model.modelId === ai.model) ? ai.model : null;
  const many = assetIds.length > 1;

  let dimension: DimensionSpec | null = null;
  if (method === "scale") dimension = { mode: "scale", factor };
  else if (method === "edge" && edge) dimension = { mode: "long_edge", pixels: edge };
  else if (method === "box" && width && height)
    dimension = { mode: "box", width, height, fit: "contain" };

  // Tant que la durée est inconnue, chaque agrandissement terminé la redemande.
  const measured = all.filter((j) => j.kind === "upscale" && j.state === "completed").length;
  const [asked, setAsked] = useState(0);
  const wanted = dimension && assetIds.length > 0;
  const open = useSession();
  // Un recadrage change la taille : le plan suit la recette de la photo ouverte.
  const recipe = open && assetIds.includes(open.assetId) && open.saved.snapshot.revisionId;
  const key = wanted ? JSON.stringify([assetIds, dimension, asked, recipe, ai, model]) : null;
  const ask = () =>
    call("batch.plan", {
      assetIds,
      workflow: { workflowId: "classic-upscale", version: 1 },
      dimension,
      upscaleOnly: true,
      folderGrantId: null,
      enhance: ai.on
        ? { strength: ai.strength / 100, processorOnly: ai.processorOnly, model }
        : null,
    });
  const plan = useReply(key, ask, 200);
  const unknown = plan.data?.durationMs === null;
  useEffect(() => {
    if (unknown) setAsked(measured);
  }, [unknown, measured]);

  const start = async () => {
    if (!plan.data) return;
    setBusy(true);
    try {
      const before = session.get()?.saved;
      await flush();
      // La dernière retouche vient d'être enregistrée : le plan d'avant ne vaut plus.
      const { planId, planHash } = session.get()?.saved === before ? plan.data : await ask();
      const { jobIds } = await call("batch.start", { planId, planHash, consentIds: [] });
      await reloadJobs();
      props.onStarted?.(jobIds);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const own = many ? undefined : all.find((j) => j.assetId === assetIds[0] && j.kind === "upscale");
  const working = own && !isOver(own) ? own : null;
  return (
    <Panel title={t("enlarge.title")} id="enlarge" icon="upscale" hue="upscale">
      <Segments
        label={t("enlarge.method")}
        value={method}
        onChange={setMethod}
        options={[
          { value: "scale", label: t("enlarge.scale") },
          { value: "edge", label: t("enlarge.edge") },
          { value: "box", label: t("enlarge.box") },
        ]}
      />
      {method === "scale" && (
        <Segments<Factor>
          label={t("enlarge.factor")}
          look="cards"
          id="factor"
          value={factor}
          onChange={setFactor}
          options={FACTORS.map((n) => ({
            value: n,
            label: `× ${n}`,
            extra: size && (
              <small>{t.megapixels({ width: size.width * n, height: size.height * n })}</small>
            ),
          }))}
        />
      )}
      {method === "edge" && (
        <>
          <div className="row">
            {EDGES.map((e) => (
              <Button key={e.value} onClick={() => setEdge(e.value)}>
                {e.label}
              </Button>
            ))}
          </div>
          <NumberField
            key={`edge-${EDGES.some((e) => e.value === edge) ? edge : "libre"}`}
            label={t("enlarge.pixels")}
            value={edge}
            min={16}
            max={65_535}
            onChange={setEdge}
          />
        </>
      )}
      {method === "box" && (
        <div className="pair">
          <NumberField
            label={t("enlarge.width")}
            value={width}
            min={16}
            max={65_535}
            onChange={setWidth}
          />
          <NumberField
            label={t("enlarge.height")}
            value={height}
            min={16}
            max={65_535}
            onChange={setHeight}
          />
        </div>
      )}
      <div className="learnt" data-on={ai.on}>
        <Toggle
          id="learnt"
          label={t("enhance.title")}
          note={t("enhance.text")}
          checked={ai.on}
          onChange={(on) => learnt.set({ ...ai, on })}
        />
        {ai.on && (
          <>
            <Dial
              id="learnt-strength"
              label={t("enhance.strength")}
              value={ai.strength}
              neutral={100}
              range={{ min: 10, max: 100 }}
              onChange={(strength) => learnt.set({ ...ai, strength })}
            />
            {others.length > 0 && (
              <Select<string>
                id="learnt-model"
                label={t("enhance.model")}
                value={model ?? ""}
                onChange={(m) => learnt.set({ ...ai, model: m || null })}
                options={[
                  ["", t("enhance.model_own")],
                  ...others.map((m): [string, string] => [m.model.modelId, m.name[t.language]]),
                ]}
              />
            )}
            <Toggle
              id="learnt-processor"
              label={t("enhance.processor_only")}
              note={t("enhance.processor_only_text")}
              checked={ai.processorOnly}
              onChange={(processorOnly) => learnt.set({ ...ai, processorOnly })}
            />
          </>
        )}
      </div>
      {size && <Sizes from={size} to={plan.data?.outputSize ?? null} />}
      <dl className="facts">
        {many && (
          <>
            <dt>{t("enlarge.jobs")}</dt>
            <dd data-id="plan-count">{plan.data?.jobCount.toLocaleString(t.language) ?? "…"}</dd>
          </>
        )}
        <dt>{t("enlarge.duration")}</dt>
        <dd>
          {plan.data?.durationMs != null
            ? t.duration(plan.data.durationMs)
            : t("enlarge.duration_unknown")}
        </dd>
      </dl>
      {plan.data?.warnings.map((w) => (
        <p className="note warning" key={w.messageKey}>
          {w.messageKey.startsWith("enhance.")
            ? t.count("enhance.classic_for", w.count, { reason: t.message(w.messageKey) })
            : t.count("plan.skipped", w.count, { reason: t.message(w.messageKey) })}
        </p>
      ))}
      {plan.error && (
        <p className="note warning" data-id="plan-error">
          {plan.error.startsWith("plan.")
            ? t("plan.skipped_one", { reason: t.message(plan.error) })
            : t.message(plan.error)}
        </p>
      )}
      {working ? (
        <Working job={working} />
      ) : (
        <Button
          kind="primary"
          hue="upscale"
          icon="upscale"
          id="enlarge-start"
          onClick={start}
          busy={busy}
          disabled={!plan.data}
        >
          {many ? t("enlarge.start_many", { n: assetIds.length }) : t("enlarge.start")}
        </Button>
      )}
      {own?.state === "failed" && (
        <p className="note warning" role="alert">
          {t(codeKey(own.errorCode))}
        </p>
      )}
      <p className="note">{t(ai.on ? "enhance.honest" : "enlarge.honest")}</p>
    </Panel>
  );
}
