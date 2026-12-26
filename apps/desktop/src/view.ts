/** Géométrie de la visionneuse : purs calculs, sans écran. */

import type { PixelSize, Viewport } from "@teraphoto/contracts";

/** Position dans l'image de référence, en pixels de cette image. */
export interface View {
  /** Pixels d'écran par pixel d'image. */
  scale: number;
  centerX: number;
  centerY: number;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export const MAX_SCALE = 16;
/** Plus grand aperçu accepté par le cœur. */
const MAX_PIXELS = 3840 * 2400;

const clamp = (v: number, low: number, high: number) => Math.min(Math.max(v, low), high);

/** `margin` : bord laissé libre autour de l'image, pour attraper les poignées d'un cadre. */
export function fitScale(image: PixelSize, screen: PixelSize, margin = 0): number {
  const room = (side: number) => Math.max(side - 2 * margin, 1);
  const scale = Math.min(room(screen.width) / image.width, room(screen.height) / image.height);
  // Une petite photo n'est pas gonflée : elle s'affiche à sa taille réelle.
  return Math.min(scale, 1);
}

/** Montre de près cet endroit, donné en parts de l'image, avec ce qui l'entoure. */
export function closeUp(area: Rect, image: PixelSize, screen: PixelSize): View {
  const wide = Math.max(area.width * image.width, area.height * image.height, 1);
  const close = Math.min(screen.width, screen.height) / (wide * 24);
  const least = fitScale(image, screen);
  return settle(
    {
      scale: clamp(close, least, Math.max(least, 2)),
      centerX: (area.x + area.width / 2) * image.width,
      centerY: (area.y + area.height / 2) * image.height,
    },
    image,
    screen,
  );
}

export function fit(image: PixelSize, screen: PixelSize, margin = 0): View {
  return {
    scale: fitScale(image, screen, margin),
    centerX: image.width / 2,
    centerY: image.height / 2,
  };
}

/** Garde l'image à l'écran et le zoom dans ses bornes. */
export function settle(view: View, image: PixelSize, screen: PixelSize, margin = 0): View {
  const scale = clamp(view.scale, fitScale(image, screen, margin), MAX_SCALE);
  const half = (side: number, length: number) => Math.min(side / 2 / scale, length / 2);
  const w = half(screen.width, image.width);
  const h = half(screen.height, image.height);
  return {
    scale,
    centerX: clamp(view.centerX, w, image.width - w),
    centerY: clamp(view.centerY, h, image.height - h),
  };
}

/** Zoome en laissant fixe le point de l'écran (x, y). */
export function zoomAt(
  view: View,
  factor: number,
  x: number,
  y: number,
  image: PixelSize,
  screen: PixelSize,
  margin = 0,
): View {
  const scale = clamp(view.scale * factor, fitScale(image, screen, margin), MAX_SCALE);
  const shift = 1 / view.scale - 1 / scale;
  const next = {
    scale,
    centerX: view.centerX + (x - screen.width / 2) * shift,
    centerY: view.centerY + (y - screen.height / 2) * shift,
  };
  return settle(next, image, screen, margin);
}

/** Où tombe à l'écran une zone d'une version de l'image, de taille `layer`. */
export function place(
  area: Rect,
  layer: PixelSize,
  view: View,
  image: PixelSize,
  screen: PixelSize,
) {
  const kx = (image.width / layer.width) * view.scale;
  const ky = (image.height / layer.height) * view.scale;
  return {
    x: screen.width / 2 - view.centerX * view.scale + area.x * kx,
    y: screen.height / 2 - view.centerY * view.scale + area.y * ky,
    width: area.width * kx,
    height: area.height * ky,
  };
}

/** Zone visible d'une version, à demander au cœur. Jamais agrandie : l'écran s'en charge. */
export function visible(
  layer: PixelSize,
  view: View,
  image: PixelSize,
  screen: PixelSize,
): Viewport {
  const kx = image.width / layer.width;
  const ky = image.height / layer.height;
  const left = (view.centerX - screen.width / 2 / view.scale) / kx;
  const top = (view.centerY - screen.height / 2 / view.scale) / ky;
  const right = (view.centerX + screen.width / 2 / view.scale) / kx;
  const bottom = (view.centerY + screen.height / 2 / view.scale) / ky;
  const x = clamp(Math.floor(left), 0, layer.width - 1);
  const y = clamp(Math.floor(top), 0, layer.height - 1);
  const width = clamp(Math.ceil(right), x + 1, layer.width) - x;
  const height = clamp(Math.ceil(bottom), y + 1, layer.height) - y;
  const shrink = Math.min(1, view.scale * kx, view.scale * ky);
  const room = Math.sqrt(MAX_PIXELS / (width * height));
  const k = Math.min(shrink, room);
  const side = (n: number) => clamp(Math.floor(n * k), 1, n);
  return {
    x,
    y,
    size: { width, height },
    output: { width: side(width), height: side(height) },
  };
}

/** Pixels d'une image allégée, au plus. */
const LIGHT = 800_000;

/** La même zone avec moins de pixels : au plus un par pixel de page. */
export function lighter(area: Viewport, density: number): Viewport {
  const { width, height } = area.output;
  const k = Math.min(1, 1 / density, Math.sqrt(LIGHT / (width * height)));
  const side = (n: number) => clamp(Math.round(n * k), 1, n);
  return { ...area, output: { width: side(width), height: side(height) } };
}

export function overview(layer: PixelSize): Viewport {
  const k = Math.min(1, 1280 / Math.max(layer.width, layer.height));
  const side = (n: number) => clamp(Math.round(n * k), 1, n);
  return {
    x: 0,
    y: 0,
    size: layer,
    output: { width: side(layer.width), height: side(layer.height) },
  };
}

export function sameViewport(a: Viewport, b: Viewport): boolean {
  return (
    a.x === b.x &&
    a.y === b.y &&
    a.size.width === b.size.width &&
    a.size.height === b.size.height &&
    a.output.width === b.output.width &&
    a.output.height === b.output.height
  );
}
