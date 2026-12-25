/** Colonne de gauche : projet, vues, doublons, albums, dossiers, étiquettes. */

import type {
  Collection,
  DuplicateKind,
  FolderNode,
  LibraryCounts,
  LibraryView,
  Project,
} from "@teraphoto/contracts";
import { type ReactNode, useMemo, useState } from "react";
import { type Key, useText } from "../i18n.ts";
import { Icon, type IconName } from "../icons.tsx";
import {
  archiveProject,
  changeAlbum,
  changeProject,
  cleanName,
  createAlbum,
  createProject,
  EVERYTHING,
  groups,
  overview,
  projects,
  type Query,
  query,
  removeAlbum,
  show,
  visit,
  visitGroups,
} from "../library.ts";
import { kept } from "../nav.ts";
import { useStore } from "../store.ts";
import { IconButton, MenuButton, type MenuItem, NameField } from "../ui.tsx";
import { drag } from "./drag.ts";

export const VIEWS: { view: LibraryView; icon: IconName; count: keyof LibraryCounts }[] = [
  { view: "all", icon: "library", count: "all" },
  { view: "last_import", icon: "clock", count: "lastImport" },
  { view: "picked", icon: "picked", count: "picked" },
  { view: "rejected", icon: "rejected", count: "rejected" },
  { view: "to_check", icon: "analyze", count: "toCheck" },
  { view: "nobody_seen", icon: "people", count: "nobodySeen" },
  { view: "enlarged", icon: "upscale", count: "enlarged" },
  { view: "missing", icon: "warning", count: "missing" },
  { view: "removed", icon: "trash", count: "removed" },
];
/** Absentes tant qu'elles sont vides : rien à y faire. */
const RARE: LibraryView[] = ["nobody_seen", "missing", "removed"];
const DROPS: Partial<Record<LibraryView, string>> = {
  picked: "picked",
  rejected: "rejected",
  removed: "removed",
};

export const GROUPS: { kind: DuplicateKind; count: "similar" | "series" | "copies" }[] = [
  { kind: "similar", count: "similar" },
  { kind: "series", count: "series" },
  { kind: "copies", count: "copies" },
];

/** Vrai si l'on regarde ce lieu, et rien de plus précis. */
function here(q: Query, place: Partial<Query>): boolean {
  const full = { ...EVERYTHING, projectId: q.projectId, ...place };
  return (
    q.view === full.view &&
    q.collectionId === full.collectionId &&
    q.folderId === full.folderId &&
    String(q.tagIds) === String(full.tagIds)
  );
}

function Place(props: {
  icon?: IconName;
  label: string;
  count?: number;
  current: boolean;
  onOpen: () => void;
  drop?: string;
  id?: string;
  tone?: "warning";
  menu?: MenuItem[];
  level?: number;
  /** Flèche d'un dossier qui en contient d'autres. */
  fold?: { open: boolean; toggle: () => void } | null;
}) {
  const t = useText();
  const over = useStore(drag)?.over;
  return (
    <li
      className="place"
      data-current={props.current}
      data-drop={props.drop}
      data-over={props.drop !== undefined && over === props.drop}
      data-tone={props.tone}
      style={{ paddingLeft: (props.level ?? 0) * 14 }}
    >
      {props.fold !== undefined &&
        (props.fold ? (
          <button
            type="button"
            className="fold"
            aria-expanded={props.fold.open}
            aria-label={t("browse.unfold", { name: props.label })}
            onClick={props.fold.toggle}
          >
            <Icon name="open" />
          </button>
        ) : (
          <span className="fold" />
        ))}
      <button
        type="button"
        className="place-open"
        aria-current={props.current ? "true" : undefined}
        title={props.label}
        data-id={props.id}
        onClick={props.onOpen}
      >
        {props.icon && <Icon name={props.icon} />}
        <span className="ellipsis">{props.label}</span>
        {props.count !== undefined && (
          <span className="count">{props.count.toLocaleString(t.language)}</span>
        )}
      </button>
      {props.menu && (
        <MenuButton
          icon="more"
          label={t("browse.more", { name: props.label })}
          items={props.menu}
        />
      )}
    </li>
  );
}

const folded = kept<string[]>("folded", []);

