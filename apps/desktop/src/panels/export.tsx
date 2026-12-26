import type {
  ExportPlanItem,
  ExportSummary,
  JobSummary,
  PixelSize,
  RenditionSpec,
  Settings,
} from "@teraphoto/contracts";
import { type CSSProperties, useEffect, useId, useRef, useState } from "react";
import { call, errorKey } from "../api.ts";
import { allFinished, finished, jobs, progress, refreshJob, watched } from "../data.ts";
import { useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { status } from "../model.ts";
import { still } from "../motion.ts";
import { kept } from "../nav.ts";
import { fail, toast } from "../notices.ts";
import { flush } from "../retouch/session.ts";
import { change, useSettings } from "../settings.ts";
import { useStore, value } from "../store.ts";
import {
  Button,
  Done,
  Field,
  IconButton,
  NumberField,
  Panel,
  Segments,
  Select,
  Steps,
  Toggle,
  usePhoto,
} from "../ui.tsx";
import { MarkChoice } from "./mark.tsx";
import { example, PIECES, problem, sizeAfter, USUAL } from "./naming.ts";

/** Dossier choisi, valable tant que l'application reste ouverte. */
export const destination = value<{ grantId: string; name: string } | null>(null);

export async function chooseFolder(): Promise<void> {
  try {
    const { grants } = await call("picker.open", { purpose: "export_folder", multiple: false });
    const grant = grants[0];
    if (grant) destination.set({ grantId: grant.grantId, name: grant.displayName });
  } catch (e) {
    fail(e);
  }
}

/** Taille finale d'un export. `own` : celle du résultat. */
type Sizing = "own" | "side" | "print";
const sizing = value<Sizing>("own");
const side = value<number | null>(2048);
/** Largeur, hauteur en millimètres, points par pouce. */
const paper = value<(number | null)[]>([150, 100, 300]);
type Frame = { fit: "contain" | "cover" | "pad"; paper?: "white" | "black" };
const frame = value<Frame>({ fit: "contain" });
const mark = value<string | null>(null);
/** Nom donné aux fichiers, retenu tant que la fenêtre reste ouverte. */
const naming = kept<string>("export-name", USUAL);

/** `undefined` : une taille reste à écrire. */
function wanted(): RenditionSpec["dimension"] | undefined {
  if (sizing.get() === "side") {
    const pixels = side.get();
    return pixels ? { mode: "long_edge", pixels } : undefined;
  }
  if (sizing.get() === "print") {
    const [widthMm, heightMm, ppi] = paper.get();
    if (!widthMm || !heightMm || !ppi) return undefined;
    const dots = (mm: number) => Math.max(16, Math.round((mm / 25.4) * ppi));
    return { mode: "box", width: dots(widthMm), height: dots(heightMm), ...frame.get() };
  }
  return null;
}

type Choices = Settings["export"];

/** Ce que chaque format sait garder. ProPhoto est trop large pour 8 bits : il lui faut 16. */
export function suited(c: Choices): Choices {
  const deep = c.format === "png" || c.format === "tiff";
  const wide = c.color.kind === "prophoto";
  const color = wide && !deep ? ({ kind: "srgb" } as const) : c.color;
  return { ...c, color, bitDepth: deep ? (wide ? 16 : c.bitDepth) : 8 };
}

const LOOKS = [
  ["srgb", "export.srgb"],
  ["display_p3", "export.p3"],
  ["adobe_rgb", "export.adobe"],
  ["prophoto", "export.prophoto"],
] as const;

/** Format et options, retenus d'un export à l'autre. Les mêmes choix sont dans les réglages. */
export function ExportChoices() {
  const t = useText();
  const c = suited(useSettings().export);
  const set = (part: Partial<Choices>) => change("export", suited({ ...c, ...part }));
  const deep = c.format === "png" || c.format === "tiff";
  return (
    <>
      <Segments
        label={t("export.format")}
        value={c.format}
        // Le TIFF sert à garder ou à imprimer : 16 bits d'office.
        onChange={(format) => set({ format, bitDepth: format === "tiff" ? 16 : 8 })}
        options={[
          { value: "jpeg", label: "JPEG" },
          { value: "png", label: "PNG" },
          { value: "tiff", label: "TIFF" },
          { value: "webp", label: "WebP" },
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
        <p className="note">{t(`export.about_${c.format}`)}</p>
      )}
      {deep && c.color.kind !== "prophoto" && (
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
        value={c.color.kind === "custom" ? "srgb" : c.color.kind}
        onChange={(kind) => set({ color: { kind } })}
        options={LOOKS.filter(([kind]) => deep || kind !== "prophoto").map(([k, name]) => [
          k,
          t(name),
        ])}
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
      <Toggle
        id="export-provenance"
        label={t("export.provenance")}
        note={t("export.provenance_text")}
        checked={c.provenance ?? false}
        onChange={(provenance) => set({ provenance })}
      />
    </>
  );
}

/** Rend ces photos à leur taille, retouches comprises : c'est ce que l'on exporte. */
async function prepare(
  assetIds: string[],
  onJobs: (ids: string[]) => void,
): Promise<{ ready: string[]; undecided: number }> {
  const { planId, planHash } = await call("batch.plan", {
    assetIds,
    workflow: { workflowId: "classic-upscale", version: 1 },
    dimension: null,
    upscaleOnly: true,
    folderGrantId: null,
  });
  const { jobIds } = await call("batch.start", { planId, planHash, consentIds: [] });
  for (const id of jobIds) watched.add(id);
  onJobs(jobIds);
  try {
    const done = await allFinished(jobIds);
    return {
      ready: done.flatMap((j) =>
        j.state === "completed" && j.artifact ? [j.artifact.artifactId] : [],
      ),
      undecided: done.filter((j) => j.state === "needs_review").length,
    };
  } finally {
    for (const id of jobIds) watched.delete(id);
  }
}

/** Avancement des photos que l'on prépare, avant l'export lui-même. */
function Preparing({ ids }: { ids: string[] }) {
  const t = useText();
  const steps = useStore(progress);
  const mine = useStore(jobs).filter((j) => ids.includes(j.jobId));
  const now = status({ id: "", jobs: mine }, steps);
  const step = now.running ? steps.get(now.running.jobId) : undefined;
  const inside = step?.done != null && step.total ? step.done / step.total : null;
  return (
    <div aria-live="polite" data-id="preparing">
      <Steps kind="develop" phase={now.phase} part={inside} />
      <p className="note">
        {ids.length > 1
          ? t("export.preparing_many", { done: now.over, total: ids.length })
          : t("export.preparing")}
      </p>
    </div>
  );
}

/** Taille du fichier : celle du résultat, ou plus petite pour un écran ou un tirage. */
function FinalSize() {
  const t = useText();
  const how = useStore(sizing);
  const most = useStore(side);
  const sheet = useStore(paper);
  const edges = useStore(frame);
  return (
    <>
      <Segments<Sizing>
        label={t("export.size")}
        id="export-sizing"
        value={how}
        onChange={sizing.set}
        options={[
          { value: "own", label: t("export.size_own") },
          { value: "side", label: t("export.size_side") },
          { value: "print", label: t("export.size_print") },
        ]}
      />
      {how === "side" && (
        <NumberField
          label={t("export.side")}
          min={64}
          max={30_000}
          value={most}
          onChange={side.set}
        />
      )}
      {how === "print" && (
        <div className="row">
          {(
            [
              ["export.print_width", 10, 2000],
              ["export.print_height", 10, 2000],
              ["export.ppi", 72, 600],
            ] as const
          ).map(([name, min, max], i) => (
            <NumberField
              key={name}
              label={t(name)}
              min={min}
              max={max}
              value={sheet[i] ?? null}
              onChange={(n) => paper.set(sheet.map((old, k) => (k === i ? n : old)))}
            />
          ))}
        </div>
      )}
      {how === "print" && (
        <Segments<string>
          label={t("export.frame")}
          id="export-frame"
          value={edges.fit === "pad" ? `pad_${edges.paper ?? "white"}` : edges.fit}
          onChange={(v) =>
            frame.set(
              v === "cover" || v === "contain"
                ? { fit: v }
                : { fit: "pad", paper: v === "pad_black" ? "black" : "white" },
            )
          }
          options={[
            { value: "contain", label: t("export.frame_whole") },
            { value: "cover", label: t("export.frame_cut") },
            { value: "pad_white", label: t("export.frame_white") },
            { value: "pad_black", label: t("export.frame_black") },
          ]}
        />
      )}
      {how !== "own" && (
        <p className="note">
          {t(how === "print" ? `export.frame_${edges.fit}_text` : "export.size_note")}
        </p>
      )}
    </>
  );
}

/** Nom des fichiers : du texte, et des morceaux que l'application remplit. */
function NameChoice(props: { many: boolean; assetId: string | null; size: PixelSize | null }) {
  const t = useText();
  const text = useStore(naming);
  const { format } = useSettings().export;
  const photo = usePhoto(props.assetId)?.summary;
  const field = useRef<HTMLInputElement>(null);
  /** Où le curseur était : un morceau s'y ajoute. */
  const caret = useRef<[number, number] | null>(null);
  const [said, shown] = [useId(), useId()];
  const wrong = problem(text, props.many);
  const put = (piece: string) => {
    const [from, to] = caret.current ?? [text.length, text.length];
    naming.set(text.slice(0, from) + piece + text.slice(to));
    const at = from + piece.length;
    caret.current = [at, at];
    requestAnimationFrame(() => {
      field.current?.focus();
      field.current?.setSelectionRange(at, at);
    });
  };
  const whole = props.size ?? photo?.size ?? null;
  const size = whole && sizeAfter(whole, wanted() ?? null);
  return (
    <>
      <Field label={t("name.title")}>
        {(id) => (
          <div className="row pack">
            <input
              ref={field}
              id={id}
              className="input"
              value={text}
              spellCheck={false}
              aria-invalid={wrong !== null}
              aria-describedby={wrong ? said : shown}
              data-id="export-name"
              onChange={(e) => naming.set(e.target.value)}
              onSelect={(e) => {
                const { selectionStart, selectionEnd, value: now } = e.currentTarget;
                caret.current = [selectionStart ?? now.length, selectionEnd ?? now.length];
              }}
            />
            <IconButton
              label={t("name.usual")}
              icon="reset"
              id="export-name-reset"
              disabled={text === USUAL}
              onClick={() => naming.set(USUAL)}
            />
          </div>
        )}
      </Field>
      <fieldset className="row pieces" aria-label={t("name.pieces")}>
        {PIECES.map(([piece, name]) => (
          <button
            type="button"
            className="pill"
            key={piece}
            data-id={`name-${piece.slice(1, -1)}`}
            onClick={() => put(piece)}
          >
            <Icon name="plus" />
            {t(name)}
          </button>
        ))}
      </fieldset>
      {wrong ? (
        <p className="problem" id={said} role="alert">
          {t(wrong)}
        </p>
      ) : (
        <p className="note" id={shown} data-id="export-example">
          {t("name.example", {
            name: example(text, photo?.fileName ?? t("name.sample"), size, format),
          })}
        </p>
      )}
    </>
  );
}

/** Exporte des résultats déjà calculés, ou des photos à leur propre taille. */
export function ExportPanel(props: {
  artifactIds: string[];
  /** Photos à préparer d'abord, s'il n'y a pas encore de résultat. */
  assetIds?: string[];
  size?: PixelSize;
  /** Le résultat attend encore l'avis de l'utilisateur. */
  undecided?: boolean;
}) {
  const { artifactIds, assetIds = [], size } = props;
  const t = useText();
  const c = suited(useSettings().export);
  const folder = useStore(destination);
  const [job, setJob] = useState<string | null>(null);
  const [preparing, setPreparing] = useState<string[] | null>(null);
  const [starting, setStarting] = useState(false);
  const [done, setDone] = useState<{ job: JobSummary; file: ExportSummary | null } | null>(null);
  const [left, setLeft] = useState<{ count: number; items: ExportPlanItem[] } | null>(null);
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

  const start = async () => {
    const dimension = wanted();
    if (!folder || dimension === undefined) return;
    const rendition: RenditionSpec = {
      dimension,
      upscaleOnly: false,
      format: c.format,
      bitDepth: c.bitDepth,
      quality: c.format === "jpeg" ? c.quality : null,
      color: c.color,
      metadata: c.metadata,
      watermarkId: mark.get(),
    };
    setStarting(true);
    setDone(null);
    setLeft(null);
    try {
      // Les derniers réglages d'abord : l'export porte sur ce que l'on voit.
      await flush();
      const { ready, undecided } =
        artifactIds.length > 0
          ? { ready: artifactIds, undecided: 0 }
          : await prepare(assetIds, setPreparing);
      setPreparing(null);
      if (undecided > 0) toast(t.count("toast.review_some", undecided));
      if (ready.length === 0) {
        if (undecided === 0) toast(t("toast.develop_failed"), "bad");
        return;
      }
      const plan = await call("export.plan", {
        artifactIds: ready,
        renditions: [rendition],
        destinationGrantId: folder.grantId,
        nameTemplate: naming.get(),
        provenance: c.provenance ?? false,
      });
      const { planId, planHash } = plan;
      // Dit dès le départ, et gardé après la fin : un fichier absent ne passe jamais inaperçu.
      if (plan.refused > 0) {
        setLeft({ count: plan.refused, items: plan.items.filter((i) => i.refusedKey) });
      }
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
      setPreparing(null);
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
  // biome-ignore lint/correctness/useExhaustiveDependencies: ces valeurs signalent la suite.
  useEffect(() => {
    outcome.current?.scrollIntoView({ block: "nearest", behavior: still() ? "auto" : "smooth" });
  }, [job, done, preparing]);

  useStore(sizing);
  useStore(side);
  useStore(paper);
  useStore(frame);
  const sized = wanted() !== undefined;
  const busy = starting || job !== null;
  const count = artifactIds.length || assetIds.length;
  const many = count > 1;
  const named = problem(useStore(naming), many) === null;
  const report = done?.job.report;
  return (
    <Panel title={t("export.title")} id="export" icon="export" hue="export">
      {size && (
        <p className="size-now">
          <strong data-id="export-size">{t.pixels(size)}</strong>
          <span className="muted">{t.megapixels(size)}</span>
        </p>
      )}
      <FinalSize />
      <ExportChoices />
      <MarkChoice value={useStore(mark)} onChange={mark.set} />
      <NameChoice many={many} assetId={assetIds[0] ?? null} size={size ?? null} />
      <div className="field">
        <span className="label">{t("export.folder")}</span>
        <div className="row">
          {folder && <strong className="ellipsis">{folder.name}</strong>}
          <Button icon="folder" id="export-folder" onClick={chooseFolder}>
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
        disabled={!folder || !!props.undecided || !sized || !named}
      >
        {many ? t("export.start_many", { n: count }) : t("export.start")}
      </Button>
      {props.undecided && <p className="note warning">{t("toast.review_first")}</p>}
      <div ref={outcome} className="outcome">
        {preparing && <Preparing ids={preparing} />}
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
                  total: count,
                })}
              </p>
            )}
          </div>
        )}
        {left && (
          <div className="receipt" role="status" data-id="export-left">
            <p>
              <strong>{t.count("export.left", left.count)}</strong>
            </p>
            {[...new Set(left.items.map((i) => i.refusedKey ?? ""))].map((key) => (
              <p className="note warning" key={key}>
                {t.message(key)}
              </p>
            ))}
            <details>
              <summary>{t("export.left_which")}</summary>
              <ul className="notes">
                {left.items.map((i) => (
                  <li key={`${i.artifactId}-${i.rendition}`}>{i.fileName}</li>
                ))}
              </ul>
              {left.count > left.items.length && (
                <p className="note">
                  {t("export.left_more", { n: left.count - left.items.length })}
                </p>
              )}
            </details>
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
    </Panel>
  );
}
