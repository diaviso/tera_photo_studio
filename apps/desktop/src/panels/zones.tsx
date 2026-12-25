/** Zones : retoucher une partie de la photo, avec un dégradé, un ovale ou un pinceau. */

import type { Adjustments, Fill, Mask, MaskShape, Stroke } from "@teraphoto/contracts";
import { type PointerEvent, type ReactNode, useState } from "react";
import { type Key, useText } from "../i18n.ts";
import type { IconName } from "../icons.tsx";
import { Dial, forbidden } from "../retouch/dial.tsx";
import { Pin } from "../retouch/pin.tsx";
import { limited, mapping, type Spot } from "../retouch/place.ts";
import { limitOf, without } from "../retouch/recipe.ts";
import { adjust, type Session, useSession } from "../retouch/session.ts";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Panel, Segments, Toggle } from "../ui.tsx";
import type { Place } from "../viewer.tsx";
import { Protection } from "./retouch.tsx";

type Kind = MaskShape["kind"];
type Local = keyof Mask["adjustments"];

const ICONS: Record<Kind, IconName> = {
  linear: "gradient",
  radial: "oval",
  brush: "brush",
  similar: "target",
  sky: "sky",
};
const MOST = 16;
const chosen = value(0);
/** Pinceau en main : taille et bord en parts, comme dans la recette. */
const brush = value({ radius: 0.05, feather: 0.6, erase: false });
/** Trait en cours, dessiné sans attendre le cœur. */
const painting = value<Stroke | null>(null);

const zones = (a: Adjustments): Mask[] => (a.masks ?? []) as Mask[];
const store = (change: (all: Mask[]) => Mask[]) =>
  adjust((a) => {
    const next = change(zones(a));
    return next.length ? { ...a, masks: next as [Mask, ...Mask[]] } : without(a, ["masks"]);
  });
const edit = (at: number, change: (m: Mask) => Mask) =>
  store((all) => all.map((m, i) => (i === at ? change(m) : m)));

/** Montre la zone choisie en couleur vive, sans rien changer à la recette. */
export const marking = value(false);
/** Recette à montrer : la photo, ou la zone choisie en évidence. */
export function marked(a: Adjustments, on: boolean): Adjustments {
  const all = zones(a);
  const at = chosen.get();
  if (!on || !all[at] || fresh.get()) return a;
  const vivid: Fill = { kind: "color", red: 1, green: 0.16, blue: 0.55 };
  const masks = all.map((m, i) => (i === at ? { ...m, disabled: false, fill: vivid } : m));
  return { ...a, masks: masks as unknown as [Mask, ...Mask[]] };
}

const FRESH: Record<Exclude<Kind, "brush">, MaskShape> = {
  similar: { kind: "similar", at: [0.5, 0.5], tolerance: 0.35, touching: true },
  sky: { kind: "sky" },
  linear: { kind: "linear", from: [0.5, 0.15], to: [0.5, 0.6] },
  radial: {
    kind: "radial",
    center: [0.5, 0.5],
    radius_x: 0.2,
    radius_y: 0.2,
    angle: 0,
    feather: 0.5,
  },
};

const LOCAL: [Local, number, string?][] = [
  ["exposure_ev", 5],
  ["contrast", 100],
  ["highlights", 100],
  ["shadows", 100],
  ["temperature_shift", 100, "linear-gradient(90deg, #4f8df5, #d9d9d9, #f0a93e)"],
  ["tint", 100, "linear-gradient(90deg, #46a758, #d9d9d9, #d6409f)"],
  ["saturation", 100],
];

