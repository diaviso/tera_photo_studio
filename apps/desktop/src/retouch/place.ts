/** Où tombe un point de la photo à l'écran, et l'inverse. Les zones sont attachées à la photo ;
 * le cœur donne le passage exact du cadre tourné à la photo (`toPhoto`). */

import type { RecipeCheck } from "@teraphoto/contracts";
import type { Place } from "../viewer.tsx";
import { turns } from "./recipe.ts";

export type Spot = [number, number];
export type Matrix = readonly number[];

const n = (m: Matrix, i: number) => m[i] ?? 0;

/** Passe `p` par la matrice ; rien s'il tombe derrière l'horizon de la perspective. */
export function through(m: Matrix, [x, y]: Spot): Spot | null {
  const row = (i: number) => n(m, i) * x + n(m, i + 1) * y + n(m, i + 2);
  const d = row(6);
  return d > 1e-3 ? [row(0) / d, row(3) / d] : null;
}

export function inverse(m: Matrix): number[] {
  const minor = (a: number, b: number, c: number, d: number) =>
    n(m, a) * n(m, b) - n(m, c) * n(m, d);
  const all = [
    minor(4, 8, 5, 7),
    minor(2, 7, 1, 8),
    minor(1, 5, 2, 4),
    minor(5, 6, 3, 8),
    minor(0, 8, 2, 6),
    minor(2, 3, 0, 5),
    minor(3, 7, 4, 6),
    minor(1, 6, 0, 7),
    minor(0, 4, 1, 3),
  ];
  // Le centre du cadre est toujours devant : son diviseur donne le signe.
  const middle = n(all, 6) / 2 + n(all, 7) / 2 + n(all, 8);
  return all.map((v) => v / (middle || 1));
}

/** Un geste peut commencer un peu en dehors de la photo. */
export const limited = (v: number) => Math.min(Math.max(v, -1), 2);

/** Passage entre l'écran et la photo, pour dessiner et tirer des zones. */
export function mapping(check: RecipeCheck, place: Place) {
  const { frame, crop, toPhoto } = check;
  const { quarter } = turns(check.adjustments.rotation_deg ?? 0);
  // Taille de la photo avant rotation.
  const sides = quarter % 2 === 0 ? [frame.width, frame.height] : [frame.height, frame.width];
  const [width = 1, height = 1] = sides;
  const most = Math.max(width, height);
  const [w, h] = [frame.width * place.scale, frame.height * place.scale];
  const back = inverse(toPhoto);
  const seen = (p: Spot): Spot | null => {
    const at = through(back, p);
    return at && [place.left + (at[0] - crop.x) * w, place.top + (at[1] - crop.y) * h];
  };
  return {
    w,
    h,
    /** Grand côté de la photo, en pixels de l'écran ; rayons et distances s'y comparent. */
    long: most * place.scale,
    ax: width / most,
    ay: height / most,
    seen,
    out: (p: Spot): Spot => seen(p) ?? [-1e4, -1e4],
    into: (x: number, y: number): Spot => {
      const on: Spot = [(x - place.left) / w + crop.x, (y - place.top) / h + crop.y];
      const [px, py] = through(toPhoto, on) ?? on;
      return [limited(px), limited(py)];
    },
  };
}
