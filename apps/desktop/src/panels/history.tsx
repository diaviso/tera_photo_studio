/** Étapes de la retouche. Revenir à l'une d'elles n'efface pas les autres. */

import type { RecipeStep } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { useText } from "../i18n.ts";
import { fail } from "../notices.ts";
import { Group, useSettingName } from "../retouch/dial.tsx";
import { restore, type Session } from "../retouch/session.ts";
import { Button } from "../ui.tsx";

const PAGE = 30;

export function History({ s }: { s: Session }) {
  const t = useText();
  const name = useSettingName();
  const [open, setOpen] = useState(false);
  const [steps, setSteps] = useState<RecipeStep[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const { assetId } = s;
  const now = s.saved.snapshot.revisionId;
  const read = async (cursor: string | null) => {
    const page = await call("recipe.history", { assetId, cursor, limit: PAGE });
    setSteps((all) => (cursor ? [...all, ...page.items] : page.items));
    setNext(page.nextCursor ?? null);
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: `now` signale une étape de plus.
  useEffect(() => {
    if (open) read(null).catch(fail);
  }, [open, assetId, now]);
  const value = (n: number | null | undefined) =>
    n == null ? null : n.toLocaleString(t.language, { maximumFractionDigits: 2 });
  const describe = (step: RecipeStep) => {
    if (step.editCount === 0) return t("history.start");
    const [first] = step.edits;
    if (step.editCount > 1 || !first) {
      const names = [...new Set(step.edits.map((e) => name(e.key)))];
      const text = names.slice(0, 3).join(", ");
      return names.length > 3 ? t("history.more", { names: text, n: names.length - 3 }) : text;
    }
    const after = value(first.after);
    return after ? `${name(first.key)} : ${after}` : name(first.key);
  };
  return (
    <Group id="history" title={t("history.title")} open={open} onToggle={() => setOpen(!open)}>
      <ol className="history" data-id="history">
        {steps.map((step) => (
          <li key={step.revisionId}>
            <button
              type="button"
              aria-current={step.current ? "step" : undefined}
              disabled={step.current}
              title={t.date(step.createdAt)}
              onClick={() => void restore(step.revisionId)}
            >
              <span className="ellipsis">{describe(step)}</span>
              <span className="muted">{t.date(step.createdAt)}</span>
            </button>
          </li>
        ))}
      </ol>
      {next && <Button onClick={() => void read(next).catch(fail)}>{t("history.older")}</Button>}
      <p className="note">{t("history.note")}</p>
    </Group>
  );
}
