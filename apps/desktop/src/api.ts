/** Dialogue avec le cœur : une commande du contrat, une réponse ou une erreur. */

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Commands, EventMessage } from "@teraphoto/contracts";

export class CoreError extends Error {
  readonly key: string;
  constructor(key: string) {
    super(key);
    this.key = key;
  }
}

/** Nom de la fonction de la fenêtre : `recipe.pickWhite` se demande par `recipe_pick_white`. */
export function spoken(name: string): string {
  return name.replace(".", "_").replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
}

export async function call<N extends keyof Commands>(
  name: N,
  request: Commands[N]["request"],
): Promise<Commands[N]["response"]> {
  let reply: { ok: boolean; data?: unknown; error?: { messageKey: string } };
  try {
    reply = await invoke(spoken(name), { request: JSON.stringify(request) });
  } catch {
    throw new CoreError("errors.unknown");
  }
  if (!reply.ok) throw new CoreError(reply.error?.messageKey ?? "errors.unknown");
  return reply.data as Commands[N]["response"];
}

export function errorKey(error: unknown): string {
  return error instanceof CoreError ? error.key : "errors.unknown";
}

export function onEvent(handler: (event: EventMessage) => void): void {
  void listen<EventMessage>("tp:event", (e) => handler(e.payload));
}

export function onDrag(handler: (over: boolean) => void): void {
  void listen<boolean>("tp:drop", (e) => handler(e.payload));
}

export function connect(): Promise<boolean> {
  return invoke<boolean>("connect");
}

/** Barre de titre assortie ; `null` suit le thème de Windows. `zoom` agrandit toute la page. */
export function appearance(dark: boolean | null, zoom: number): Promise<void> {
  return invoke("appearance", { dark, zoom });
}

/** Rouvre le cœur après un changement du dossier de travail, puis relit tout. */
export async function reopen(): Promise<void> {
  await invoke("reopen");
  location.reload();
}

/** Version de chaque vignette : une photo retouchée change d'adresse, donc d'image. */
const drawn = new Map<string, number>();

export function noteThumbnails(photos: Iterable<{ assetId: string; thumbVersion: number }>): void {
  for (const p of photos) drawn.set(p.assetId, p.thumbVersion);
}

export function thumbnailUrl(assetId: string): string {
  return `${convertFileSrc(assetId, "tpthumb")}?v=${drawn.get(assetId) ?? 0}`;
}
