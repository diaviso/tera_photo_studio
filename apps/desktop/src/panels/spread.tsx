/** Donner un style, ou la retouche d'une photo, à toute la sélection. */

import type { RecipePart, SpreadSource } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { spread } from "../library.ts";
import { useStore, value } from "../store.ts";
import { useSamples } from "../style/samples.ts";
import { readStyles, styles } from "../style/session.ts";
import { Button, Panel, PhotoName, Segments, Thumb, Toggle, useReply } from "../ui.tsx";
import { Dose, StyleGrid } from "./styles.tsx";

type From = "assistant" | "style" | "photo";
const NAMED: [RecipePart, Key][] = [
  ["light", "retouch.light"],
  ["color", "retouch.colour"],
  ["detail", "retouch.detail"],
  ["effects", "retouch.effects"],
  ["frame", "crop.tab"],
  ["masks", "zones.tab"],
];
const PARTS = NAMED.map(([part]) => part);
/** Photos proposées comme modèle. */
const OFFERED = 24;

const from = value<From>("style");
const picked = value<string | null>(null);
const dose = value(1);
/** Le cadre et les zones sont propres à une photo : ils ne suivent que sur demande. */
const parts = value<ReadonlySet<RecipePart>>(new Set(["light", "color", "detail", "effects"]));

function FromStyle({ assetId }: { assetId: string }) {
  const all = useStore(styles);
  const chosen = useStore(picked);
  const intensity = useStore(dose);
  useEffect(readStyles, []);
  const { data } = useReply(assetId, () => call("recipe.get", { assetId }));
  const samples = useSamples(assetId, data?.snapshot.adjustments ?? null, all);
  if (!all) return null;
  return (
    <>
      <StyleGrid
        items={all}
        samples={samples}
        chosen={chosen}
        onChoose={({ preset }) => picked.set(preset.id)}
      />
      {chosen && <Dose value={intensity} onChange={dose.set} />}
    </>
  );
}

function FromPhoto(props: { ids: string[]; model: string; onModel: (id: string) => void }) {
  const t = useText();
  const some = useStore(parts);
  const flip = (part: RecipePart) =>
    parts.update((now) => new Set(PARTS.filter((p) => now.has(p) !== (p === part))));
  return (
    <>
      <div className="models" role="radiogroup" aria-label={t("spread.model")}>
        {props.ids.slice(0, OFFERED).map((id) => (
          <label key={id}>
            <input
              type="radio"
              name="model"
              checked={id === props.model}
              onChange={() => props.onModel(id)}
            />
            <Thumb assetId={id} />
          </label>
        ))}
      </div>
      <p className="note ellipsis">
        <PhotoName assetId={props.model} />
      </p>
      {NAMED.map(([p, name]) => (
        <Toggle
          key={p}
          id={`part-${p}`}
          label={t(name)}
          checked={some.has(p)}
          onChange={() => flip(p)}
        />
      ))}
    </>
  );
}

export function SpreadPanel({ ids }: { ids: string[] }) {
  const t = useText();
  const source = useStore(from);
  const all = useStore(styles);
  const chosen = useStore(picked);
  const intensity = useStore(dose);
  const some = useStore(parts);
  const [asked, setAsked] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [first = ""] = ids;
  const model = asked && ids.includes(asked) ? asked : first;
  const style = all?.find((i) => i.preset.id === chosen);
  const chooseFrom = (): SpreadSource | null => {
    if (source === "assistant") return { kind: "suggestions" };
    if (source === "photo")
      return some.size > 0
        ? { kind: "photo", assetId: model, parts: PARTS.filter((p) => some.has(p)) }
        : null;
    return style && intensity > 0 ? { kind: "preset", presetId: style.preset.id, intensity } : null;
  };
  const wanted = chooseFrom();
  const targets = source === "photo" ? ids.filter((id) => id !== model) : ids;
  const run = async () => {
    if (!wanted) return;
    setBusy(true);
    await spread(targets, wanted);
    setBusy(false);
  };
  return (
    <Panel title={t("spread.title")} id="spread" icon="develop" hue="sort">
      <Segments<From>
        label={t("spread.from")}
        id="spread-from"
        value={source}
        onChange={from.set}
        options={[
          { value: "assistant", label: t("assistant.title") },
          { value: "style", label: t("spread.from_style") },
          { value: "photo", label: t("spread.from_photo") },
        ]}
      />
      {source === "assistant" && <p>{t("assistant.series")}</p>}
      {source === "photo" && <FromPhoto ids={ids} model={model} onModel={setAsked} />}
      {source === "style" && <FromStyle assetId={first} />}
      <Button
        kind="primary"
        hue="sort"
        icon="check"
        id="spread-run"
        busy={busy}
        disabled={!wanted}
        onClick={() => void run()}
      >
        {t.count("spread.run", targets.length)}
      </Button>
      <p className="note">{t("spread.note")}</p>
    </Panel>
  );
}
