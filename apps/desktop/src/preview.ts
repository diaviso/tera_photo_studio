/** Aperçus : demandes au cœur, pixels lus dans la mémoire partagée (ADR-01). */

import type {
  PixelSize,
  PreviewFailed,
  PreviewReady,
  PreviewRequest,
  Viewport,
} from "@teraphoto/contracts";
import { call, connect } from "./api.ts";
import { value } from "./store.ts";

/** Une version de la photo à montrer. */
export interface Shot {
  /** Change de version sans changer de clé : l'ancienne image reste en attendant la nouvelle. */
  key: string;
  version: string;
  size: PixelSize;
  label: string;
  ask: Pick<
    PreviewRequest,
    "artifactId" | "revisionId" | "draft" | "uncropped" | "untouched" | "proof" | "mark"
  >;
}

export interface Picture {
  area: Viewport;
  canvas: OffscreenCanvas;
  /** Un pixel sur quelques-uns, tel quel : de quoi compter les tons. */
  sample: Uint8ClampedArray;
  /** Version montrée, et sa taille entière. */
  version: string;
  size: PixelSize;
}

type Answer = { ready: PreviewReady } | { failed: true } | { dropped: true };

/** Numéro de la demande, écrit par l'application juste avant les pixels. */
const HEADER = 64;
let memory: ArrayBuffer | null = null;
let last = 0;
const waiting = new Map<number, { pane: number; end: (answer: Answer) => void }>();
/** `false` si la mémoire partagée n'a pas pu être ouverte. */
export const connected = value<boolean | null>(null);

interface SharedBufferEvent extends Event {
  getBuffer(): ArrayBuffer;
}

export async function openMemory(): Promise<void> {
  const page = (window as unknown as { chrome?: { webview?: EventTarget } }).chrome?.webview;
  page?.addEventListener("sharedbufferreceived", (event) => {
    memory = (event as SharedBufferEvent).getBuffer();
    connected.set(true);
  });
  const done = await connect().catch(() => false);
  if (!done || !page) connected.set(false);
}

export function previewReady(ready: PreviewReady): void {
  // Copie immédiate : l'emplacement resservira.
  waiting.get(ready.generation)?.end({ ready });
  waiting.delete(ready.generation);
}

export function previewFailed(failed: PreviewFailed): void {
  waiting.get(failed.generation)?.end({ failed: true });
  waiting.delete(failed.generation);
}

function read(ready: PreviewReady, area: Viewport, shot: Shot): Picture | null {
  const { width, height } = ready.size;
  const start = ready.bufferOffset;
  if (!memory || start < HEADER || start + width * height * 4 > memory.byteLength) return null;
  const number = new Int32Array(memory, start - HEADER, 1);
  const intact = () => number[0] === ready.generation;
  if (!intact()) return null;
  const pixels = new Uint8ClampedArray(new Uint8ClampedArray(memory, start, width * height * 4));
  // Un autre aperçu a pu commencer à écrire pendant la copie.
  if (!intact()) return null;
  const canvas = new OffscreenCanvas(width, height);
  canvas.getContext("2d")?.putImageData(new ImageData(pixels, width, height), 0, 0);
  const sample = thinned(pixels, width, height);
  return { area, canvas, sample, version: shot.version, size: shot.size };
}

/** Des pixels exacts, régulièrement espacés : une moyenne cacherait les extrêmes. */
function thinned(pixels: Uint8ClampedArray, width: number, height: number): Uint8ClampedArray {
  const step = Math.max(1, Math.ceil(Math.max(width, height) / 480));
  const from = new Uint32Array(pixels.buffer, pixels.byteOffset, width * height);
  const across = Math.ceil(width / step);
  const out = new Uint32Array(across * Math.ceil(height / step));
  for (let y = 0, at = 0; y < height; y += step)
    for (let x = 0; x < width; x += step, at++) out[at] = from[y * width + x] ?? 0;
  return new Uint8ClampedArray(out.buffer);
}

/** Le cœur ne répond pas à une demande dépassée dans le même volet : on l'oublie ici aussi. */
function supersede(pane: number): void {
  for (const [generation, w] of waiting) {
    if (w.pane !== pane) continue;
    waiting.delete(generation);
    w.end({ dropped: true });
  }
}

/** Image demandée ; `null` si le cœur ne peut pas la montrer, `dropped` si une autre l'a remplacée. */
export async function request(
  assetId: string,
  shot: Shot,
  viewport: Viewport,
  pane: number,
): Promise<Picture | "dropped" | null> {
  for (let attempt = 0; attempt < 3; attempt++) {
    last += 1;
    const generation = last;
    supersede(pane);
    const answer = new Promise<Answer>((end) => {
      waiting.set(generation, { pane, end });
    });
    try {
      await call("preview.request", {
        ...shot.ask,
        assetId,
        viewport,
        pane,
        generation,
      });
    } catch {
      waiting.delete(generation);
      return null;
    }
    const got = await answer;
    if ("dropped" in got) return "dropped";
    if ("failed" in got) return null;
    const picture = read(got.ready, viewport, shot);
    if (picture) return picture;
  }
  return null;
}
