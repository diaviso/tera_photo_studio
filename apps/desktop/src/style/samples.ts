/** Chaque style montré sur la vraie photo, calculé par le même moteur que l'aperçu. */

import type { Adjustments, PixelSize, PresetItem } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { type Picture, request } from "../preview.ts";

const EDGE = 208;
/** Volet à part : ces images ne remplacent jamais celles de la visionneuse. */
const PANE = 40;
/** Le temps que la main s'arrête. */
const CALM = 350;

export type Samples = ReadonlyMap<string, Picture | null>;

function within({ width, height }: PixelSize): PixelSize {
  const scale = Math.min(1, EDGE / Math.max(width, height));
  const side = (n: number) => Math.max(1, Math.round(n * scale));
  return { width: side(width), height: side(height) };
}

/** `null` pour un style : il n'a pas pu être calculé. Absent : il arrive. */
export function useSamples(
  assetId: string | null,
  base: Adjustments | null,
  items: PresetItem[] | null,
): Samples {
  const [samples, setSamples] = useState<Samples>(new Map());
  const wanted = items?.map(({ preset }) => `${preset.id}/${preset.version}`).join();
  const key = assetId && base && wanted ? `${assetId} ${JSON.stringify(base)} ${wanted}` : null;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` décrit toute la demande.
  useEffect(() => {
    if (!key || !assetId || !base || !items) return;
    let live = true;
    const draw = async () => {
      for (const { preset } of items) {
        const got = await call("preset.apply", {
          assetId,
          adjustments: base,
          presetId: preset.id,
          intensity: 1,
        }).catch(() => null);
        if (!live) return;
        let picture: Picture | "dropped" | null = null;
        if (got) {
          const { size, adjustments } = got.check;
          const version = `${preset.id} ${key}`;
          const ask = { draft: adjustments, uncropped: false, untouched: false };
          const shot = { key: preset.id, version, size, label: preset.name, ask };
          picture = await request(assetId, shot, { x: 0, y: 0, size, output: within(size) }, PANE);
        }
        if (!live || picture === "dropped") return;
        const made = picture;
        setSamples((all) => new Map(all).set(preset.id, made));
      }
    };
    const timer = setTimeout(() => void draw(), CALM);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [key]);
  return samples;
}
