/** Assistant : ce que l'application a mesuré, ce qu'elle propose, et rien sans un clic. */

import type { Adjustments, Suggestion } from "@teraphoto/contracts";
import { useState } from "react";
import { call } from "../api.ts";
import { analyze } from "../data.ts";
import { useText } from "../i18n.ts";
import { Icon, type IconName } from "../icons.tsx";
import { revision } from "../library.ts";
import { kept, tab } from "../nav.ts";
import { Group } from "../retouch/dial.tsx";
import { without } from "../retouch/recipe.ts";
import { adjust, type Session } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Button, useReply } from "../ui.tsx";

const ICONS: Record<Suggestion["kind"], IconName> = {
  dark: "dark",
  pale: "bright",
  burnt: "bright",
  blocked: "dark",
  flat: "split",
  tinted: "pipette",
  noisy: "tilesSmall",
  soft: "smart",
  blurry: "blurry",
  small: "upscale",
};

type Fields = [keyof Adjustments, unknown][];
const fields = (a: Adjustments) => Object.entries(a) as Fields;

/** Appliquée, libre, ou cachée parce que l'utilisateur a choisi une autre valeur. */
function standing(draft: Adjustments, s: Suggestion): "on" | "off" | "yours" {
  const all = fields(s.adjustments);
  if (all.length > 0 && all.every(([name, v]) => draft[name] === v)) return "on";
  return all.some(([name]) => draft[name] != null) ? "yours" : "off";
}

const open = kept("assistant", true);

export function Assistant({ s }: { s: Session }) {
  const t = useText();
  const shown = useStore(open);
  const [asked, setAsked] = useState(false);
  const { assetId, saved } = s;
  // Une nouvelle mesure ou un autre mode de protection change ce qui peut être proposé.
  const key = `${assetId} ${JSON.stringify(saved.limits)} ${useStore(revision)}`;
  const { data } = useReply(shown ? key : null, () =>
    call("recipe.suggest", { assetId, adjustments: {} }),
  );
  const [last, setLast] = useState(data);
  if (data && data !== last) setLast(data);
  const reply = data ?? last;
  const items = (reply?.items ?? []).filter((i) => standing(s.draft, i) !== "yours");
  const free = items.filter(
    (i) => fields(i.adjustments).length > 0 && standing(s.draft, i) === "off",
  );
  const number = new Intl.NumberFormat(t.language, {
    maximumFractionDigits: 2,
    signDisplay: "exceptZero",
  });
  const describe = (a: Adjustments) =>
    fields(a)
      .map(([name, v]) => `${t.setting(`recipe.${name}`)} ${number.format(Number(v))}`)
      .join(", ");
  return (
    <Group
      id="assistant"
      title={t("assistant.title")}
      open={shown}
      onToggle={() => open.set(!shown)}
    >
      {reply && !reply.measured && (
        <>
          <p className="note">{t("assistant.unmeasured")}</p>
          <Button
            icon="analyze"
            id="assistant-measure"
            busy={asked}
            onClick={() => {
              setAsked(true);
              void analyze([assetId]);
            }}
          >
            {t("actions.analyze")}
          </Button>
        </>
      )}
      {reply?.measured && items.length === 0 && (
        <p className="note" data-id="assistant-fine">
          <Icon name="check" /> {t("assistant.fine")}
        </p>
      )}
      {items.length > 0 && (
        <ul className="suggestions" data-id="suggestions">
          {items.map((i) => {
            const on = standing(s.draft, i) === "on";
            const change = fields(i.adjustments);
            return (
              <li key={i.kind} data-suggestion={i.kind} data-on={on}>
                <Icon name={ICONS[i.kind]} />
                <div>
                  <strong>{t(`suggest.${i.kind}`)}</strong>
                  <p>{t(`suggest.${i.kind}_text`)}</p>
                  {change.length > 0 && <p className="muted">{describe(i.adjustments)}</p>}
                  {i.certainty === "estimated" && (
                    <p className="muted">{t("assistant.estimated")}</p>
                  )}
                </div>
                {change.length > 0 && (
                  <Button
                    {...(on ? { kind: "quiet" as const } : {})}
                    onClick={() =>
                      adjust((a) =>
                        on
                          ? without(
                              a,
                              change.map(([name]) => name),
                            )
                          : { ...a, ...i.adjustments },
                      )
                    }
                  >
                    {t(on ? "assistant.remove" : "assistant.apply")}
                  </Button>
                )}
                {i.kind === "small" && (
                  <Button onClick={() => tab.set("enlarge")}>{t("enlarge.title")}</Button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {free.length > 1 && (
        <Button
          kind="primary"
          hue="sort"
          icon="smart"
          id="assistant-all"
          onClick={() => adjust((a) => Object.assign({}, a, ...free.map((i) => i.adjustments)))}
        >
          {t("assistant.all")}
        </Button>
      )}
    </Group>
  );
}
