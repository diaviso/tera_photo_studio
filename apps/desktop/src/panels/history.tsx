/** Étapes de la retouche. Revenir à l'une d'elles n'efface pas les autres ; un nom la retrouve. */

import type { RecipeStep } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { cleanName } from "../library.ts";
import { fail } from "../notices.ts";
import { Group } from "../retouch/dial.tsx";
import { restore, type Session } from "../retouch/session.ts";
import { Button, IconButton, NameField, Toggle } from "../ui.tsx";

const PAGE = 30;

export function History({ s }: { s: Session }) {
  const t = useText();
  const name = t.setting;
  const [open, setOpen] = useState(false);
  const [named, setNamed] = useState(false);
  const [steps, setSteps] = useState<RecipeStep[]>([]);
  const [next, setNext] = useState<string | null>(null);
  /** Étape dont on écrit le nom. */
  const [naming, setNaming] = useState<string | null>(null);
  const { assetId } = s;
  const now = s.saved.snapshot.revisionId;
  const read = async (cursor: string | null) => {
    const page = await call("recipe.history", { assetId, cursor, limit: PAGE, named });
    setSteps((all) => (cursor ? [...all, ...page.items] : page.items));
    setNext(page.nextCursor ?? null);
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: `now` signale une étape de plus.
  useEffect(() => {
    if (open) read(null).catch(fail);
  }, [open, assetId, now, named]);
  const value = (n: number | null | undefined) =>
    n == null ? null : n.toLocaleString(t.language, { maximumFractionDigits: 2 });
  const describe = (step: RecipeStep) => {
    if (step.kind === "variant") return t("history.variant");
    if (step.kind === "mode")
      return t("history.mode", { mode: t(`mode.${step.identityMode.toLowerCase()}` as Key) });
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
  const label = async (step: RecipeStep, text: string | null) => {
    setNaming(null);
    // Échap ne change rien ; un nom vide retire l'ancien.
    const wanted = text === null ? (step.name ?? null) : cleanName(text);
    if (wanted === (step.name ?? null)) return;
    const { revisionId } = step;
    try {
      await call("recipe.label", { assetId, revisionId, name: wanted });
      setSteps((all) =>
        all
          .map((o) => (o.revisionId === revisionId ? { ...o, name: wanted } : o))
          .filter((o) => !named || o.name),
      );
    } catch (e) {
      fail(e);
    }
  };
  return (
    <Group id="history" title={t("history.title")} open={open} onToggle={() => setOpen(!open)}>
      <Toggle
        id="history-named"
        label={t("history.named_only")}
        checked={named}
        onChange={setNamed}
      />
      <ol className="history" data-id="history">
        {steps.map((step) =>
          naming === step.revisionId ? (
            <li key={step.revisionId}>
              <NameField
                label={t("history.name")}
                initial={step.name ?? ""}
                id="step-name"
                onDone={(text) => void label(step, text)}
              />
            </li>
          ) : (
            <li key={step.revisionId}>
              <button
                type="button"
                aria-current={step.current ? "step" : undefined}
                disabled={step.current}
                title={`${describe(step)}, ${t.date(step.createdAt)}`}
                onClick={() => void restore(step.revisionId)}
              >
                <span className="ellipsis">
                  {step.name ? <strong>{step.name}</strong> : describe(step)}
                </span>
                <span className="muted">{t.date(step.createdAt)}</span>
              </button>
              <IconButton
                label={t("history.rename", { name: step.name ?? describe(step) })}
                icon="edit"
                onClick={() => setNaming(step.revisionId)}
              />
            </li>
          ),
        )}
      </ol>
      {named && steps.length === 0 && <p className="note">{t("history.none_named")}</p>}
      {next && <Button onClick={() => void read(next).catch(fail)}>{t("history.older")}</Button>}
      <p className="note">{t("history.note")}</p>
    </Group>
  );
}
