/** Poignée posée sur la photo : se tire à la souris, se pousse aux flèches. */

import { type PointerEvent, useRef } from "react";

export function Pin<T>(props: {
  id: string;
  label: string;
  /** Où elle se trouve, en pixels de l'écran. */
  at: readonly [number, number];
  /** Ce qu'elle change, tel qu'au début du geste. */
  value: T;
  onMove: (from: T, dx: number, dy: number) => void;
  onSelect?: () => void;
  onRemove?: () => void;
  /** Un clic, Entrée ou Espace : ouvre ce que la pastille désigne. */
  onOpen?: () => void;
  /** Donne la main au clavier dès qu'elle apparaît. */
  focus?: boolean;
}) {
  const { value, onMove, onSelect, onRemove } = props;
  const start = useRef<{ x: number; y: number; value: T } | null>(null);
  const end = () => {
    start.current = null;
  };
  return (
    <button
      type="button"
      className="pin"
      data-id={props.id}
      aria-label={props.label}
      title={props.label}
      // biome-ignore lint/a11y/noAutofocus: la poignée apparaît parce qu'on vient de la demander.
      autoFocus={props.focus ?? false}
      style={{ left: props.at[0], top: props.at[1] }}
      onFocus={onSelect}
      onClick={props.onOpen}
      onPointerDown={(e: PointerEvent) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        start.current = { x: e.clientX, y: e.clientY, value };
        onSelect?.();
      }}
      onPointerMove={(e) => {
        const from = start.current;
        if (from) onMove(from.value, e.clientX - from.x, e.clientY - from.y);
      }}
      onPointerUp={end}
      onPointerCancel={end}
      onKeyDown={(e) => {
        const by = e.shiftKey ? 20 : 2;
        const step = {
          ArrowLeft: [-by, 0],
          ArrowRight: [by, 0],
          ArrowUp: [0, -by],
          ArrowDown: [0, by],
        }[e.key];
        if (step) onMove(value, step[0] ?? 0, step[1] ?? 0);
        else if (onRemove && (e.key === "Delete" || e.key === "Backspace")) onRemove();
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    />
  );
}
