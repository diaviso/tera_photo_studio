import { useEffect, useRef, useState } from "react";
import { morePhotos, opened, photos } from "./data.ts";
import { useText } from "./i18n.ts";
import { still } from "./motion.ts";
import { useStore } from "./store.ts";
import { IconButton, Thumb } from "./ui.tsx";

const STEP = 88;

/** Les autres photos, sous la visionneuse : on passe de l'une à l'autre sans revenir en arrière. */
export function Filmstrip({ assetId }: { assetId: string }) {
  const t = useText();
  const { items, total } = useStore(photos);
  const at = items.findIndex((p) => p.assetId === assetId);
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

  useEffect(() => {
    if (!box || at < 0) return;
    const smooth = placed.current && !still();
    placed.current = true;
    const left = at * STEP - (box.clientWidth - STEP) / 2;
    box.scrollTo({ left, behavior: smooth ? "smooth" : "auto" });
  }, [box, at]);

  const from = Math.max(0, Math.floor(area.left / STEP) - 2);
  const to = Math.min(items.length, Math.ceil((area.left + area.width) / STEP) + 2);
  useEffect(() => {
    if (to > items.length - 20 && items.length < total) void morePhotos();
  }, [to, items.length, total]);

  const before = at > 0 ? items[at - 1]?.assetId : undefined;
  const after = at >= 0 ? items[at + 1]?.assetId : undefined;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const next = { PageUp: before, PageDown: after }[e.key];
      if (!next) return;
      e.preventDefault();
      opened.set(next);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [before, after]);

  if (total < 2 || at < 0) return null;
  return (
    <nav className="filmstrip" aria-label={t("studio.strip")}>
      <IconButton
        label={t("studio.previous")}
        icon="before"
        disabled={!before}
        onClick={() => before && opened.set(before)}
      />
      <div ref={setBox}>
        <div style={{ width: items.length * STEP }}>
          {items.slice(from, to).map((p, i) => (
            <button
              type="button"
              key={p.assetId}
              title={p.fileName}
              aria-label={p.fileName}
              aria-current={p.assetId === assetId}
              data-enlarged={!!p.enlargedTo}
              style={{ left: (from + i) * STEP }}
              onClick={() => opened.set(p.assetId)}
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
        onClick={() => after && opened.set(after)}
      />
    </nav>
  );
}
