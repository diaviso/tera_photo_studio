/** Curseur d'un réglage : un nom, une valeur que l'on peut taper, une piste. */

import { type CSSProperties, type ReactNode, useId, useState } from "react";
import { isKey, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import type { Range } from "./recipe.ts";

export interface DialProps {
  label: string;
  value: number;
  range: Range;
  /** Valeur sans effet, où revient un double clic. */
  neutral?: number;
  step?: number;
  /** Bornes de la protection, à l'intérieur de `range`. */
  limit?: Range | null;
  unit?: string;
  /** Couleurs de la piste, quand elles disent ce que fait le réglage. */
  track?: string;
  /** Texte de la valeur : « 5 600 K ». */
  format?: (n: number) => string;
  onChange: (value: number) => void;
  id?: string;
}

const clamp = (n: number, r: Range) => Math.min(Math.max(n, r.min), r.max);

/** Interdit tant qu'une personne peut être sur la photo. */
export function forbidden(limit: Range | null | undefined): boolean {
  return limit?.min === 0 && limit.max === 0;
}

export function Dial(props: DialProps) {
  const t = useText();
  const id = useId();
  const [typed, setTyped] = useState<string | null>(null);
  const { neutral = 0, step = 1, limit, onChange } = props;
  const range = limit && !forbidden(limit) ? limit : props.range;
  const locked = forbidden(limit);
  const value = clamp(props.value, range);
  const digits = step >= 1 ? 0 : step >= 0.1 ? 1 : 2;
  const plain = (n: number) =>
    n.toLocaleString(t.language, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
      useGrouping: false,
    });
  const signed = range.min < 0 && value > 0 ? `+${plain(value)}` : plain(value);
  const at = (n: number) => (clamp(n, range) - range.min) / (range.max - range.min);
  const finish = () => {
    const n = Number(typed?.replace(",", ".").replace(/[^\d.+-]/g, ""));
    if (typed !== null && typed.trim() !== "" && Number.isFinite(n)) onChange(clamp(n, range));
    setTyped(null);
  };
  const style = {
    "--from": Math.min(at(neutral), at(value)),
    "--to": Math.max(at(neutral), at(value)),
    "--mark": at(neutral),
    "--track": props.track,
  } as CSSProperties;
  return (
    <div
      className="dial"
      data-changed={value !== neutral}
      data-locked={locked}
      data-tinted={!!props.track}
      title={locked ? t("recipe.locked") : undefined}
    >
      <div className="dial-head">
        <label htmlFor={id}>{props.label}</label>
        {locked ? (
          <Icon name="shield" />
        ) : (
          <>
            {value !== neutral && (
              <button
                type="button"
                className="dial-reset"
                aria-label={t("recipe.reset_one", { name: props.label })}
                title={t("recipe.reset_one", { name: props.label })}
                onClick={() => onChange(neutral)}
              >
                <Icon name="reset" />
              </button>
            )}
            <input
              className="dial-value"
              aria-label={t("recipe.value_of", { name: props.label })}
              inputMode="decimal"
              data-editing={typed !== null}
              value={typed ?? (props.format ? props.format(value) : signed)}
              onFocus={(e) => {
                setTyped(plain(value));
                requestAnimationFrame(() => e.target.select());
              }}
              onChange={(e) => setTyped(e.target.value.slice(0, 8))}
              onBlur={finish}
              onKeyDown={(e) => {
                const by = { ArrowUp: 1, ArrowDown: -1 }[e.key];
                if (e.key === "Enter") finish();
                if (e.key === "Escape") setTyped(null);
                if (!by) return;
                e.preventDefault();
                const n = clamp(value + by * step * (e.shiftKey ? 10 : 1), range);
                onChange(n);
                setTyped(plain(n));
              }}
            />
          </>
        )}
      </div>
      <input
        id={id}
        type="range"
        min={range.min}
        max={range.max}
        step={step}
        value={value}
        disabled={locked}
        style={style}
        aria-valuetext={props.format?.(value) ?? signed}
        data-id={props.id}
        onChange={(e) => onChange(Number(e.target.value))}
        onDoubleClick={() => onChange(neutral)}
      />
    </div>
  );
}

/** Groupe de réglages que l'on ouvre et referme. */
export function Group(props: {
  title: string;
  id: string;
  open: boolean;
  onToggle: () => void;
  /** Le groupe agit sur la photo : un point le dit même refermé. */
  changed?: boolean;
  onReset?: (() => void) | undefined;
  children: ReactNode;
}) {
  const t = useText();
  const body = useId();
  return (
    <section className="group-box" data-open={props.open} data-id={`group-${props.id}`}>
      <header>
        <button
          type="button"
          aria-expanded={props.open}
          aria-controls={body}
          onClick={props.onToggle}
          data-id={`toggle-${props.id}`}
        >
          <Icon name="open" />
          <h3>{props.title}</h3>
          {props.changed && (
            <span
              className="dot"
              role="img"
              aria-label={t("recipe.changed")}
              title={t("recipe.changed")}
            />
          )}
        </button>
        {props.changed && props.onReset && (
          <button
            type="button"
            className="button quiet square"
            aria-label={t("recipe.reset_one", { name: props.title })}
            title={t("recipe.reset_one", { name: props.title })}
            onClick={props.onReset}
          >
            <Icon name="reset" />
          </button>
        )}
      </header>
      <div id={body} className="group-body" inert={!props.open}>
        <div>{props.children}</div>
      </div>
    </section>
  );
}

/** Nom d'un réglage de la recette, tel que le cœur l'envoie : `recipe.hsl.blue.hue`. */
export function useSettingName(): (key: string) => string {
  const t = useText();
  return (key) => {
    if (isKey(key)) return t(key);
    const parts = key.split(".").slice(1);
    const [first = "", second = "", third = ""] = parts;
    const say = (k: string) => (isKey(k) ? t(k) : null);
    if (first === "hsl") {
      const names = [say(`hue.${second}`), say(`recipe.hsl.${third}`)];
      if (names.every(Boolean)) return names.join(" · ");
    }
    if (first === "split_tone") {
      const names = [say(`recipe.${second}`), say(`recipe.hsl.${third}`)];
      return [t("recipe.split_tone"), ...names.filter(Boolean)].join(" · ");
    }
    return say(`recipe.${first}`) ?? t("recipe.other");
  };
}
