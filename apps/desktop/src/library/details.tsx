/** Ce que l'on sait des photos choisies, et ce que l'on peut en faire. */

import type { SelectionDetail } from "@teraphoto/contracts";
import { type KeyboardEvent, useEffect, useState } from "react";
import { call } from "../api.ts";
import { analyze, searchOriginals } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import {
  cleanName,
  createAlbum,
  inAlbum,
  inProject,
  listing,
  mark,
  overview,
  projects,
  purge,
  rate,
  remove,
  restore,
  revealPhoto,
  revision,
  selectAll,
  selection,
  selectNone,
  tag,
  untag,
  write,
} from "../library.ts";
import { go, openPhoto } from "../nav.ts";
import { EnlargePanel } from "../panels/enlarge.tsx";
import { ExportPanel } from "../panels/export.tsx";
import { PastePanel } from "../panels/paste.tsx";
import { SheetPanel } from "../panels/sheet.tsx";
import { SpreadPanel } from "../panels/spread.tsx";
import { useSettings } from "../settings.ts";
import { useStore, value } from "../store.ts";
import {
  Button,
  Confirm,
  Flags,
  IconButton,
  MenuButton,
  NameField,
  Segments,
  Stars,
  Thumb,
  usePhoto,
} from "../ui.tsx";
import { FORMATS, SIGNALS } from "./grid.tsx";
import { LegendCard } from "./legend.tsx";
import { survey } from "./survey.tsx";

