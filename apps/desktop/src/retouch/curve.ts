/** Courbe monotone : la même que celle du moteur (`tone::curve`), pour la dessiner. */

export type Point = readonly [number, number];

export const STRAIGHT: Point[] = [
  [0, 0],
  [1, 1],
];

export function straight(points: readonly Point[]): boolean {
  return points.every(([x, y]) => x === y) && points[0]?.[0] === 0 && points.at(-1)?.[0] === 1;
}

/** Pente en un point : moyenne harmonique pondérée des pentes voisines, sans dépassement. */
function tangent(points: readonly Point[], i: number): number {
  const slope = (n: number) => {
    const [x0, y0] = points[n] as Point;
    const [x1, y1] = points[n + 1] as Point;
    return (y1 - y0) / (x1 - x0);
  };
  if (i === 0) return slope(0);
  if (i === points.length - 1) return slope(i - 1);
  const [a, b] = [slope(i - 1), slope(i)];
  if (a * b <= 0) return 0;
  const [before, here, after] = [points[i - 1], points[i], points[i + 1]] as Point[];
  const h0 = (here?.[0] ?? 0) - (before?.[0] ?? 0);
  const h1 = (after?.[0] ?? 0) - (here?.[0] ?? 0);
  const [w0, w1] = [2 * h1 + h0, h1 + 2 * h0];
  return (w0 + w1) / (w0 / a + w1 / b);
}

export function value(points: readonly Point[], x: number): number {
  const first = points[0] as Point;
  const last = points.at(-1) as Point;
  if (x <= first[0]) return first[1];
  if (x >= last[0]) return last[1];
  const i = points.findIndex(([px]) => px > x) - 1;
  const [x0, y0] = points[i] as Point;
  const [x1, y1] = points[i + 1] as Point;
  const h = x1 - x0;
  const k = (x - x0) / h;
  const [m0, m1] = [tangent(points, i), tangent(points, i + 1)];
  return (
    (2 * k ** 3 - 3 * k ** 2 + 1) * y0 +
    (k ** 3 - 2 * k ** 2 + k) * h * m0 +
    (3 * k ** 2 - 2 * k ** 3) * y1 +
    (k ** 3 - k ** 2) * h * m1
  );
}

/** Déplace un point sans passer ses voisins. */
export function moved(points: readonly Point[], i: number, x: number, y: number): Point[] {
  const gap = 0.01;
  const low = i === 0 ? 0 : (points[i - 1]?.[0] ?? 0) + gap;
  const high = i === points.length - 1 ? 1 : (points[i + 1]?.[0] ?? 1) - gap;
  const at: Point = [round(Math.min(Math.max(x, low), high)), round(Math.min(Math.max(y, 0), 1))];
  return points.map((p, n) => (n === i ? at : p));
}

/** Ajoute un point sur la courbe, s'il reste de la place. Rend son rang. */
export function added(points: readonly Point[], x: number, y: number): [Point[], number] | null {
  if (points.length >= 16) return null;
  const at = points.findIndex(([px]) => px > x);
  const rank = at < 0 ? points.length : at;
  const near = [points[rank - 1], points[rank]].some((p) => p && Math.abs(p[0] - x) < 0.02);
  if (near) return null;
  return [[...points.slice(0, rank), [round(x), round(y)], ...points.slice(rank)], rank];
}

const round = (n: number) => Math.round(n * 1000) / 1000;