export function ZonesPanel() {
  const t = useText();
  const s = useSession();
  const at = useStore(chosen);
  const tool = useStore(brush);
  /** Pinceau choisi, mais pas encore posé : la zone naît avec le premier trait. */
  const waiting = useStore(fresh);
  if (!s) return null;
  const all = zones(s.draft);
  const zone = waiting ? undefined : all[at];
  if (forbidden(limitOf(s.saved.limits, "masks")))
    return (
      <Panel title={t("zones.title")} id="zones" icon="gradient">
        <p className="note">{t("zones.locked")}</p>
        <Protection s={s} />
      </Panel>
    );
  const add = (kind: Kind) => {
    if (kind === "brush") {
      fresh.set(true);
      return;
    }
    fresh.set(false);
    const mask = { shape: FRESH[kind], invert: false, disabled: false, adjustments: {} };
    store((list) => [...list, mask]);
    chosen.set(all.length);
  };
  const remove = (i: number) => {
    store((list) => list.filter((_, n) => n !== i));
    chosen.set(Math.max(0, i - 1));
  };
  const painted = waiting || zone?.shape.kind === "brush";
  return (
    <Panel title={t("zones.title")} id="zones" icon="gradient">
      <div className="tools">
        {(["linear", "radial", "brush", "similar", "sky"] as const).map((k) => (
          <Button
            key={k}
            icon={ICONS[k]}
            id={`zone-${k}`}
            disabled={all.length >= MOST}
            onClick={() => add(k)}
          >
            {t(`zones.${k}`)}
          </Button>
        ))}
      </div>
      {all.length === 0 && !waiting && <p className="note">{t("zones.help")}</p>}
      {all.length > 0 && (
        <ul className="zone-list" aria-label={t("zones.title")}>
          {all.map((m, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: une zone n'a que son rang.
            <li key={i} data-current={i === at && !waiting} data-off={m.disabled}>
              <button
                type="button"
                className="zone-open"
                aria-pressed={i === at && !waiting}
                onClick={() => {
                  fresh.set(false);
                  chosen.set(i);
                }}
              >
                {t("zones.name", { kind: t(`zones.${m.shape.kind}`), n: i + 1 })}
              </button>
              <IconButton
                label={t(m.disabled ? "zones.enable" : "zones.disable")}
                icon={m.disabled ? "hidden" : "seen"}
                pressed={!m.disabled}
                onClick={() => edit(i, (z) => ({ ...z, disabled: !z.disabled }))}
              />
              <IconButton label={t("zones.remove")} icon="trash" onClick={() => remove(i)} />
            </li>
          ))}
        </ul>
      )}
      {waiting && <p className="note">{t("zones.paint")}</p>}
      {painted && (
        <div className="stack">
          <h4>{t("zones.brush")}</h4>
          <Dial
            label={t("zones.size")}
            value={tool.radius * 200}
            neutral={10}
            range={{ min: 0.5, max: 100 }}
            step={0.5}
            onChange={(n) => brush.update((b) => ({ ...b, radius: n / 200 }))}
          />
          <Dial
            label={t("zones.feather")}
            value={tool.feather * 100}
            neutral={60}
            range={{ min: 0, max: 100 }}
            onChange={(n) => brush.update((b) => ({ ...b, feather: n / 100 }))}
          />
          {!waiting && (
            <Toggle
              label={t("zones.erase")}
              checked={tool.erase}
              onChange={(erase) => brush.update((b) => ({ ...b, erase }))}
            />
          )}
        </div>
      )}
      {zone && (
        <Zone key={at} zone={zone} at={at} s={s}>
          {zone.shape.kind === "similar" && (
            <>
              <p className="note">{t("zones.similar_help")}</p>
              <Dial
                id="zone-tolerance"
                label={t("zones.tolerance")}
                value={zone.shape.tolerance * 100}
                neutral={35}
                range={{ min: 0, max: 100 }}
                onChange={(n) =>
                  edit(at, (z) => ({
                    ...z,
                    shape: { ...z.shape, tolerance: n / 100 } as MaskShape,
                  }))
                }
              />
              <Toggle
                label={t("zones.touching")}
                checked={zone.shape.touching}
                onChange={(touching) =>
                  edit(at, (z) => ({ ...z, shape: { ...z.shape, touching } as MaskShape }))
                }
              />
            </>
          )}
          {zone.shape.kind === "sky" && <p className="note">{t("zones.sky_help")}</p>}
          {zone.shape.kind === "radial" && (
            <Dial
              label={t("zones.feather")}
              value={zone.shape.feather * 100}
              neutral={50}
              range={{ min: 0, max: 100 }}
              onChange={(n) =>
                edit(at, (z) => ({ ...z, shape: { ...z.shape, feather: n / 100 } as MaskShape }))
              }
            />
          )}
        </Zone>
      )}
    </Panel>
  );
}

