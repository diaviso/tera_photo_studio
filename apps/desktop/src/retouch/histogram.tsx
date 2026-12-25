/** Répartition des tons de l'image affichée, comptée sur ses pixels. */

import { useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import type { Picture } from "../preview.ts";
import { useStore, value } from "../store.ts";

export interface Tones {
  /** Hauteurs de 0 à 1. */
  light: number[];
  red: number[];
  green: number[];
  blue: number[];
  /** Part de l'image sans détail, dans le noir et dans le blanc. */
  black: number;
  white: number;
}

export const tones = value<Tones | null>(null);
/** Montre sur la photo ce qui est bouché ou brûlé. */
export const clipping = value(false);

const BINS = 128;
const WIDE = 480;

/** Compte sur des pixels exacts, un sur quelques-uns : une moyenne cacherait les extrêmes. */
export function measure(picture: Picture): void {
  const { width, height } = picture.canvas;
  const k = Math.min(1, WIDE / Math.max(width, height));
  const [w, h] = [Math.max(1, Math.round(width * k)), Math.max(1, Math.round(height * k))];
  const small = new OffscreenCanvas(w, h);
  const pen = small.getContext("2d", { willReadFrequently: true });
  if (!pen) return;
  pen.imageSmoothingEnabled = false;
  pen.drawImage(picture.canvas, 0, 0, w, h);
  tones.set(count(pen.getImageData(0, 0, w, h).data));
}

export function count(pixels: Uint8ClampedArray): Tones {
  const bins = { light: empty(), red: empty(), green: empty(), blue: empty() };
  let [black, white, seen] = [0, 0, 0];
  for (let i = 0; i < pixels.length; i += 4) {
    // Hors de la photo tournée, il n'y a rien à compter.
    if (pixels[i + 3] === 0) continue;
    const [r, g, b] = [pixels[i] ?? 0, pixels[i + 1] ?? 0, pixels[i + 2] ?? 0];
    seen += 1;
    add(bins.red, r);
    add(bins.green, g);
    add(bins.blue, b);
    add(bins.light, 0.2126 * r + 0.7152 * g + 0.0722 * b);
    if (r <= 1 && g <= 1 && b <= 1) black += 1;
    if (r >= 254 || g >= 254 || b >= 254) white += 1;
  }
  const all = [bins.light, bins.red, bins.green, bins.blue];
  // Les deux extrêmes, souvent énormes, n'écrasent pas le reste du dessin.
  const inner = all.flatMap((c) => c.slice(1, -1));
  const top = Math.max(1, ...inner);
  const drawn = (c: number[]) => c.map((n) => Math.min(1, Math.sqrt(n / top)));
  return {
    light: drawn(bins.light),
    red: drawn(bins.red),
    green: drawn(bins.green),
    blue: drawn(bins.blue),
    black: seen ? black / seen : 0,
    white: seen ? white / seen : 0,
  };
}

const empty = () => new Array<number>(BINS).fill(0);
function add(bins: number[], level: number): void {
  const at = Math.min(BINS - 1, Math.floor((level / 256) * BINS));
  bins[at] = (bins[at] ?? 0) + 1;
}

const W = 256;
const H = 72;
function outline(bins: readonly number[]): string {
  const at = (n: number, i: number) =>
    `L${((i / (bins.length - 1)) * W).toFixed(1)} ${((1 - n) * H).toFixed(1)}`;
  return `M0 ${H}${bins.map(at).join("")}L${W} ${H}Z`;
}

export function Histogram() {
  const t = useText();
  const now = useStore(tones);
  const shown = useStore(clipping);
  const part = (n: number) =>
    n === 0
      ? "0"
      : n < 0.001
        ? "< 0,1".replace(",", t.language === "fr" ? "," : ".")
        : (n * 100).toLocaleString(t.language, { maximumFractionDigits: 1 });
  return (
    <div className="histogram" data-id="histogram">
      <svg
        viewBox={`0 0 ${W} ${H}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={t("histogram.title")}
      >
        {now && (
          <>
            <path data-ink="light" d={outline(now.light)} />
            <path data-ink="red" d={outline(now.red)} />
            <path data-ink="green" d={outline(now.green)} />
            <path data-ink="blue" d={outline(now.blue)} />
          </>
        )}
      </svg>
      <button
        type="button"
        className="clipping"
        aria-pressed={shown}
        title={t("histogram.show")}
        onClick={() => clipping.set(!shown)}
        data-id="clipping"
      >
        <span data-end="black">
          <Icon name="dark" />
          {t("histogram.black", { n: part(now?.black ?? 0) })}
        </span>
        <span data-end="white">
          {t("histogram.white", { n: part(now?.white ?? 0) })}
          <Icon name="bright" />
        </span>
      </button>
    </div>
  );
}
