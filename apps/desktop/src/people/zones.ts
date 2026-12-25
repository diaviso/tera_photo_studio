/** Zones protégées : lire la carte du cœur, placer les têtes montrées à la main. Purs calculs. */

import type { HeadZone, PixelSize, ZoneMap } from "@teraphoto/contracts";

export interface Cells {
  width: number;
  height: number;
  /** De 0 à 255, ligne par ligne. */
  data: Uint8Array;
}

export function decoded({ width, height, cells }: ZoneMap): Cells {
  return { width, height, data: Uint8Array.from(atob(cells), (c) => c.charCodeAt(0)) };
}

type Colour = [number, number, number];
/** À partir de là, une cellule compte comme protégée à l'écran. */
const HALF = 128;

/** Pixels du voile : une teinte légère dedans, un trait net au bord. */
export function tinted({ width, height, data }: Cells, [r, g, b]: Colour): Uint8ClampedArray {
  const out = new Uint8ClampedArray(width * height * 4);
  // Une zone qui touche le bord de la photo n'a pas de trait à cet endroit.
  const inside = (x: number, y: number) =>
    x < 0 || y < 0 || x >= width || y >= height || (data[y * width + x] ?? 0) >= HALF;
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const at = y * width + x;
      const value = data[at] ?? 0;
      if (value === 0) continue;
      const edge =
        value >= HALF &&
        !(inside(x - 1, y) && inside(x + 1, y) && inside(x, y - 1) && inside(x, y + 1));
      out.set([r, g, b, edge ? 235 : (value / 255) * 92], at * 4);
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
