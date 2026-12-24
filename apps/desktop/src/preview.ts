/** Aperçus : demandes au cœur, pixels lus dans la mémoire partagée (ADR-01). */

import type { PreviewFailed, PreviewReady, Viewport } from "@teraphoto/contracts";
import { call, connect } from "./api.ts";
import { value } from "./store.ts";

export interface Picture {
  area: Viewport;
  canvas: OffscreenCanvas;
}

type Answer = { ready: PreviewReady } | { failed: true };

/** Numéro de la demande, écrit par l'application juste avant les pixels. */
const HEADER = 64;
let memory: ArrayBuffer | null = null;
let last = 0;
const waiting = new Map<number, (answer: Answer) => void>();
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
  waiting.get(ready.generation)?.({ ready });
  waiting.delete(ready.generation);
}

export function previewFailed(failed: PreviewFailed): void {
  waiting.get(failed.generation)?.({ failed: true });
  waiting.delete(failed.generation);
}

function read(ready: PreviewReady, area: Viewport): Picture | null {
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
  return { area, canvas };
}

export async function request(
  assetId: string,
  artifactId: string | null,
  viewport: Viewport,
): Promise<Picture | null> {
  for (let attempt = 0; attempt < 3; attempt++) {
    last += 1;
    const generation = last;
    const answer = new Promise<Answer>((resolve) => {
      waiting.set(generation, resolve);
    });
    try {
      await call("preview.request", {
        assetId,
        artifactId,
        revisionId: null,
        draft: null,
        viewport,
        generation,
      });
    } catch {
      waiting.delete(generation);
      return null;
    }
    const got = await answer;
    if ("failed" in got) return null;
    const picture = read(got.ready, viewport);
    if (picture) return picture;
  }
  return null;
}
