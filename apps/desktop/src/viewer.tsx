import type { CropRect, PixelSize, Viewport } from "@teraphoto/contracts";
import {
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { thumbnailUrl } from "./api.ts";
import { useText } from "./i18n.ts";
import { animate, easeInOut, easeOut, still } from "./motion.ts";
import { connected, type Picture, request, type Shot } from "./preview.ts";
import { clipping } from "./retouch/histogram.tsx";
import { proofing } from "./retouch/proof.ts";
import { type Backdrop, change, useSettings } from "./settings.ts";
import { useStore } from "./store.ts";
import { Button, IconButton, Segments } from "./ui.tsx";
import * as geometry from "./view.ts";

export type Mode = "original" | "split" | "side" | "result";

/** Où tombe l'image à l'écran, en pixels de la page. */
export interface Place {
  scale: number;
  left: number;
  top: number;
  /** Côtés de la surface d'affichage. */
  width: number;
  height: number;
}

/** Une version de l'image : vue d'ensemble, puis zone visible en détail. */
interface Layer {
  overview: Picture | null;
  detail: Picture | null;
  wanted: Viewport | null;
  busy: boolean;
  /** Version que le cœur n'a pas pu montrer. */
  failed: string | null;
}

interface Shown {
  image: PixelSize;
  pane: PixelSize;
  at: geometry.View;
  /** Bord laissé libre autour de l'image. */
  margin: number;
}

type Change = (v: geometry.View, image: PixelSize, pane: PixelSize) => geometry.View;

const close = (a: number, b: number) => Math.abs(a / b - 1) < 1e-3;
/** Sans nouveau réglage depuis ce temps, le geste est fini. */
const CALM = 160;

export function Viewer(props: {
  assetId: string;
  /** Ce que l'on compare ; seul `after` existe s'il n'y a rien à comparer. */
  before: Shot | null;
  after: Shot;
  mode: Mode;
  onMode: (mode: Mode) => void;
  /** Le résultat vient d'arriver : la séparation le dévoile. */
  reveal?: boolean;
  onRevealed?: () => void;
  /** Changer cette valeur remet l'image entière à l'écran. */
  framing?: string;
  /** Dessin posé sur la photo : cadre, zones. */
  overlay?: ((place: Place) => ReactNode) | undefined;
  /** Repères posés sur la photo dans tous les modes, sans rien à y saisir. */
  over?: ((place: Place) => ReactNode) | undefined;
  /** Endroit à montrer de près, en parts de la photo. En changer y conduit. */
  look?: CropRect | null;
  /** Boutons de plus dans la barre. */
  tools?: ReactNode;
  /** Ce dessin a des poignées jusque sur les bords de la photo : il lui faut de la place. */
  handles?: boolean;
  /** Chaque nouvelle image de `after`. */
  onPicture?: ((picture: Picture) => void) | undefined;
}) {
  const t = useText();
  const { assetId, before, after, onMode, onRevealed, framing = "", overlay, onPicture } = props;
  const { over, look = null, tools } = props;
  const mode: Mode = before ? props.mode : "result";
  // Les deux versions s'affichent à la même taille, celle de la seconde.
  const image = after.size;

  const canvas = useRef<HTMLCanvasElement>(null);
  const surface = useRef<HTMLDivElement>(null);
  const layers = useRef(new Map<string, Layer>());
  const view = useRef<Shown | null>(null);
  const framed = useRef(framing);
  const [place, setPlace] = useState<Place | null>(null);
  const margin = overlay && (props.handles ?? true) ? 28 * devicePixelRatio : 0;
  const marked = useStore(clipping);
  const [stage, setStage] = useState<PixelSize | null>(null);
  const [divider, setDivider] = useState(0.5);
  const [zoom, setZoom] = useState(1);
  /** Versions entièrement affichées, ou `null` tant qu'il en manque une. */
  const [shown, setShown] = useState<string | null>(null);
  const [broken, setBroken] = useState(false);
  const [seen, setSeen] = useState(false);
  const memory = useStore(connected);
  const back = useSettings().display.backdrop;
  const redraw = useRef(() => {});
  const frame = useRef(0);
  /** Zoom animé en cours : de quoi l'arrêter, et sa destination. */
  const glide = useRef<{ stop: () => void; to: geometry.View } | null>(null);

  /** Fin du geste en cours. D'ici là, une image allégée suit la main. */
  const calm = useRef(0);
  const { key, version } = after;
  const settled = useRef({ key, version });

  const later = useCallback(() => {
    if (frame.current) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      redraw.current();
    });
  }, []);

  const fetchNext = async (shot: Shot, layer: Layer, pane: number) => {
    if (layer.busy || layer.failed === shot.version) return;
    const whole = geometry.overview(shot.size);
    const current = (p: Picture | null) => p?.version === shot.version;
    const fits = (p: Picture | null, area: Viewport) =>
      p !== null && current(p) && geometry.sameViewport(p.area, area);
    let area: Viewport | null = null;
    if (!layer.overview) area = whole;
    // Pendant un zoom animé, seule la destination mérite un calcul.
    else if (glide.current) return;
    else {
      const moving = performance.now() < calm.current;
      const full = layer.wanted;
      const wanted = full && moving ? geometry.lighter(full, devicePixelRatio) : full;
      if (wanted && !fits(layer.detail, wanted)) area = wanted;
      else if (!moving && !current(layer.overview)) area = whole;
    }
    if (!area) return;
    layer.busy = true;
    const picture = await request(assetId, shot, area, pane);
    layer.busy = false;
    if (!picture) layer.failed = shot.version;
    else if (picture !== "dropped") {
      layer.failed = null;
      const first = !layer.overview;
      if (area === whole) layer.overview = picture;
      else layer.detail = picture;
      // L'image d'abord, ses mesures ensuite.
      if (first || area !== whole) setTimeout(() => onSeen.current?.(shot, picture));
    }
    // Tout de suite : un réglage plus récent attend peut-être son image.
    if (layers.current.get(shot.key) === layer) redraw.current();
  };
  const onSeen = useRef<((shot: Shot, picture: Picture) => void) | null>(null);
  onSeen.current = (shot, picture) => {
    if (shot.key === after.key) onPicture?.(picture);
  };

  redraw.current = () => {
    const target = canvas.current;
    const pen = target?.getContext("2d");
    if (!target || !pen || !stage || memory !== true) return;
    if (target.width !== stage.width || target.height !== stage.height) {
      target.width = stage.width;
      target.height = stage.height;
    }
    const pane =
      mode === "side"
        ? { width: Math.max(1, Math.floor(stage.width / 2)), height: stage.height }
        : stage;
    const last = view.current;
    let at: geometry.View;
    const again = framed.current !== framing;
    framed.current = framing;
    const alike = (a: PixelSize, b: PixelSize) => a.width === b.width && a.height === b.height;
    if (
      again ||
      !last ||
      close(last.at.scale, geometry.fitScale(last.image, last.pane, last.margin))
    ) {
      // Image entière avant, image entière après : fenêtre, mode ou résultat ont pu changer.
      const same =
        !again &&
        last &&
        alike(last.image, image) &&
        alike(last.pane, pane) &&
        last.margin === margin;
      at = same ? last.at : geometry.fit(image, pane, margin);
    } else {
      // Nouveau résultat, d'une autre taille : même cadrage.
      const k = image.width / last.image.width;
      const { scale, centerX, centerY } = last.at;
      at = geometry.settle(
        { scale: scale / k, centerX: centerX * k, centerY: centerY * k },
        image,
        pane,
        margin,
      );
    }
    view.current = { image, pane, at, margin };
    setZoom(at.scale);
    if (overlay || over) {
      const k = devicePixelRatio;
      const next: Place = {
        scale: at.scale / k,
        left: (pane.width / 2 - at.centerX * at.scale) / k,
        top: (pane.height / 2 - at.centerY * at.scale) / k,
        width: stage.width / k,
        height: stage.height / k,
      };
      const keys = Object.keys(next) as (keyof Place)[];
      setPlace((old) => (old && keys.every((n) => old[n] === next[n]) ? old : next));
    }

    pen.clearRect(0, 0, stage.width, stage.height);
    pen.imageSmoothingEnabled = at.scale < 4;
    pen.imageSmoothingQuality = "high";
    const cut = Math.round(stage.width * divider);
    const far = stage.width - pane.width;
    const parts: { shot: Shot; from: number; to: number; shift: number }[] = [];
    if (mode !== "result" && before)
      parts.push({ shot: before, from: 0, to: mode === "split" ? cut : pane.width, shift: 0 });
    if (mode !== "original")
      parts.push({
        shot: after,
        from: mode === "split" ? cut : far,
        to: stage.width,
        shift: far,
      });
    let ready = true;
    let failed = false;
    for (const { shot, from, to, shift } of parts) {
      let layer = layers.current.get(shot.key);
      if (!layer) {
        layer = { overview: null, detail: null, wanted: null, busy: false, failed: null };
        layers.current.set(shot.key, layer);
      }
      layer.wanted = geometry.visible(shot.size, at, image, pane);
      void fetchNext(shot, layer, shot === before ? 1 : 0);
      ready &&= layer.overview !== null;
      failed ||= layer.failed === shot.version;
      pen.save();
      pen.beginPath();
      pen.rect(from, 0, to - from, stage.height);
      pen.clip();
      for (const picture of [layer.overview, layer.detail]) {
        if (!picture) continue;
        const { x, y, size: s } = picture.area;
        const area = { x, y, width: s.width, height: s.height };
        const box = geometry.place(area, picture.size, at, image, pane);
        const drawn = marked && shot === after ? marks(picture) : picture.canvas;
        pen.drawImage(drawn, box.x + shift, box.y, box.width, box.height);
      }
      pen.restore();
      if (layer.overview) setSeen(true);
    }
    setBroken(failed);
    setShown(ready ? `${mode}/${after.key}` : null);
  };

  // Avant tout dessin : la première demande d'un geste doit déjà être légère.
  useLayoutEffect(() => {
    const old = settled.current;
    settled.current = { key, version };
    if (old.key !== key || old.version === version) return;
    calm.current = performance.now() + CALM;
    redraw.current();
    const timer = setTimeout(later, CALM + 5);
    return () => clearTimeout(timer);
  }, [key, version, later]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: tout changement se redessine.
  useEffect(later, [
    stage,
    divider,
    mode,
    before,
    after,
    framing,
    marked,
    memory,
    later,
    !overlay,
    !over,
  ]);

  const move = useCallback(
    (change: Change) => {
      const now = view.current;
      if (!now) return;
      glide.current?.stop();
      glide.current = null;
      view.current = { ...now, at: change(now.at, now.image, now.pane) };
      later();
    },
    [later],
  );

  /** Comme `move`, en glissant jusqu'à la destination. */
  const glideTo = useCallback(
    (change: Change) => {
      const now = view.current;
      if (!now) return;
      const from = now.at;
      const to = change(glide.current?.to ?? from, now.image, now.pane);
      if (still()) {
        move(() => to);
        return;
      }
      glide.current?.stop();
      const same = close(from.scale, to.scale);
      const stop = animate(
        220,
        (k) => {
          const e = easeOut(k);
          const scale = from.scale * (to.scale / from.scale) ** e;
          const part = same ? e : (1 / from.scale - 1 / scale) / (1 / from.scale - 1 / to.scale);
          const live = view.current;
          if (!live) return;
          view.current = {
            ...live,
            at: {
              scale,
              centerX: from.centerX + (to.centerX - from.centerX) * part,
              centerY: from.centerY + (to.centerY - from.centerY) * part,
            },
          };
          later();
        },
        () => {
          glide.current = null;
          if (view.current) view.current = { ...view.current, at: to };
          later();
        },
      );
      glide.current = { stop, to };
    },
    [later, move],
  );

  const zoomBy = useCallback(
    (factor: number) =>
      glideTo((v, i, p) => geometry.zoomAt(v, factor, p.width / 2, p.height / 2, i, p, margin)),
    [glideTo, margin],
  );
  const fit = useCallback(
    () => glideTo((_, i, p) => geometry.fit(i, p, margin)),
    [glideTo, margin],
  );
  const actual = useCallback(
    () => glideTo((v, i, p) => geometry.settle({ ...v, scale: 1 }, i, p)),
    [glideTo],
  );

  useEffect(() => {
    if (look) glideTo((_, i, p) => geometry.closeUp(look, i, p));
  }, [look, glideTo]);

  /** Position du pointeur dans son volet, en pixels d'écran. */
  const pointed = useCallback((x: number, y: number) => {
    const k = devicePixelRatio;
    const width = view.current?.pane.width ?? 1;
    return [(x * k) % width, y * k] as const;
  }, []);

  useEffect(() => {
    const target = canvas.current;
    const around = surface.current;
    if (!target || !around) return;
    const observer = new ResizeObserver(([entry]) => {
      const box = entry?.devicePixelContentBoxSize[0];
      if (box) setStage({ width: Math.max(1, box.inlineSize), height: Math.max(1, box.blockSize) });
    });
    observer.observe(target, { box: "device-pixel-content-box" });
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      // La molette agit aussi au-dessus d'un cadre ou d'une poignée.
      const box = around.getBoundingClientRect();
      const [x, y] = pointed(e.clientX - box.left, e.clientY - box.top);
      const factor = Math.exp(-e.deltaY * 0.0015);
      move((v, i, p) => geometry.zoomAt(v, factor, x, y, i, p, margin));
    };
    around.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      observer.disconnect();
      around.removeEventListener("wheel", onWheel);
      glide.current?.stop();
    };
  }, [move, pointed, margin]);

  // Le résultat attend derrière la séparation, puis se dévoile d'un balayage.
  const reveal = !!props.reveal && mode === "split";
  const visible = shown === `split/${after.key}`;
  useEffect(() => {
    if (!reveal) return;
    if (still()) {
      onRevealed?.();
      return;
    }
    if (!visible) {
      setDivider(1);
      return;
    }
    return animate(
      1500,
      (k) => setDivider(k < 0.65 ? 1 - easeInOut(k / 0.65) : easeInOut((k - 0.65) / 0.35) / 2),
      onRevealed,
    );
  }, [reveal, visible, onRevealed]);

  const drag = useRef<{ x: number; y: number } | null>(null);
  const onDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x: e.clientX, y: e.clientY };
  };
  const onDrag = (e: PointerEvent) => {
    const from = drag.current;
    if (!from) return;
    const k = devicePixelRatio;
    const [dx, dy] = [(e.clientX - from.x) * k, (e.clientY - from.y) * k];
    drag.current = { x: e.clientX, y: e.clientY };
    move((v, i, p) =>
      geometry.settle(
        { ...v, centerX: v.centerX - dx / v.scale, centerY: v.centerY - dy / v.scale },
        i,
        p,
        margin,
      ),
    );
  };
  const onUp = () => {
    drag.current = null;
  };
  const onDouble = (e: { nativeEvent: MouseEvent }) => {
    if (close(zoom, 1)) {
      fit();
      return;
    }
    const [x, y] = pointed(e.nativeEvent.offsetX, e.nativeEvent.offsetY);
    glideTo((v, i, p) => geometry.zoomAt(v, 1 / v.scale, x, y, i, p, margin));
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.altKey) return;
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    const step = steps[e.key];
    if (step) {
      glideTo((v, i, p) =>
        geometry.settle(
          {
            ...v,
            centerX: v.centerX + (step[0] * p.width) / 6 / v.scale,
            centerY: v.centerY + (step[1] * p.height) / 6 / v.scale,
          },
          i,
          p,
          margin,
        ),
      );
    } else if (e.key === "+" || e.key === "=") zoomBy(1.5);
    else if (e.key === "-") zoomBy(1 / 1.5);
    else return;
    e.preventDefault();
  };

  useEffect(() => {
    const onShortcut = (e: globalThis.KeyboardEvent) => {
      const typing =
        e.target instanceof HTMLElement &&
        e.target.closest(
          "input:not([type=radio], [type=checkbox], [type=range]), select, textarea",
        );
      if (typing || e.ctrlKey || e.altKey || e.metaKey) return;
      // Les touches de chiffres d'un clavier français demandent Maj : la position suffit.
      if (e.code === "Digit0" || e.code === "Numpad0") fit();
      else if (e.code === "Digit1" || e.code === "Numpad1") actual();
      else if (e.key.toLowerCase() === "p" && before)
        onMode(mode === "original" ? "result" : "original");
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, [fit, actual, before, mode, onMode]);

  const onDivider = (e: PointerEvent<HTMLDivElement>) => {
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const box = canvas.current?.getBoundingClientRect();
    if (box) setDivider(Math.min(Math.max((e.clientX - box.left) / box.width, 0), 1));
  };
  const onDividerKey = (e: KeyboardEvent) => {
    const step = { ArrowLeft: -0.02, ArrowRight: 0.02, Home: -1, End: 1 }[e.key];
    if (step === undefined) return;
    e.preventDefault();
    e.stopPropagation();
    setDivider((d) => Math.min(Math.max(d + step, 0), 1));
  };

  const failed = broken || memory === false;
  const state = failed ? "failed" : shown === null ? "loading" : "ready";
  return (
    <div className="viewer">
      <div className="toolbar">
        {before && (
          <Segments<Mode>
            label={t("studio.mode")}
            value={mode}
            onChange={onMode}
            options={[
              { value: "original", label: before.label, icon: "original" },
              { value: "split", label: t("studio.split"), icon: "split" },
              { value: "side", label: t("studio.side"), icon: "side" },
              { value: "result", label: after.label, icon: "result" },
            ]}
          />
        )}
        {!before && framing !== "crop" && <span className="muted">{t.pixels(after.size)}</span>}
        <span className="spring" />
        {tools}
        <Segments<Backdrop>
          label={t("studio.backdrop")}
          compact
          value={back}
          onChange={(backdrop) => change("display", { backdrop })}
          options={(["black", "grey", "white"] as const).map((b) => ({
            value: b,
            label: t(`studio.${b}`),
            extra: <i className="swatch" data-back={b} />,
          }))}
        />
        {after.ask.proof && (
          <Button
            kind="quiet"
            icon="seen"
            id="proof-off"
            pressed
            title={t("proof.off")}
            onClick={() => proofing.set(null)}
          >
            {t("proof.short")}
          </Button>
        )}
        <div className="zoom-tools">
          <IconButton label={t("studio.zoom_out")} icon="minus" onClick={() => zoomBy(1 / 1.5)} />
          <output className="zoom" aria-label={t("studio.zoom")} data-id="zoom">
            {`${Math.round(zoom * 1000) / 10}`.replace(".", t.language === "fr" ? "," : ".")} %
          </output>
          <IconButton label={t("studio.zoom_in")} icon="plus" onClick={() => zoomBy(1.5)} />
          <IconButton label={t("studio.fit")} icon="fit" onClick={fit} />
          <button
            type="button"
            className="button quiet"
            onClick={actual}
            title={t("studio.actual")}
            aria-label={t("studio.actual")}
          >
            1:1
          </button>
        </div>
      </div>
      <div
        ref={surface}
        className="stage"
        data-state={state}
        data-seen={seen}
        data-back={back}
        data-moving={reveal}
        data-id="stage"
      >
        <img
          className="stage-thumb"
          src={thumbnailUrl(assetId)}
          alt=""
          draggable={false}
          style={{
            maxWidth: after.size.width / devicePixelRatio,
            maxHeight: after.size.height / devicePixelRatio,
          }}
        />
        <canvas
          ref={canvas}
          role="img"
          aria-label={t("studio.viewer")}
          tabIndex={0}
          onPointerDown={onDown}
          onPointerMove={onDrag}
          onPointerUp={onUp}
          onPointerCancel={onUp}
          onDoubleClick={onDouble}
          onKeyDown={onKey}
        />
        {(mode === "split" || mode === "side") && (
          <>
            <span className="tag left">{before?.label}</span>
            <span className="tag right">{after.label}</span>
          </>
        )}
        {mode === "side" && <span className="middle" />}
        {mode !== "original" && after.ask.proof && (
          <span className="tag proof">
            {t(after.ask.proof.alert ? "proof.tag_alert" : "proof.tag")}
          </span>
        )}
        {over && place && mode !== "side" && <div className="overlay">{over(place)}</div>}
        {over &&
          place &&
          mode === "side" &&
          (["left", "right"] as const).map((half) => (
            <div className="overlay" key={half} data-half={half}>
              {over(place)}
            </div>
          ))}
        {overlay && place && mode === "result" && <div className="overlay">{overlay(place)}</div>}
        {mode === "split" && (
          <div
            className="divider"
            role="slider"
            tabIndex={0}
            aria-label={t("studio.divider")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(divider * 100)}
            style={{ left: `${divider * 100}%` }}
            onPointerDown={(e) => {
              if (reveal) onRevealed?.();
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={onDivider}
            onKeyDown={onDividerKey}
          />
        )}
        {state === "loading" && (
          <p className="over" role="status">
            <span className="spinner" />
            {t("studio.loading")}
          </p>
        )}
        {failed && (
          <div className="over" role="alert">
            <p>{t("studio.preview_failed")}</p>
            <Button
              onClick={() => {
                layers.current.clear();
                setBroken(false);
                later();
              }}
            >
              {t("studio.retry_preview")}
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}

const painted = new WeakMap<OffscreenCanvas, OffscreenCanvas>();

/** L'image, avec en bleu ce qui est bouché et en rouge ce qui est brûlé. */
function marks({ canvas }: Picture): OffscreenCanvas {
  const known = painted.get(canvas);
  if (known) return known;
  const { width, height } = canvas;
  const out = new OffscreenCanvas(width, height);
  const pen = out.getContext("2d", { willReadFrequently: true });
  if (!pen) return canvas;
  pen.drawImage(canvas, 0, 0);
  const image = pen.getImageData(0, 0, width, height);
  const p = image.data;
  for (let i = 0; i < p.length; i += 4) {
    const [r = 0, g = 0, b = 0] = [p[i], p[i + 1], p[i + 2]];
    if (r >= 254 || g >= 254 || b >= 254) [p[i], p[i + 1], p[i + 2]] = [255, 45, 60];
    else if (p[i + 3] && r <= 1 && g <= 1 && b <= 1) [p[i], p[i + 1], p[i + 2]] = [40, 110, 255];
  }
  pen.putImageData(image, 0, 0);
  painted.set(canvas, out);
  return out;
}
