/** Lire et écrire une recette par le nom de ses réglages : purs calculs. */

import type { Adjustments, CropRect, MaskShape, RecipeLimits } from "@teraphoto/contracts";

/** Réglages dont le contrat exige toutes les parties. */
const WHOLE: Record<string, object> = {
  split_tone: {
    shadows: { hue: 220, saturation: 0 },
    highlights: { hue: 45, saturation: 0 },
    balance: 0,
  },
  grain: { amount: 0, seed: 1 },
  perspective: { vertical: 0, horizontal: 0 },
};

type Tree = { [name: string]: unknown };

/** Valeur d'un réglage ; `undefined` s'il est neutre. */
export function read(recipe: Adjustments, path: string): number | undefined {
  let at: unknown = recipe;
  for (const name of path.split(".")) {
    if (typeof at !== "object" || at === null) return undefined;
    at = (at as Tree)[name];
  }
  return typeof at === "number" ? at : undefined;
}

/** Nouvelle recette avec ce réglage ; l'ancienne ne change pas. */
export function write(recipe: Adjustments, path: string, value: number): Adjustments {
  const [first = "", ...rest] = path.split(".");
  if (rest.length === 0) return { ...recipe, [first]: value };
  const root: Tree = structuredClone((recipe as Tree)[first] ?? WHOLE[first] ?? {}) as Tree;
  let at = root;
  for (const name of rest.slice(0, -1)) {
    at[name] = { ...(at[name] as object | undefined) };
    at = at[name] as Tree;
  }
  at[rest.at(-1) ?? ""] = value;
  return { ...recipe, [first]: root };
}

/** Recette sans ces réglages. */
export function without(recipe: Adjustments, names: readonly string[]): Adjustments {
  const kept = Object.entries(recipe).filter(([name]) => !names.includes(name));
  return Object.fromEntries(kept) as Adjustments;
}

export function touched(recipe: Adjustments, names: readonly string[]): boolean {
  return names.some((n) => (recipe as Tree)[n] != null);
}

export interface Range {
  min: number;
  max: number;
}

const family = (path: string) => `recipe.${path.replace(/^hsl\.\w+\./, "hsl.")}`;

/** Bornes imposées par la protection ; `null` : tout le domaine est permis. */
export function limitOf(limits: RecipeLimits, path: string): Range | null {
  return limits.limits.find((l) => l.key === family(path)) ?? null;
}

/** Bornes plus serrées que gardent les personnes, quand leurs zones sont connues. */
export function softOf(limits: RecipeLimits, path: string): Range | null {
  return limits.people.find((l) => l.key === family(path)) ?? null;
}

/** Cadrage : propre à chaque photo, il ne se copie pas de l'une à l'autre. */
export const FRAMING = ["crop", "rotation_deg", "flip_horizontal", "perspective"] as const;
const OWN = [...FRAMING, "masks"];

/** Recette de cette photo, avec les réglages copiés d'une autre. */
export function pasted(own: Adjustments, copied: Adjustments): Adjustments {
  const kept = Object.entries(own).filter(([name]) => OWN.includes(name));
  return { ...without(copied, OWN), ...Object.fromEntries(kept) };
}

/** Le redressement s'ajoute aux quarts de tour, dans un seul angle. */
export function turns(degrees: number): { quarter: number; tilt: number } {
  // Comme le moteur : 135 degrés et -135 degrés s'arrondissent en s'éloignant de zéro.
  const whole = Math.sign(degrees) * Math.round(Math.abs(degrees) / 90);
  const quarter = Math.abs(degrees) <= 45 ? 0 : whole;
  return { quarter, tilt: degrees - quarter * 90 };
}

/** Photo montrée tournée d'un quart de tour ; cadre, lignes et zones tournent avec elle. */
export function rotated(a: Adjustments, clockwise: boolean): Adjustments {
  const { quarter, tilt } = turns(a.rotation_deg ?? 0);
  const by = clockwise ? 1 : -1;
  const { vertical = 0, horizontal = 0 } = a.perspective ?? {};
  return {
    ...a,
    // Dans un miroir, tourner à droite revient à tourner la photo à gauche.
    rotation_deg: angle(quarter + (a.flip_horizontal ? -by : by), tilt),
    ...(a.perspective && {
      perspective: clockwise
        ? { horizontal: -vertical, vertical: horizontal }
        : { horizontal: vertical, vertical: -horizontal },
    }),
    ...(a.crop && { crop: turnedFrame(a.crop, clockwise) }),
    ...placed(
      a,
      ([x, y]) => (clockwise ? [1 - y, x] : [y, 1 - x]),
      (d) => d + by * 90,
    ),
  };
}

export function mirrored(a: Adjustments): Adjustments {
  const { quarter, tilt } = turns(a.rotation_deg ?? 0);
  const { vertical = 0, horizontal = 0 } = a.perspective ?? {};
  return {
    ...a,
    flip_horizontal: !a.flip_horizontal,
    ...(tilt && { rotation_deg: angle(quarter, -tilt) }),
    ...(a.perspective && { perspective: { vertical, horizontal: -horizontal } }),
    ...(a.crop && { crop: { ...a.crop, x: 1 - a.crop.x - a.crop.width } }),
    ...placed(
      a,
      ([x, y]) => [1 - x, y],
      (d) => -d,
    ),
  };
}

type Spot = [number, number];

/** Zones de la recette, déplacées par `move` et tournées par `spin`. */
function placed(
  a: Adjustments,
  move: (p: Spot) => Spot,
  spin: (degrees: number) => number,
): Pick<Adjustments, "masks"> {
  if (!a.masks) return {};
  const at = (p: number[]) => move(p as Spot);
  const shape = (s: MaskShape): MaskShape => {
    if (s.kind === "linear") return { ...s, from: at(s.from), to: at(s.to) };
    if (s.kind === "radial") {
      const degrees = ((spin(s.angle) + 540) % 360) - 180;
      return { ...s, center: at(s.center), angle: degrees };
    }
    const strokes = s.strokes.map((k) => ({ ...k, points: k.points.map(at) }));
    return { ...s, strokes } as MaskShape;
  };
  return { masks: a.masks.map((m) => ({ ...m, shape: shape(m.shape) })) as typeof a.masks };
}

function turnedFrame({ x, y, width, height }: CropRect, clockwise: boolean): CropRect {
  const size = { width: height, height: width };
  return clockwise ? { x: 1 - y - height, y: x, ...size } : { x: y, y: 1 - x - width, ...size };
}

export function angle(quarter: number, tilt: number): number {
  const total = quarter * 90 + tilt;
  // Toujours entre -180 et 180.
  return total > 180 ? total - 360 : total < -180 ? total + 360 : total;
}
