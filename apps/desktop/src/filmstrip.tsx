import { useEffect, useRef, useState } from "react";
import { useText } from "./i18n.ts";
import { focus, listing, need, pick, rankOf } from "./library.ts";
import { still } from "./motion.ts";
import { opened } from "./nav.ts";
import { fail } from "./notices.ts";
import { useStore } from "./store.ts";
import { IconButton, Thumb } from "./ui.tsx";

const STEP = 88;

/** Les autres photos, sous la visionneuse : on passe de l'une à l'autre sans revenir en arrière. */
export function Filmstrip({ assetId }: { assetId: string }) {
  const t = useText();
  const { items, total, key } = useStore(listing);
  const [at, setAt] = useState(-1);
  const [box, setBox] = useState<HTMLDivElement | null>(null);
  const [area, setArea] = useState({ left: 0, width: 0 });
  const placed = useRef(false);

  useEffect(() => {
    if (!box) return;
    const measure = () => setArea({ left: box.scrollLeft, width: box.clientWidth });
    const onWheel = (e: WheelEvent) => {
      box.scrollLeft += e.deltaY;
    };
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    box.addEventListener("scroll", measure, { passive: true });
    box.addEventListener("wheel", onWheel, { passive: true });
    return () => {
      observer.disconnect();
      box.removeEventListener("scroll", measure);
      box.removeEventListener("wheel", onWheel);
    };
  }, [box]);

  // Le rang change si la liste change : photo écartée, autre tri.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `items` et `key` disent quand le refaire.
  useEffect(() => {
    if (items.get(at)?.assetId === assetId) return;
    let current = true;
    rankOf(assetId)
      .then((rank) => current && setAt(rank))
      .catch(fail);
    return () => {
      current = false;
    };
  }, [assetId, items, key]);

  useEffect(() => {
    if (!box || at < 0) return;
    const smooth = placed.current && !still();
    placed.current = true;
    const left = at * STEP - (box.clientWidth - STEP) / 2;
    box.scrollTo({ left, behavior: smooth ? "smooth" : "auto" });
  }, [box, at]);

  const from = Math.max(0, Math.floor(area.left / STEP) - 2);
  const to = Math.min(total, Math.ceil((area.left + area.width) / STEP) + 2);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `items` : une page a pu manquer.
  useEffect(() => {
    // La photo ouverte et ses voisines, même avant le premier affichage de la bande.
    if (at >= 0) need(Math.max(0, Math.min(from, at - 1)), Math.max(to, at + 2));
  }, [from, to, at, items]);

  const before = at > 0 ? items.get(at - 1)?.assetId : undefined;
  const after = at >= 0 ? items.get(at + 1)?.assetId : undefined;
  const open = (id: string, rank: number) => {
    setAt(rank);
    opened.set(id);
    // De retour dans la bibliothèque, la photo regardée est celle qui est choisie.
    focus.set(rank);
    void pick(rank, "one").catch(fail);
  };
  const turn = useRef(open);
  turn.current = open;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const by = { PageUp: -1, PageDown: 1 }[e.key];
      const next = by === 1 ? after : by === -1 ? before : undefined;
      if (!next || !by) return;
      e.preventDefault();
      turn.current(next, at + by);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [before, after, at]);
  const shown = [];
  for (let i = from; i < to; i++) {
    const photo = items.get(i);
    if (photo) shown.push({ photo, rank: i });
  }

  if (total < 2 || at < 0) return null;
  return (
    <nav className="filmstrip" aria-label={t("studio.strip")}>
      <IconButton
        label={t("studio.previous")}
        icon="before"
        disabled={!before}
        onClick={() => before && open(before, at - 1)}
      />
      <div ref={setBox}>
        <div style={{ width: total * STEP }}>
          {shown.map(({ photo: p, rank }) => (
            <button
              type="button"
              key={p.assetId}
              title={p.fileName}
              aria-label={p.fileName}
              aria-current={p.assetId === assetId}
              data-enlarged={!!p.enlargedTo}
              data-flag={p.flag}
              style={{ left: rank * STEP }}
              onClick={() => open(p.assetId, rank)}
            >
              <Thumb assetId={p.assetId} />
            </button>
          ))}
        </div>
      </div>
      <IconButton
        label={t("studio.next")}
        icon="after"
        disabled={!after}
        onClick={() => after && open(after, at + 1)}
      />
    </nav>
  );
}