function Group(props: { id: string; title: string; action?: ReactNode; children: ReactNode }) {
  const closed = useStore(folded).includes(props.id);
  return (
    <section className="group" data-closed={closed}>
      <header>
        <button
          type="button"
          aria-expanded={!closed}
          onClick={() =>
            folded.update((all) =>
              closed ? all.filter((id) => id !== props.id) : [...all, props.id],
            )
          }
        >
          <Icon name="open" />
          {props.title}
        </button>
        {props.action}
      </header>
      {!closed && props.children}
    </section>
  );
}

function Albums({ albums }: { albums: Collection[] }) {
  const t = useText();
  const q = useStore(query);
  const grouped = useStore(groups) !== null;
  const [naming, setNaming] = useState<string | null>(null);
  return (
    <Group
      id="albums"
      title={t("browse.albums")}
      action={
        <IconButton
          label={t("browse.new_album")}
          icon="plus"
          id="new-album"
          onClick={() => {
            folded.update((all) => all.filter((id) => id !== "albums"));
            setNaming("new");
          }}
        />
      }
    >
      <ul>
        {naming === "new" && (
          <li>
            <NameField
              label={t("browse.album_name")}
              id="album-name"
              onDone={(text) => {
                setNaming(null);
                const name = cleanName(text ?? "");
                if (name) void createAlbum(name, null);
              }}
            />
          </li>
        )}
        {albums.map((a) =>
          naming === a.collectionId ? (
            <li key={a.collectionId}>
              <NameField
                label={t("browse.album_name")}
                initial={a.name}
                onDone={(text) => {
                  setNaming(null);
                  const name = cleanName(text ?? "");
                  if (name && name !== a.name) void changeAlbum(a, name);
                }}
              />
            </li>
          ) : (
            <Place
              key={a.collectionId}
              icon={a.kind === "smart" ? "smart" : "album"}
              label={a.name}
              count={a.photoCount}
              current={!grouped && q.collectionId === a.collectionId}
              onOpen={() => visit({ collectionId: a.collectionId })}
              menu={[
                {
                  label: t("browse.rename"),
                  icon: "edit",
                  run: () => setNaming(a.collectionId),
                },
                {
                  label: t("browse.delete_album"),
                  icon: "trash",
                  danger: true,
                  run: () => void removeAlbum(a),
                },
              ]}
              {...(a.kind === "manual" ? { drop: `album:${a.collectionId}` } : {})}
            />
          ),
        )}
        {albums.length === 0 && naming === null && <li className="note">{t("browse.no_album")}</li>}
      </ul>
    </Group>
  );
}

const unfolded = kept<string[]>("unfolded", []);

function Folders({ folders }: { folders: FolderNode[] }) {
  const t = useText();
  const q = useStore(query);
  const grouped = useStore(groups) !== null;
  const open = new Set(useStore(unfolded));
  const children = useMemo(() => {
    const known = new Set(folders.map((f) => f.folderId));
    const map = new Map<string | null, FolderNode[]>();
    for (const f of folders) {
      const parent = f.parentId && known.has(f.parentId) ? f.parentId : null;
      map.set(parent, [...(map.get(parent) ?? []), f]);
    }
    return map;
  }, [folders]);
  const rows = (parent: string | null, level: number): ReactNode[] =>
    (children.get(parent) ?? []).flatMap((f) => {
      const inside = children.has(f.folderId);
      const shown = open.has(f.folderId);
      return [
        <Place
          key={f.folderId}
          icon="folder"
          label={f.name}
          count={f.count}
          level={level}
          current={!grouped && q.folderId === f.folderId}
          onOpen={() => visit({ folderId: f.folderId })}
          fold={
            inside
              ? {
                  open: shown,
                  toggle: () =>
                    unfolded.update((all) =>
                      shown ? all.filter((id) => id !== f.folderId) : [...all, f.folderId],
                    ),
                }
              : null
          }
        />,
        ...(shown ? rows(f.folderId, level + 1) : []),
      ];
    });
  return (
    <Group id="folders" title={t("browse.folders")}>
      <ul>{rows(null, 0)}</ul>
    </Group>
  );
}

