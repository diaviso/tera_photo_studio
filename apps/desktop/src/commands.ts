/** Actions de l'application : une seule liste pour la palette, le clavier et l'aide. */

import type { LibraryView, WorkflowEntry } from "@teraphoto/contracts";
import { analyze, importFrom } from "./data.ts";
import { commandName, flowName, idOf, openFlow } from "./flows/session.ts";
import type { Key, Translate } from "./i18n.ts";
import type { IconName } from "./icons.tsx";
import { filtersOpen, searchAsked } from "./library/filters.tsx";
import {
  EVERYTHING,
  type GroupKind,
  groups,
  overview,
  projects,
  selectAll,
  selection,
  show,
  undo,
  undoable,
  visit,
  visitGroups,
} from "./library.ts";
import { go, goSettings, opened, palette, type Section, screen, tab } from "./nav.ts";
import { turn } from "./retouch/session.ts";
import { picking } from "./retouch/white.tsx";
import { change, settings, type TileSize } from "./settings.ts";

export interface Command {
  id: string;
  label: string;
  icon: IconName;
  /** Touches, déjà traduites. */
  keys?: string;
  /** Mots qui y mènent aussi. */
  also?: string;
  run: () => void;
}

export function toStudio(): void {
  const chosen = [...selection.get()];
  if (screen.get() === "library" && chosen.length === 1 && chosen[0]) opened.set(chosen[0]);
  go("studio");
}

export function toExport(): void {
  tab.set("export");
  if (screen.get() !== "studio") toStudio();
}

export function toSearch(): void {
  go("library");
  groups.set(null);
  // Le champ existe une fois l'écran affiché.
  requestAnimationFrame(() => searchAsked.update((n) => n + 1));
}

const VIEWS: [LibraryView, IconName][] = [
  ["all", "library"],
  ["last_import", "clock"],
  ["picked", "picked"],
  ["rejected", "rejected"],
  ["to_check", "analyze"],
  ["nobody_seen", "people"],
  ["enlarged", "upscale"],
  ["missing", "warning"],
  ["removed", "trash"],
];
const GROUPS: GroupKind[] = ["scenes", "similar", "series", "copies"];
const TILES: [TileSize, IconName][] = [
  ["small", "tilesSmall"],
  ["medium", "tilesMedium"],
  ["large", "tilesLarge"],
];
export const SECTIONS: [Section, IconName][] = [
  ["display", "display"],
  ["library", "library"],
  ["models", "smart"],
  ["storage", "storage"],
  ["export", "export"],
  ["backup", "backup"],
  ["services", "remote"],
  ["extensions", "album"],
  ["privacy", "shield"],
  ["keyboard", "keyboard"],
  ["updates", "reset"],
  ["about", "info"],
];

export function commands(t: Translate, known: WorkflowEntry[] = []): Command[] {
  const { display, library } = settings.get();
  const there = (run: () => void) => () => {
    go("library");
    run();
  };
  const list: Command[] = [
    {
      id: "import",
      label: t("library.import"),
      icon: "import",
      keys: "Ctrl O",
      run: () => void importFrom("import_files"),
    },
    {
      id: "import-folder",
      label: t("library.import_folder"),
      icon: "folder",
      keys: `Ctrl ${t("keys.shift")} O`,
      run: () => void importFrom("import_folder"),
    },
    { id: "search", label: t("search.title"), icon: "search", keys: "Ctrl F", run: toSearch },
    {
      id: "library",
      label: t("nav.library"),
      icon: "library",
      keys: "G",
      run: () => go("library"),
    },
    { id: "studio", label: t("nav.studio"), icon: "studio", keys: "E", run: toStudio },
    { id: "export", label: t("export.title"), icon: "export", keys: "Ctrl E", run: toExport },
    { id: "flows", label: t("nav.flows"), icon: "flows", run: () => go("flows") },
    // Une commande rapide ouvre l'enchaînement contrôlé : elle ne le lance pas à l'aveugle.
    ...known.map((e) => ({
      id: `flow-${idOf(e)}`,
      label: e.command ? `/${commandName(e.command)}` : e.name,
      icon: "flows" as const,
      also: e.shipped ? flowName(t, e) : t("nav.flows"),
      run: () => openFlow(idOf(e)),
    })),
    {
      id: "batch-match",
      label: "/BatchMatch",
      icon: "flows",
      also: t("group.scenes"),
      run: () => {
        go("library");
        visitGroups("scenes");
      },
    },
    { id: "jobs", label: t("nav.jobs"), icon: "jobs", run: () => go("jobs") },
    { id: "help", label: t("nav.help"), icon: "help", keys: "F1", run: () => go("help") },
    ...(undoable.get()
      ? [
          {
            id: "undo",
            label: t("palette.undo"),
            icon: "undo" as const,
            keys: "Ctrl Z",
            run: () => void undo(),
          },
        ]
      : []),
    ...VIEWS.map(([view, icon]) => ({
      id: `view-${view}`,
      label: t(`view.${view}` as Key),
      icon,
      also: t("nav.library"),
      run: there(() => visit({ view })),
    })),
    ...GROUPS.map((kind) => ({
      id: `group-${kind}`,
      label: t(`group.${kind}` as Key),
      icon: kind === "scenes" ? ("album" as const) : kind,
      also: t("browse.groups"),
      run: there(() => visitGroups(kind)),
    })),
    {
      id: "filters",
      label: t("filter.title"),
      icon: "filter",
      run: there(() => filtersOpen.set(true)),
    },
    {
      id: "analyze",
      label: t("palette.analyze"),
      icon: "analyze",
      run: () => void analyze([]),
    },
    {
      id: "theme",
      label: t(display.theme === "light" ? "palette.dark" : "palette.light"),
      icon: display.theme === "light" ? "dark" : "bright",
      also: t("settings.theme"),
      run: () => change("display", { theme: display.theme === "light" ? "dark" : "light" }),
    },
    {
      id: "detail",
      label: t(display.detail === "expert" ? "palette.simple" : "palette.expert"),
      icon: "display",
      run: () => change("display", { detail: display.detail === "expert" ? "simple" : "expert" }),
    },
    {
      id: "layout",
      label: t(library.layout === "grid" ? "library.as_list" : "library.as_grid"),
      icon: library.layout === "grid" ? "list" : "tilesMedium",
      run: there(() => change("library", { layout: library.layout === "grid" ? "list" : "grid" })),
    },
    ...TILES.map(([size, icon]) => ({
      id: `tiles-${size}`,
      label: t("palette.tiles", { size: t(`library.${size}`).toLowerCase() }),
      icon,
      run: there(() => change("library", { layout: "grid", tileSize: size })),
    })),
    ...SECTIONS.map(([section, icon]) => ({
      id: `settings-${section}`,
      label: t("palette.settings", { name: t(`section.${section}` as Key) }),
      icon,
      run: () => goSettings(section),
    })),
    ...projects.get().map((p) => ({
      id: p.projectId,
      label: p.name,
      icon: "project" as const,
      also: t("browse.projects"),
      run: there(() => show({ ...EVERYTHING, projectId: p.projectId })),
    })),
    ...(overview.get()?.collections ?? []).map((c) => ({
      id: c.collectionId,
      label: c.name,
      icon: c.kind === "smart" ? ("smart" as const) : ("album" as const),
      also: t("browse.albums"),
      run: there(() => visit({ collectionId: c.collectionId })),
    })),
    ...(overview.get()?.tags ?? []).map((x) => ({
      id: x.tagId,
      label: x.name,
      icon: "tag" as const,
      also: t("browse.tags"),
      run: there(() => visit({ tagIds: [x.tagId] })),
    })),
  ];
  return list;
}

