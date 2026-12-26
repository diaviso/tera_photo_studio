/** Contrôle d'un résultat : ce qui a été vérifié, l'avis demandé, et ce qui lui a été fait. */

import type {
  CropRect,
  GuardMeasure,
  GuardReport,
  PixelSize,
  ProvenanceOperation,
  ProvenanceReport,
  ReviewDecision,
} from "@teraphoto/contracts";
import { type CSSProperties, useEffect, useState } from "react";
import { call } from "../api.ts";
import { reloadJobs } from "../data.ts";
import { type Key, type Translate, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { revision } from "../library.ts";
import { fail, toast } from "../notices.ts";
import { useStore, value } from "../store.ts";
import { Button } from "../ui.tsx";
import type { Place } from "../viewer.tsx";

type Tone = "good" | "warn" | "bad";

function verdict(r: GuardReport): { tone: Tone; title: Key } {
  if (r.verdict === "PASS") return { tone: "good", title: "guard.pass" };
  if (r.verdict === "REJECT") return { tone: "bad", title: "guard.reject" };
  if (!r.review) return { tone: "warn", title: "guard.review" };
  return r.review.decision === "accept"
    ? { tone: "good", title: "guard.accepted" }
    : { tone: "bad", title: "guard.refused" };
}

/** Une part se lit en pour cent ; un écart de couleur, en points. */
function shown(t: Translate, key: string, n: number): string {
  if (key === "guard.detail_kept" || key === "guard.seam") return `${Math.round(n * 100)}\u00a0%`;
  if (key === "guard.learnt_drift")
    return `${(n * 100).toLocaleString(t.language, { maximumFractionDigits: 2 })}\u00a0%`;
  return n.toLocaleString(t.language, { maximumFractionDigits: 1 });
}

function Measure({ m }: { m: GuardMeasure }) {
  const t = useText();
  const [n, min, max] = [m.value, m.min, m.max].map((v) => shown(t, m.key, v)) as [
    string,
    string,
    string,
  ];
  // La barre laisse voir un dépassement : la zone permise n'en occupe que les deux tiers.
  const end = m.max * 1.5;
  const at = (v: number) => Math.min(Math.max(v / end, 0), 1);
  const style = {
    "--from": at(m.min),
    "--to": at(m.max),
    "--at": at(m.value),
  } as CSSProperties;
  const inside = m.value >= m.min && m.value <= m.max;
  return (
    <li data-inside={inside}>
      <span>{t.message(m.key)}</span>
      <span className="muted">
        {m.min > 0 ? t("guard.between", { n, min, max }) : t("guard.up_to", { n, max })}
      </span>
      <i className="gauge" style={style} aria-hidden="true" />
    </li>
  );
}

/** Endroit d'un résultat montré sur la photo. */
export const spot = value<{ artifactId: string; area: CropRect } | null>(null);
/** Un carré de quelques points resterait invisible : le cadre a au moins ce côté. */
const LEAST = 36;

/** Cadre autour de l'endroit le plus touché. */
export function SpotFrame(props: { area: CropRect; size: PixelSize; place: Place }) {
  const { area, size, place } = props;
  const side = (part: number, of: number) => Math.max(part * of * place.scale, LEAST);
  const [width, height] = [side(area.width, size.width), side(area.height, size.height)];
  const left = place.left + (area.x + area.width / 2) * size.width * place.scale - width / 2;
  const top = place.top + (area.y + area.height / 2) * size.height * place.scale - height / 2;
  return <i className="worst" data-id="worst" style={{ left, top, width, height }} />;
}

function Worst({ artifactId, area }: { artifactId: string; area: CropRect }) {
  const t = useText();
  const shown = useStore(spot)?.artifactId === artifactId;
  useEffect(
    () => () => {
      if (spot.get()?.artifactId === artifactId) spot.set(null);
    },
    [artifactId],
  );
  const middle = (from: number, part: number) => Math.round((from + part / 2) * 100);
  return (
    <>
      <Button
        icon="target"
        id="guard-worst"
        pressed={shown}
        onClick={() => spot.set(shown ? null : { artifactId, area })}
      >
        {t("guard.worst")}
      </Button>
      <p role="status">
        {shown &&
          t("guard.worst_at", {
            x: middle(area.x, area.width),
            y: middle(area.y, area.height),
          })}
      </p>
    </>
  );
}

export function GuardCard({ artifactId }: { artifactId: string }) {
  const t = useText();
  const at = useStore(revision);
  const [found, setFound] = useState<GuardReport | null>(null);
  const [busy, setBusy] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `at` signale un catalogue changé.
  useEffect(() => {
    let current = true;
    call("guard.get", { artifactId })
      .then((r) => current && setFound(r))
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [artifactId, at]);
  if (found?.artifactId !== artifactId) return null;
  const decide = async (decision: ReviewDecision) => {
    setBusy(true);
    try {
      const { guardId, artifactSha256 } = found;
      const { applied, report } = await call("guard.review", { guardId, artifactSha256, decision });
      setFound(report);
      // Un résultat refusé quitte la liste : le dire avant qu'il disparaisse.
      if (applied && decision === "refuse") toast(t("guard.refused"));
      await reloadJobs();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const { tone, title } = verdict(found);
  const waiting = found.verdict === "REVIEW" && !found.review;
  const blocked = found.blockedKey;
  const decided = blocked === "errors.review_required" || blocked === "errors.review_refused";
  const worst = found.measures.find((m) => m.at)?.at;
  return (
    <div className={`guard ${tone}`} data-id="guard" data-verdict={found.verdict}>
      <Icon name={tone === "good" ? "shield" : "warning"} />
      <div className="stack">
        <p className="verdict">
          <strong>{t(title)}</strong>
          <span className="pill">{t(`mode.${found.identityMode.toLowerCase()}` as Key)}</span>
        </p>
        {found.reasonKeys.map((k) => (
          <p key={k}>{t.message(k)}</p>
        ))}
        {found.measures.length > 0 && (
          <ul className="measures" aria-label={t("guard.measures")}>
            {found.measures.map((m) => (
              <Measure key={m.key} m={m} />
            ))}
          </ul>
        )}
        {worst && <Worst artifactId={artifactId} area={worst} />}
        {blocked && !decided && <p className="problem">{t.message(blocked)}</p>}
        {waiting && <p>{t("guard.compare")}</p>}
        {found.verdict === "REVIEW" && (
          <div className="row">
            {found.review?.decision !== "accept" && (
              <Button
                icon="check"
                id="review-accept"
                busy={busy}
                onClick={() => void decide("accept")}
              >
                {t("guard.accept")}
              </Button>
            )}
            {found.review?.decision !== "refuse" && (
              <Button
                kind="quiet"
                id="review-refuse"
                disabled={busy}
                onClick={() => void decide("refuse")}
              >
                {t("guard.refuse")}
              </Button>
            )}
          </div>
        )}
        <Provenance artifactId={artifactId} />
      </div>
    </div>
  );
}

function describe(t: Translate, o: ProvenanceOperation): string {
  const number = (n: number) => n.toLocaleString(t.language, { maximumFractionDigits: 2 });
  // Le rang de la zone suit : « Exposition : 0,5 (zone 1) ».
  const name = t.setting(o.zone == null ? o.key : o.key.replace(".masks.", "."));
  const more = [
    o.zone != null && t("provenance.zone", { n: o.zone }),
    o.onPeople != null && t("provenance.on_people", { n: number(o.onPeople) }),
  ].filter(Boolean);
  const value = o.value == null ? name : `${name}\u00a0: ${number(o.value)}`;
  return more.length > 0 ? `${value} (${more.join(", ")})` : value;
}

/** Tout ce qui a été fait à ce résultat, ou à ce fichier exporté. */
export function Provenance(props: { artifactId?: string; exportId?: string }) {
  const t = useText();
  const { artifactId = null, exportId = null } = props;
  const [open, setOpen] = useState(false);
  const [report, setReport] = useState<ProvenanceReport | null>(null);
  useEffect(() => {
    if (!open) return;
    let current = true;
    call("provenance.get", { artifactId, exportId })
      .then((r) => current && setReport(r))
      .catch(fail);
    return () => {
      current = false;
    };
  }, [open, artifactId, exportId]);
  return (
    <details
      className="provenance"
      data-id="provenance"
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary>{t("provenance.title")}</summary>
      {report && (
        <>
          <p>{report.statement[t.language]}</p>
          <ul>
            {report.operations.length === 0 && <li>{t("provenance.nothing")}</li>}
            {report.operations.map((o, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: liste figée, réglages parfois répétés.
              <li key={i}>{describe(t, o)}</li>
            ))}
          </ul>
          <dl className="facts">
            <dt>{t("provenance.sizes")}</dt>
            <dd>
              {t("provenance.from_to", {
                from: t.pixels(report.originalSize),
                to: t.pixels(report.finalSize),
              })}
            </dd>
            {report.learnt && (
              <>
                <dt>{t("provenance.learnt")}</dt>
                <dd>
                  {report.learnt.name}
                  {` · ${t("provenance.learnt_part", { n: Math.round(report.learnt.alpha * 100) })}`}
                  {report.learnt.service
                    ? ` · ${t("provenance.by_service", {
                        name: report.learnt.service.name,
                        date: t.date(report.learnt.service.sentAt),
                      })}`
                    : ` · ${report.learnt.chip?.maker ?? t("provenance.processor")}`}
                </dd>
              </>
            )}
            {report.classicBecause && (
              <>
                <dt>{t("provenance.classic")}</dt>
                <dd>{t.message(report.classicBecause)}</dd>
              </>
            )}
            {report.engine && (
              <>
                <dt>{t("provenance.engine")}</dt>
                <dd>
                  {report.engine.name} {report.engine.version}
                </dd>
              </>
            )}
            <dt>{t("provenance.checked")}</dt>
            <dd>{t.date(report.guard.checkedAt)}</dd>
            {report.file && (
              <>
                <dt>{t("provenance.file")}</dt>
                <dd className="mono">{report.file.sha256.slice(0, 16)}…</dd>
                <dt>{t("provenance.file_size")}</dt>
                <dd>
                  {report.file.size.width} × {report.file.size.height}
                  {report.file.frame === "cover" && ` · ${t("provenance.cut")}`}
                  {report.file.frame === "pad" && ` · ${t("provenance.margins")}`}
                  {report.file.watermark && ` · ${t("provenance.watermark")}`}
                </dd>
              </>
            )}
          </dl>
        </>
      )}
    </details>
  );
}
