/** Zones : retoucher une partie de la photo, avec un dégradé, un ovale ou un pinceau. */

import type { Adjustments, Mask, MaskShape, Stroke } from "@teraphoto/contracts";
import { type KeyboardEvent, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { type Key, useText } from "../i18n.ts";
import type { IconName } from "../icons.tsx";
import { Dial, forbidden } from "../retouch/dial.tsx";
import { limitOf, without } from "../retouch/recipe.ts";
import { adjust, type Session, useSession } from "../retouch/session.ts";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Panel, Toggle } from "../ui.tsx";
import type { Place } from "../viewer.tsx";
import { Protection } from "./retouch.tsx";

type Kind = MaskShape["kind"];
type Local = keyof Mask["adjustments"];

const ICONS: Record<Kind, IconName> = { linear: "gradient", radial: "oval", brush: "brush" };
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

const FRESH: Record<"linear" | "radial", MaskShape> = {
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
        {(["linear", "radial", "brush"] as const).map((k) => (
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
  const { zone, at } = props;
  return (
    <div className="stack" data-id="zone">
      <h4>{t("zones.effect")}</h4>
      {LOCAL.map(([name, max, track]) => (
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

type Spot = [number, number];

/** Formes dessinées sur la photo, avec leurs poignées. */
export function ZonesFrame({ place }: { place: Place }) {
  const t = useText();
  const s = useSession();
  const at = useStore(chosen);
  const waiting = useStore(fresh);
  const live = useStore(painting);
  const tool = useStore(brush);
  const [cursor, setCursor] = useState<Spot | null>(null);
  const start = useRef<{ x: number; y: number; shape: MaskShape } | null>(null);
  if (!s || forbidden(limitOf(s.saved.limits, "masks"))) return null;
  const { frame, crop } = s.check;
  const [w, h] = [frame.width * place.scale, frame.height * place.scale];
  const long = Math.max(w, h);
  const out = ([x, y]: Spot): Spot => [place.left + (x - crop.x) * w, place.top + (y - crop.y) * h];
  const into = (x: number, y: number): Spot => [
    limited((x - place.left) / w + crop.x),
    limited((y - place.top) / h + crop.y),
  ];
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
  if (!shape) return null;

  const handle = (
    name: Key,
    spot: Spot,
    change: (from: MaskShape, dx: number, dy: number) => MaskShape,
  ) => {
    const onKey = (e: KeyboardEvent) => {
      const by = e.shiftKey ? 20 : 2;
      const step = {
        ArrowLeft: [-by, 0],
        ArrowRight: [by, 0],
        ArrowUp: [0, -by],
        ArrowDown: [0, by],
      }[e.key];
      if (!step) return;
      e.preventDefault();
      e.stopPropagation();
      reshape(change(shape, step[0] ?? 0, step[1] ?? 0));
    };
    return (
      <button
        type="button"
        key={name}
        className="pin"
        data-id={name}
        aria-label={t(name)}
        title={t(name)}
        style={{ left: spot[0], top: spot[1] }}
        onPointerDown={(e) => {
          e.stopPropagation();
          e.currentTarget.setPointerCapture(e.pointerId);
          start.current = { x: e.clientX, y: e.clientY, shape };
        }}
        onPointerMove={(e) => {
          const from = start.current;
          if (from) reshape(change(from.shape, e.clientX - from.x, e.clientY - from.y));
        }}
        onPointerUp={() => {
          start.current = null;
        }}
        onKeyDown={onKey}
      />
    );
  };

  if (shape.kind === "linear") {
    const [a, b] = [out(shape.from as Spot), out(shape.to as Spot)];
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const far = Math.hypot(dx, dy) || 1;
    const reach = place.width + place.height;
    const across = ([x, y]: Spot) => {
      const [ux, uy] = [(-dy / far) * reach, (dx / far) * reach];
      return `M${x - ux} ${y - uy}L${x + ux} ${y + uy}`;
    };
    const slide = (p: Spot, x: number, y: number): Spot => [
      limited(p[0] + x / w),
      limited(p[1] + y / h),
    ];
    const linear = (from: MaskShape) => from as Extract<MaskShape, { kind: "linear" }>;
    return (
      <>
        <svg className="zone-lines" aria-hidden="true">
          <path d={across(a)} />
          <path d={across(b)} data-soft="true" />
          <path d={`M${a.join(" ")}L${b.join(" ")}`} data-soft="true" />
        </svg>
        {handle("zones.pin_from", a, (f, x, y) => ({
          ...linear(f),
          from: slide(linear(f).from as Spot, x, y),
        }))}
        {handle("zones.pin_to", b, (f, x, y) => ({
          ...linear(f),
          to: slide(linear(f).to as Spot, x, y),
        }))}
        {handle("zones.pin_move", [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], (f, x, y) => ({
          ...linear(f),
          from: slide(linear(f).from as Spot, x, y),
          to: slide(linear(f).to as Spot, x, y),
        }))}
      </>
    );
  }

  const c = out(shape.center as Spot);
  const [rx, ry] = [shape.radius_x * long, shape.radius_y * long];
  const turn = (shape.angle * Math.PI) / 180;
  const [cos, sin] = [Math.cos(turn), Math.sin(turn)];
  const radial = (from: MaskShape) => from as Extract<MaskShape, { kind: "radial" }>;
  const size = (r: number) => Math.min(Math.max(r, 0.005), 2);
  const inner = 1 - shape.feather;
  const lever = ry + 28;
  return (
    <>
      <svg className="zone-lines" aria-hidden="true">
        <g transform={`translate(${c.join(" ")}) rotate(${shape.angle})`}>
          <ellipse rx={rx} ry={ry} />
          {inner > 0.02 && <ellipse rx={rx * inner} ry={ry * inner} data-soft="true" />}
          <path d={`M0 ${-ry}V${-lever}`} data-soft="true" />
        </g>
      </svg>
      {handle("zones.pin_move", c, (f, x, y) => {
        const [cx, cy] = radial(f).center as Spot;
        return { ...radial(f), center: [limited(cx + x / w), limited(cy + y / h)] };
      })}
      {handle("zones.pin_wide", [c[0] + rx * cos, c[1] + rx * sin], (f, x, y) => ({
        ...radial(f),
        radius_x: size(radial(f).radius_x + (x * cos + y * sin) / long),
      }))}
      {handle("zones.pin_tall", [c[0] - ry * sin, c[1] + ry * cos], (f, x, y) => ({
        ...radial(f),
        radius_y: size(radial(f).radius_y + (y * cos - x * sin) / long),
      }))}
      {handle("zones.pin_turn", [c[0] + lever * sin, c[1] - lever * cos], (f, x, y) => {
        const from = (radial(f).angle * Math.PI) / 180;
        const [px, py] = [lever * Math.sin(from) + x, -lever * Math.cos(from) + y];
        const degrees = (Math.atan2(px, -py) * 180) / Math.PI;
        return { ...radial(f), angle: Math.round(degrees * 10) / 10 };
      })}
    </>
  );
}

const limited = (n: number) => Math.min(Math.max(n, -1), 2);
