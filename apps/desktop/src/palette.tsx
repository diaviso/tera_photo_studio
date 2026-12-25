/** Ctrl+K : trouver une action, une vue, un album, en tapant quelques lettres. */

import { useEffect, useMemo, useState } from "react";
import { commands, search } from "./commands.ts";
import { flows, readFlows } from "./flows/session.ts";
import { useText } from "./i18n.ts";
import { Icon } from "./icons.tsx";
import { palette } from "./nav.ts";
import { useStore } from "./store.ts";
import { Dialog } from "./ui.tsx";

export function Palette() {
  const t = useText();
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const known = useStore(flows);
  // Les enchaînements font partie des commandes : elles sont relues quand ils arrivent.
  const all = useMemo(() => commands(t, known ?? []), [t, known]);
  useEffect(() => {
    if (!flows.get()) readFlows().catch(() => undefined);
  }, []);
  const found = search(all, text).slice(0, 60);
  const close = () => palette.set(false);
  const run = (index: number) => {
    const chosen = found[index];
    if (!chosen) return;
    close();
    // La palette se ferme d'abord : l'action a tout l'écran.
    requestAnimationFrame(chosen.run);
  };
  const move = (to: number) => {
    const next = Math.min(Math.max(to, 0), found.length - 1);
    setAt(next);
    document.getElementById(`command-${next}`)?.scrollIntoView({ block: "nearest" });
  };
  return (
    <Dialog title={t("palette.title")} onClose={close} className="palette">
      <div className="search">
        <Icon name="search" />
        <input
          type="text"
          role="combobox"
          className="input"
          autoFocus
          aria-label={t("palette.title")}
          aria-expanded="true"
          aria-controls="commands"
          aria-activedescendant={found[at] ? `command-${at}` : undefined}
          placeholder={t("palette.hint")}
          value={text}
          spellCheck={false}
          data-id="palette"
          onChange={(e) => {
            setText(e.target.value);
            setAt(0);
          }}
          onKeyDown={(e) => {
            const by = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[e.key];
            if (by) {
              e.preventDefault();
              move(at + by);
            } else if (e.key === "Enter") {
              e.preventDefault();
              run(at);
            } else if (e.key.toLowerCase() === "k" && e.ctrlKey) {
              e.preventDefault();
              close();
            }
          }}
        />
      </div>
      <div id="commands" className="commands" role="listbox" aria-label={t("palette.title")}>
        {found.map((c, i) => (
          // biome-ignore lint/a11y/useKeyWithClickEvents: le clavier est géré par le champ.
          <div
            key={c.id}
            id={`command-${i}`}
            role="option"
            tabIndex={-1}
            aria-selected={i === at}
            onPointerMove={() => i !== at && setAt(i)}
            onClick={() => run(i)}
          >
            <Icon name={c.icon} />
            <span className="ellipsis">{c.label}</span>
            {c.also && <small>{c.also}</small>}
            <span className="spring" />
            {c.keys?.split(" ").map((k) => (
              <kbd key={k}>{k}</kbd>
            ))}
          </div>
        ))}
        {found.length === 0 && <p className="note padded">{t("palette.none")}</p>}
      </div>
    </Dialog>
  );
}
