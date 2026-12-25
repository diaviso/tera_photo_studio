/** Recadrer : le cadre se tire sur la photo, les réglages sont ici. */

import type { Adjustments, CropRect, PixelSize } from "@teraphoto/contracts";
import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { HANDLES, type Handle, pull, shaped, shift } from "../retouch/crop.ts";
import { Dial } from "../retouch/dial.tsx";
import {
  angle,
  FRAMING,
  limitOf,
  mirrored,
  rotated,
  touched,
  turns,
  without,
} from "../retouch/recipe.ts";
import { adjust, useSession } from "../retouch/session.ts";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Panel, Segments } from "../ui.tsx";
import type { Place } from "../viewer.tsx";
import { Setting } from "./retouch.tsx";

type Shape = "free" | "photo" | "1:1" | "5:4" | "4:3" | "3:2" | "16:9";
const SHAPES: Shape[] = ["free", "photo", "1:1", "5:4", "4:3", "3:2", "16:9"];
const shape = value<Shape>("free");
/** Cadre debout plutôt que couché. */
const upright = value(false);
/** Cadre pendant que l'on tire dessus, avant que le cœur ne l'ait vérifié. */
const held = value<CropRect | null>(null);

function ratioOf(s: Shape, standing: boolean, frame: PixelSize): number | null {
  if (s === "free") return null;
  if (s === "photo") return frame.width / frame.height;
  const [a = 1, b = 1] = s.split(":").map(Number);
  return standing ? b / a : a / b;
}

const crop = (rect: CropRect) => adjust((a) => ({ ...a, crop: rect }));

export function CropPanel() {
  const t = useText();
  const s = useSession();
  const chosen = useStore(shape);
  const standing = useStore(upright);
  if (!s) return null;
  const { quarter, tilt } = turns(s.draft.rotation_deg ?? 0);
  const { size, frame } = s.check;
  const reshape = (next: Shape, up: boolean) => {
    shape.set(next);
    upright.set(up);
    const ratio = ratioOf(next, up, frame);
    if (ratio !== null) crop(shaped(s.check.crop, ratio, frame));
  };
  const quarterTurn = (clockwise: boolean) => {
    upright.set(!standing);
    adjust((a) => rotated(a, clockwise));
  };
  const oriented = chosen !== "free" && chosen !== "photo" && chosen !== "1:1";
  return (
    <Panel title={t("crop.title")} id="crop" icon="crop">
      <p className="size-now">
        <strong data-id="crop-size">{t.pixels(size)}</strong>
        <span className="muted">{t.megapixels(size)}</span>
      </p>
      {/* Toujours là : un lecteur d'écran n'annonce que ce qui change dans une zone connue. */}
      <div role="status" data-id="cuts">
        {s.check.cutsPeople && (
          <p className="advice inline">
            <Icon name="people" />
            <span>{t("crop.cuts")}</span>
          </p>
        )}
      </div>
      <Segments<Shape>
        label={t("crop.shape")}
        look="cards"
        id="shape"
        value={chosen}
        onChange={(next) => reshape(next, standing)}
        options={SHAPES.map((v) => ({
          value: v,
          label:
            v === "free" ? t("crop.free") : v === "photo" ? t("crop.photo") : v.replace(":", " : "),
        }))}
      />
      {oriented && (
        <Segments
          label={t("crop.way")}
          value={standing ? "up" : "flat"}
          onChange={(w) => reshape(chosen, w === "up")}
          options={[
            { value: "flat", label: t("crop.flat") },
            { value: "up", label: t("crop.up") },
          ]}
        />
      )}
      <Dial
        id="dial-tilt"
        label={t("crop.tilt")}
        value={tilt}
        range={quarter ? { min: -44.9, max: 44.9 } : { min: -45, max: 45 }}
        step={0.1}
        format={(n) =>
          `${n.toLocaleString(t.language, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}°`
        }
        onChange={(n) => adjust((a) => ({ ...a, rotation_deg: angle(quarter, n) }))}
      />
      <div className="row">
        <IconButton
          label={t("crop.left")}
          icon="turnLeft"
          id="turn-left"
          onClick={() => quarterTurn(false)}
        />
        <IconButton
          label={t("crop.right")}
          icon="turnRight"
          id="turn-right"
          onClick={() => quarterTurn(true)}
        />
        <IconButton
          label={t("crop.mirror")}
          icon="mirror"
          id="mirror"
          pressed={!!s.draft.flip_horizontal}
          onClick={() => adjust(mirrored)}
        />
      </div>
      <h3 className="part">{t("crop.lines")}</h3>
      <Setting path="perspective.vertical" label={t("crop.vertical")} />
      <Setting path="perspective.horizontal" label={t("crop.horizontal")} />
      {limitOf(s.saved.limits, "perspective") && <p className="note">{t("crop.lines_held")}</p>}
      <Button
        icon="reset"
        id="crop-reset"
        disabled={!touched(s.draft, FRAMING)}
        onClick={() => {
          shape.set("free");
          adjust((a) => without(a, FRAMING) as Adjustments);
        }}
      >
        {t("crop.reset")}
      </Button>
    </Panel>
  );
}

