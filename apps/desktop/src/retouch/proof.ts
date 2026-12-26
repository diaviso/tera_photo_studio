/** Épreuve à l'écran : la photo montrée avec les couleurs qui resteront dans le fichier. */

import type { IccProfile, Proof, ProofIntent } from "@teraphoto/contracts";
import { useMemo } from "react";
import type { Shot } from "../preview.ts";
import { useSettings } from "../settings.ts";
import { useStore, value } from "../store.ts";

export interface Proofing {
  /** Profil importé, ou `null` : les couleurs choisies pour l'export. */
  profile: IccProfile | null;
  intent: ProofIntent;
  /** Peint en magenta ce qui sera perdu. */
  alert: boolean;
}

/** Épreuve en cours, tant que la fenêtre reste ouverte. `null` : la photo telle quelle. */
export const proofing = value<Proofing | null>(null);

/** Ce que l'on demande au cœur. Le même calcul que celui du fichier exporté. */
export function useProof(): Proof | null {
  const now = useStore(proofing);
  const { color } = useSettings().export;
  return useMemo(() => {
    if (!now) return null;
    const { profile, intent, alert } = now;
    if (profile) return { color: { kind: "custom", profileId: profile.profileId }, intent, alert };
    return { color: color.kind === "custom" ? { kind: "srgb" } : color, intent, alert };
  }, [now, color]);
}

type Shots = { before: Shot | null; after: Shot };

/** Seule la photo telle qu'elle est maintenant passe à l'épreuve, jamais l'original. */
export function useProofed(shots: Shots | null, off: boolean): Shots | null {
  const proof = useProof();
  return useMemo(() => {
    if (!shots || !proof || off) return shots;
    const { after } = shots;
    const version = `${JSON.stringify(proof)} ${after.version}`;
    return { ...shots, after: { ...after, version, ask: { ...after.ask, proof } } };
  }, [shots, proof, off]);
}
