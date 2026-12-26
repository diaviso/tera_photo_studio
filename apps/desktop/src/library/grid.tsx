/** Les photos : grille ou liste. Seules les lignes visibles existent à l'écran. */

import type { AssetSort, AssetSummary, PhotoSignal } from "@teraphoto/contracts";
import { type KeyboardEvent, type MouseEvent, useEffect, useState } from "react";
import { analyze, jobs, progress, searchOriginals } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import {
  focus,
  inAlbum,
  listing,
  mark,
  need,
  overview,
  pick,
  rate,
  remove,
  restore,
  revealPhoto,
  selectAll,
  selection,
  selectNone,
  withSelection,
} from "../library.ts";
import { isOver, status } from "../model.ts";
import { go, opened, openPhoto } from "../nav.ts";
import { fail } from "../notices.ts";
import { search } from "../people/session.ts";
import { copied, nobodyOn, pasting } from "../retouch/session.ts";
import { change, type TileSize, useSettings } from "../settings.ts";
import { useStore } from "../store.ts";
import { Bar, Menu, type MenuItem, type Spot, Stars, Thumb } from "../ui.tsx";
import { drag, grab } from "./drag.ts";

const WIDTHS: Record<TileSize, number> = { small: 140, medium: 196, large: 292 };
const GAP = 14;
/** Nom et dimensions sous la vignette. */
const CAPTION = 52;
const ROW = 52;

export const SIGNALS: Record<PhotoSignal, Key> = {
  blurry: "signal.blurry",
  dark: "signal.dark",
  bright: "signal.bright",
};

export const FORMATS: Record<string, string> = {
  "image/jpeg": "JPEG",
  "image/png": "PNG",
  "image/tiff": "TIFF",
  "image/webp": "WebP",
  "image/heic": "HEIC (iPhone)",
  "image/x-raw": "RAW",
};

