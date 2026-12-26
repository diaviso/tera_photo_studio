/** Petits éléments partagés par les écrans. */

import type { AssetDetail, AssetFlag, JobKind, JobPhase } from "@teraphoto/contracts";
import { type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { call, errorKey, noteThumbnails, thumbnailUrl } from "./api.ts";
import { type Key, useText } from "./i18n.ts";
import { Icon, type IconName } from "./icons.tsx";
import { listing, revision } from "./library.ts";
import { PHASES } from "./model.ts";
import { useStore } from "./store.ts";

/** Couleur de l'action : importer, agrandir, exporter ou trier. */
export type Hue = JobKind | "sort";

export function Button(props: {
  children: ReactNode;
  /** Absent pour un bouton qui envoie son formulaire. */
  onClick?: () => void;
  type?: "button" | "submit";
  icon?: IconName;
  kind?: "primary" | "quiet" | "danger";
  hue?: Hue;
  /** Travail lancé par ce bouton, pas encore commencé. */
  busy?: boolean;
  disabled?: boolean;
  /** Bouton à deux états. */
  pressed?: boolean;
  id?: string;
  /** Info-bulle, pour un bouton dont le mot peut être masqué faute de place. */
  title?: string;
}) {
  const { busy = false } = props;
  return (
    <button
      type={props.type ?? "button"}
      className={`button ${props.kind ?? ""}`}
      data-hue={props.hue}
      onClick={busy ? undefined : props.onClick}
      disabled={props.disabled ?? false}
      // Grisé, il perdrait le clavier au milieu du travail qu'il vient de lancer.
      aria-disabled={busy || undefined}
      aria-busy={busy}
      aria-pressed={props.pressed}
      data-id={props.id}
      title={props.title}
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
  /** Bouton à deux états. */
  pressed?: boolean;
  id?: string;
}) {
  return (
    <button
      type="button"
      className="button quiet square"
      aria-label={props.label}
      aria-pressed={props.pressed}
      title={props.label}
      onClick={props.onClick}
      disabled={props.disabled ?? false}
      data-id={props.id}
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
  hue?: Hue;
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
  look?: "cards" | "tabs";
  id?: string;
}) {
  const name = useId();
  return (
    <fieldset
      className={`segments ${props.look ?? ""}`}
      data-compact={props.compact}
      data-group={props.id}
    >
      <legend>{props.label}</legend>
      <div>
        {props.options.map((o) => (
          <label
            key={o.value}
            data-hue={o.hue}
            title={props.compact || props.look === "tabs" ? o.label : undefined}
          >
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
  const t = useText();
  const [typed, setTyped] = useState(String(props.value ?? ""));
  const { min, max } = props;
  const fits = (text: string) => text !== "" && Number(text) >= min && Number(text) <= max;
  const wrong = typed !== "" && !fits(typed);
  return (
    <Field label={props.label}>
      {(id) => (
        <>
          <input
            id={id}
            className="input"
            inputMode="numeric"
            value={typed}
            aria-invalid={props.value === null || wrong}
            aria-describedby={wrong ? `${id}-why` : undefined}
            onChange={(e) => {
              const text = e.target.value.replace(/\D/g, "").slice(0, 6);
              setTyped(text);
              props.onChange(fits(text) ? Number(text) : null);
            }}
          />
          {wrong && (
            <p className="note warning" id={`${id}-why`}>
              {t("field.between", { min, max })}
            </p>
          )}
        </>
      )}
    </Field>
  );
}

export function Panel(props: {
  title: string;
  id: string;
  icon?: IconName;
  hue?: Hue;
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
export function Ring(props: { part: number | null; hue: Hue; children?: ReactNode }) {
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
export function Done({ hue }: { hue: Hue }) {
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
revision.subscribe(() => details.clear());

export function usePhoto(assetId: string | null): AssetDetail | null {
  const at = useStore(revision);
  const [found, setFound] = useState<AssetDetail | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `at` signale un catalogue changé.
  useEffect(() => {
    let current = true;
    if (!assetId) return;
    let detail = details.get(assetId);
    if (!detail) {
      detail = call("asset.get", { assetId });
      details.set(assetId, detail);
      detail.catch(() => details.delete(assetId));
    }
    detail
      .then((d) => {
        noteThumbnails([d.summary]);
        if (current) setFound(d);
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [assetId, at]);
  return found?.summary.assetId === assetId ? found : null;
}

/** Une photo ne change pas de nom : on ne le demande qu'une fois. */
const names = new Map<string, string>();
listing.subscribe(() => {
  for (const a of listing.get().items.values()) names.set(a.assetId, a.fileName);
});

export function PhotoName({ assetId }: { assetId: string | null }) {
  const [name, setName] = useState<string | null>(null);
  const known = assetId ? names.get(assetId) : undefined;
  useEffect(() => {
    if (!assetId || known) return;
    let current = true;
    call("asset.get", { assetId })
      .then(({ summary }) => {
        names.set(assetId, summary.fileName);
        if (current) setName(summary.fileName);
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [assetId, known]);
  return <>{known ?? name ?? "…"}</>;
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

export function Select<T extends string | number>(props: {
  label: string;
  value: T;
  options: [T, string][];
  onChange: (value: T) => void;
  id?: string;
}) {
  return (
    <Field label={props.label}>
      {(id) => (
        <select
          id={id}
          className="input"
          value={props.value}
          data-id={props.id}
          onChange={(e) => {
            const chosen = props.options.find(([v]) => String(v) === e.target.value);
            if (chosen) props.onChange(chosen[0]);
          }}
        >
          {props.options.map(([v, text]) => (
            <option key={v} value={v}>
              {text}
            </option>
          ))}
        </select>
      )}
    </Field>
  );
}

/** Interrupteur : une phrase, oui ou non. */
export function Toggle(props: {
  label: string;
  note?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  id?: string;
}) {
  return (
    <label className="toggle">
      <input
        type="checkbox"
        role="switch"
        aria-checked={props.checked}
        checked={props.checked}
        onChange={(e) => props.onChange(e.target.checked)}
        data-id={props.id}
      />
      <span>
        {props.label}
        {props.note && <small>{props.note}</small>}
      </span>
    </label>
  );
}

const FIVE = [1, 2, 3, 4, 5];

/** Cinq étoiles. Cliquer sur la note actuelle la retire. */
export function Stars(props: {
  value: number | null;
  onChange?: (value: number) => void;
  /** Dans une liste, le clavier passe par les touches 0 à 5. */
  inside?: boolean;
}) {
  const t = useText();
  const { value, onChange } = props;
  const label =
    value === null ? t("stars.mixed") : value ? t.count("stars.n", value) : t("stars.none");
  if (!onChange)
    return (
      <span className="stars" role="img" aria-label={label}>
        {FIVE.slice(0, value ?? 0).map((n) => (
          <Icon key={n} name="star" />
        ))}
      </span>
    );
  return (
    <fieldset className="stars" aria-label={label} data-mixed={value === null}>
      {FIVE.map((n) => (
        <button
          type="button"
          key={n}
          tabIndex={props.inside ? -1 : 0}
          data-on={n <= (value ?? 0)}
          data-id={`star-${n}`}
          aria-pressed={n === value}
          aria-label={t.count("stars.n", n)}
          title={t.count("stars.n", n)}
          onClick={(e) => {
            e.stopPropagation();
            onChange(n === value ? 0 : n);
          }}
        >
          <Icon name="star" />
        </button>
      ))}
    </fieldset>
  );
}

const FLAGS: { flag: AssetFlag; key: Key; hint: string }[] = [
  { flag: "picked", key: "flag.pick", hint: "P" },
  { flag: "unmarked", key: "flag.unmark", hint: "U" },
  { flag: "rejected", key: "flag.reject", hint: "X" },
];

/** Retenir, laisser en attente, écarter. */
export function Flags(props: {
  value: AssetFlag | null;
  onChange: (flag: AssetFlag) => void;
  /** Lettres du clavier, dans la bibliothèque seulement. */
  hints?: boolean;
}) {
  const t = useText();
  return (
    <fieldset className="flags" aria-label={t("flag.title")}>
      {FLAGS.map(({ flag, key, hint }) => (
        <button
          type="button"
          key={flag}
          data-flag={flag}
          data-id={`flag-${flag}`}
          aria-pressed={props.value === flag}
          title={props.hints ? `${t(key)} (${hint})` : t(key)}
          onClick={() => props.onChange(flag)}
        >
          <Icon name={flag} />
          <span>{t(key)}</span>
        </button>
      ))}
    </fieldset>
  );
}

export interface MenuItem {
  label: string;
  icon?: IconName;
  /** Raccourci affiché à droite. */
  hint?: string;
  danger?: boolean;
  checked?: boolean;
  disabled?: boolean;
  id?: string;
  run: () => void;
}
export interface Spot {
  x: number;
  y: number;
}

/** Liste d'actions près du pointeur ou d'un bouton. `null` trace un trait. */
export function Menu(props: {
  label: string;
  at: Spot;
  items: (MenuItem | null)[];
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const { at, onClose } = props;
  useLayoutEffect(() => {
    const menu = box.current;
    if (!menu) return;
    menu.showPopover();
    const { width, height } = menu.getBoundingClientRect();
    menu.style.left = `${Math.max(8, Math.min(at.x, innerWidth - width - 8))}px`;
    menu.style.top = `${Math.max(8, Math.min(at.y, innerHeight - height - 8))}px`;
    menu.querySelector<HTMLElement>("button:enabled")?.focus();
  }, [at]);
  const move = (by: number) => {
    const all = [...(box.current?.querySelectorAll<HTMLElement>("button:enabled") ?? [])];
    if (!Number.isFinite(by)) {
      all.at(by < 0 ? 0 : -1)?.focus();
      return;
    }
    const now = all.indexOf(document.activeElement as HTMLElement);
    all[(now + by + all.length) % all.length]?.focus();
  };
  return (
    <div
      ref={box}
      className="menu"
      role="menu"
      popover="auto"
      aria-label={props.label}
      onToggle={(e) => e.newState === "closed" && onClose()}
      onKeyDown={(e) => {
        const ends = { Home: Number.NEGATIVE_INFINITY, End: Number.POSITIVE_INFINITY };
        const by = { ArrowDown: 1, ArrowUp: -1, ...ends }[e.key];
        if (by) {
          e.preventDefault();
          move(by);
        } else if (e.key === "Tab") {
          // On ne sort pas d'un menu en le laissant ouvert derrière soi.
          e.preventDefault();
          box.current?.hidePopover();
        }
        // Les touches de la bibliothèque n'agissent pas derrière un menu ouvert.
        e.stopPropagation();
      }}
    >
      {props.items.map((item, i) =>
        item ? (
          <button
            type="button"
            key={item.label}
            {...(item.checked === undefined
              ? { role: "menuitem" }
              : { role: "menuitemcheckbox", "aria-checked": item.checked })}
            disabled={item.disabled ?? false}
            data-danger={item.danger}
            data-id={item.id}
            onClick={() => {
              box.current?.hidePopover();
              item.run();
            }}
          >
            {item.checked ? <Icon name="check" /> : item.icon && <Icon name={item.icon} />}
            <span>{item.label}</span>
            {item.hint && <kbd>{item.hint}</kbd>}
          </button>
        ) : (
          // biome-ignore lint/suspicious/noArrayIndexKey: un trait n'a pas d'identité.
          <hr key={i} />
        ),
      )}
    </div>
  );
}

/** Bouton qui ouvre une liste d'actions sous lui. */
export function MenuButton(props: {
  label: string;
  items: (MenuItem | null)[];
  icon?: IconName;
  /** Texte du bouton ; sans lui, seule l'icône se voit. */
  children?: ReactNode;
  disabled?: boolean;
  id?: string;
}) {
  const [at, setAt] = useState<Spot | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      <button
        ref={button}
        type="button"
        className={props.children ? "button" : "button quiet square"}
        aria-haspopup="menu"
        aria-expanded={at !== null}
        aria-label={props.children ? undefined : props.label}
        title={props.label}
        disabled={props.disabled ?? false}
        data-id={props.id}
        onClick={(e) => {
          e.stopPropagation();
          const r = e.currentTarget.getBoundingClientRect();
          setAt({ x: r.left, y: r.bottom + 4 });
        }}
      >
        {props.icon && <Icon name={props.icon} />}
        {props.children}
      </button>
      {at && (
        <Menu
          label={props.label}
          at={at}
          items={props.items}
          onClose={() => {
            setAt(null);
            button.current?.focus();
          }}
        />
      )}
    </>
  );
}

/** Question qui bloque : réservée à ce qui ne s'annule pas. */
export function Dialog(props: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  className?: string;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const title = useId();
  const from = useRef<Element | null>(null);
  useLayoutEffect(() => {
    from.current = document.activeElement;
    box.current?.showModal();
  }, []);
  // Retirée d'un coup, la boîte ne rend pas d'elle-même le clavier à qui l'a ouverte.
  useEffect(
    () => () => {
      const back = from.current;
      if (document.activeElement === document.body && back instanceof HTMLElement) back.focus();
    },
    [],
  );
  return (
    <dialog
      ref={box}
      className={`dialog ${props.className ?? ""}`}
      aria-labelledby={title}
      onClose={props.onClose}
      onKeyDown={(e) => e.stopPropagation()}
      onPointerDown={(e) => e.target === box.current && box.current?.close()}
    >
      <div>
        <h2 id={title}>{props.title}</h2>
        {props.children}
      </div>
    </dialog>
  );
}

export function Confirm(props: {
  title: string;
  text: string;
  action: string;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const t = useText();
  return (
    <Dialog title={props.title} onClose={props.onClose}>
      <p>{props.text}</p>
      <div className="row end">
        <Button onClick={props.onClose}>{t("dialog.cancel")}</Button>
        <Button
          kind="danger"
          id="confirm"
          onClick={() => {
            props.onClose();
            props.onConfirm();
          }}
        >
          {props.action}
        </Button>
      </div>
    </Dialog>
  );
}

/** Nom à donner sur place : Entrée valide, Échap abandonne. */
export function NameField(props: {
  label: string;
  initial?: string;
  onDone: (name: string | null) => void;
  id?: string;
}) {
  const [text, setText] = useState(props.initial ?? "");
  const over = useRef(false);
  const finish = (name: string | null) => {
    if (over.current) return;
    over.current = true;
    props.onDone(name);
  };
  return (
    <input
      className="input"
      // biome-ignore lint/a11y/noAutofocus: le champ apparaît parce qu'on vient de le demander.
      autoFocus
      aria-label={props.label}
      placeholder={props.label}
      value={text}
      maxLength={120}
      data-id={props.id}
      onFocus={(e) => e.target.select()}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => finish(text)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(text);
        if (e.key === "Escape") finish(null);
      }}
    />
  );
}