/** Cadre dessiné sur la photo : on le déplace, on tire ses bords et ses coins. */
export function CropFrame({ place }: { place: Place }) {
  const t = useText();
  const s = useSession();
  const live = useStore(held);
  const [grid, setGrid] = useState(false);
  const chosen = useStore(shape);
  const standing = useStore(upright);
  const start = useRef<{ x: number; y: number; rect: CropRect; handle: Handle | null } | null>(
    null,
  );
  // Le cadre tiré reste affiché jusqu'à la réponse du cœur, qui a pu le ramener dans la photo.
  const checked = s?.check;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `checked` signale cette réponse.
  useEffect(() => {
    if (!start.current) held.set(null);
  }, [checked]);
  if (!s) return null;
  const { frame } = s.check;
  const rect = live ?? s.check.crop;
  const [w, h] = [frame.width * place.scale, frame.height * place.scale];
  const box = {
    left: place.left + rect.x * w,
    top: place.top + rect.y * h,
    width: rect.width * w,
    height: rect.height * h,
  };
  const ratio = ratioOf(chosen, standing, frame);
  const change = (from: CropRect, handle: Handle | null, dx: number, dy: number) =>
    handle ? pull(from, handle, dx, dy, ratio, frame) : shift(from, dx, dy);
  const down = (handle: Handle | null) => (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { x: e.clientX, y: e.clientY, rect, handle };
    setGrid(true);
  };
  const onMove = (e: PointerEvent) => {
    const from = start.current;
    if (!from) return;
    held.set(change(from.rect, from.handle, (e.clientX - from.x) / w, (e.clientY - from.y) / h));
  };
  const onUp = () => {
    start.current = null;
    setGrid(false);
    const last = held.get();
    if (last) crop(last);
  };
  const onKey = (handle: Handle | null) => (e: KeyboardEvent) => {
    const by = (e.shiftKey ? 10 : 1) * 0.002;
    const step = {
      ArrowLeft: [-by, 0],
      ArrowRight: [by, 0],
      ArrowUp: [0, -by],
      ArrowDown: [0, by],
    }[e.key];
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    crop(change(s.draft.crop ?? rect, handle, step[0] ?? 0, step[1] ?? 0));
  };
  const shade = `M0 0H${place.width}V${place.height}H0Z M${box.left} ${box.top}V${box.top + box.height}H${box.left + box.width}V${box.top}Z`;
  return (
    <>
      <svg className="crop-shade" aria-hidden="true">
        <path d={shade} />
      </svg>
      {/* biome-ignore lint/a11y/useSemanticElements: un cadre que l'on déplace n'a pas d'élément prévu. */}
      <div
        className="crop-box"
        role="group"
        aria-label={t("crop.frame")}
        // biome-ignore lint/a11y/noNoninteractiveTabindex: les flèches déplacent le cadre.
        tabIndex={0}
        style={box}
        data-grid={grid}
        data-id="crop-box"
        onPointerDown={down(null)}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onPointerCancel={onUp}
        onKeyDown={onKey(null)}
      >
        {HANDLES.map((handle) => (
          <button
            type="button"
            key={handle}
            data-handle={handle}
            aria-label={t(`crop.handle_${handle}`)}
            onPointerDown={down(handle)}
            onPointerMove={onMove}
            onPointerUp={onUp}
            onKeyDown={onKey(handle)}
          />
        ))}
      </div>
    </>
  );
}
