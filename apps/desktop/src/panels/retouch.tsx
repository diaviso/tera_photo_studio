/** Retouche : lumière, couleur, courbes, détails. Le cœur garde tout, l'original ne change pas. */

import type { Adjustments, Profile } from "@teraphoto/contracts";
import { type ReactNode, useEffect, useState } from "react";
import { call } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { kept, tab } from "../nav.ts";
import { fail, toast } from "../notices.ts";
import { answer, answering } from "../people/session.ts";
import { Dial, Group } from "../retouch/dial.tsx";
import { Histogram } from "../retouch/histogram.tsx";
import { limitOf, type Range, read, softOf, touched, without, write } from "../retouch/recipe.ts";
import {
  adjust,
  copied,
  copyHere,
  pasting,
  type Session,
  saving,
  turn,
  useSession,
} from "../retouch/session.ts";
import { PickWhite } from "../retouch/white.tsx";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Panel, Toggle } from "../ui.tsx";
import { Assistant } from "./assistant.tsx";
import { CURVES, Curves } from "./curve.tsx";
import { History } from "./history.tsx";
import { PastePanel } from "./paste.tsx";
import { Styles } from "./styles.tsx";
import { Variants } from "./variants.tsx";

const HUNDRED: Range = { min: -100, max: 100 };
const PART: Range = { min: 0, max: 100 };

/** Un réglage de la recette, relié à son curseur. */
export function Setting(props: {
  path: string;
  range?: Range;
  neutral?: number;
  step?: number;
  /** Le contrat compte de 0 à 1, l'écran de 0 à 100. */
  part?: boolean;
  track?: string;
  label?: string;
  format?: (n: number) => string;
}) {
  const s = useSession();
  const { setting: name } = useText();
  if (!s) return null;
  const { path, part = false, neutral = 0 } = props;
  const k = part ? 100 : 1;
  const scaled = (r: Range | null) => r && { min: r.min * k, max: r.max * k };
  const { limits } = s.saved;
  const [step, track, format] = [props.step, props.track, props.format];
  return (
    <Dial
      id={`dial-${path}`}
      label={props.label ?? name(`recipe.${path}`)}
      value={(read(s.draft, path) ?? neutral) * k}
      neutral={neutral * k}
      range={props.range ?? (part ? PART : HUNDRED)}
      limit={scaled(limitOf(limits, path))}
      soft={scaled(softOf(limits, path))}
      {...(step && { step })}
      {...(track && { track })}
      {...(format && { format })}
      onChange={(v) =>
        adjust((a) =>
          v === neutral * k && !path.includes(".") ? without(a, [path]) : write(a, path, v / k),
        )
      }
    />
  );
}

const HUES = [
  ["red", "#e5484d"],
  ["orange", "#f0883e"],
  ["yellow", "#e2c541"],
  ["green", "#46a758"],
  ["aqua", "#2fb5b5"],
  ["blue", "#3b82f6"],
  ["purple", "#8e5cf0"],
  ["magenta", "#d6409f"],
] as const;
type Hue = (typeof HUES)[number][0];
const mixed = value<Hue>("red");

function Mixer() {
  const t = useText();
  const s = useSession();
  const chosen = useStore(mixed);
  const at = HUES.findIndex(([h]) => h === chosen);
  const [, ink = ""] = HUES[at] ?? [];
  const side = (by: number) => HUES[(at + by + HUES.length) % HUES.length]?.[1] ?? ink;
  return (
    <>
      <fieldset className="hues" aria-label={t("recipe.hsl")}>
        {HUES.map(([h, colour]) => (
          <button
            type="button"
            key={h}
            style={{ background: colour }}
            aria-pressed={h === chosen}
            aria-label={t(`hue.${h}`)}
            title={t(`hue.${h}`)}
            data-changed={["hue", "saturation", "luminance"].some((c) =>
              read(s?.draft ?? {}, `hsl.${h}.${c}`),
            )}
            data-id={`hue-${h}`}
            onClick={() => mixed.set(h)}
          />
        ))}
      </fieldset>
      <Setting
        path={`hsl.${chosen}.hue`}
        range={{ min: -180, max: 180 }}
        label={t("recipe.hsl.hue")}
        track={`linear-gradient(90deg, ${side(-1)}, ${ink}, ${side(1)})`}
      />
      <Setting
        path={`hsl.${chosen}.saturation`}
        label={t("recipe.hsl.saturation")}
        track={`linear-gradient(90deg, #8b8b8b, ${ink})`}
      />
      <Setting
        path={`hsl.${chosen}.luminance`}
        label={t("recipe.hsl.luminance")}
        track={`linear-gradient(90deg, #1c1c1c, ${ink}, #f4f4f4)`}
      />
    </>
  );
}

