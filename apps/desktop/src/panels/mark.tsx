/** Filigranes : les choisir, les écrire, importer un logo. Le cœur les dessine. */

import type { Watermark, WatermarkAnchor, WatermarkSpec } from "@teraphoto/contracts";
import { useEffect, useRef, useState } from "react";
import { call } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { fail } from "../notices.ts";
import { Dial } from "../retouch/dial.tsx";
import { useStore, value } from "../store.ts";
import { Button, IconButton, Segments, Toggle } from "../ui.tsx";

const marks = value<Watermark[] | null>(null);

async function reload(): Promise<void> {
  marks.set((await call("watermark.list", {})).items);
}

const ANCHORS: WatermarkAnchor[] = [
  "top_left",
  "top_right",
  "center",
  "bottom_left",
  "bottom_right",
];

/** Le dessin du cœur, tel qu'il sera posé. */
function Drawn({ mark }: { mark: Watermark }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { width, height, rgba } = mark.thumb;
  useEffect(() => {
    const bytes = new Uint8ClampedArray(width * height * 4);
    for (let i = 0; i < bytes.length; i++) bytes[i] = Number.parseInt(rgba.substr(i * 2, 2), 16);
    canvas.current?.getContext("2d")?.putImageData(new ImageData(bytes, width, height), 0, 0);
  }, [width, height, rgba]);
  const { content } = mark.spec;
  return (
    <span
      className="mark-thumb"
      aria-hidden="true"
      data-light={content.kind === "text" && content.light}
    >
      <canvas ref={canvas} width={width} height={height} />
    </span>
  );
}

const FRESH: WatermarkSpec = {
  content: { kind: "text", text: "", light: true, bold: false },
  anchor: "bottom_right",
  elsewhere: true,
  scale: 0.04,
  opacity: 0.7,
};

function nameOf(mark: Watermark): string {
  const { content } = mark.spec;
  return content.kind === "text" ? content.text : content.name;
}

function Editor(props: { mark: Watermark | null; onDone: (mark: Watermark | null) => void }) {
  const t = useText();
  const [spec, setSpec] = useState(props.mark?.spec ?? FRESH);
  const [busy, setBusy] = useState(false);
  const { content } = spec;
  const save = async () => {
    setBusy(true);
    try {
      const saved = await call("watermark.save", {
        watermarkId: props.mark?.watermarkId ?? null,
        spec,
      });
      await reload();
      props.onDone(saved);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <form
      className="stack card-inset"
      data-id="mark-editor"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {content.kind === "text" && (
        <>
          <label className="field">
            <span className="label">{t("mark.text")}</span>
            <input
              className="input"
              data-id="mark-text"
              value={content.text}
              maxLength={120}
              placeholder={t("mark.text_hint")}
              onChange={(e) => setSpec({ ...spec, content: { ...content, text: e.target.value } })}
            />
          </label>
          <Segments
            label={t("mark.ink")}
            value={content.light ? "light" : "dark"}
            onChange={(v) => setSpec({ ...spec, content: { ...content, light: v === "light" } })}
            options={[
              { value: "light", label: t("mark.light") },
              { value: "dark", label: t("mark.dark") },
            ]}
          />
          <Toggle
            label={t("mark.bold")}
            checked={content.bold}
            onChange={(bold) => setSpec({ ...spec, content: { ...content, bold } })}
          />
        </>
      )}
      <fieldset className="anchors" aria-label={t("mark.place")}>
        {ANCHORS.map((a) => (
          <label key={a} data-place={a} title={t(`mark.${a}` as Key)}>
            <input
              type="radio"
              name="anchor"
              value={a}
              checked={spec.anchor === a}
              aria-label={t(`mark.${a}` as Key)}
              onChange={() => setSpec({ ...spec, anchor: a })}
            />
          </label>
        ))}
      </fieldset>
      <Dial
        id="mark-scale"
        label={t("mark.scale")}
        value={Math.round(spec.scale * 100)}
        neutral={content.kind === "text" ? 4 : 12}
        range={{ min: 2, max: 50 }}
        onChange={(n) => setSpec({ ...spec, scale: n / 100 })}
      />
      <Dial
        id="mark-opacity"
        label={t("mark.opacity")}
        value={Math.round(spec.opacity * 100)}
        neutral={70}
        range={{ min: 5, max: 100 }}
        onChange={(n) => setSpec({ ...spec, opacity: n / 100 })}
      />
      <Toggle
        label={t("mark.elsewhere")}
        note={t("mark.elsewhere_text")}
        checked={spec.elsewhere}
        onChange={(elsewhere) => setSpec({ ...spec, elsewhere })}
      />
      <div className="row end">
        <Button onClick={() => props.onDone(null)}>{t("dialog.cancel")}</Button>
        <Button
          kind="primary"
          id="mark-save"
          type="submit"
          busy={busy}
          disabled={content.kind === "text" && !content.text.trim()}
        >
          {t("mark.save")}
        </Button>
      </div>
    </form>
  );
}

/** Choix du filigrane d'un export. `null` : aucun. */
export function MarkChoice(props: { value: string | null; onChange: (id: string | null) => void }) {
  const t = useText();
  const all = useStore(marks);
  const [editing, setEditing] = useState<Watermark | "new" | null>(null);
  useEffect(() => {
    if (all === null) reload().catch(fail);
  }, [all]);
  const add = async () => {
    try {
      const { grants } = await call("picker.open", { purpose: "watermark", multiple: false });
      const grant = grants[0];
      if (!grant) return;
      const made = await call("watermark.import", { grantId: grant.grantId });
      await reload();
      props.onChange(made.watermarkId);
      setEditing(made);
    } catch (e) {
      fail(e);
    }
  };
  const drop = async (mark: Watermark) => {
    try {
      await call("watermark.remove", { watermarkId: mark.watermarkId });
      if (props.value === mark.watermarkId) props.onChange(null);
      await reload();
    } catch (e) {
      fail(e);
    }
  };
  return (
    <fieldset className="field marks" data-id="marks">
      <legend className="label">{t("mark.title")}</legend>
      <label className="mark-row">
        <input
          type="radio"
          name="mark"
          checked={props.value === null}
          onChange={() => props.onChange(null)}
        />
        <span>{t("mark.none")}</span>
      </label>
      {all?.map((m) => (
        <div key={m.watermarkId} className="mark-row">
          <label>
            <input
              type="radio"
              name="mark"
              checked={props.value === m.watermarkId}
              onChange={() => props.onChange(m.watermarkId)}
            />
            <Drawn mark={m} />
            <span className="ellipsis">{nameOf(m)}</span>
          </label>
          <IconButton
            icon="edit"
            label={t("mark.edit", { name: nameOf(m) })}
            onClick={() => setEditing(m)}
          />
          <IconButton
            icon="trash"
            label={t("mark.remove", { name: nameOf(m) })}
            onClick={() => void drop(m)}
          />
        </div>
      ))}
      {editing ? (
        <Editor
          key={editing === "new" ? "new" : editing.watermarkId}
          mark={editing === "new" ? null : editing}
          onDone={(m) => {
            setEditing(null);
            if (m) props.onChange(m.watermarkId);
          }}
        />
      ) : (
        <div className="row">
          <Button icon="plus" id="mark-new" onClick={() => setEditing("new")}>
            {t("mark.new")}
          </Button>
          <Button icon="import" id="mark-import" onClick={add}>
            {t("mark.import")}
          </Button>
        </div>
      )}
    </fieldset>
  );
}
