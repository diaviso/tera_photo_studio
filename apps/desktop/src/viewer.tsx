import type { ArtifactRef, PixelSize, Viewport } from "@teraphoto/contracts";
import {
  type KeyboardEvent,
  type PointerEvent,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { thumbnailUrl } from "./api.ts";
import { useText } from "./i18n.ts";
import { animate, easeInOut, easeOut, still } from "./motion.ts";
import { connected, type Picture, request } from "./preview.ts";
import { type Backdrop, change, useSettings } from "./settings.ts";
import { useStore } from "./store.ts";
import { Button, IconButton, Segments } from "./ui.tsx";
import * as geometry from "./view.ts";

export type Mode = "original" | "split" | "side" | "result";

/** Une version de l'image : vue d'ensemble, puis zone visible en détail. */
interface Layer {
  size: PixelSize;
  overview: Picture | null;
  detail: Picture | null;
  wanted: Viewport | null;
  busy: boolean;
  failed: boolean;
}

interface Shown {
  image: PixelSize;
  pane: PixelSize;
  at: geometry.View;
}

type Change = (v: geometry.View, image: PixelSize, pane: PixelSize) => geometry.View;

const close = (a: number, b: number) => Math.abs(a / b - 1) < 1e-3;

export function Viewer(props: {
  assetId: string;
  size: PixelSize;
  result: ArtifactRef | null;
  mode: Mode;
  onMode: (mode: Mode) => void;
  /** Résultat qui vient d'arriver : la séparation le dévoile. */
  fresh: string | null;
  onRevealed: () => void;
}) {
  const t = useText();
  const { assetId, size, result, onMode, fresh, onRevealed } = props;
  const mode: Mode = result ? props.mode : "original";
  // Avec un résultat, l'original s'affiche à la même taille que lui.
  const image = result?.size ?? size;

  const canvas = useRef<HTMLCanvasElement>(null);
  const layers = useRef(new Map<string, Layer>());
  const view = useRef<Shown | null>(null);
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

  const later = useCallback(() => {
    if (frame.current) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      redraw.current();
    });
  }, []);

  const fetchNext = async (key: string, artifactId: string | null, layer: Layer) => {
    if (layer.busy || layer.failed) return;
    const first = !layer.overview;
    // Pendant un zoom animé, seule la destination mérite un calcul.
    if (!first && glide.current) return;
    const area = first ? geometry.overview(layer.size) : layer.wanted;
    if (!area) return;
    if (!first && layer.detail && geometry.sameViewport(layer.detail.area, area)) return;
    layer.busy = true;
    const picture = await request(assetId, artifactId, area);
    layer.busy = false;
    if (!picture) layer.failed = true;
    else if (first) layer.overview = picture;
    else layer.detail = picture;
    if (layers.current.get(key) === layer) later();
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
    if (!last || close(last.at.scale, geometry.fitScale(last.image, last.pane))) {
      // Image entière avant, image entière après : fenêtre, mode ou résultat ont pu changer.
      at = last && last.image === image && last.pane === pane ? last.at : geometry.fit(image, pane);
    } else {
      // Nouveau résultat, d'une autre taille : même cadrage.
      const k = image.width / last.image.width;
      const { scale, centerX, centerY } = last.at;
      at = geometry.settle(
        { scale: scale / k, centerX: centerX * k, centerY: centerY * k },
        image,
        pane,
      );
    }
    view.current = { image, pane, at };
    setZoom(at.scale);

    pen.clearRect(0, 0, stage.width, stage.height);
    pen.imageSmoothingEnabled = at.scale < 4;
    pen.imageSmoothingQuality = "high";
    const cut = Math.round(stage.width * divider);
    const far = stage.width - pane.width;
    const parts: { artifact: ArtifactRef | null; from: number; to: number; shift: number }[] = [];
    if (mode !== "result")
      parts.push({ artifact: null, from: 0, to: mode === "split" ? cut : pane.width, shift: 0 });
    if (mode !== "original" && result)
      parts.push({
        artifact: result,
        from: mode === "split" ? cut : far,
        to: stage.width,
        shift: far,
      });
    let ready = true;
    let failed = false;
    for (const part of parts) {
      const artifactId = part.artifact?.artifactId ?? null;
      const key = `${assetId}/${artifactId ?? ""}`;
      let layer = layers.current.get(key);
      if (!layer) {
        layer = {
          size: part.artifact?.size ?? size,
          overview: null,
          detail: null,
          wanted: null,
          busy: false,
          failed: false,
        };
        layers.current.set(key, layer);
      }
      layer.wanted = geometry.visible(layer.size, at, image, pane);
      void fetchNext(key, artifactId, layer);
      ready &&= layer.overview !== null;
      failed ||= layer.failed && !layer.overview;
      pen.save();
      pen.beginPath();
      pen.rect(part.from, 0, part.to - part.from, stage.height);
      pen.clip();
      for (const picture of [layer.overview, layer.detail]) {
        if (!picture) continue;
        const { x, y, size: s } = picture.area;
        const area = { x, y, width: s.width, height: s.height };
        const to = geometry.place(area, layer.size, at, image, pane);
        pen.drawImage(picture.canvas, to.x + part.shift, to.y, to.width, to.height);
      }
      pen.restore();
      if (layer.overview) setSeen(true);
    }
    setBroken(failed);
    setShown(ready ? `${mode}/${result?.artifactId ?? ""}` : null);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: tout changement se redessine.
  useEffect(later, [stage, divider, mode, result, memory, later]);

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
      glideTo((v, i, p) => geometry.zoomAt(v, factor, p.width / 2, p.height / 2, i, p)),
    [glideTo],
  );
  const fit = useCallback(() => glideTo((_, i, p) => geometry.fit(i, p)), [glideTo]);
  const actual = useCallback(
    () => glideTo((v, i, p) => geometry.settle({ ...v, scale: 1 }, i, p)),
    [glideTo],
  );

  /** Position du pointeur dans son volet, en pixels d'écran. */
  const pointed = useCallback((x: number, y: number) => {
    const k = devicePixelRatio;
    const width = view.current?.pane.width ?? 1;
    return [(x * k) % width, y * k] as const;
  }, []);

  useEffect(() => {
    const target = canvas.current;
    if (!target) return;
    const observer = new ResizeObserver(([entry]) => {
      const box = entry?.devicePixelContentBoxSize[0];
      if (box) setStage({ width: Math.max(1, box.inlineSize), height: Math.max(1, box.blockSize) });
    });
    observer.observe(target, { box: "device-pixel-content-box" });
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const [x, y] = pointed(e.offsetX, e.offsetY);
      const factor = Math.exp(-e.deltaY * 0.0015);
      move((v, i, p) => geometry.zoomAt(v, factor, x, y, i, p));
    };
    target.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      observer.disconnect();
      target.removeEventListener("wheel", onWheel);
      glide.current?.stop();
    };
  }, [move, pointed]);

  // Le résultat attend derrière la séparation, puis se dévoile d'un balayage.
  const reveal = fresh !== null && fresh === result?.artifactId && mode === "split";
  const visible = shown === `split/${fresh}`;
  useEffect(() => {
    if (!reveal) return;
    if (still()) {
      onRevealed();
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
    glideTo((v, i, p) => geometry.zoomAt(v, 1 / v.scale, x, y, i, p));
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
        e.target instanceof HTMLElement && e.target.closest("input:not([type=radio]), select");
      if (typing || e.ctrlKey || e.altKey || e.metaKey) return;
      // Les touches de chiffres d'un clavier français demandent Maj : la position suffit.
      if (e.code === "Digit0" || e.code === "Numpad0") fit();
      else if (e.code === "Digit1" || e.code === "Numpad1") actual();
      else if (e.key.toLowerCase() === "p" && result)
        onMode(mode === "original" ? "result" : "original");
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, [fit, actual, result, mode, onMode]);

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
        {result && (
          <Segments<Mode>
            label={t("studio.mode")}
            value={mode}
            onChange={onMode}
            options={[
              { value: "original", label: t("studio.original"), icon: "original" },
              { value: "split", label: t("studio.split"), icon: "split" },
              { value: "side", label: t("studio.side"), icon: "side" },
              { value: "result", label: t("studio.result"), icon: "result" },
            ]}
          />
        )}
        {!result && <span className="muted">{t.pixels(size)}</span>}
        <span className="spring" />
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
            maxWidth: size.width / devicePixelRatio,
            maxHeight: size.height / devicePixelRatio,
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
            <span className="tag left">{t("studio.tag_original")}</span>
            <span className="tag right">{t("studio.result")}</span>
          </>
        )}
        {mode === "side" && <span className="middle" />}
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
              if (reveal) onRevealed();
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
