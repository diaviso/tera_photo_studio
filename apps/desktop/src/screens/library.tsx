import type { AssetSummary } from "@teraphoto/contracts";
import { type KeyboardEvent, type MouseEvent, useEffect, useRef, useState } from "react";
import {
  everyPhoto,
  fail,
  go,
  importFrom,
  jobs,
  morePhotos,
  opened,
  openPhoto,
  photos,
  progress,
  selection,
} from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon, type IconName, Logo } from "../icons.tsx";
import { isOver, status } from "../model.ts";
import { EnlargePanel } from "../panels/enlarge.tsx";
import { type TileSize, tileSize } from "../settings.ts";
import { useStore } from "../store.ts";
import { Bar, Button, Segments, Thumb, usePhoto } from "../ui.tsx";

const WIDTHS: Record<TileSize, number> = { small: 148, medium: 204, large: 292 };
const GAP = 14;
/** Nom et dimensions sous la vignette. */
const CAPTION = 52;

/** Seules les lignes visibles existent à l'écran : dix mille photos restent fluides. */
function useWindow(count: number, wanted: number) {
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
  const columns = Math.max(1, Math.floor((area.width + GAP) / (wanted + GAP)));
  // Les vignettes se partagent toute la largeur : aucun vide à droite.
  const width = Math.max(0, (area.width - GAP * (columns - 1)) / columns);
  const height = (width * 2) / 3 + CAPTION;
  const line = height + GAP;
  const first = Math.max(0, Math.floor(area.top / line) - 1);
  const lines = Math.ceil(area.height / line) + 3;
  return {
    box,
    setBox,
    columns,
    width,
    height,
    line,
    from: first * columns,
    to: area.width ? Math.min(count, (first + lines) * columns) : 0,
    full: Math.ceil(count / columns) * line,
  };
}