function ProjectSwitch({ current }: { current: Project | undefined }) {
  const t = useText();
  const all = useStore(projects);
  const over = useStore(drag)?.over;
  const [naming, setNaming] = useState<"new" | "rename" | null>(null);
  if (naming)
    return (
      <NameField
        key={naming}
        label={t("browse.project_name")}
        initial={naming === "rename" ? (current?.name ?? "") : ""}
        id="project-name"
        onDone={(text) => {
          setNaming(null);
          const name = cleanName(text ?? "");
          if (!name) return;
          if (naming === "new") void createProject(name);
          else if (current && name !== current.name) void changeProject(current, name);
        }}
      />
    );
  const items: (MenuItem | null)[] = [
    {
      label: t("browse.every_project"),
      checked: !current,
      run: () => show(EVERYTHING),
    },
    ...all.map((p) => ({
      label: p.name,
      checked: p.projectId === current?.projectId,
      run: () => show({ ...EVERYTHING, projectId: p.projectId }),
    })),
    null,
    {
      label: t("browse.new_project"),
      icon: "plus",
      id: "new-project",
      run: () => setNaming("new"),
    },
    ...(current
      ? [
          {
            label: t("browse.rename_project"),
            icon: "edit" as const,
            run: () => setNaming("rename"),
          },
          {
            label: t("browse.archive"),
            icon: "project" as const,
            run: () => void archiveProject(current, true),
          },
        ]
      : []),
  ];
  return (
    <div className="project" data-over={over?.startsWith("project:")}>
      <MenuButton label={t("browse.project")} icon="project" items={items} id="project">
        <span className="ellipsis">{current?.name ?? t("browse.every_project")}</span>
        <Icon name="open" />
      </MenuButton>
    </div>
  );
}

export function Browse() {
  const t = useText();
  const q = useStore(query);
  const kind = useStore(groups);
  const seen = useStore(overview);
  const all = useStore(projects);
  const dragging = useStore(drag) !== null;
  const current = all.find((p) => p.projectId === q.projectId);
  const counts = seen?.counts;
  return (
    <nav className="browse" aria-label={t("browse.title")} data-dragging={dragging}>
      <ProjectSwitch current={current} />
      <div className="browse-body">
        <ul>
          {VIEWS.filter(
            ({ view, count }) => !RARE.includes(view) || counts?.[count] || q.view === view,
          ).map(({ view, icon, count }) => {
            const drop = DROPS[view];
            return (
              <Place
                key={view}
                icon={icon}
                label={t(`view.${view}` as Key)}
                current={!kind && here(q, { view })}
                onOpen={() => visit({ view })}
                id={`view-${view}`}
                {...(counts ? { count: counts[count] } : {})}
                {...(drop ? { drop } : {})}
                {...(view === "missing" ? { tone: "warning" } : {})}
              />
            );
          })}
        </ul>
        <Group id="groups" title={t("browse.groups")}>
          <ul>
            <Place
              icon="album"
              label={t("group.scenes")}
              current={kind === "scenes"}
              onOpen={() => visitGroups("scenes")}
              id="group-scenes"
            />
            {GROUPS.map((g) => (
              <Place
                key={g.kind}
                icon={g.kind}
                label={t(`group.${g.kind}` as Key)}
                current={kind === g.kind}
                onOpen={() => visitGroups(g.kind)}
                id={`group-${g.kind}`}
                {...(counts ? { count: counts[g.count] } : {})}
              />
            ))}
          </ul>
        </Group>
        <Albums albums={seen?.collections ?? []} />
        {all.length > 0 && dragging && (
          <Group id="projects" title={t("browse.projects")}>
            <ul>
              {all.map((p) => (
                <Place
                  key={p.projectId}
                  icon="project"
                  label={p.name}
                  count={p.photoCount}
                  current={false}
                  drop={`project:${p.projectId}`}
                  onOpen={() => {}}
                />
              ))}
            </ul>
          </Group>
        )}
        {(seen?.folders.length ?? 0) > 0 && <Folders folders={seen?.folders ?? []} />}
        {(seen?.tags.length ?? 0) > 0 && (
          <Group id="tags" title={t("browse.tags")}>
            <ul>
              {seen?.tags.map((tag) => (
                <Place
                  key={tag.tagId}
                  icon="tag"
                  label={tag.name}
                  count={tag.count}
                  current={!kind && q.tagIds.includes(tag.tagId)}
                  drop={`tag:${tag.tagId}`}
                  onOpen={() => visit({ tagIds: [tag.tagId] })}
                />
              ))}
            </ul>
          </Group>
        )}
      </div>
    </nav>
  );
}