/** Point commun des photos choisies, relu à chaque changement. */
export function useDescription(ids: string[]): SelectionDetail | null {
  const at = useStore(revision);
  const [found, setFound] = useState<{ key: string; detail: SelectionDetail } | null>(null);
  const key = ids.join();
  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` résume les photos choisies.
  useEffect(() => {
    if (ids.length === 0) return;
    let current = true;
    const timer = setTimeout(() => {
      call("asset.describe", { assetIds: ids })
        .then((detail) => current && setFound({ key, detail }))
        .catch(() => {});
    }, 60);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [key, at]);
  return found?.key === key ? found.detail : null;
}

function Tags({ ids, detail }: { ids: string[]; detail: SelectionDetail | null }) {
  const t = useText();
  const known = useStore(overview)?.tags ?? [];
  const [text, setText] = useState("");
  const add = () => {
    const name = cleanName(text);
    setText("");
    if (name) tag(ids, name);
  };
  return (
    <section className="block">
      <h3>{t("browse.tags")}</h3>
      {(detail?.tags.length ?? 0) > 0 && (
        <ul className="chips">
          {detail?.tags.map((x) => (
            <li key={x.tagId} className="pill" data-part={x.count < ids.length}>
              <Icon name="tag" />
              <span className="ellipsis">{x.name}</span>
              {x.count < ids.length && <small>{x.count}</small>}
              <button
                type="button"
                aria-label={t("details.untag", { name: x.name })}
                title={t("details.untag", { name: x.name })}
                onClick={() => untag(ids, x.tagId, x.name)}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
      )}
      <input
        className="input"
        list="known-tags"
        aria-label={t("details.add_tag")}
        placeholder={t("details.add_tag")}
        value={text}
        maxLength={120}
        data-id="add-tag"
        onChange={(e) => setText(e.target.value)}
        onBlur={add}
        onKeyDown={(e: KeyboardEvent) => {
          if (e.key === "Enter") add();
          if (e.key === "Escape") setText("");
        }}
      />
      <datalist id="known-tags">
        {known.map((x) => (
          <option key={x.tagId} value={x.name} />
        ))}
      </datalist>
    </section>
  );
}

function Albums({ ids, detail }: { ids: string[]; detail: SelectionDetail | null }) {
  const t = useText();
  const albums = (useStore(overview)?.collections ?? []).filter((c) => c.kind === "manual");
  const all = useStore(projects);
  const [naming, setNaming] = useState(false);
  const count = (list: { count: number }[] | undefined, at: number) => list?.[at]?.count ?? 0;
  const inside = albums.flatMap((album) => {
    const at = detail?.collections.findIndex((c) => c.collectionId === album.collectionId) ?? -1;
    return at < 0 ? [] : [{ album, n: count(detail?.collections, at) }];
  });
  const within = all.flatMap((project) => {
    const at = detail?.projects.findIndex((p) => p.projectId === project.projectId) ?? -1;
    return at < 0 ? [] : [{ project, n: count(detail?.projects, at) }];
  });
  const full = new Set(inside.filter((i) => i.n === ids.length).map((i) => i.album.collectionId));
  const whole = new Set(within.filter((i) => i.n === ids.length).map((i) => i.project.projectId));
  return (
    <section className="block">
      <h3>{t("details.places")}</h3>
      {inside.length + within.length > 0 && (
        <ul className="chips">
          {[
            ...inside.map(({ album, n }) => ({
              id: album.collectionId,
              icon: "album" as const,
              name: album.name,
              n,
              out: () => inAlbum(ids, album, false),
            })),
            ...within.map(({ project, n }) => ({
              id: project.projectId,
              icon: "project" as const,
              name: project.name,
              n,
              out: () => inProject(ids, project, false),
            })),
          ].map((x) => (
            <li key={x.id} className="pill" data-part={x.n < ids.length}>
              <Icon name={x.icon} />
              <span className="ellipsis">{x.name}</span>
              {x.n < ids.length && <small>{x.n}</small>}
              <button
                type="button"
                aria-label={t("details.take_out", { name: x.name })}
                title={t("details.take_out", { name: x.name })}
                onClick={x.out}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {naming ? (
        <NameField
          label={t("browse.album_name")}
          onDone={(text) => {
            setNaming(false);
            const name = cleanName(text ?? "");
            if (name) void createAlbum(name, null, ids);
          }}
        />
      ) : (
        <MenuButton
          label={t("details.add_to")}
          icon="plus"
          id="add-to"
          items={[
            ...albums.map((a) => ({
              label: a.name,
              icon: "album" as const,
              checked: full.has(a.collectionId),
              run: () => inAlbum(ids, a, !full.has(a.collectionId)),
            })),
            ...all.map((p) => ({
              label: t("details.project", { name: p.name }),
              icon: "project" as const,
              checked: whole.has(p.projectId),
              run: () => inProject(ids, p, !whole.has(p.projectId)),
            })),
            ...(albums.length + all.length > 0 ? [null] : []),
            {
              label: t("browse.new_album"),
              icon: "plus" as const,
              run: () => setNaming(true),
            },
          ]}
        >
          {t("details.add_to")}
        </MenuButton>
      )}
    </section>
  );
}

function Note({ ids, detail }: { ids: string[]; detail: SelectionDetail | null }) {
  const t = useText();
  const saved = detail?.note ?? "";
  const [text, setText] = useState(saved);
  // biome-ignore lint/correctness/useExhaustiveDependencies: la note lue remplace la précédente.
  useEffect(() => setText(saved), [saved, detail === null]);
  const mixed = detail !== null && detail.note === null;
  return (
    <section className="block">
      <h3>{t("details.note")}</h3>
      <textarea
        className="input"
        rows={2}
        aria-label={t("details.note")}
        placeholder={t(mixed ? "details.note_mixed" : "details.note_hint")}
        value={text}
        maxLength={4000}
        data-id="note"
        onChange={(e) => setText(e.target.value)}
        onBlur={() => detail && text !== saved && write(ids, text)}
        onKeyDown={(e) => {
          if (e.key === "Escape") setText(saved);
        }}
      />
    </section>
  );
}

const PERCENT = (n: number) => `${Math.round(n * 100)}\u00a0%`;

/** Mesures réelles du moteur ; en mode Expert, avec leurs valeurs. */
export function Facts({ assetId }: { assetId: string }) {
  const t = useText();
  const photo = usePhoto(assetId);
  const expert = useSettings().display.detail === "expert";
  if (!photo) return null;
  const { summary, analysis, places } = photo;
  return (
    <section className="block">
      <h3>{t("studio.info")}</h3>
      {summary.signals.map((s) => (
        <p key={s} className="advice">
          <Icon name={s} />
          <span>
            <strong>{t(SIGNALS[s])}</strong> {t(`signal.${s}_text` as Key)}
          </span>
        </p>
      ))}
      <dl className="facts">
        <dt>{t("studio.size")}</dt>
        <dd>{t.pixels(summary.size)}</dd>
        {summary.enlargedTo && (
          <>
            <dt>{t("studio.result")}</dt>
            <dd>{t.pixels(summary.enlargedTo)}</dd>
          </>
        )}
        <dt>{t("studio.file")}</dt>
        <dd>
          {FORMATS[summary.mediaType] ?? summary.mediaType}, {t.bytes(summary.fileBytes)}
        </dd>
        {summary.takenAt && (
          <>
            <dt>{t("sort.taken")}</dt>
            <dd>{t.date(summary.takenAt)}</dd>
          </>
        )}
        {summary.camera && (
          <>
            <dt>{t("sort.camera")}</dt>
            <dd>{summary.camera}</dd>
          </>
        )}
        <dt>{t("sort.imported")}</dt>
        <dd>{t.date(summary.importedAt)}</dd>
        <dt>{t(places.length > 1 ? "details.folders" : "export.folder")}</dt>
        <dd>
          {places.map((p, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: deux dossiers peuvent porter le même nom.
            <span key={i} className="where" data-lost={!p.available}>
              {p.folderName}
            </span>
          ))}
        </dd>
        {expert && analysis && (
          <>
            <dt>{t("sort.sharpness")}</dt>
            <dd>
              {analysis.sharpness == null ? t("details.no_edge") : PERCENT(analysis.sharpness)}
            </dd>
            <dt>{t("details.brightness")}</dt>
            <dd>{PERCENT(analysis.brightness)}</dd>
            <dt>{t("details.black")}</dt>
            <dd>{PERCENT(analysis.black)}</dd>
            <dt>{t("details.white")}</dt>
            <dd>{PERCENT(analysis.white)}</dd>
          </>
        )}
        {expert && (
          <>
            <dt>{t("details.hash")}</dt>
            <dd className="mono">{photo.sha256.slice(0, 16)}…</dd>
          </>
        )}
      </dl>
      {!analysis && summary.status === "available" && (
        <Button icon="analyze" hue="sort" onClick={() => void analyze([assetId])}>
          {t("actions.analyze")}
        </Button>
      )}
    </section>
  );
}

/** Original absent ou modifié : dire quoi faire. */
function Lost({ assetId }: { assetId: string }) {
  const t = useText();
  const photo = usePhoto(assetId);
  if (!photo || photo.summary.status === "available") return null;
  const missing = photo.summary.status === "missing";
  return (
    <div className="advice bad">
      <Icon name="warning" />
      <div>
        <strong>{t(missing ? "library.missing" : "library.changed")}</strong>
        <p>{t(missing ? "details.missing_text" : "details.changed_text")}</p>
        <Button
          icon="relink"
          hue="sort"
          id="relink-one"
          onClick={() => void searchOriginals([assetId])}
        >
          {t("actions.relink")}
        </Button>
      </div>
    </div>
  );
}

function One({ assetId, removed }: { assetId: string; removed: boolean }) {
  const t = useText();
  const name = usePhoto(assetId)?.summary.fileName ?? "…";
  return (
    <>
      <button
        type="button"
        className="one-photo"
        aria-label={t("library.open")}
        title={t("library.open")}
        onClick={() => openPhoto(assetId)}
        disabled={removed}
      >
        <Thumb key={assetId} assetId={assetId} />
      </button>
      <h2 className="ellipsis" title={name}>
        {name}
      </h2>
      {!removed && (
        <div className="row pack">
          <Button
            kind="primary"
            hue="upscale"
            icon="studio"
            id="open-studio"
            onClick={() => openPhoto(assetId)}
          >
            {t("library.open")}
          </Button>
          <IconButton
            label={t("actions.reveal")}
            icon="folder"
            id="reveal"
            onClick={() => void revealPhoto(assetId)}
          />
        </div>
      )}
    </>
  );
}

/** Pile des premières photos choisies. */
function Pile({ ids }: { ids: string[] }) {
  return (
    <div className="pile" aria-hidden="true">
      {ids.slice(0, 5).map((id, i) => (
        <span key={id} style={{ rotate: `${(i - Math.min(ids.length, 5) / 2 + 0.5) * 7}deg` }}>
          <Thumb assetId={id} />
        </span>
      ))}
    </div>
  );
}

type Panel = "sort" | "style" | "enlarge" | "export" | "sheet";
const panel = value<Panel>("sort");

export function Details({ removed }: { removed: boolean }) {
  const t = useText();
  const ids = [...useStore(selection)];
  const shown = useStore(panel);
  const { items } = useStore(listing);
  const [asking, setAsking] = useState(false);
  const detail = useDescription(ids);
  const only = ids.length === 1 ? ids[0] : undefined;
  const many = ids.length > 1;
  // La grille sait déjà la note : pas d'attente après une touche.
  const quick = only ? [...items.values()].find((a) => a.assetId === only) : undefined;
  const rating = quick ? quick.rating : (detail?.rating ?? null);
  const flag = quick ? quick.flag : (detail?.flag ?? null);
  return (
    <aside className="side" data-picked={ids.length > 0} aria-label={t("details.title")}>
      <header className="side-head">
        <div className="row">
          <p data-id="selected-count" className="title">
            {t.count("library.selected", ids.length)}
          </p>
          <span className="spring" />
          <Button kind="quiet" id="select-all" onClick={() => void selectAll()}>
            {t("library.select_all")}
          </Button>
          <IconButton
            label={t("library.select_none")}
            icon="close"
            disabled={ids.length === 0}
            onClick={selectNone}
          />
        </div>
        {many && !removed && (
          <Segments<Panel>
            label={t("studio.tools")}
            id="panel"
            value={shown}
            onChange={panel.set}
            options={[
              { value: "sort", label: t("details.sort"), icon: "star", hue: "analyze" },
              { value: "style", label: t("spread.title"), icon: "develop", hue: "sort" },
              { value: "enlarge", label: t("enlarge.title"), icon: "upscale", hue: "upscale" },
              { value: "export", label: t("export.title"), icon: "export", hue: "export" },
              { value: "sheet", label: t("sheet.short"), icon: "library", hue: "export" },
            ]}
          />
        )}
      </header>
      <div className="side-body" key={`${Math.min(ids.length, 2)}-${many ? shown : ""}`}>
        {!removed && <PastePanel ids={ids} />}
        {ids.length === 0 && (
          <div className="hint">
            <span className="empty-icon">
              <Icon name="pointer" />
            </span>
            <strong>{t("library.none")}</strong>
            <p className="note">{t("library.none_text")}</p>
          </div>
        )}
        {many && !removed && shown === "style" && <SpreadPanel ids={ids} />}
        {many && !removed && shown === "enlarge" && (
          <EnlargePanel assetIds={ids} onStarted={() => go("jobs")} />
        )}
        {many && !removed && shown === "export" && <ExportPanel artifactIds={[]} assetIds={ids} />}
        {many && !removed && shown === "sheet" && <SheetPanel assetIds={ids} />}
        {ids.length > 0 && (removed || !many || shown === "sort") && (
          <div className="panel details" data-id="details">
            {only && <One assetId={only} removed={removed} />}
            {many && <Pile ids={ids} />}
            {many && detail && <p className="note">{t.bytes(detail.totalBytes)}</p>}
            {removed ? (
              <>
                <p className="note">{t("details.removed_text")}</p>
                <Button icon="undo" id="restore" onClick={() => void restore(ids)}>
                  {t("actions.restore")}
                </Button>
                <Button kind="danger" icon="trash" id="purge" onClick={() => setAsking(true)}>
                  {t("actions.purge")}
                </Button>
              </>
            ) : (
              <>
                {only && <Lost assetId={only} />}
                {many && ids.length <= 4 && (
                  <Button icon="compare" id="survey" onClick={() => survey.set(ids)}>
                    {t("survey.open")}
                  </Button>
                )}
                <div className="judge">
                  <Stars value={rating} onChange={(n) => rate(ids, n)} />
                  <Flags value={flag} hints onChange={(f) => mark(ids, f)} />
                </div>
                <Tags ids={ids} detail={detail} />
                <Albums ids={ids} detail={detail} />
                <Note key={ids.join()} ids={ids} detail={detail} />
                {only && <Facts assetId={only} />}
                {only && <LegendCard assetId={only} />}
                <Button kind="quiet" icon="trash" id="remove" onClick={() => void remove(ids)}>
                  {t("actions.remove")}
                </Button>
              </>
            )}
          </div>
        )}
      </div>
      {asking && (
        <Confirm
          title={t.count("purge.title", ids.length)}
          text={t("purge.text")}
          action={t("actions.purge")}
          onConfirm={() => void purge(ids)}
          onClose={() => setAsking(false)}
        />
      )}
    </aside>
  );
}