const fresh = value(false);

function Zone(props: { zone: Mask; at: number; s: Session; children: ReactNode }) {
  const t = useText();
  const { zone, at, s } = props;
  const lit = useStore(marking);
  const fill = zone.fill ?? null;
  /** Remplacer change le contenu : jamais quand quelqu'un peut être n'importe où. */
  const replaces = s.saved.limits.zone !== "whole";
  const color = fill?.kind === "color" ? fill : null;
  const put = (next: Fill | null) =>
    edit(at, ({ fill: _, ...z }) => (next ? { ...z, fill: next } : z) as Mask);
  return (
    <div className="stack" data-id="zone">
      <Button
        icon={lit ? "seen" : "hidden"}
        id="zone-mark"
        pressed={lit}
        onClick={() => marking.update((v) => !v)}
      >
        {t("zones.mark")}
      </Button>
      <h4>{t("zones.effect")}</h4>
      {replaces && (
        <Segments<"none" | Fill["kind"]>
          label={t("zones.fill")}
          id="zone-fill"
          value={fill?.kind ?? "none"}
          onChange={(k) =>
            put(
              k === "none"
                ? null
                : k === "color"
                  ? { kind: "color", red: 1, green: 1, blue: 1 }
                  : { kind: "transparent" },
            )
          }
          options={[
            { value: "none", label: t("zones.fill_none") },
            { value: "transparent", label: t("zones.fill_transparent") },
            { value: "color", label: t("zones.fill_color") },
          ]}
        />
      )}
      {color && (
        <label className="row">
          <span>{t("zones.color")}</span>
          <input
            type="color"
            data-id="zone-color"
            value={hex(color)}
            onChange={(e) => put({ kind: "color", ...parts(e.target.value) })}
          />
        </label>
      )}
      {fill && <p className="note">{t("zones.fill_note")}</p>}
      {!fill &&
        LOCAL.map(([name, max, track]) => (
          <Dial
            key={name}
            id={`local-${name}`}
            label={t(`recipe.${name}` as Key)}
            value={zone.adjustments[name] ?? 0}
            range={{ min: -max, max }}
            step={max === 5 ? 0.05 : 1}
            {...(track && { track })}
            onChange={(n) =>
              edit(at, (z) => ({ ...z, adjustments: { ...z.adjustments, [name]: n } }))
            }
          />
        ))}
      {props.children}
      <Toggle
        label={t("zones.invert")}
        checked={zone.invert}
        onChange={(invert) => edit(at, (z) => ({ ...z, invert }))}
      />
    </div>
  );
}

