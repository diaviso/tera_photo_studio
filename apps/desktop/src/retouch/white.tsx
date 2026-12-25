/** Pipette : montrer un gris de la photo, et le cœur règle la balance des blancs. */

import { type CSSProperties, type KeyboardEvent, useEffect, useRef, useState } from "react";
import { call, errorKey } from "../api.ts";
import { current, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { toast } from "../notices.ts";
import { useStore, value } from "../store.ts";
import { Button } from "../ui.tsx";
import type { Place } from "../viewer.tsx";
import { without } from "./recipe.ts";
import { adjust, reduced, session, useSession } from "./session.ts";

/** La pipette est en main. */
export const picking = value(false);

/** Rayon regardé autour du pointeur, et grossissement de la loupe, en pixels d'écran. */
const RADIUS = 5;
const POWER = 6;
const LENS = 124;
/** Au-delà, le pointeur a déplacé la photo : ce n'était pas un clic. */
const STILL = 4;

export function PickWhite() {
  const t = useText();
  const on = useStore(picking);
  useEffect(() => () => picking.set(false), []);
  return (
    <Button
      icon="pipette"
      id="pick-white"
      pressed={on}
      title={`${t("white.pick_help")} (B)`}
      onClick={() => picking.update((v) => !v)}
    >
      {t(on ? "white.cancel" : "white.pick")}
    </Button>
  );
}

/** Règle la photo ouverte sur cet endroit. Rend la raison d'un refus. */
async function settle(x: number, y: number, radius: number): Promise<string | null> {
  const s = session.get();
  if (!s) return null;
  const { assetId, draft } = s;
  try {
    const point = { x, y, radius, uncropped: false };
    const found = await call("recipe.pickWhite", { assetId, adjustments: draft, point });
    const { temperatureKelvin: kelvin, temperatureShift: shift, tint, complete } = found;
    const before = without(draft, ["temperature_kelvin", "temperature_shift", "tint"]);
    const wanted = {
      ...before,
      ...(kelvin !== null && { temperature_kelvin: kelvin }),
      ...(shift !== null && { temperature_shift: shift }),
      tint,
    };
    if (session.get()?.assetId !== assetId) return null;
    adjust(() => wanted);
    const names = await reduced(assetId, wanted);
    const t = current();
    if (names.length > 0) toast(t("toast.reduced", { names: names.join(", ") }));
    else if (!complete) toast(t("white.partial"));
    return null;
  } catch (e) {
    return errorKey(e);
  }
}

/** Loupe posée sur la photo. La souris la déplace ; au clavier, les flèches et Entrée. */
export function WhitePicker({ place }: { place: Place }) {
  const t = useText();
  const s = useSession();
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const lens = useRef<HTMLCanvasElement>(null);
  const { scale, left, top } = place;
  const size = s?.check.size ?? { width: 1, height: 1 };
  const [wide, high] = [size.width * scale, size.height * scale];
  // Le moteur regarde toujours quelques pixels, même très agrandis.
  const radius = Math.max(RADIUS, 1.5 * scale);
  const inside =
    at !== null && at.x >= left && at.y >= top && at.x < left + wide && at.y < top + high;

  const take = async (spot: { x: number; y: number }) => {
    if (busy) return;
    const x = (spot.x - left) / wide;
    const y = (spot.y - top) / high;
    if (x < 0 || y < 0 || x > 1 || y > 1) return;
    setBusy(true);
    const reason = await settle(x, y, Math.min(radius / Math.max(wide, high), 0.1));
    setBusy(false);
    setRefusal(reason);
    if (!reason) picking.set(false);
  };
  const live = useRef(take);
  live.current = take;

  // La photo reste sous la main : un clic choisit, un glissement la déplace.
  useEffect(() => {
    const stage = root.current?.closest<HTMLElement>(".stage");
    const photo = stage?.querySelector("canvas");
    if (!stage || !photo) return;
    let from: { x: number; y: number } | null = null;
    const where = (e: MouseEvent) => {
      const box = stage.getBoundingClientRect();
      return { x: e.clientX - box.left, y: e.clientY - box.top };
    };
    const onMove = (e: PointerEvent) => setAt(where(e));
    const onDown = (e: PointerEvent) => {
      from = e.button === 0 ? where(e) : null;
    };
    const onUp = (e: PointerEvent) => {
      const to = where(e);
      if (from && Math.hypot(to.x - from.x, to.y - from.y) < STILL) void live.current(to);
      from = null;
    };
    const onLeave = () => setAt(null);
    // Un double clic changerait le zoom.
    const onDouble = (e: MouseEvent) => e.stopPropagation();
    photo.addEventListener("pointermove", onMove);
    photo.addEventListener("pointerdown", onDown);
    photo.addEventListener("pointerup", onUp);
    photo.addEventListener("pointerleave", onLeave);
    stage.addEventListener("dblclick", onDouble, true);
    stage.dataset.picking = "true";
    const before = document.activeElement;
    button.current?.focus({ preventScroll: true });
    return () => {
      photo.removeEventListener("pointermove", onMove);
      photo.removeEventListener("pointerdown", onDown);
      photo.removeEventListener("pointerup", onUp);
      photo.removeEventListener("pointerleave", onLeave);
      stage.removeEventListener("dblclick", onDouble, true);
      delete stage.dataset.picking;
      if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    };
  }, []);
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      picking.set(false);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  // Ce que la loupe grossit : la photo telle que l'écran la montre.
  // biome-ignore lint/correctness/useExhaustiveDependencies: la photo change sous la loupe.
  useEffect(() => {
    const photo = root.current?.closest(".stage")?.querySelector("canvas");
    const pen = lens.current?.getContext("2d");
    if (!photo || !pen || !at) return;
    const k = devicePixelRatio;
    const side = Math.round(LENS * k);
    if (pen.canvas.width !== side) pen.canvas.width = pen.canvas.height = side;
    pen.clearRect(0, 0, side, side);
    pen.imageSmoothingEnabled = false;
    const seen = side / POWER;
    pen.drawImage(photo, at.x * k - seen / 2, at.y * k - seen / 2, seen, seen, 0, 0, side, side);
  }, [at, place, s?.seen]);

  const onKey = (e: KeyboardEvent) => {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[
      e.key
    ];
    if (!by) return;
    e.preventDefault();
    e.stopPropagation();
    const step = e.shiftKey ? 30 : 3;
    const keep = (v: number, low: number, long: number, most: number) =>
      Math.min(Math.max(v, low, 0), low + long - 1, most);
    setAt((old) => {
      const now = old ?? { x: left + wide / 2, y: top + high / 2 };
      return {
        x: keep(now.x + (by[0] ?? 0) * step, left, wide, place.width),
        y: keep(now.y + (by[1] ?? 0) * step, top, high, place.height),
      };
    });
  };
  const style =
    at && ({ left: at.x, top: at.y, "--spot": `${radius * POWER * 2}px` } as CSSProperties);
  return (
    <div ref={root} className="picker" data-busy={busy} data-id="white-picker">
      <button
        ref={button}
        type="button"
        className="lens"
        data-shown={inside}
        data-id="white-lens"
        style={style ?? { left: "50%", top: "50%" }}
        aria-label={t("white.lens")}
        onKeyDown={onKey}
        onClick={() => void take(at ?? { x: left + wide / 2, y: top + high / 2 })}
      >
        <canvas ref={lens} />
        <i />
      </button>
      <p key={refusal} className="picker-help" role="status" data-refused={!busy && !!refusal}>
        {busy ? <span className="spinner" /> : refusal && <Icon name="warning" />}
        {busy ? t("white.busy") : refusal ? t.message(refusal) : t("white.hint")}
      </p>
    </div>
  );
}
