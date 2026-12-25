/** Cadre de recadrage, en fractions de la photo redressée : purs calculs. */

import type { CropRect, PixelSize } from "@teraphoto/contracts";

export type Handle = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";
export const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];

/** Plus petit cadre que l'on peut dessiner, en fraction d'un côté. */
const SMALL = 0.02;
const clamp = (v: number, low: number, high: number) => Math.min(Math.max(v, low), high);

/** Déplace le cadre sans sortir de la photo. */
export function shift(c: CropRect, dx: number, dy: number): CropRect {
  return { ...c, x: clamp(c.x + dx, 0, 1 - c.width), y: clamp(c.y + dy, 0, 1 - c.height) };
}

/**
 * Tire un bord ou un coin de (dx, dy). `ratio` : largeur sur hauteur, en pixels.
 * Le bord opposé ne bouge pas.
 */
export function pull(
  c: CropRect,
  handle: Handle,
  dx: number,
  dy: number,
  ratio: number | null,
  frame: PixelSize,
): CropRect {
  let [left, top, right, bottom] = [c.x, c.y, c.x + c.width, c.y + c.height];
  if (handle.includes("w")) left = clamp(left + dx, 0, right - SMALL);
  if (handle.includes("e")) right = clamp(right + dx, left + SMALL, 1);
  if (handle.includes("n")) top = clamp(top + dy, 0, bottom - SMALL);
  if (handle.includes("s")) bottom = clamp(bottom + dy, top + SMALL, 1);
  if (ratio === null) return { x: left, y: top, width: right - left, height: bottom - top };

  // En fractions, la proportion dépend de celle de la photo.
  const k = (ratio * frame.height) / frame.width;
  let [width, height] = [right - left, bottom - top];
  if (handle === "n" || handle === "s") width = height * k;
  else if (handle === "e" || handle === "w") height = width / k;
  else if (width / k > height) height = width / k;
  else width = height * k;
  // Point fixe : le coin opposé, ou le milieu du bord opposé.
  const fixX = handle.includes("w") ? 1 : handle.includes("e") ? 0 : 0.5;
  const fixY = handle.includes("n") ? 1 : handle.includes("s") ? 0 : 0.5;
  const anchorX = fixX === 1 ? c.x + c.width : fixX === 0 ? c.x : c.x + c.width / 2;
  const anchorY = fixY === 1 ? c.y + c.height : fixY === 0 ? c.y : c.y + c.height / 2;
  const roomX =
    fixX === 1 ? anchorX : fixX === 0 ? 1 - anchorX : 2 * Math.min(anchorX, 1 - anchorX);
  const roomY =
    fixY === 1 ? anchorY : fixY === 0 ? 1 - anchorY : 2 * Math.min(anchorY, 1 - anchorY);
  const fits = Math.min(1, roomX / width, roomY / height);
  width *= fits;
  height *= fits;
  return { x: anchorX - fixX * width, y: anchorY - fixY * height, width, height };
}

/** Plus grand cadre de cette proportion, au même centre que l'ancien. */
export function shaped(c: CropRect, ratio: number, frame: PixelSize): CropRect {
  const k = (ratio * frame.height) / frame.width;
  const area = c.width * c.height;
  let width = Math.sqrt(area * k);
  let height = width / k;
  const fits = Math.min(1, 1 / width, 1 / height);
  // Des pixels entiers : un carré l'est exactement.
  const wide = Math.max(1, Math.round(width * fits * frame.width));
  width = Math.min(1, wide / frame.width);
  height = Math.min(1, Math.max(1, Math.round(wide / ratio)) / frame.height);
  const x = clamp(c.x + c.width / 2 - width / 2, 0, 1 - width);
  const y = clamp(c.y + c.height / 2 - height / 2, 0, 1 - height);
  return { x, y, width, height };
}