const WHEEL =
  "linear-gradient(90deg, #e5484d, #e2c541, #46a758, #2fb5b5, #3b82f6, #d6409f, #e5484d)";

function Toning() {
  const t = useText();
  return (
    <>
      {(["shadows", "highlights"] as const).map((zone) => (
        <div className="stack" key={zone}>
          <h4>{t(`recipe.${zone}`)}</h4>
          <Setting
            path={`split_tone.${zone}.hue`}
            range={{ min: 0, max: 360 }}
            neutral={zone === "shadows" ? 220 : 45}
            label={t("recipe.hsl.hue")}
            track={WHEEL}
            format={(n) => `${Math.round(n)}°`}
          />
          <Setting
            path={`split_tone.${zone}.saturation`}
            range={PART}
            label={t("recipe.hsl.saturation")}
          />
        </div>
      ))}
      <Setting path="split_tone.balance" label={t("recipe.balance")} />
    </>
  );
}

const GREY = { red: 0.3, green: 0.59, blue: 0.11 };

function BlackAndWhite({ s }: { s: Session }) {
  const t = useText();
  const on = s.draft.monochrome != null;
  return (
    <>
      <Toggle
        label={t("recipe.monochrome_on")}
        checked={on}
        id="monochrome"
        onChange={(yes) =>
          adjust((a) => (yes ? { ...a, monochrome: GREY } : without(a, ["monochrome"])))
        }
      />
      {on &&
        (["red", "green", "blue"] as const).map((c) => (
          <Setting
            key={c}
            path={`monochrome.${c}`}
            range={{ min: -100, max: 200 }}
            part
            neutral={GREY[c]}
            label={t(`recipe.weight_${c}`)}
          />
        ))}
    </>
  );
}

/** Tables de couleurs importées. Relues à l'ouverture du groupe. */
const tables = value<Profile[] | null>(null);

