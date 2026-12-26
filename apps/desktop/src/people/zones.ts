/** Zones protégées : lire la carte du cœur, placer les têtes montrées à la main. Purs calculs. */

import type { CropRect, HeadZone, PixelSize, ZoneMap } from "@teraphoto/contracts";
import { through } from "../retouch/place.ts";

export interface Cells {
  width: number;
  height: number;
  /** De 0 à 255, ligne par ligne. */
  data: Uint8Array | Float32Array;
}

export function decoded({ width, height, cells }: ZoneMap): Cells {
  return { width, height, data: Uint8Array.from(atob(cells), (c) => c.charCodeAt(0)) };
}

type Colour = [number, number, number];
/** À partir de là, une cellule compte comme protégée à l'écran. */
const HALF = 128;

/** La même carte sur `times` fois plus de points, pour que son contour soit lisse à l'écran. */
export function finer({ width, height, data }: Cells, times: number): Cells {
  const [w, h] = [width * times, height * times];
  const out = new Float32Array(w * h);
  // Pour chaque point : la case d'avant, celle d'après, et la part de la seconde.
  const steps = (count: number, last: number) =>
    Array.from({ length: count }, (_, i) => {
      const at = Math.min(Math.max((i + 0.5) / times - 0.5, 0), last);
      const low = Math.floor(at);
      return [low, Math.min(low + 1, last), at - low] as const;
    });
  const columns = steps(w, width - 1);
  let to = 0;
  for (const [top, bottom, v] of steps(h, height - 1)) {
    const [a, b] = [top * width, bottom * width];
    for (const [left, right, u] of columns) {
      const above = (data[a + left] ?? 0) * (1 - u) + (data[a + right] ?? 0) * u;
      const below = (data[b + left] ?? 0) * (1 - u) + (data[b + right] ?? 0) * u;
      out[to++] = above * (1 - v) + below * v;
    }
  }
  return { width: w, height: h, data: out };
}

/** Points le long du grand côté, pour une carte posée sur la photo retouchée. */
const ACROSS = 320;

/** La carte de la photo entière, vue dans son cadre d'aujourd'hui : tournée, redressée, coupée. */
export function framed(
  cells: Cells,
  { crop, toPhoto }: { crop: CropRect; toPhoto: readonly number[] },
  size: PixelSize,
): Cells {
  const k = ACROSS / Math.max(size.width, size.height);
  const side = (n: number) => Math.max(1, Math.round(n * k));
  const [width, height] = [side(size.width), side(size.height)];
  const data = new Float32Array(width * height);
  const last = (n: number, count: number) => Math.min(Math.max(n, 0), count - 1);
  const cell = (x: number, y: number) =>
    cells.data[last(y, cells.height) * cells.width + last(x, cells.width)] ?? 0;
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const on = through(toPhoto, [
        crop.x + ((x + 0.5) / width) * crop.width,
        crop.y + ((y + 0.5) / height) * crop.height,
      ]);
      // Hors de la photo : les coins vides d'une photo redressée.
      if (!on || on.some((v) => v < 0 || v > 1)) continue;
      const [u, v] = [on[0] * cells.width - 0.5, on[1] * cells.height - 0.5];
      const [left, top] = [Math.floor(u), Math.floor(v)];
      const [a, b] = [u - left, v - top];
      const above = cell(left, top) * (1 - a) + cell(left + 1, top) * a;
      const below = cell(left, top + 1) * (1 - a) + cell(left + 1, top + 1) * a;
      data[y * width + x] = above * (1 - b) + below * b;
    }
  return { width, height, data };
}

/** Pixels du voile : une teinte légère dedans, un trait net au bord. */
export function tinted({ width, height, data }: Cells, [r, g, b]: Colour): Uint8ClampedArray {
  const out = new Uint8ClampedArray(width * height * 4);
  // Une zone qui touche le bord de la photo n'a pas de trait à cet endroit.
  const near = (x: number, y: number, or: number) =>
    x < 0 || y < 0 || x >= width || y >= height ? or : (data[y * width + x] ?? 0);
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const at = y * width + x;
      const value = data[at] ?? 0;
      if (value === 0) continue;
      const across = near(x + 1, y, value) - near(x - 1, y, value);
      const down = near(x, y + 1, value) - near(x, y - 1, value);
      // Distance au bord, en points : le trait s'efface en douceur de part et d'autre.
      const away = (Math.abs(value - HALF) * 2) / Math.hypot(across, down);
      const line = Math.min(Math.max(1.6 - away, 0), 1);
      const tint = (value / 255) * 92;
      out.set([r, g, b, tint + (235 - tint) * line], at * 4);
    }
  return out;
}

/** Plus petite et plus grande tête que l'on peut montrer, en part du grand côté. */
const LEAST = 0.008;
const LARGEST = 0.5;
/** Tête posée d'un simple clic. */
export const USUAL = { halfWidth: 0.045, halfHeight: 0.06 };

const within = (n: number, low: number, high: number) => Math.min(Math.max(n, low), high);

/** Tête ramenée dans la photo, à une taille possible. */
export function sensible(head: HeadZone): HeadZone {
  return {
    x: within(head.x, 0, 1),
    y: within(head.y, 0, 1),
    halfWidth: within(head.halfWidth, LEAST, LARGEST),
    halfHeight: within(head.halfHeight, LEAST, LARGEST),
  };
}

export interface Spot {
  x: number;
  y: number;
}

/** Tête dessinée d'un coin à l'autre, en fractions de la photo ; un simple clic pose la taille usuelle. */
export function drawn(from: Spot, to: Spot, photo: PixelSize): HeadZone {
  const long = Math.max(photo.width, photo.height);
  const halfWidth = (Math.abs(to.x - from.x) * photo.width) / long / 2;
  const halfHeight = (Math.abs(to.y - from.y) * photo.height) / long / 2;
  if (halfWidth < LEAST && halfHeight < LEAST) return sensible({ ...from, ...USUAL });
  return sensible({
    x: (from.x + to.x) / 2,
    y: (from.y + to.y) / 2,
    halfWidth,
    halfHeight,
  });
}
