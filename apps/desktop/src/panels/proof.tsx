/** Épreuve à l'écran : réglages, et profils d'écran ou d'imprimante importés. */

import type { IccProfile } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { useText } from "../i18n.ts";
import { fail, toast } from "../notices.ts";
import { clipping } from "../retouch/histogram.tsx";
import { type Proofing, proofing } from "../retouch/proof.ts";
import { useStore, value } from "../store.ts";
import { Button, Panel, Segments, Select, Toggle } from "../ui.tsx";

const profiles = value<IccProfile[] | null>(null);
const START: Proofing = { profile: null, intent: "relative", alert: false };

export function ProofPanel() {
  const t = useText();
  const now = useStore(proofing);
  const all = useStore(profiles) ?? [];
  const [busy, setBusy] = useState(false);
  const on = now !== null;
  const read = async () => profiles.set((await call("icc.list", {})).items);
  // biome-ignore lint/correctness/useExhaustiveDependencies: relus à l'ouverture de l'épreuve.
  useEffect(() => {
    if (on && !profiles.get()) read().catch(fail);
  }, [on]);
  const set = (part: Partial<Proofing>) => {
    // Une seule couleur d'alerte à la fois sur la photo.
    if (part.alert) clipping.set(false);
    proofing.set({ ...(now ?? START), ...part });
  };
  const add = async () => {
    setBusy(true);
    try {
      const { grants } = await call("picker.open", { purpose: "colour_profiles", multiple: true });
      if (grants.length === 0) return;
      const got = await call("icc.import", { grantIds: grants.map((g) => g.grantId) });
      for (const r of got.refused) toast(`${r.name} : ${t.message(r.reasonKey)}`, "bad");
      await read();
      if (got.items[0]) set({ profile: got.items[0] });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const remove = async (profile: IccProfile) => {
    try {
      // L'aperçu d'abord : il ne doit plus rien demander à ce profil.
      set({ profile: null });
      profiles.set((await call("icc.remove", { profileId: profile.profileId })).items);
      toast(t("icc.removed", { name: profile.name }));
    } catch (e) {
      fail(e);
    }
  };
  const named = (p: IccProfile) =>
    t(p.device === "screen" ? "icc.screen" : p.inks === "cmyk" ? "icc.cmyk" : "icc.printer", {
      name: p.name,
    });
  const chosen = now?.profile ?? null;
  return (
    <Panel title={t("proof.title")} id="proof" icon="seen" hue="export">
      <Toggle
        id="proof-on"
        label={t("proof.on")}
        note={t("proof.on_text")}
        checked={on}
        onChange={(yes) => (yes ? set({}) : proofing.set(null))}
      />
      {now && (
        <>
          <Select<string>
            label={t("proof.target")}
            id="proof-target"
            value={chosen?.profileId ?? ""}
            onChange={(id) => set({ profile: all.find((p) => p.profileId === id) ?? null })}
            options={[
              ["", t("proof.as_export")],
              ...all.map((p): [string, string] => [p.profileId, named(p)]),
            ]}
          />
          {chosen && (
            <Segments
              label={t("proof.intent")}
              id="proof-intent"
              value={now.intent}
              onChange={(intent) => set({ intent })}
              options={[
                { value: "relative", label: t("proof.relative") },
                { value: "perceptual", label: t("proof.perceptual") },
              ]}
            />
          )}
          <Toggle
            id="proof-alert"
            label={t("proof.alert")}
            note={t("proof.alert_text")}
            checked={now.alert}
            onChange={(alert) => set({ alert })}
          />
          <p className="note">{t(chosen ? "proof.limits_device" : "proof.limits")}</p>
          <div className="row pack">
            <Button icon="plus" id="icc-add" busy={busy} onClick={() => void add()}>
              {t("icc.add")}
            </Button>
            {chosen && (
              <Button kind="quiet" icon="trash" id="icc-remove" onClick={() => void remove(chosen)}>
                {t("icc.remove")}
              </Button>
            )}
          </div>
        </>
      )}
    </Panel>
  );
}