function Tile(props: {
  photo: AssetSummary;
  index: number;
  total: number;
  selected: boolean;
  focused: boolean;
  style: { transform: string; width: number; height: number };
  onPick: (e: MouseEvent) => void;
  onToggle: () => void;
}) {
  const t = useText();
  const { photo } = props;
  const isOpened = useStore(opened) === photo.assetId;
  const steps = useStore(progress);
  const job = useStore(jobs).find((j) => j.assetId === photo.assetId && !isOver(j));
  const problem = photo.status === "available" ? null : t(`library.${photo.status}`);
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: le clavier est géré par la grille.
    <div
      role="option"
      id={`photo-${photo.assetId}`}
      className="tile"
      style={props.style}
      aria-selected={props.selected}
      aria-setsize={props.total}
      aria-posinset={props.index + 1}
      tabIndex={-1}
      data-focused={props.focused}
      onClick={props.onPick}
      onDoubleClick={() => openPhoto(photo.assetId)}
    >
      <div className="tile-photo" style={isOpened ? { viewTransitionName: "photo" } : undefined}>
        <Thumb assetId={photo.assetId} />
        {photo.enlargedTo && !job && (
          <span
            className="chip"
            title={t("library.enlarged", { size: t.pixels(photo.enlargedTo) })}
          >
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
      <button
        type="button"
        className="tick"
        tabIndex={-1}
        aria-label={t("library.pick", { name: photo.fileName })}
        aria-pressed={props.selected}
        onClick={(e) => {
          e.stopPropagation();
          props.onToggle();
        }}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        <Icon name="check" />
      </button>
      <span className="name" title={photo.fileName}>
        {photo.fileName}
      </span>
      <span className="size">
        {problem ? (
          <strong className="problem">{problem}</strong>
        ) : (
          `${photo.size.width} × ${photo.size.height}`
        )}
      </span>
    </div>
  );
}

const STEPS: { hue: "import" | "upscale" | "export"; icon: IconName; title: Key; text: Key }[] = [
  { hue: "import", icon: "import", title: "welcome.import", text: "welcome.import_text" },
  { hue: "upscale", icon: "upscale", title: "enlarge.title", text: "welcome.enlarge_text" },
  { hue: "export", icon: "export", title: "export.title", text: "welcome.export_text" },
];

/** Premier écran : ce que l'application fait, et par où commencer. */
function Welcome() {
  const t = useText();
  return (
    <div className="welcome">
      <div className="aurora" aria-hidden="true" />
      <Logo />
      <h1>{t("library.empty")}</h1>
      <p className="lead">{t("library.empty_text")}</p>
      <div className="dropzone">
        <span className="badge-icon large" data-hue="import">
          <Icon name="import" />
        </span>
        <strong>{t("welcome.drop")}</strong>
        <span className="muted">{t("welcome.or")}</span>
        <div className="row">
          <Button
            kind="primary"
            hue="import"
            icon="import"
            id="import"
            onClick={() => importFrom("import_files")}
          >
            {t("library.import")}
          </Button>
          <Button icon="folder" onClick={() => importFrom("import_folder")}>
            {t("library.import_folder")}
          </Button>
        </div>
      </div>
      <ol className="how" aria-label={t("welcome.steps")}>
        {STEPS.map((s) => (
          <li key={s.hue} data-hue={s.hue}>
            <span className="badge-icon">
              <Icon name={s.icon} />
            </span>
            <strong>{t(s.title)}</strong>
            <span className="muted">{t(s.text)}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

function OnePhoto({ assetId }: { assetId: string }) {
  const t = useText();
  const summary = usePhoto(assetId)?.summary;
  const latest = useStore(photos).items.find((p) => p.assetId === assetId)?.enlargedTo;
  return (
    <section className="panel one">
      <div className="one-photo">
        <Thumb key={assetId} assetId={assetId} />
      </div>
      <h2 className="ellipsis">{summary?.fileName ?? "…"}</h2>
      {summary && (
        <dl className="facts">
          <dt>{t("studio.size")}</dt>
          <dd>{t.pixels(summary.size)}</dd>
          <dt>{t("studio.file")}</dt>
          <dd>{t.bytes(summary.fileBytes)}</dd>
          {latest && (
            <>
              <dt>{t("studio.result")}</dt>
              <dd>{t.pixels(latest)}</dd>
            </>
          )}
        </dl>
      )}
      <Button kind="primary" icon="studio" id="open-studio" onClick={() => openPhoto(assetId)}>
        {t("library.open")}
      </Button>
    </section>
  );
}

export function Library() {
  const t = useText();
  const { items, total, loaded } = useStore(photos);
  const chosen = useStore(selection);
  const size = useStore(tileSize);
  const importing = useStore(jobs).find((j) => j.kind === "import" && !isOver(j));
  const steps = useStore(progress);
  const view = useWindow(items.length, WIDTHS[size]);
  const [focus, setFocus] = useState(0);
  const anchor = useRef(0);

  useEffect(() => {
    if (view.to > items.length - view.columns * 4 && items.length < total) void morePhotos();
  }, [view.to, view.columns, items.length, total]);

  const range = (a: number, b: number) =>
    items.slice(Math.min(a, b), Math.max(a, b) + 1).map((p) => p.assetId);

  const pick = (index: number, mode: "one" | "toggle" | "range") => {
    const id = items[index]?.assetId;
    if (!id) return;
    setFocus(index);
    if (mode === "range") {
      selection.set(new Set(range(anchor.current, index)));
      return;
    }
    anchor.current = index;
    if (mode === "one") {
      selection.set(new Set([id]));
      return;
    }
    selection.update((all) => {
      const next = new Set(all);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  };

  const selectAll = () => {
    everyPhoto()
      .then((ids) => selection.set(new Set(ids)))
      .catch(fail);
  };

  const onKey = (e: KeyboardEvent) => {
    const moves: Record<string, number> = {
      ArrowRight: 1,
      ArrowLeft: -1,
      ArrowDown: view.columns,
      ArrowUp: -view.columns,
      PageDown: view.columns * 4,
      PageUp: -view.columns * 4,
      Home: -items.length,
      End: items.length,
    };
    const by = moves[e.key];
    if (by !== undefined) {
      e.preventDefault();
      const next = Math.min(Math.max(focus + by, 0), items.length - 1);
      if (e.ctrlKey) setFocus(next);
      else pick(next, e.shiftKey ? "range" : "one");
      const top = Math.floor(next / view.columns) * view.line;
      const { box } = view;
      if (box && top < box.scrollTop) box.scrollTop = top;
      if (box && top + view.line > box.scrollTop + box.clientHeight - GAP)
        box.scrollTop = top + view.line - box.clientHeight + GAP * 2;
    } else if (e.key === " ") {
      e.preventDefault();
      pick(focus, "toggle");
    } else if (e.key === "Enter") {
      const id = items[focus]?.assetId;
      if (id) openPhoto(id);
    } else if (e.key === "a" && e.ctrlKey) {
      e.preventDefault();
      selectAll();
    } else if (e.key === "Escape") {
      selection.set(new Set());
    }
  };

  if (loaded && total === 0 && !importing) return <Welcome />;

  const ids = [...chosen];
  const only = ids.length === 1 ? ids[0] : undefined;
  const focused = items[focus];
  const adding = importing && status({ id: importing.jobId, jobs: [importing] }, steps);
  return (
    <div className="with-panel">
      <div className="main">
        <header className="toolbar">
          <h1>{t("nav.library")}</h1>
          <span className="muted" data-id="photo-count">
            {t.count("library.count", total)}
          </span>
          <span className="spring" />
          <Segments<TileSize>
            label={t("library.tiles")}
            compact
            value={size}
            onChange={tileSize.set}
            options={[
              { value: "small", label: t("library.small"), icon: "tilesSmall" },
              { value: "medium", label: t("library.medium"), icon: "tilesMedium" },
              { value: "large", label: t("library.large"), icon: "tilesLarge" },
            ]}
          />
          <div className="row">
            <Button icon="folder" onClick={() => importFrom("import_folder")}>
              {t("library.import_folder")}
            </Button>
            <Button
              kind="primary"
              hue="import"
              icon="import"
              id="import"
              onClick={() => importFrom("import_files")}
            >
              {t("library.import")}
            </Button>
          </div>
        </header>
        {adding && (
          <div className="adding" data-hue="import" role="status">
            <Bar part={adding.part} label={t("library.adding")} />
            <p className="note">
              {t("library.adding")}
              {adding.total > 1 &&
                ` · ${t("jobs.progress", { done: adding.over, total: adding.total })}`}
            </p>
          </div>
        )}
        <div
          className="grid"
          ref={view.setBox}
          role="listbox"
          tabIndex={0}
          aria-label={t("library.grid")}
          aria-multiselectable="true"
          aria-busy={!loaded}
          aria-activedescendant={focused ? `photo-${focused.assetId}` : undefined}
          onKeyDown={onKey}
        >
          {!loaded && (
            <div className="skeletons" aria-hidden="true">
              {[...Array(12).keys()].map((i) => (
                <i key={i} />
              ))}
            </div>
          )}
          <div role="presentation" style={{ height: view.full }}>
            {items.slice(view.from, view.to).map((photo, i) => {
              const index = view.from + i;
              const x = (index % view.columns) * (view.width + GAP);
              const y = Math.floor(index / view.columns) * view.line;
              return (
                <Tile
                  key={photo.assetId}
                  photo={photo}
                  index={index}
                  total={total}
                  selected={chosen.has(photo.assetId)}
                  focused={index === focus}
                  style={{
                    transform: `translate(${x}px, ${y}px)`,
                    width: view.width,
                    height: view.height,
                  }}
                  onPick={(e) => pick(index, e.shiftKey ? "range" : e.ctrlKey ? "toggle" : "one")}
                  onToggle={() => pick(index, "toggle")}
                />
              );
            })}
          </div>
        </div>
      </div>
      <aside className="side" data-picked={ids.length > 0}>
        <header className="side-head">
          <p data-id="selected-count" className="title">
            {t.count("library.selected", ids.length)}
          </p>
          <div className="row">
            <Button onClick={selectAll}>{t("library.select_all")}</Button>
            <Button onClick={() => selection.set(new Set())} disabled={ids.length === 0}>
              {t("library.select_none")}
            </Button>
          </div>
        </header>
        <div className="side-body" key={Math.min(ids.length, 2)}>
          {only && <OnePhoto assetId={only} />}
          {ids.length > 1 && <EnlargePanel assetIds={ids} onStarted={() => go("jobs")} />}
          {ids.length === 0 && (
            <div className="hint">
              <span className="empty-icon">
                <Icon name="pointer" />
              </span>
              <strong>{t("library.none")}</strong>
              <p className="note">{t("library.none_text")}</p>
            </div>
          )}
        </div>
      </aside>
    </div>
  );
}