/** Sans accents ni majuscules : « ecarte » trouve « Écartées ». */
export function plain(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Tous les mots tapés, dans n'importe quel ordre ; un début de nom passe devant. */
export function search(all: Command[], text: string): Command[] {
  const words = plain(text).split(/\s+/).filter(Boolean);
  if (words.length === 0) return all;
  const ranked = all.flatMap((c) => {
    const label = plain(c.label);
    const whole = `${label} ${plain(c.also ?? "")}`;
    if (!words.every((w) => whole.includes(w))) return [];
    const first = words[0] ?? "";
    const rank = label.startsWith(first) ? 0 : label.includes(` ${first}`) ? 1 : 2;
    return [{ c, rank }];
  });
  return ranked.sort((a, b) => a.rank - b.rank).map((r) => r.c);
}

/** L'utilisateur a coupé les raccourcis d'une seule touche : elles n'agissent plus que dans un champ. */
export function quietLetters(): () => void {
  const stop = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.altKey || e.metaKey || !/^[\p{L}\d]$/u.test(e.key)) return;
    const field = "input:not([type=radio], [type=checkbox], [type=range]), select, textarea";
    if (e.target instanceof HTMLElement && e.target.closest(field)) return;
    e.stopImmediatePropagation();
  };
  window.addEventListener("keydown", stop, true);
  return () => window.removeEventListener("keydown", stop, true);
}

/** Raccourcis valables sur tous les écrans. */
export function onKey(e: KeyboardEvent): void {
  const key = e.key.toLowerCase();
  const command: Record<string, () => void> = {
    o: () => void importFrom(e.shiftKey ? "import_folder" : "import_files"),
    e: toExport,
    f: toSearch,
    k: () => palette.update((open) => !open),
  };
  const target = e.target instanceof HTMLElement ? e.target : null;
  const typing = !!target?.closest(
    // Une valeur validée par Entrée n'est plus une saisie : Ctrl+Z annule le réglage.
    "input:not([type=radio], [type=checkbox], [type=range], [data-editing=false]), select, textarea",
  );
  if (e.ctrlKey && !e.altKey) {
    const here = screen.get() === "studio";
    if ((key === "z" || key === "y") && !typing) {
      e.preventDefault();
      const forward = key === "y" || e.shiftKey;
      // Dans le Studio, on annule d'abord la retouche ; ailleurs, le rangement.
      if (!(here && turn(forward ? 1 : -1)) && !forward) void undo();
    } else if (key === "a" && !typing && !e.defaultPrevented && screen.get() === "library") {
      // Le clavier peut être resté sur le menu : il rejoint les photos avec la sélection.
      const grid = document.querySelector<HTMLElement>(".grid");
      if (!grid || document.querySelector("dialog[open]")) return;
      e.preventDefault();
      grid.focus({ preventScroll: true });
      void selectAll();
    } else if (command[key]) {
      e.preventDefault();
      command[key]();
    } else if (["r", "p", "g", "j", "u"].includes(key)) {
      // Recharger la page ou l'imprimer n'a pas de sens dans une application.
      e.preventDefault();
    }
    return;
  }
  if (key === "f5" || key === "f3" || key === "f7") e.preventDefault();
  if (key === "f1") {
    e.preventDefault();
    go("help");
  }
  if (typing || e.altKey || e.metaKey) return;
  if (key === "g") go("library");
  else if (key === "e") toStudio();
  else if (key === "b" && screen.get() === "studio" && opened.get()) {
    tab.set("retouch");
    picking.update((on) => !on);
  }
}
