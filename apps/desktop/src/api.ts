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

export async function call<N extends keyof Commands>(
  name: N,
  request: Commands[N]["request"],
): Promise<Commands[N]["response"]> {
  let reply: { ok: boolean; data?: unknown; error?: { messageKey: string } };
  try {
    reply = await invoke(name.replace(".", "_"), { request: JSON.stringify(request) });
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

/** Barre de titre assortie ; `null` suit le thème de Windows. */
export function appearance(dark: boolean | null): Promise<void> {
  return invoke("appearance", { dark });
}

/** Rouvre le cœur après un changement du dossier de travail, puis relit tout. */
export async function reopen(): Promise<void> {
  await invoke("reopen");
  location.reload();
}

export function thumbnailUrl(assetId: string): string {
  return convertFileSrc(assetId, "tpthumb");
}
