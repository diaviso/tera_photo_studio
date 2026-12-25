import type { LibraryOverview } from "@teraphoto/contracts";
import { importFrom, jobs, progress, searchOriginals } from "../data.ts";
import { type Key, type Translate, useText } from "../i18n.ts";
import { Icon, type IconName, Logo } from "../icons.tsx";
import { Browse } from "../library/browse.tsx";
import { Details } from "../library/details.tsx";
import { Arrangement, FilterButton, Filters, Search } from "../library/filters.tsx";
import { Photos } from "../library/grid.tsx";
import { Groups } from "../library/groups.tsx";
import { Scenes } from "../library/scenes.tsx";
import { Survey, survey } from "../library/survey.tsx";
import {
  groups,
  listing,
  narrowed,
  overview,
  projects,
  type Query,
  query,
  selectAll,
  selection,
  show,
  visit,
} from "../library.ts";
import { isOver, status } from "../model.ts";
import { kept, sceneCount } from "../nav.ts";
import { nobodyOn } from "../retouch/session.ts";
import { useStore } from "../store.ts";
import { Bar, Button, Empty, type Hue, IconButton } from "../ui.tsx";

/** `null` : selon la place disponible. */
const browsing = kept<boolean | null>("browsing", null);

const STEPS: { hue: Hue; icon: IconName; title: Key; text: Key }[] = [
  { hue: "import", icon: "import", title: "welcome.import", text: "welcome.import_text" },
  { hue: "sort", icon: "star", title: "welcome.sort", text: "welcome.sort_text" },
  { hue: "upscale", icon: "upscale", title: "enlarge.title", text: "welcome.enlarge_text" },
  { hue: "export", icon: "export", title: "export.title", text: "welcome.export_text" },
];

/** Bibliothèque vide : ce que l'application fait, et par où commencer. */
function Start() {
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

/** Nom du lieu que l'on regarde. */
function title(t: Translate, q: Query, seen: LibraryOverview | null): string {
  const album = seen?.collections.find((c) => c.collectionId === q.collectionId);
  if (album) return album.name;
  const folder = seen?.folders.find((f) => f.folderId === q.folderId);
  if (folder) return folder.name;
  const tag = seen?.tags.find((x) => x.tagId === q.tagIds[0]);
  if (tag) return tag.name;
  return t(`view.${q.view}` as Key);
}

/** Rien à montrer : dire pourquoi, et comment en sortir. */
function Nothing({ q }: { q: Query }) {
  const t = useText();
  if (narrowed(q))
    return (
      <Empty icon="search" title={t("empty.search")} text={t("empty.search_text")}>
        <Button
          kind="primary"
          onClick={() => show({ text: "", minRating: 0, flags: [], signals: [], mediaType: null })}
        >
          {t("filter.clear")}
        </Button>
      </Empty>
    );
  const text: Key = q.collectionId
    ? "empty.album"
    : q.view === "all"
      ? "empty.project"
      : (`empty.${q.view}` as Key);
  return (
    <Empty icon="library" title={t("empty.title")} text={t(text)}>
      {q.view === "all" && !q.collectionId ? (
        <Button
          kind="primary"
          hue="import"
          icon="import"
          onClick={() => importFrom("import_files")}
        >
          {t("library.import")}
        </Button>
      ) : (
        <Button kind="primary" onClick={() => visit({})}>
          {t("view.all")}
        </Button>
      )}
    </Empty>
  );
}

const WORKING = {
  import: "library.adding",
  analyze: "library.analyzing",
  people: "library.searching",
  relink: "library.relinking",
} as const;

/** Import, analyse ou recherche en cours : visible sans quitter ses photos. */
function Adding() {
  const t = useText();
  const steps = useStore(progress);
  const job = useStore(jobs).findLast((j) => j.kind in WORKING && !isOver(j));
  if (!job) return null;
  const now = status({ id: job.jobId, jobs: [job] }, steps);
  const label = t(WORKING[job.kind as keyof typeof WORKING]);
  return (
    <div className="adding" data-hue={job.kind} role="status">
      <Bar part={now.part} label={label} />
      <p className="note">
        {label}
        {now.total > 1 && ` · ${t("jobs.progress", { done: now.over, total: now.total })}`}
      </p>
    </div>
  );
}

export function Library() {
  const t = useText();
  const { total, loaded } = useStore(listing);
  const q = useStore(query);
  const kind = useStore(groups);
  const seen = useStore(overview);
  const scenes = useStore(sceneCount);
  const project = useStore(projects).find((p) => p.projectId === q.projectId);
  const comparing = useStore(survey).length > 0;
  const open = useStore(browsing);
  const importing = useStore(jobs).some((j) => j.kind === "import" && !isOver(j));

  if (comparing) return <Survey />;
  const nothing = seen && !q.projectId && seen.counts.all + seen.counts.removed === 0;
  if (loaded && nothing && !importing) return <Start />;

  const removed = !kind && q.view === "removed";
  const missing = seen?.counts.missing ?? 0;
  return (
    <div className="library" data-browse={open ?? "auto"} data-groups={kind !== null}>
      <Browse />
      <div className="main">
        <header className="toolbar">
          <IconButton
            label={t("browse.toggle")}
            icon="panel"
            id="browse-toggle"
            onClick={() => {
              const nav = document.querySelector(".browse");
              browsing.set(!nav || getComputedStyle(nav).display === "none");
            }}
          />
          <div className="heading">
            <h1 className="ellipsis" data-id="place">
              {kind ? t(`group.${kind}` as Key) : title(t, q, seen)}
            </h1>
            <span className="muted ellipsis">
              {project && `${project.name} · `}
              {kind ? (
                kind === "scenes" ? (
                  t.count("scene.count", scenes)
                ) : (
                  t.count("groups.count", seen?.counts[kind] ?? 0)
                )
              ) : (
                <span data-id="photo-count">{t.count("library.count", total)}</span>
              )}
            </span>
          </div>
          <span className="spring" />
          {!kind && (
            <>
              <Search />
              <FilterButton />
              <Arrangement />
            </>
          )}
          <IconButton
            label={t("library.import_folder")}
            icon="folder"
            onClick={() => importFrom("import_folder")}
          />
          <Button
            kind="primary"
            hue="import"
            icon="import"
            id="import"
            title={t("library.import")}
            onClick={() => importFrom("import_files")}
          >
            <span className="label">{t("welcome.import")}</span>
          </Button>
        </header>
        {!kind && <Filters />}
        <Adding />
        {!kind && q.view === "missing" && missing > 0 && (
          <div className="advice inline">
            <Icon name="relink" />
            <span>{t("missing.text")}</span>
            <Button hue="sort" id="relink-all" onClick={() => void searchOriginals([])}>
              {t("actions.relink")}
            </Button>
          </div>
        )}
        {!kind && q.view === "nobody_seen" && total > 0 && (
          <div className="advice inline">
            <Icon name="people" />
            <span>{t("nobody.text")}</span>
            <Button
              hue="sort"
              id="nobody-all"
              onClick={() => void selectAll().then(() => nobodyOn([...selection.get()]))}
            >
              {t("nobody.all")}
            </Button>
          </div>
        )}
        {kind === "scenes" ? (
          <Scenes />
        ) : kind ? (
          <Groups key={kind} kind={kind} />
        ) : loaded && total === 0 && !importing ? (
          <Nothing q={q} />
        ) : (
          <Photos removed={removed} />
        )}
      </div>
      {!kind && <Details removed={removed} />}
    </div>
  );
}