/** Partie visible d'une grille : dix mille photos restent fluides. */
function useWindow(count: number, wanted: number | null, start: string) {
  // Un état, pas une référence : la grille apparaît après le premier import.
  const [box, setBox] = useState<HTMLDivElement | null>(null);
  const [area, setArea] = useState({ width: 0, height: 0, top: 0 });
  useEffect(() => {
    if (!box) return;
    const measure = () => {
      const style = getComputedStyle(box);
      const width = box.clientWidth - Number.parseFloat(style.paddingLeft) * 2;
      setArea({ width, height: box.clientHeight, top: box.scrollTop });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    box.addEventListener("scroll", measure, { passive: true });
    return () => {
      observer.disconnect();
      box.removeEventListener("scroll", measure);
    };
  }, [box]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: une autre liste se lit du début.
  useEffect(() => {
    if (box) box.scrollTop = 0;
  }, [box, start]);
  const columns = wanted ? Math.max(1, Math.floor((area.width + GAP) / (wanted + GAP))) : 1;
  // Les vignettes se partagent toute la largeur : aucun vide à droite.
  const width = Math.max(0, (area.width - GAP * (columns - 1)) / columns);
  const height = wanted ? (width * 2) / 3 + CAPTION : ROW;
  const line = wanted ? height + GAP : ROW;
  const first = Math.max(0, Math.floor(area.top / line) - 1);
  const lines = Math.ceil(area.height / line) + 3;
  return {
    box,
    setBox,
    columns,
    width,
    height,
    line,
    from: Math.min(first * columns, count),
    to: area.width ? Math.min(count, (first + lines) * columns) : 0,
    full: Math.ceil(count / columns) * line,
  };
}

function Marks({ photo }: { photo: AssetSummary }) {
  const t = useText();
  return (
    <span className="marks">
      {photo.edited && (
        <span className="mark" data-edited="true" title={t("library.edited")}>
          <Icon name="develop" />
          <span className="hidden">{t("library.edited")}</span>
        </span>
      )}
      {photo.signals.map((s) => (
        <span key={s} className="mark" title={t(SIGNALS[s])}>
          <Icon name={s} />
          <span className="hidden">{t(SIGNALS[s])}</span>
        </span>
      ))}
    </span>
  );
}

function Flag({ photo }: { photo: AssetSummary }) {
  const t = useText();
  if (photo.flag === "unmarked") return null;
  const text = t(photo.flag === "picked" ? "library.picked" : "library.rejected");
  return (
    <span className="flag" data-flag={photo.flag} title={text}>
      <Icon name={photo.flag} />
      <span className="hidden">{text}</span>
    </span>
  );
}

interface ItemProps {
  photo: AssetSummary;
  index: number;
  total: number;
  selected: boolean;
  focused: boolean;
  list: boolean;
  style: { transform: string; width: number; height: number };
  onMenu: (at: Spot) => void;
}

function Item(props: ItemProps) {
  const t = useText();
  const { photo, index, selected, list } = props;
  const isOpened = useStore(opened) === photo.assetId;
  const steps = useStore(progress);
  const job = useStore(jobs).find(
    (j) => j.assetId === photo.assetId && j.kind === "upscale" && !isOver(j),
  );
  const problem = photo.status === "available" ? null : t(`library.${photo.status}`);
  const choose = (mode: "one" | "toggle" | "range") => void pick(index, mode).catch(fail);
  const size = `${photo.size.width} × ${photo.size.height}`;
  // Sans cela, un lecteur d'écran lirait les cinq étoiles de chaque photo.
  const said = [
    photo.fileName,
    problem ?? size,
    photo.rating > 0 && t.count("stars.n", photo.rating),
    photo.flag !== "unmarked" && t(photo.flag === "picked" ? "library.picked" : "library.rejected"),
    ...photo.signals.map((s) => t(SIGNALS[s])),
    photo.edited && t("library.edited"),
  ].filter(Boolean);
  const stars = <Stars inside value={photo.rating} onChange={(n) => rate([photo.assetId], n)} />;
  const picture = (
    <div className="tile-photo" style={isOpened ? { viewTransitionName: "photo" } : undefined}>
      <Thumb assetId={photo.assetId} />
      {!list && <Flag photo={photo} />}
      {!list && !job && <Marks photo={photo} />}
      {!list && photo.enlargedTo && !job && (
        <span className="chip" title={t("library.enlarged", { size: t.pixels(photo.enlargedTo) })}>
          <Icon name="upscale" />
          {t.megapixels(photo.enlargedTo)}
        </span>
      )}
      {job && (
        <span className="tile-work">
          <Bar
            part={status({ id: job.jobId, jobs: [job] }, steps).part}
            label={t("enlarge.working")}
          />
        </span>
      )}
    </div>
  );
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: le clavier est géré par la grille.
    <div
      role="option"
      id={`photo-${photo.assetId}`}
      className={list ? "line" : "tile"}
      style={props.style}
      aria-label={said.join(", ")}
      aria-selected={selected}
      aria-setsize={props.total}
      aria-posinset={index + 1}
      tabIndex={-1}
      data-focused={props.focused}
      data-flag={photo.flag}
      onClick={(e: MouseEvent) => choose(e.shiftKey ? "range" : e.ctrlKey ? "toggle" : "one")}
      onDoubleClick={() => openPhoto(photo.assetId)}
      onPointerDown={(e) => grab(e, () => (selected ? [...selection.get()] : [photo.assetId]))}
      onContextMenu={(e) => {
        e.preventDefault();
        if (!selected) choose("one");
        props.onMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      {picture}
      <button
        type="button"
        className="tick"
        tabIndex={-1}
        aria-label={t("library.pick", { name: photo.fileName })}
        aria-pressed={selected}
        onClick={(e) => {
          e.stopPropagation();
          choose(e.shiftKey ? "range" : "toggle");
        }}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        <Icon name="check" />
      </button>
      <span className="name" title={photo.fileName}>
        {photo.fileName}
      </span>
      {list ? (
        <>
          {/* biome-ignore lint/a11y/noStaticElementInteractions: un double-clic sur une étoile n'ouvre pas la photo. */}
          <span className="cell" onDoubleClick={(e) => e.stopPropagation()}>
            {stars}
          </span>
          <span className="cell">
            <Flag photo={photo} />
            <Marks photo={photo} />
          </span>
          <span className="cell wide">{photo.takenAt ? t.date(photo.takenAt) : "–"}</span>
          <span className="cell">
            {problem ? <strong className="problem">{problem}</strong> : size}
          </span>
          <span className="cell small">{t.bytes(photo.fileBytes)}</span>
          <span className="cell small">{FORMATS[photo.mediaType] ?? "–"}</span>
          <span className="cell wide">{photo.camera ?? "–"}</span>
        </>
      ) : (
        // biome-ignore lint/a11y/noStaticElementInteractions: un double-clic sur une étoile n'ouvre pas la photo.
        <span className="size" onDoubleClick={(e) => e.stopPropagation()}>
          {problem ? <strong className="problem">{problem}</strong> : <span>{size}</span>}
          {stars}
        </span>
      )}
    </div>
  );
}

/** Colonnes de la liste ; cliquer sur un titre trie, recliquer inverse. */
const COLUMNS: [AssetSort | null, Key, string][] = [
  ["name", "sort.name", "name"],
  ["rating", "sort.rating", ""],
  ["sharpness", "list.marks", ""],
  ["taken", "sort.taken", "wide"],
  ["pixels", "sort.pixels", ""],
  [null, "list.bytes", "small"],
  ["format", "sort.format", "small"],
  ["camera", "sort.camera", "wide"],
];

function Head() {
  const t = useText();
  const { sort, descending } = useSettings().library;
  return (
    <div className="line head">
      <span />
      {COLUMNS.map(([by, key, kind]) =>
        by ? (
          <button
            type="button"
            key={key}
            className={`cell ${kind}`}
            aria-pressed={sort === by}
            title={t("sort.by", { what: t(key) })}
            onClick={() =>
              change("library", { sort: by, descending: sort === by ? !descending : by !== "name" })
            }
          >
            <span>{t(key)}</span>
            {sort === by && (
              <>
                <Icon name={descending ? "down" : "up"} />
                <span className="hidden">
                  {t(descending ? "sort.descending" : "sort.ascending")}
                </span>
              </>
            )}
          </button>
        ) : (
          <span key={key} className={`cell ${kind}`}>
            {t(key)}
          </span>
        ),
      )}
    </div>
  );
}

/** Actions sur les photos choisies, au clic droit. */
export function photoActions(
  t: ReturnType<typeof useText>,
  ids: string[],
  removed: boolean,
): (MenuItem | null)[] {
  const only = ids.length === 1 ? ids[0] : undefined;
  const albums = overview.get()?.collections.filter((c) => c.kind === "manual") ?? [];
  if (removed) return [{ label: t("actions.restore"), icon: "undo", run: () => void restore(ids) }];
  return [
    ...(only
      ? [
          {
            label: t("library.open"),
            icon: "studio" as const,
            hint: "E",
            run: () => openPhoto(only),
          },
          {
            label: t("actions.reveal"),
            icon: "folder" as const,
            run: () => void revealPhoto(only),
          },
          null,
        ]
      : []),
    { label: t("flag.pick"), icon: "picked", hint: "P", run: () => mark(ids, "picked") },
    { label: t("flag.reject"), icon: "rejected", hint: "X", run: () => mark(ids, "rejected") },
    { label: t("flag.unmark"), icon: "unmarked", hint: "U", run: () => mark(ids, "unmarked") },
    ...(albums.length > 0 ? [null] : []),
    ...albums.slice(0, 8).map((a) => ({
      label: t("actions.to_album", { name: a.name }),
      icon: "album" as const,
      run: () => inAlbum(ids, a, true),
    })),
    null,
    {
      label: t("actions.paste"),
      icon: "paste",
      disabled: !copied.get(),
      run: () => pasting.set(true),
    },
    { label: t("actions.nobody"), icon: "shield", run: () => void nobodyOn(ids) },
    { label: t("actions.search_people"), icon: "people", run: () => void search(ids) },
    null,
    { label: t("actions.batch"), icon: "flows", run: () => go("flows") },
    { label: t("actions.analyze"), icon: "analyze", run: () => void analyze(ids) },
    { label: t("actions.relink"), icon: "relink", run: () => void searchOriginals(ids) },
    null,
    {
      label: t("actions.remove"),
      icon: "trash",
      hint: t("keys.delete_key"),
      danger: true,
      run: () => void remove(ids),
    },
  ];
}

export function Photos({ removed }: { removed: boolean }) {
  const t = useText();
  const { items, total, loaded, key } = useStore(listing);
  const chosen = useStore(selection);
  const at = useStore(focus);
  const { layout, tileSize } = useSettings().library;
  const list = layout === "list";
  const view = useWindow(total, list ? null : WIDTHS[tileSize], key);
  const [menu, setMenu] = useState<Spot | null>(null);
  const dragging = useStore(drag);

  // biome-ignore lint/correctness/useExhaustiveDependencies: `items` : une page a pu manquer.
  useEffect(() => {
    if (view.to > view.from) need(view.from, view.to);
  }, [view.from, view.to, items]);

  // Un bouton qui disparaît (« Annuler » d'un message) laisse le clavier sans personne.
  const { box } = view;
  useEffect(() => {
    if (!box) return;
    const adopt = (e: globalThis.KeyboardEvent) => {
      const nobody =
        e.target === document.body ||
        (e.target instanceof HTMLElement && e.target.matches("main.screen"));
      if (!nobody || e.key === "Tab") return;
      e.stopImmediatePropagation();
      box.focus({ preventScroll: true });
      if (!box.dispatchEvent(new globalThis.KeyboardEvent("keydown", e))) e.preventDefault();
    };
    window.addEventListener("keydown", adopt, true);
    return () => window.removeEventListener("keydown", adopt, true);
  }, [box]);

  const step = (by: number, e: KeyboardEvent) => {
    e.preventDefault();
    const next = Math.min(Math.max(at + by, 0), total - 1);
    if (e.ctrlKey) focus.set(next);
    else void pick(next, e.shiftKey ? "range" : "one").catch(fail);
    const top = Math.floor(next / view.columns) * view.line;
    if (box && top < box.scrollTop) box.scrollTop = top;
    if (box && top + view.line > box.scrollTop + box.clientHeight - GAP)
      box.scrollTop = top + view.line - box.clientHeight + GAP * 2;
  };

  const onKey = (e: KeyboardEvent) => {
    const across = list ? 0 : 1;
    const page = view.columns * Math.max(1, Math.floor((box?.clientHeight ?? 0) / view.line));
    const moves: Record<string, number> = {
      ArrowRight: across,
      ArrowLeft: -across,
      ArrowDown: view.columns,
      ArrowUp: -view.columns,
      PageDown: page,
      PageUp: -page,
      Home: -total,
      End: total,
    };
    const by = moves[e.key];
    const ids = [...chosen];
    if (by !== undefined) step(by, e);
    else if (e.key === " ") {
      e.preventDefault();
      void pick(at, "toggle").catch(fail);
    } else if (e.key === "Enter") {
      const id = items.get(at)?.assetId;
      if (id) openPhoto(id);
    } else if (e.key === "a" && e.ctrlKey) {
      e.preventDefault();
      void selectAll();
    } else if (e.key === "Escape") selectNone();
    else if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) {
      e.preventDefault();
      const r = document.querySelector(".grid [data-focused='true']")?.getBoundingClientRect();
      if (r && ids.length > 0) setMenu({ x: r.left + 24, y: r.top + 24 });
    } else if (!e.ctrlKey && !e.altKey && !removed) {
      const flag = { p: "picked", x: "rejected", u: "unmarked" }[e.key.toLowerCase()];
      if (/^[0-5]$/.test(e.key)) withSelection((ids) => rate(ids, Number(e.key)));
      else if (flag) withSelection((ids) => mark(ids, flag as "picked" | "rejected" | "unmarked"));
      else if (e.key === "Delete") withSelection((ids) => void remove(ids));
    }
  };

  const focused = items.get(at);
  const shown: number[] = [];
  for (let i = view.from; i < view.to; i++) shown.push(i);
  return (
    <>
      {list && <Head />}
      <div
        className="grid"
        ref={view.setBox}
        role="listbox"
        tabIndex={0}
        aria-label={t("library.grid")}
        aria-multiselectable="true"
        aria-busy={!loaded}
        aria-activedescendant={focused ? `photo-${focused.assetId}` : undefined}
        data-list={list}
        data-dragging={dragging !== null}
        onKeyDown={onKey}
        // Le clavier reste à la grille : une vignette peut disparaître avec le focus.
        onClick={() => box?.focus({ preventScroll: true })}
      >
        {!loaded && (
          <div className="skeletons" aria-hidden="true">
            {[...Array(12).keys()].map((i) => (
              <i key={i} />
            ))}
          </div>
        )}
        <div role="presentation" style={{ height: view.full }}>
          {shown.map((index) => {
            const photo = items.get(index);
            const x = (index % view.columns) * (view.width + GAP);
            const y = Math.floor(index / view.columns) * view.line;
            const style = {
              transform: `translate(${x}px, ${y}px)`,
              width: view.width,
              height: view.height,
            };
            if (!photo) return <i key={index} className="blank" style={style} />;
            return (
              <Item
                key={photo.assetId}
                photo={photo}
                index={index}
                total={total}
                list={list}
                selected={chosen.has(photo.assetId)}
                focused={index === at}
                style={style}
                onMenu={setMenu}
              />
            );
          })}
        </div>
      </div>
      {menu && (
        <Menu
          label={t("actions.title")}
          at={menu}
          items={photoActions(t, [...chosen], removed)}
          onClose={() => {
            setMenu(null);
            box?.focus({ preventScroll: true });
          }}
        />
      )}
      {dragging && (
        <span
          className="ghost"
          style={{ transform: `translate(${dragging.x + 14}px, ${dragging.y + 10}px)` }}
        >
          <Icon name="album" />
          {t.count("library.count", dragging.ids.length)}
        </span>
      )}
    </>
  );
}
