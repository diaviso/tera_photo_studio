/** Coller des réglages copiés, en choisissant lesquels. La protection repasse après. */

import { useEffect, useRef, useState } from "react";
import { useText } from "../i18n.ts";
import { copied, pasteOn, pasting } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Button } from "../ui.tsx";
import { PARTS, Parts, parts } from "./spread.tsx";

export function PastePanel({ ids }: { ids: string[] }) {
  const t = useText();
  const open = useStore(pasting);
  const clip = useStore(copied);
  const some = useStore(parts);
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLElement>(null);
  const shown = open && clip !== null && ids.length > 0;
  // Le clavier entre dans le panneau, puis revient au bouton qui l'a ouvert.
  useEffect(() => {
    if (!shown) return;
    const from = document.activeElement;
    box.current?.querySelector("input")?.focus();
    return () => {
      if (from instanceof HTMLElement && from.isConnected) from.focus();
    };
  }, [shown]);
  if (!shown) return null;
  const run = async () => {
    setBusy(true);
    await pasteOn(
      ids,
      PARTS.filter((p) => some.has(p)),
    );
    setBusy(false);
    pasting.set(false);
  };
  return (
    <section
      ref={box}
      className="paste-box"
      aria-label={t("paste.title")}
      data-id="paste"
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        pasting.set(false);
      }}
    >
      <h3>{t("paste.title")}</h3>
      <Parts id="paste" />
      <p className="note">{t("paste.note")}</p>
      <div className="row">
        <Button
          kind="primary"
          hue="sort"
          icon="paste"
          id="paste-run"
          busy={busy}
          disabled={some.size === 0}
          onClick={() => void run()}
        >
          {t.count("paste.run", ids.length)}
        </Button>
        <Button kind="quiet" id="paste-close" onClick={() => pasting.set(false)}>
          {t("dialog.cancel")}
        </Button>
      </div>
    </section>
  );
}