function Tables({ s }: { s: Session }) {
  const t = useText();
  const all = useStore(tables);
  const [busy, setBusy] = useState(false);
  const used = s.draft.lut ?? null;
  useEffect(() => {
    if (tables.get()) return;
    call("profile.list", {})
      .then(({ items }) => tables.set(items))
      .catch(fail);
  }, []);
  const add = async () => {
    setBusy(true);
    try {
      const { grants } = await call("picker.open", { purpose: "colour_tables", multiple: true });
      if (grants.length === 0) return;
      const got = await call("profile.import", { grantIds: grants.map((g) => g.grantId) });
      const known = new Set(all?.map((p) => p.profileId));
      const fresh = got.items.find((p) => !known.has(p.profileId));
      tables.set((await call("profile.list", {})).items);
      for (const r of got.refused) toast(`${r.name} : ${t.message(r.reasonKey)}`, "bad");
      if (fresh) use(fresh.profileId);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const use = (profile_id: string | null) =>
    adjust((a) =>
      profile_id ? { ...a, lut: { profile_id, amount: a.lut?.amount ?? 1 } } : without(a, ["lut"]),
    );
  const remove = async (profileId: string) => {
    try {
      tables.set((await call("profile.remove", { profileId })).items);
    } catch (e) {
      fail(e);
    }
  };
  return (
    <>
      {all?.length === 0 && <p className="note">{t("lut.none")}</p>}
      {!!all?.length && (
        <div className="choices" role="radiogroup" aria-label={t("recipe.lut")}>
          <label>
            <input type="radio" name="lut" checked={!used} onChange={() => use(null)} />
            <span>{t("lut.without")}</span>
          </label>
          {all.map((p) => (
            <div className="row pack" key={p.profileId}>
              <label className="spring">
                <input
                  type="radio"
                  name="lut"
                  checked={used?.profile_id === p.profileId}
                  onChange={() => use(p.profileId)}
                />
                <span className="ellipsis">{p.name}</span>
              </label>
              <IconButton
                label={t("lut.remove", { name: p.name })}
                icon="trash"
                onClick={() => void remove(p.profileId)}
              />
            </div>
          ))}
        </div>
      )}
      {used && <Setting path="lut.amount" part neutral={1} label={t("lut.amount")} />}
      {used && (all?.find((p) => p.profileId === used.profile_id)?.skinShift ?? 0) > 5 && (
        <p className="note warning">{t("lut.skin")}</p>
      )}
      <Button icon="plus" id="lut-add" onClick={add} busy={busy}>
        {t("lut.add")}
      </Button>
    </>
  );
}

const LIGHT = [
  "exposure_ev",
  "auto_exposure_max_ev",
  "contrast",
  "highlights",
  "shadows",
  "whites",
  "blacks",
];
const COLOUR = ["temperature_kelvin", "temperature_shift", "tint", "vibrance", "saturation"];
const DETAIL = [
  "sharpen_amount",
  "sharpen_radius_px",
  "sharpen_threshold",
  "denoise_luma",
  "denoise_chroma",
  "moire",
  "deblock",
  "deblur",
  "hot_pixels",
  "chromatic_aberration",
];
const EFFECTS = ["local_contrast", "dehaze", "vignette", "grain"];

const open = kept<Record<string, boolean>>("groups", { light: true, colour: true });

function Box(props: {
  id: string;
  title: Key;
  names: readonly string[];
  children: ReactNode;
  s: Session;
}) {
  const t = useText();
  const all = useStore(open);
  const { id, names } = props;
  return (
    <Group
      id={id}
      title={t(props.title)}
      open={!!all[id]}
      onToggle={() => open.update((o) => ({ ...o, [id]: !o[id] }))}
      changed={touched(props.s.draft, names)}
      onReset={() => adjust((a) => without(a, names))}
    >
      {props.children}
    </Group>
  );
}

/** Ce que la protection limite sur cette photo, et comment la lever quand elle est sans objet. */
export function Protection({ s }: { s: Session }) {
  const t = useText();
  const busy = useStore(answering);
  const { nobody, zone, identityMode } = s.saved.limits;
  const state =
    identityMode === "DOCUMENTARY"
      ? "documentary"
      : nobody
        ? "off"
        : zone === "people"
          ? "people"
          : "all";
  return (
    <div
      className={`guard ${state === "off" ? "" : "good"}`}
      data-id="protection"
      data-state={state}
    >
      <Icon name="shield" />
      <div>
        <p className="verdict">
          <strong>{t(`protection.${state}`)}</strong>
          {identityMode === "PRO" && <span className="pill">{t("mode.pro")}</span>}
        </p>
        <p>{t(`protection.${state}_text`)}</p>
        <p className="links">
          <button
            type="button"
            className="link"
            data-id="see-people"
            onClick={() => tab.set("people")}
          >
            {t("protection.see")}
          </button>
          {zone !== "people" && (
            <button
              type="button"
              className="link"
              disabled={busy}
              data-id={nobody ? "protect" : "nobody"}
              onClick={() => void answer(nobody ? "forget" : "nobody")}
            >
              {t(nobody ? "protection.put_back" : "protection.nobody")}
            </button>
          )}
        </p>
      </div>
    </div>
  );
}

const kelvin = (n: number) => `${Math.round(n)} K`;
const WARMTH = "linear-gradient(90deg, #4f8df5, #d9d9d9, #f0a93e)";
const TINT = "linear-gradient(90deg, #46a758, #d9d9d9, #d6409f)";

export function RetouchPanel() {
  const t = useText();
  const s = useSession();
  if (!s) return null;
  const flag = (name: keyof Adjustments) => ({
    label: t(`recipe.${name}` as Key),
    checked: s.draft[name] === true,
    id: name,
    onChange: (yes: boolean) => adjust((a) => ({ ...a, [name]: yes })),
  });
  return (
    <Panel title={t("retouch.title")} id="retouch" icon="develop">
      <Histogram />
      <Protection s={s} />
      <div className="recipe-groups">
        <Assistant s={s} />
        <Styles s={s} />
        <Box id="light" title="retouch.light" names={LIGHT} s={s}>
          <Setting path="exposure_ev" range={{ min: -5, max: 5 }} step={0.05} />
          <Setting path="contrast" />
          <Setting path="highlights" />
          <Setting path="shadows" />
          <Setting path="whites" />
          <Setting path="blacks" />
          <Setting path="auto_exposure_max_ev" range={{ min: 0, max: 2 }} step={0.05} />
        </Box>
        <Box id="colour" title="retouch.colour" names={COLOUR} s={s}>
          <PickWhite />
          {s.saved.shotKelvin ? (
            <Setting
              path="temperature_kelvin"
              range={{ min: 2000, max: 15000 }}
              neutral={s.saved.shotKelvin}
              step={10}
              track={WARMTH}
              format={kelvin}
            />
          ) : (
            <Setting path="temperature_shift" track={WARMTH} />
          )}
          <Setting path="tint" track={TINT} />
          <Setting path="vibrance" />
          <Setting path="saturation" />
        </Box>
        <Box id="curves" title="recipe.curves" names={CURVES} s={s}>
          <Curves />
        </Box>
        <Box id="mixer" title="recipe.hsl" names={["hsl"]} s={s}>
          <Mixer />
        </Box>
        <Box id="toning" title="recipe.split_tone" names={["split_tone"]} s={s}>
          <Toning />
        </Box>
        <Box id="mono" title="recipe.monochrome" names={["monochrome"]} s={s}>
          <BlackAndWhite s={s} />
        </Box>
        <Box id="lut" title="recipe.lut" names={["lut"]} s={s}>
          <Tables s={s} />
        </Box>
        <Box id="details" title="retouch.detail" names={DETAIL} s={s}>
          <Setting path="sharpen_amount" part />
          {(read(s.draft, "sharpen_amount") ?? 0) > 0 && (
            <>
              <Setting
                path="sharpen_radius_px"
                range={{ min: 0.3, max: 4 }}
                neutral={1}
                step={0.1}
              />
              <Setting path="sharpen_threshold" part />
            </>
          )}
          <Setting path="denoise_luma" part />
          <Setting path="denoise_chroma" part />
          <Setting path="moire" part />
          <Setting path="deblock" part />
          <Setting path="deblur" part />
          <Toggle {...flag("hot_pixels")} />
          <Toggle {...flag("chromatic_aberration")} />
        </Box>
        <Box id="effects" title="retouch.effects" names={EFFECTS} s={s}>
          <Setting path="local_contrast" />
          <Setting path="dehaze" part />
          <Setting path="vignette" part />
          <Setting path="grain.amount" part label={t("recipe.grain")} />
        </Box>
      </div>
      <Variants s={s} />
      <History s={s} />
    </Panel>
  );
}

/** Annuler, rétablir, copier, coller, tout remettre : toujours à portée. */
export function RetouchBar() {
  const t = useText();
  const s = useSession();
  const busy = useStore(saving);
  const clip = useStore(copied);
  const choosing = useStore(pasting);
  if (!s) return null;
  const pending = s.draft !== s.saved.snapshot.adjustments;
  const some = Object.keys(s.draft).length > 0;
  return (
    <>
      <PastePanel ids={[s.assetId]} />
      <footer className="retouch-bar">
        <IconButton
          label={`${t("retouch.undo")} (Ctrl Z)`}
          icon="undo"
          id="retouch-undo"
          disabled={s.past.length === 0 && !pending}
          onClick={() => turn(-1)}
        />
        <IconButton
          label={`${t("retouch.redo")} (Ctrl Y)`}
          icon="redo"
          id="retouch-redo"
          disabled={s.future.length === 0}
          onClick={() => turn(1)}
        />
        <span className="saved muted" role="status" data-busy={busy || pending} data-id="saved">
          {busy || pending ? <span className="spinner" /> : some && <Icon name="check" />}
          {busy || pending ? t("retouch.saving") : some ? t("retouch.saved") : ""}
        </span>
        <span className="spring" />
        <IconButton
          label={t("retouch.copy")}
          icon="copies"
          id="retouch-copy"
          disabled={!some}
          onClick={() => void copyHere()}
        />
        <IconButton
          label={t("retouch.paste")}
          icon="paste"
          id="retouch-paste"
          disabled={!clip}
          pressed={choosing}
          onClick={() => pasting.set(!choosing)}
        />
        <IconButton
          label={t("retouch.reset")}
          icon="reset"
          id="retouch-reset"
          disabled={!some}
          onClick={() => adjust(() => ({}))}
        />
      </footer>
    </>
  );
}
