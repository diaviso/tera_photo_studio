/** Courbes : on tire des points, la photo suit. */

import type { Adjustments } from "@teraphoto/contracts";
import { type KeyboardEvent, type PointerEvent, useRef, useState } from "react";
import { useText } from "../i18n.ts";
import { added, moved, type Point, STRAIGHT, straight, value } from "../retouch/curve.ts";
import { tones } from "../retouch/histogram.tsx";
import { without } from "../retouch/recipe.ts";
import { adjust, useSession } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Segments } from "../ui.tsx";

type Channel = "curve_luma" | "curve_red" | "curve_green" | "curve_blue";
const CHANNELS: Channel[] = ["curve_luma", "curve_red", "curve_green", "curve_blue"];
export const CURVES: readonly string[] = CHANNELS;
const BACK: Record<Channel, "light" | "red" | "green" | "blue"> = {
  curve_luma: "light",
  curve_red: "red",
  curve_green: "green",
  curve_blue: "blue",
};

const SIDE = 256;

export function Curves() {
  const t = useText();
  const s = useSession();
  const [channel, setChannel] = useState<Channel>("curve_luma");
  const [chosen, setChosen] = useState<number | null>(null);
  const box = useRef<SVGSVGElement>(null);
  const behind = useStore(tones);
  if (!s) return null;
  const points = ((s.draft[channel] as Point[] | null | undefined) ?? STRAIGHT) as Point[];
  const put = (next: Point[]) =>
    adjust((a) =>
      straight(next)
        ? without(a, [channel])
        : ({ ...a, [channel]: next.map((p) => [...p]) } as Adjustments),
    );
  const where = (e: PointerEvent) => {
    const r = box.current?.getBoundingClientRect();
    if (!r) return [0, 0] as const;
    return [(e.clientX - r.left) / r.width, 1 - (e.clientY - r.top) / r.height] as const;
  };
  const remove = (i: number) => {
    if (i === 0 || i === points.length - 1) return;
    put(points.filter((_, n) => n !== i));
    setChosen(null);
  };
  const onDown = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    const [x, y] = where(e);
    const near = points.findIndex(([px, py]) => Math.hypot(px - x, py - y) < 0.05);
    if (near >= 0) setChosen(near);
    else {
      const more = added(points, Math.min(Math.max(x, 0), 1), Math.min(Math.max(y, 0), 1));
      if (!more) return;
      put(more[0]);
      setChosen(more[1]);
    }
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onMove = (e: PointerEvent<SVGSVGElement>) => {
    if (chosen === null || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const [x, y] = where(e);
    put(moved(points, chosen, x, y));
  };
  const onKey = (e: KeyboardEvent, i: number) => {
    const [x, y] = points[i] ?? [0, 0];
    const by = e.shiftKey ? 0.05 : 0.01;
    const step = {
      ArrowLeft: [-by, 0],
      ArrowRight: [by, 0],
      ArrowUp: [0, by],
      ArrowDown: [0, -by],
    }[e.key];
    if (step) put(moved(points, i, x + (step[0] ?? 0), y + (step[1] ?? 0)));
    else if (e.key === "Delete" || e.key === "Backspace") remove(i);
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const line = Array.from({ length: 65 }, (_, i) => {
    const x = i / 64;
    const y = Math.min(Math.max(value(points, x), 0), 1);
    return `${i ? "L" : "M"}${(x * SIDE).toFixed(1)} ${((1 - y) * SIDE).toFixed(1)}`;
  }).join("");
  const held = s.check.changes.find((c) => c.key === `recipe.${channel}`);
  return (
    <>
      <Segments<Channel>
        label={t("recipe.channel")}
        value={channel}
        onChange={(c) => {
          setChannel(c);
          setChosen(null);
        }}
        options={CHANNELS.map((c) => ({
          value: c,
          label: t(`recipe.${c}_short` as "recipe.curve_luma_short"),
        }))}
        id="channel"
      />
      {/* biome-ignore lint/a11y/useSemanticElements: un dessin SVG ne peut pas être un fieldset. */}
      <svg
        ref={box}
        className="curve"
        viewBox={`0 0 ${SIDE} ${SIDE}`}
        data-channel={channel}
        data-id="curve"
        role="group"
        aria-label={t("recipe.curves")}
        onPointerDown={onDown}
        onPointerMove={onMove}
      >
        <path
          className="curve-grid"
          d="M64 0V256M128 0V256M192 0V256M0 64H256M0 128H256M0 192H256"
        />
        {behind && <path className="curve-tones" d={shape(behind[BACK[channel]])} />}
        <path className="curve-line-neutral" d="M0 256L256 0" />
        <path className="curve-line" d={line} />
        {points.map(([x, y], i) => (
          <circle
            // biome-ignore lint/suspicious/noArrayIndexKey: un point garde son rang quand il bouge.
            key={i}
            cx={x * SIDE}
            cy={(1 - y) * SIDE}
            r={6}
            tabIndex={0}
            role="slider"
            aria-label={t("recipe.point", { n: i + 1 })}
            aria-valuenow={Math.round(y * 100)}
            aria-valuetext={`${Math.round(x * 100)} → ${Math.round(y * 100)}`}
            data-chosen={i === chosen}
            onFocus={() => setChosen(i)}
            onKeyDown={(e) => onKey(e, i)}
            onDoubleClick={() => remove(i)}
          />
        ))}
      </svg>
      <p className="note">{held ? t("recipe.curve_held") : t("recipe.curve_help")}</p>
    </>
  );
}

/** Contour d'un histogramme, dans un carré de 256. */
export function shape(bins: readonly number[]): string {
  const top = bins.map(
    (n, i) => `L${((i / (bins.length - 1)) * SIDE).toFixed(1)} ${((1 - n) * SIDE).toFixed(1)}`,
  );
  return `M0 ${SIDE}${top.join("")}L${SIDE} ${SIDE}Z`;
}
