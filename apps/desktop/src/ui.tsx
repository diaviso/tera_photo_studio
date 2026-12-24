/** Petits éléments partagés par les écrans. */

import type { AssetDetail, JobKind, JobPhase } from "@teraphoto/contracts";
import { type ReactNode, useEffect, useId, useState } from "react";
import { call, errorKey, thumbnailUrl } from "./api.ts";
import { photos } from "./data.ts";
import { useText } from "./i18n.ts";
import { Icon, type IconName } from "./icons.tsx";
import { PHASES } from "./model.ts";
import { useStore } from "./store.ts";

export function Button(props: {
  children: ReactNode;
  onClick: () => void;
  icon?: IconName;
  kind?: "primary" | "quiet";
  /** Couleur de l'action : importer, agrandir ou exporter. */
  hue?: JobKind;
  /** Travail lancé par ce bouton, pas encore commencé. */
  busy?: boolean;
  disabled?: boolean;
  id?: string;
}) {
  const { busy = false } = props;
  return (
    <button
      type="button"
      className={`button ${props.kind ?? ""}`}
      data-hue={props.hue}
      onClick={props.onClick}
      disabled={busy || (props.disabled ?? false)}
      aria-busy={busy}
      data-id={props.id}
    >
      {busy ? <span className="spinner" /> : props.icon && <Icon name={props.icon} />}
      {props.children}
    </button>
  );
}

export function IconButton(props: {
  label: string;
  icon: IconName;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className="button quiet square"
      aria-label={props.label}
      title={props.label}
      onClick={props.onClick}
      disabled={props.disabled ?? false}
    >
      <Icon name={props.icon} />
    </button>
  );
}

interface Option<T> {
  value: T;
  label: string;
  icon?: IconName;
  /** Couleur de l'action que ce choix ouvre. */
  hue?: JobKind;
  /** Précision sous le choix, ou pastille de couleur. */
  extra?: ReactNode;
}

