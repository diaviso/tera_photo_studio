/** Styles : on les voit sur sa photo, on dose, on garde les siens. */

import type { PresetItem } from "@teraphoto/contracts";
import { useEffect, useRef, useState } from "react";
import { useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { cleanName } from "../library.ts";
import type { Picture } from "../preview.ts";
import { Dial, Group } from "../retouch/dial.tsx";
import type { Session } from "../retouch/session.ts";
import { useStore, type Value, value } from "../store.ts";
import { type Samples, useSamples } from "../style/samples.ts";
import {
  addStyles,
  favorite,
  forget,
  giveStyle,
  keepStyle,
  readStyles,
  styleName,
  styles,
  styleText,
  takeOff,
  trial,
  trying,
  wear,
} from "../style/session.ts";
import { Button, Confirm, MenuButton, NameField } from "../ui.tsx";

function Sample({ picture }: { picture: Picture | null | undefined }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const to = canvas.current;
    if (!to || !picture) return;
    to.width = picture.canvas.width;
    to.height = picture.canvas.height;
    to.getContext("2d")?.drawImage(picture.canvas, 0, 0);
  }, [picture]);
  return (
    <span className="style-picture" data-waiting={picture === undefined}>
      {picture ? <canvas ref={canvas} /> : picture === null && <Icon name="warning" />}
    </span>
  );
}

/** Favoris d'abord, puis les siens, puis ceux de l'application. */
function ordered(items: PresetItem[]): PresetItem[] {
  const rank = (i: PresetItem) => (i.favorite ? 0 : i.origin === "user" ? 1 : 2);
  return [...items].sort((a, b) => rank(a) - rank(b));
}

export function StyleGrid(props: {
  items: PresetItem[];
  samples: Samples;
  chosen: string | null;
  onChoose: (item: PresetItem) => void;
  /** Retouche du moment, pour mettre à jour un style personnel. */
  draft?: Session["draft"];
}) {
  const t = useText();
  const { draft, samples, chosen } = props;
  const [leaving, setLeaving] = useState<PresetItem | null>(null);
  return (
    <>
      <ul className="styles" data-id="styles">
        {ordered(props.items).map((item) => {
          const { preset } = item;
          const name = styleName(t, item);
          const own = item.origin === "user";
          return (
            <li key={preset.id} data-style={preset.id}>
              <button
                type="button"
                className="style"
                aria-pressed={chosen === preset.id}
                title={styleText(t, item) || name}
                onClick={() => props.onChoose(item)}
              >
                <Sample picture={samples.get(preset.id)} />
                <span className="style-name">
                  {item.favorite && <Icon name="star" />}
                  <span>{name}</span>
                </span>
              </button>
              <MenuButton
                label={t("style.actions", { name })}
                icon="more"
                items={[
                  {
                    id: "style-favorite",
                    label: t(item.favorite ? "style.unfavorite" : "style.favorite"),
                    icon: "star",
                    run: () => void favorite(preset.id, !item.favorite),
                  },
                  {
                    id: "style-export",
                    label: t("style.export"),
                    icon: "export",
                    run: () => void giveStyle(item),
                  },
                  ...(own && draft
                    ? [
                        {
                          id: "style-update",
                          label: t("style.update"),
                          icon: "develop" as const,
                          run: () => void keepStyle(draft, preset.name, preset),
                        },
                      ]
                    : []),
                  ...(own
                    ? [
                        null,
                        {
                          id: "style-delete",
                          label: t("style.delete"),
                          icon: "trash" as const,
                          danger: true,
                          run: () => setLeaving(item),
                        },
                      ]
                    : []),
                ]}
              />
            </li>
          );
        })}
      </ul>
      {leaving && (
        <Confirm
          title={t("style.delete_title", { name: leaving.preset.name })}
          text={t("style.delete_text")}
          action={t("style.delete")}
          onConfirm={() => void forget(leaving.preset.id)}
          onClose={() => setLeaving(null)}
        />
      )}
    </>
  );
}

export function Dose(props: { value: number; onChange: (part: number) => void }) {
  const t = useText();
  return (
    <Dial
      id="style-dose"
      label={t("style.dose")}
      value={Math.round(props.value * 100)}
      range={{ min: 0, max: 100 }}
      neutral={100}
      format={(n) => `${n} %`}
      onChange={(n) => props.onChange(n / 100)}
    />
  );
}

const open: Value<boolean> = value(true);

export function Styles({ s }: { s: Session }) {
  const t = useText();
  const shown = useStore(open);
  const all = useStore(styles);
  const now = trying(s, useStore(trial));
  const [naming, setNaming] = useState(false);
  useEffect(readStyles, []);
  const samples = useSamples(shown ? s.assetId : null, now?.base ?? s.draft, all);
  return (
    <Group
      id="styles"
      title={t("style.title")}
      open={shown}
      onToggle={() => open.set(!shown)}
      changed={now !== null}
      onReset={takeOff}
    >
      {all && (
        <StyleGrid
          items={all}
          samples={samples}
          chosen={now?.presetId ?? null}
          draft={s.draft}
          onChoose={({ preset }) =>
            now?.presetId === preset.id ? takeOff() : void wear(preset.id, 1)
          }
        />
      )}
      {now && <Dose value={now.intensity} onChange={(part) => void wear(now.presetId, part)} />}
      {now && now.reduced.length > 0 && (
        <p className="note" data-id="style-reduced">
          {t("toast.reduced", { names: now.reduced.join(", ") })}
        </p>
      )}
      {now && now.skipped.length > 0 && (
        <p className="note">{t("style.skipped", { names: now.skipped.join(", ") })}</p>
      )}
      <div className="row pack">
        {naming ? (
          <NameField
            label={t("style.name")}
            id="style-name"
            onDone={(text) => {
              setNaming(false);
              const name = text && cleanName(text);
              if (name) void keepStyle(s.draft, name);
            }}
          />
        ) : (
          <Button
            icon="plus"
            id="style-save"
            disabled={Object.keys(s.draft).length === 0}
            onClick={() => setNaming(true)}
          >
            {t("style.save")}
          </Button>
        )}
        <Button kind="quiet" icon="import" id="style-import" onClick={() => void addStyles()}>
          {t("style.import")}
        </Button>
      </div>
    </Group>
  );
}
