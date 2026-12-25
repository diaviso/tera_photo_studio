/** Services externes, vus de l'écran. Le cœur décide ; ceci ne fait que redire son état. */

import type { ProviderChange, ProviderListResponse } from "@teraphoto/contracts";
import { call } from "./api.ts";
import type { Language } from "./i18n.ts";
import { fail } from "./notices.ts";
import { value } from "./store.ts";

/** `null` tant que le cœur n'a pas répondu. */
export const services = value<ProviderListResponse | null>(null);
/** Change quand la liste des envois est à relire. */
export const sentAt = value(0);

export async function reloadServices(): Promise<void> {
  services.set(await call("provider.list", {}));
}

/** Change un réglage. Ce qui ouvre ou dépense davantage est redemandé par Windows. */
export async function configure(change: ProviderChange): Promise<boolean> {
  try {
    const { applied, services: now } = await call("provider.configure", { change });
    services.set(now);
    return applied;
  } catch (e) {
    fail(e);
    return false;
  }
}

/** Millionièmes de dollar, en dollars ; les petites sommes gardent leurs décimales. */
export function dollars(language: Language, micros: number): string {
  return (micros / 1e6).toLocaleString(language, {
    style: "currency",
    currency: "USD",
    maximumFractionDigits: micros > 0 && micros < 100_000 ? 4 : 2,
  });
}