/** Choix exclusif : flèches du clavier et lecteur d'écran fournis par Windows. */
export function Segments<T extends string | number>(props: {
  label: string;
  value: T;
  options: Option<T>[];
  onChange: (value: T) => void;
  /** N'affiche que les icônes ; le texte reste lu et montré au survol. */
  compact?: boolean;
  look?: "cards";
  id?: string;
}) {
  const name = useId();
  return (
    <fieldset className={`segments ${props.look ?? ""}`} data-compact={props.compact}>
      <legend>{props.label}</legend>
      <div>
        {props.options.map((o) => (
          <label key={o.value} data-hue={o.hue} title={props.compact ? o.label : undefined}>
            <input
              type="radio"
              name={name}
              value={o.value}
              checked={o.value === props.value}
              onChange={() => props.onChange(o.value)}
              data-id={props.id && `${props.id}-${o.value}`}
            />
            <span>
              {o.icon && <Icon name={o.icon} />}
              <span className="label">{o.label}</span>
              {o.extra}
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export function Field(props: { label: ReactNode; children: (id: string) => ReactNode }) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      {props.children(id)}
    </div>
  );
}

/** Nombre entier saisi librement ; `null` tant qu'il n'est pas valable. */
export function NumberField(props: {
  label: string;
  value: number | null;
  min: number;
  max: number;
  onChange: (value: number | null) => void;
}) {
  const [typed, setTyped] = useState(String(props.value ?? ""));
  return (
    <Field label={props.label}>
      {(id) => (
        <input
          id={id}
          className="input"
          inputMode="numeric"
          value={typed}
          aria-invalid={props.value === null}
          onChange={(e) => {
            const text = e.target.value.replace(/\D/g, "").slice(0, 6);
            setTyped(text);
            const n = Number(text);
            props.onChange(text !== "" && n >= props.min && n <= props.max ? n : null);
          }}
        />
      )}
    </Field>
  );
}

export function Panel(props: {
  title: string;
  id: string;
  icon?: IconName;
  hue?: JobKind;
  children: ReactNode;
}) {
  return (
    <section
      className="panel"
      aria-labelledby={`${props.id}-title`}
      data-id={props.id}
      data-hue={props.hue}
    >
      <h2 id={`${props.id}-title`}>
        {props.icon && (
          <span className="badge-icon">
            <Icon name={props.icon} />
          </span>
        )}
        {props.title}
      </h2>
      {props.children}
    </section>
  );
}

export function Bar({ part, label }: { part: number | null; label: string }) {
  return part === null ? (
    <progress className="bar" aria-label={label} />
  ) : (
    <progress className="bar" aria-label={label} max={1} value={part} />
  );
}

const ROUND = 2 * Math.PI * 15;

/** Anneau d'avancement ; tourne si l'avancement n'est pas mesurable. */
export function Ring(props: { part: number | null; hue: JobKind; children?: ReactNode }) {
  const { part } = props;
  return (
    <span className="ring" data-hue={props.hue} data-unknown={part === null}>
      <svg viewBox="0 0 36 36" aria-hidden="true">
        <circle cx="18" cy="18" r="15" />
        <circle
          cx="18"
          cy="18"
          r="15"
          strokeDasharray={ROUND}
          strokeDashoffset={ROUND * (1 - (part ?? 0.25))}
        />
      </svg>
      <span>{props.children}</span>
    </span>
  );
}

/** Coche qui se dessine une fois. */
export function Done({ hue }: { hue: JobKind }) {
  return (
    <span className="done-mark" data-hue={hue}>
      <svg viewBox="0 0 36 36" aria-hidden="true">
        <circle cx="18" cy="18" r="15" pathLength={1} />
        <path d="M11 18.500l5 5L25.500 13.500" pathLength={1} />
      </svg>
    </span>
  );
}

/** Étapes réelles du travail ; celle en cours se remplit. */
export function Steps(props: { kind: JobKind; phase: JobPhase | null; part: number | null }) {
  const t = useText();
  const phases = PHASES[props.kind];
  const at = props.phase ? phases.indexOf(props.phase) : -1;
  return (
    <ol className="steps" data-hue={props.kind}>
      {phases.map((phase, i) => {
        const state = i < at ? "over" : i === at ? "now" : "next";
        return (
          <li key={phase} data-state={state} aria-current={state === "now" ? "step" : undefined}>
            <Bar
              part={state === "over" ? 1 : state === "now" ? props.part : 0}
              label={t(`phase.${phase}`)}
            />
            <span>{t(`phase.${phase}`)}</span>
          </li>
        );
      })}
    </ol>
  );
}

/** Vignette qui apparaît en fondu une fois chargée. */
export function Thumb({ assetId }: { assetId: string }) {
  const [ready, setReady] = useState(false);
  return (
    <img
      className="thumb"
      src={thumbnailUrl(assetId)}
      alt=""
      draggable={false}
      data-ready={ready}
      onLoad={() => setReady(true)}
      onError={() => setReady(true)}
    />
  );
}

export function Empty(props: {
  icon: IconName;
  title: string;
  text: string;
  children?: ReactNode;
}) {
  return (
    <div className="empty">
      <span className="empty-icon">
        <Icon name={props.icon} />
      </span>
      <h1>{props.title}</h1>
      <p>{props.text}</p>
      <div className="row">{props.children}</div>
    </div>
  );
}

const details = new Map<string, Promise<AssetDetail>>();

export function usePhoto(assetId: string | null): AssetDetail | null {
  const [found, setFound] = useState<AssetDetail | null>(null);
  useEffect(() => {
    let current = true;
    setFound(null);
    if (!assetId) return;
    // Une photo du catalogue ne change jamais : son contenu fait son identité.
    let detail = details.get(assetId);
    if (!detail) {
      detail = call("asset.get", { assetId });
      details.set(assetId, detail);
      detail.catch(() => details.delete(assetId));
    }
    detail.then((d) => current && setFound(d)).catch(() => {});
    return () => {
      current = false;
    };
  }, [assetId]);
  return found?.summary.assetId === assetId ? found : null;
}

export function PhotoName({ assetId }: { assetId: string | null }) {
  const loaded = useStore(photos).items.find((a) => a.assetId === assetId);
  const detail = usePhoto(loaded ? null : assetId);
  return <>{loaded?.fileName ?? detail?.summary.fileName ?? "…"}</>;
}

/** Résultat d'une demande au cœur, refaite quand `key` change. */
export function useReply<T>(
  key: string | null,
  ask: () => Promise<T>,
  delay = 0,
): { data: T | null; error: string | null } {
  const [reply, setReply] = useState<{ key: string | null; data: T | null; error: string | null }>({
    key: null,
    data: null,
    error: null,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` décrit toute la demande.
  useEffect(() => {
    if (key === null) return;
    let current = true;
    const timer = setTimeout(() => {
      ask().then(
        (data) => current && setReply({ key, data, error: null }),
        (e) => current && setReply({ key, data: null, error: errorKey(e) }),
      );
    }, delay);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [key]);
  return reply.key === key ? reply : { data: null, error: null };
}