type Rgb = { red: number; green: number; blue: number };
const hex = ({ red, green, blue }: Rgb) =>
  `#${[red, green, blue]
    .map((v) =>
      Math.round(v * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
const parts = (s: string): Rgb => {
  const one = (i: number) => Number.parseInt(s.slice(i, i + 2), 16) / 255;
  return { red: one(1), green: one(3), blue: one(5) };
};

/** Formes dessinées sur la photo, avec leurs poignées. */
export function ZonesFrame({ place }: { place: Place }) {
  const t = useText();
  const s = useSession();
  const at = useStore(chosen);
  const waiting = useStore(fresh);
  const live = useStore(painting);
  const tool = useStore(brush);
  const [cursor, setCursor] = useState<Spot | null>(null);
  if (!s || forbidden(limitOf(s.saved.limits, "masks"))) return null;
  const { w, h, long, ax, ay, seen, out, into } = mapping(s.check, place);
  const zone = waiting ? undefined : zones(s.draft)[at];
  const shape = zone?.shape;
  const reshape = (next: MaskShape) => edit(at, (z) => ({ ...z, shape: next }));

  if (waiting || shape?.kind === "brush") {
    const erase = !waiting && tool.erase;
    const point = (e: PointerEvent): Spot => {
      const r = e.currentTarget.getBoundingClientRect();
      return into(e.clientX - r.left, e.clientY - r.top);
    };
    const finish = () => {
      const stroke = painting.get();
      painting.set(null);
      if (!stroke) return;
      if (waiting) {
        const mask: Mask = {
          shape: { kind: "brush", strokes: [stroke] },
          invert: false,
          disabled: false,
          // Sans effet, le premier trait ne se verrait pas.
          adjustments: { exposure_ev: 0.7 },
        };
        const n = zones(s.draft).length;
        store((all) => [...all, mask]);
        fresh.set(false);
        chosen.set(n);
      } else if (shape?.kind === "brush" && shape.strokes.length < 200) {
        const strokes = [...shape.strokes, stroke] as unknown as [Stroke, ...Stroke[]];
        reshape({ ...shape, strokes });
      }
    };
    const near = tool.radius * long;
    return (
      <svg
        className="paint"
        role="img"
        aria-label={t("zones.canvas")}
        data-id="paint"
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          painting.set({ ...tool, erase, points: [point(e)] });
        }}
        onPointerMove={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setCursor([e.clientX - r.left, e.clientY - r.top]);
          const stroke = painting.get();
          if (!stroke) return;
          const next = point(e);
          const last = stroke.points.at(-1) as Spot;
          // Des points plus serrés que le bord du pinceau n'apportent rien.
          const far = Math.hypot((next[0] - last[0]) * w, (next[1] - last[1]) * h);
          if (far < Math.max(2, near * 0.12) || stroke.points.length >= 2000) return;
          painting.set({ ...stroke, points: [...stroke.points, next] as Stroke["points"] });
        }}
        onPointerUp={finish}
        onPointerCancel={finish}
        onPointerLeave={() => setCursor(null)}
      >
        {live && (
          <polyline
            className="paint-live"
            data-erase={erase}
            points={live.points.map((p) => out(p as Spot).join()).join(" ")}
            strokeWidth={near * 2}
          />
        )}
        {cursor && (
          <>
            <circle className="paint-ring" cx={cursor[0]} cy={cursor[1]} r={near} />
            <circle
              className="paint-ring"
              data-inner="true"
              cx={cursor[0]}
              cy={cursor[1]}
              r={near * (1 - tool.feather)}
            />
          </>
        )}
      </svg>
    );
  }
  if (!shape || shape.kind === "sky") return null;

  /** Poignée : `spot` dit où elle est sur la photo, `change` ce que la déplacer produit. */
  const handle = (
    name: Key,
    spot: (from: MaskShape) => Spot,
    change: (from: MaskShape, to: Spot) => MaskShape,
  ) => (
    <Pin
      key={name}
      id={name}
      label={t(name)}
      at={out(spot(shape))}
      value={shape}
      onMove={(from, dx, dy) => {
        const start = seen(spot(from));
        if (start) reshape(change(from, into(start[0] + dx, start[1] + dy)));
      }}
    />
  );
  const lineOf = (points: Spot[]) =>
    points
      .map(seen)
      .filter((p) => p !== null)
      .map((p, i) => `${i ? "L" : "M"}${p.join(" ")}`)
      .join("");

  if (shape.kind === "similar") {
    const similar = (from: MaskShape) => from as Extract<MaskShape, { kind: "similar" }>;
    return handle(
      "zones.pin_colour",
      (f) => similar(f).at as Spot,
      (f, to) => ({ ...similar(f), at: to }),
    );
  }

  if (shape.kind === "linear") {
    const linear = (from: MaskShape) => from as Extract<MaskShape, { kind: "linear" }>;
    const ends = (f: MaskShape) => [linear(f).from as Spot, linear(f).to as Spot] as const;
    const [a, b] = ends(shape);
    const [dx, dy] = [(b[0] - a[0]) * ax, (b[1] - a[1]) * ay];
    const far = Math.hypot(dx, dy) || 1;
    /** Ligne de même force, d'un bord à l'autre de la photo. */
    const across = ([x, y]: Spot) =>
      lineOf(
        Array.from({ length: 41 }, (_, i): Spot => {
          const k = (i - 20) / 10;
          return [x - ((dy / far) * k) / ax, y + ((dx / far) * k) / ay];
        }),
      );
    const middle = (f: MaskShape): Spot => {
      const [p, q] = ends(f);
      return [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
    };
    return (
      <>
        <svg className="zone-lines" aria-hidden="true">
          <path d={across(a)} />
          <path d={across(b)} data-soft="true" />
          <path d={lineOf([a, b])} data-soft="true" />
        </svg>
        {handle(
          "zones.pin_from",
          (f) => ends(f)[0],
          (f, to) => ({ ...linear(f), from: to }),
        )}
        {handle(
          "zones.pin_to",
          (f) => ends(f)[1],
          (f, to) => ({ ...linear(f), to }),
        )}
        {handle("zones.pin_move", middle, (f, to) => {
          const [p, q] = ends(f);
          const m = middle(f);
          const by = (e: Spot): Spot => [
            limited(e[0] + to[0] - m[0]),
            limited(e[1] + to[1] - m[1]),
          ];
          return { ...linear(f), from: by(p), to: by(q) };
        })}
      </>
    );
  }

  const radial = (from: MaskShape) => from as Extract<MaskShape, { kind: "radial" }>;
  /** Point de l'ovale : `x` et `y` le long de ses axes, en parts du grand côté. */
  const around = (f: MaskShape, x: number, y: number): Spot => {
    const { center, angle } = radial(f);
    const [cos, sin] = [Math.cos((angle * Math.PI) / 180), Math.sin((angle * Math.PI) / 180)];
    const [cx, cy] = center as Spot;
    return [cx + (x * cos - y * sin) / ax, cy + (x * sin + y * cos) / ay];
  };
  /** Le même passage, à l'envers. */
  const along = (f: MaskShape, p: Spot): Spot => {
    const { center, angle } = radial(f);
    const [cos, sin] = [Math.cos((angle * Math.PI) / 180), Math.sin((angle * Math.PI) / 180)];
    const [dx, dy] = [(p[0] - (center[0] ?? 0)) * ax, (p[1] - (center[1] ?? 0)) * ay];
    return [dx * cos + dy * sin, dy * cos - dx * sin];
  };
  const size = (r: number) => Math.min(Math.max(r, 0.005), 2);
  const inner = 1 - shape.feather;
  const lever = (f: MaskShape) => radial(f).radius_y + 28 / long;
  const oval = (part: number) =>
    `${lineOf(
      Array.from({ length: 72 }, (_, i) => {
        const a = (i / 72) * Math.PI * 2;
        return around(
          shape,
          shape.radius_x * part * Math.cos(a),
          shape.radius_y * part * Math.sin(a),
        );
      }),
    )}Z`;
  return (
    <>
      <svg className="zone-lines" aria-hidden="true">
        <path d={oval(1)} />
        {inner > 0.02 && <path d={oval(inner)} data-soft="true" />}
        <path
          d={lineOf([around(shape, 0, -shape.radius_y), around(shape, 0, -lever(shape))])}
          data-soft="true"
        />
      </svg>
      {handle(
        "zones.pin_move",
        (f) => radial(f).center as Spot,
        (f, to) => ({ ...radial(f), center: to }),
      )}
      {handle(
        "zones.pin_wide",
        (f) => around(f, radial(f).radius_x, 0),
        (f, to) => ({ ...radial(f), radius_x: size(along(f, to)[0]) }),
      )}
      {handle(
        "zones.pin_tall",
        (f) => around(f, 0, radial(f).radius_y),
        (f, to) => ({ ...radial(f), radius_y: size(along(f, to)[1]) }),
      )}
      {handle(
        "zones.pin_turn",
        (f) => around(f, 0, -lever(f)),
        (f, to) => {
          const [cx, cy] = radial(f).center as Spot;
          const degrees = (Math.atan2((to[0] - cx) * ax, (cy - to[1]) * ay) * 180) / Math.PI;
          return { ...radial(f), angle: Math.round(degrees * 10) / 10 };
        },
      )}
    </>
  );
}
