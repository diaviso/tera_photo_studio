/** Variantes : plusieurs retouches de la même photo, sans copier le fichier. */

import type { Variant } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { cleanName, remember, revision } from "../library.ts";
import { fail } from "../notices.ts";
import { Group } from "../retouch/dial.tsx";
import { createVariant, openVariant, type Session } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Button, IconButton, NameField } from "../ui.tsx";

export function Variants({ s }: { s: Session }) {
  const t = useText();
  const at = useStore(revision);
  const [open, setOpen] = useState(false);
  const [items, setItems] = useState<Variant[]>([]);
  /** Nom en cours d'écriture : celui d'une variante, ou d'une nouvelle. */
  const [naming, setNaming] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { assetId } = s;
  const now = s.saved.snapshot.revisionId;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `at` et `now` signalent un changement.
  useEffect(() => {
    let current = true;
    call("variant.list", { assetId })
      .then((r) => current && setItems(r.items))
      .catch(fail);
    return () => {
      current = false;
    };
  }, [assetId, at, now]);
  const called = (v: Variant) => v.name ?? t("variants.first");
  const run = async (act: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await act();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const rename = (variantId: string, text: string | null) => {
    setNaming(null);
    const name = cleanName(text ?? "");
    if (name)
      void run(async () =>
        setItems((await call("variant.rename", { assetId, variantId, name })).items),
      );
  };
  const remove = (v: Variant) =>
    run(async () => {
      const { variantId } = v;
      const done = await call("variant.remove", { assetId, variantId });
      remember(done.changeId, done.changed, t("variants.removed", { name: called(v) }));
    });
  const current = items.find((v) => v.open);
  return (
    <Group
      id="variants"
      title={current ? t("variants.now", { name: called(current) }) : t("variants.title")}
      open={open}
      onToggle={() => setOpen(!open)}
    >
      {items.length > 0 && (
        <ul className="zone-list" aria-label={t("variants.title")} data-id="variants">
          {items.map((v) => (
            <li key={v.variantId} data-current={v.open}>
              {naming === v.variantId ? (
                <NameField
                  label={t("variants.name")}
                  initial={called(v)}
                  id="variant-name"
                  onDone={(text) => rename(v.variantId, text)}
                />
              ) : (
                <>
                  <button
                    type="button"
                    className="zone-open"
                    aria-current={v.open ? "true" : undefined}
                    disabled={busy}
                    title={t.date(v.createdAt)}
                    onClick={() => !v.open && void run(() => openVariant(v.variantId))}
                  >
                    {called(v)}
                  </button>
                  <span className="pill">{t(`mode.${v.identityMode.toLowerCase()}` as Key)}</span>
                  <IconButton
                    label={t("variants.rename", { name: called(v) })}
                    icon="edit"
                    disabled={busy}
                    onClick={() => setNaming(v.variantId)}
                  />
                  <IconButton
                    label={t(v.open ? "variants.remove_open" : "variants.remove", {
                      name: called(v),
                    })}
                    icon="trash"
                    disabled={busy || v.open}
                    onClick={() => void remove(v)}
                  />
                </>
              )}
            </li>
          ))}
        </ul>
      )}
      {naming === "" ? (
        <NameField
          label={t("variants.name")}
          initial={t("variants.default", { n: Math.max(items.length, 1) + 1 })}
          id="variant-name"
          onDone={(text) => {
            setNaming(null);
            const name = cleanName(text ?? "");
            if (name) void run(() => createVariant(name));
          }}
        />
      ) : (
        <Button icon="plus" id="variant-new" busy={busy} onClick={() => setNaming("")}>
          {t("variants.create")}
        </Button>
      )}
      <p className="note">{t("variants.note")}</p>
    </Group>
  );
}
