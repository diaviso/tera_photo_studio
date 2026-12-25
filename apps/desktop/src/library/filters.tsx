/** Recherche, critères et tri, au-dessus des photos. */

import type { AssetFlag, AssetSort, LibraryLayout, PhotoSignal } from "@teraphoto/contracts";
import { useEffect, useRef, useState } from "react";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { cleanName, createAlbum, narrowed, query, show, visit } from "../library.ts";
import { change, type TileSize, useSettings } from "../settings.ts";
import { useStore, value } from "../store.ts";
import { Button, IconButton, MenuButton, NameField, Segments, Stars } from "../ui.tsx";
import { FORMATS, SIGNALS } from "./grid.tsx";

export const filtersOpen = value(false);
/** Croît quand Ctrl+F demande le champ. */
export const searchAsked = value(0);

export function Search() {
  const t = useText();
  const q = useStore(query);
  const asked = useStore(searchAsked);
  const box = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(q.text);
  const later = useRef(0);
  // Le champ suit un changement venu d'ailleurs : autre vue, critères effacés.
  useEffect(() => setText(q.text), [q.text]);
  useEffect(() => {
    if (asked > 0) box.current?.select();
  }, [asked]);
  const look = (next: string) => {
    setText(next);
    clearTimeout(later.current);
    later.current = window.setTimeout(() => show({ text: next.slice(0, 200) }), 140);
  };
  return (
    <div className="search">
      <Icon name="search" />
      <input
        ref={box}
        type="search"
        className="input"
        aria-label={t("search.title")}
        placeholder={t("search.title")}
        title={t("search.hint")}
        value={text}
        maxLength={200}
        spellCheck={false}
        data-id="search"
        onChange={(e) => look(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            look("");
            box.current?.blur();
          }
          if (e.key === "Enter" || e.key === "ArrowDown") {
            e.preventDefault();
            document.querySelector<HTMLElement>(".grid")?.focus();
          }
        }}
      />
    </div>
  );
}

function toggled<T>(all: T[], one: T): T[] {
  return all.includes(one) ? all.filter((o) => o !== one) : [...all, one];
}

const FLAGS: [AssetFlag, Key][] = [
  ["picked", "library.picked"],
  ["unmarked", "library.unmarked"],
  ["rejected", "library.rejected"],
];

/** Critères en plus du lieu. Ensemble, ils peuvent devenir un album qui se remplit seul. */
export function Filters() {
  const t = useText();
  const q = useStore(query);
  const open = useStore(filtersOpen);
  const [naming, setNaming] = useState(false);
  const active = narrowed(q);
  if (!open && !active) return null;
  return (
    <div className="filters" data-id="filters">
      <span className="row">
        <span className="muted">{t("filter.rating")}</span>
        <Stars value={q.minRating} onChange={(minRating) => show({ minRating })} />
      </span>
      <fieldset className="chips" aria-label={t("flag.title")}>
        {FLAGS.map(([flag, key]) => (
          <button
            type="button"
            key={flag}
            className="pill"
            aria-pressed={q.flags.includes(flag)}
            data-id={`filter-${flag}`}
            onClick={() => show({ flags: toggled(q.flags, flag) })}
          >
            <Icon name={flag} />
            {t(key)}
          </button>
        ))}
      </fieldset>
      <fieldset className="chips" aria-label={t("filter.signals")}>
        {(Object.keys(SIGNALS) as PhotoSignal[]).map((s) => (
          <button
            type="button"
            key={s}
            className="pill"
            aria-pressed={q.signals.includes(s)}
            data-id={`filter-${s}`}
            onClick={() => show({ signals: toggled(q.signals, s) })}
          >
            <Icon name={s} />
            {t(SIGNALS[s])}
          </button>
        ))}
      </fieldset>
      <fieldset className="chips" aria-label={t("export.format")}>
        {Object.entries(FORMATS).map(([media, name]) => (
          <button
            type="button"
            key={media}
            className="pill"
            aria-pressed={q.mediaType === media}
            onClick={() => show({ mediaType: q.mediaType === media ? null : media })}
          >
            {name}
          </button>
        ))}
      </fieldset>
      <span className="spring" />
      {active &&
        (naming ? (
          <NameField
            label={t("browse.album_name")}
            id="smart-name"
            onDone={(text) => {
              setNaming(false);
              const name = cleanName(text ?? "");
              if (!name) return;
              const { projectId, collectionId, ...rest } = q;
              void createAlbum(name, { ...rest, projectId, collectionId: null }).then(
                (album) => album && visit({ collectionId: album.collectionId }),
              );
            }}
          />
        ) : (
          <div className="row">
            {q.collectionId === null && q.view !== "removed" && (
              <Button icon="smart" id="save-search" onClick={() => setNaming(true)}>
                {t("filter.save")}
              </Button>
            )}
            <Button
              kind="quiet"
              icon="close"
              id="clear-filters"
              onClick={() =>
                show({ text: "", minRating: 0, flags: [], signals: [], mediaType: null })
              }
            >
              {t("filter.clear")}
            </Button>
          </div>
        ))}
    </div>
  );
}

const SORTS: [AssetSort, Key][] = [
  ["imported", "sort.imported"],
  ["taken", "sort.taken"],
  ["name", "sort.name"],
  ["rating", "sort.rating"],
  ["sharpness", "sort.sharpness"],
  ["pixels", "sort.pixels"],
  ["format", "sort.format"],
  ["camera", "sort.camera"],
];

/** Tri, grille ou liste, taille des vignettes. */
export function Arrangement() {
  const t = useText();
  const { sort, descending, layout, tileSize } = useSettings().library;
  const now = SORTS.find(([s]) => s === sort)?.[1] ?? "sort.imported";
  const sizes: [TileSize, Key][] = [
    ["small", "library.small"],
    ["medium", "library.medium"],
    ["large", "library.large"],
  ];
  return (
    <>
      <MenuButton
        label={t("sort.title")}
        icon={descending ? "down" : "up"}
        id="sort"
        items={[
          ...SORTS.map(([by, key]) => ({
            label: t(key),
            checked: by === sort,
            run: () => change("library", { sort: by, descending: by !== "name" }),
          })),
          null,
          {
            label: t(descending ? "sort.ascending" : "sort.descending"),
            icon: descending ? "up" : "down",
            run: () => change("library", { descending: !descending }),
          },
        ]}
      >
        <span className="label">{t(now)}</span>
      </MenuButton>
      <Segments<LibraryLayout>
        label={t("library.layout")}
        compact
        id="layout"
        value={layout}
        onChange={(next) => change("library", { layout: next })}
        options={[
          { value: "grid", label: t("library.as_grid"), icon: "tilesMedium" },
          { value: "list", label: t("library.as_list"), icon: "list" },
        ]}
      />
      {layout === "grid" && (
        <MenuButton
          label={t("library.tiles")}
          id="tiles"
          icon={
            tileSize === "small"
              ? "tilesSmall"
              : tileSize === "large"
                ? "tilesLarge"
                : "tilesMedium"
          }
          items={sizes.map(([size, key]) => ({
            label: t(key),
            checked: size === tileSize,
            run: () => change("library", { tileSize: size }),
          }))}
        />
      )}
    </>
  );
}

export function FilterButton() {
  const t = useText();
  const open = useStore(filtersOpen);
  const active = narrowed(useStore(query));
  return (
    <IconButton
      label={t("filter.title")}
      icon="filter"
      id="filter"
      pressed={open || active}
      onClick={() => filtersOpen.set(!open)}
    />
  );
}
