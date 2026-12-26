import type {
  AssetSort,
  Backup,
  BackupVerifyResponse,
  Capabilities,
  Settings as Everything,
  LibraryLayout,
  StorageInfo,
} from "@teraphoto/contracts";
import { type ReactNode, useState } from "react";
import { call, reopen } from "../api.ts";
import { SECTIONS } from "../commands.ts";
import { analyze, searchOriginals } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon, type IconName, Logo } from "../icons.tsx";
import { overview, revision } from "../library.ts";
import { type Section, section } from "../nav.ts";
import { fail, toast } from "../notices.ts";
import { ExportChoices } from "../panels/export.tsx";
import {
  type Backdrop,
  change,
  reset,
  type Theme,
  type TileSize,
  useSettings,
} from "../settings.ts";
import { useStore } from "../store.ts";
import {
  Button,
  IconButton,
  NumberField,
  Panel,
  Segments,
  Select,
  Toggle,
  useReply,
} from "../ui.tsx";
import {
  Diagnostic,
  LettersChoice,
  Power,
  PutBack,
  TextChoice,
  Updates,
  useRestored,
} from "./care.tsx";
import { Extensions } from "./extensions.tsx";
import { Shortcuts } from "./help.tsx";
import { Models } from "./models.tsx";
import { Services } from "./services.tsx";
import { Speed } from "./speed.tsx";

/** Pas encore, lu, lu et écrit. */
const FORMAT_STATE = ["settings.format_no", "settings.format_read", "settings.format_yes"] as const;

const FORMATS: Record<string, string> = {
  "image/jpeg": "JPEG",
  "image/png": "PNG",
  "image/tiff": "TIFF",
  "image/webp": "WebP",
  "image/heic": "HEIC (iPhone)",
  "image/x-raw": "RAW",
};

/** Petit dessin de l'interface dans chaque thème. */
function Mini({ look }: { look: Theme }) {
  const halves = look === "auto" ? (["dark", "light"] as const) : [look];
  return (
    <span className="mini" aria-hidden="true">
      {halves.map((h) => (
        <span key={h} data-look={h}>
          <i />
          <i />
          <i />
        </span>
      ))}
    </span>
  );
}

export function ThemeChoice() {
  const t = useText();
  return (
    <Segments<Theme>
      label={t("settings.theme")}
      look="cards"
      value={useSettings().display.theme}
      onChange={(theme) => change("display", { theme })}
      options={[
        { value: "dark", label: t("settings.dark"), extra: <Mini look="dark" /> },
        { value: "light", label: t("settings.light"), extra: <Mini look="light" /> },
        { value: "auto", label: t("settings.auto"), extra: <Mini look="auto" /> },
      ]}
    />
  );
}

export function LanguageChoice() {
  const t = useText();
  return (
    <Segments<Everything["display"]["language"]>
      label={t("settings.language")}
      id="language"
      value={useSettings().display.language}
      onChange={(language) => change("display", { language })}
      options={[
        { value: "auto", label: t("settings.auto") },
        { value: "fr", label: "Français" },
        { value: "en", label: "English" },
      ]}
    />
  );
}

export function useCapabilities(): Capabilities | null {
  return useReply("capabilities", () => call("system.capabilities", {})).data;
}

export function Computer({ data }: { data: Capabilities }) {
  const t = useText();
  return (
    <dl className="facts" data-id="computer">
      <dt>{t("settings.windows")}</dt>
      <dd>
        {data.osName} ({data.osBuild})
      </dd>
      <dt>{t("settings.cpu")}</dt>
      <dd>{data.cpuName}</dd>
      <dt>{t("settings.memory")}</dt>
      <dd>{t.bytes(data.ramBytes)}</dd>
      <dt>{t("settings.gpu")}</dt>
      <dd>{data.gpus.map((g) => g.name).join(", ") || t("settings.gpu_none")}</dd>
      <dt>{t("settings.disk")}</dt>
      <dd>{t.bytes(data.freeDiskBytes)}</dd>
    </dl>
  );
}

function Display() {
  const t = useText();
  const { motion, backdrop, detail } = useSettings().display;
  return (
    <>
      <Panel title={t("settings.look")} id="display" icon="display">
        <ThemeChoice />
        <LanguageChoice />
        <TextChoice />
        <Segments<Everything["display"]["motion"]>
          label={t("settings.motion")}
          id="motion"
          value={motion}
          onChange={(motion) => change("display", { motion })}
          options={[
            { value: "full", label: t("settings.motion_full") },
            { value: "less", label: t("settings.motion_less") },
          ]}
        />
      </Panel>
      <Panel title={t("nav.studio")} id="studio-settings" icon="studio">
        <Segments<Backdrop>
          label={t("settings.backdrop")}
          value={backdrop}
          onChange={(backdrop) => change("display", { backdrop })}
          options={[
            { value: "black", label: t("settings.black") },
            { value: "grey", label: t("settings.grey") },
            { value: "white", label: t("settings.white") },
          ]}
        />
        <Segments<Everything["display"]["detail"]>
          label={t("settings.detail")}
          id="detail"
          value={detail}
          onChange={(detail) => change("display", { detail })}
          options={[
            { value: "simple", label: t("settings.simple") },
            { value: "expert", label: t("settings.expert") },
          ]}
        />
        <p className="note">{t("settings.detail_text")}</p>
      </Panel>
    </>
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

function Photos() {
  const t = useText();
  const { layout, tileSize, sort, descending, subfolders } = useSettings().library;
  const counts = useStore(overview)?.counts;
  return (
    <>
      <Panel title={t("settings.presentation")} id="library-settings" icon="library">
        <Segments<LibraryLayout>
          label={t("library.layout")}
          value={layout}
          onChange={(layout) => change("library", { layout })}
          options={[
            { value: "grid", label: t("library.as_grid"), icon: "tilesMedium" },
            { value: "list", label: t("library.as_list"), icon: "list" },
          ]}
        />
        <Segments<TileSize>
          label={t("library.tiles")}
          value={tileSize}
          onChange={(tileSize) => change("library", { tileSize })}
          options={[
            { value: "small", label: t("library.small") },
            { value: "medium", label: t("library.medium") },
            { value: "large", label: t("library.large") },
          ]}
        />
        <Select<AssetSort>
          label={t("sort.title")}
          value={sort}
          onChange={(sort) => change("library", { sort })}
          options={SORTS.map(([value, key]) => [value, t(key)])}
        />
        <Toggle
          label={t("sort.descending")}
          checked={descending}
          onChange={(descending) => change("library", { descending })}
        />
      </Panel>
      <Panel title={t("jobs.import")} id="import-settings" icon="import" hue="import">
        <Toggle
          label={t("settings.subfolders")}
          note={t("settings.subfolders_text")}
          checked={subfolders}
          onChange={(subfolders) => change("library", { subfolders })}
          id="subfolders"
        />
      </Panel>
      <Panel title={t("settings.care")} id="care" icon="analyze" hue="analyze">
        <p className="note">{t("settings.care_text")}</p>
        <p>{t.count("groups.unanalyzed", counts?.unanalyzed ?? 0)}</p>
        <Button
          icon="analyze"
          hue="sort"
          disabled={!counts?.unanalyzed}
          onClick={() => void analyze([])}
        >
          {t("palette.analyze")}
        </Button>
        <p>{t.count("settings.missing", counts?.missing ?? 0)}</p>
        <Button
          icon="relink"
          hue="sort"
          disabled={!counts?.missing}
          onClick={() => void searchOriginals([])}
        >
          {t("actions.relink")}
        </Button>
      </Panel>
    </>
  );
}

const GB = 1024 ** 3;
const LIMITS = [2, 5, 10, 20, 50, 100, 200, 500];

/** Une demande au cœur, relue après chaque action. */
function useFresh<T>(name: string, ask: () => Promise<T>) {
  const at = useStore(revision);
  const [turn, setTurn] = useState(0);
  const [last, setLast] = useState<T | null>(null);
  const { data } = useReply(`${name}-${turn}-${at}`, () =>
    ask().then((d) => {
      setLast(d);
      return d;
    }),
  );
  return { data: data ?? last, again: () => setTurn((n) => n + 1) };
}

/** Choisit où ranger les images de travail ; `false` revient au dossier d'origine. */
export async function moveWork(choose: boolean): Promise<void> {
  try {
    let grantId: string | null = null;
    if (choose) {
      const ask = { purpose: "work_folder", multiple: false } as const;
      const { grants } = await call("picker.open", ask);
      if (!grants[0]) return;
      grantId = grants[0].grantId;
    }
    await call("storage.move", { grantId });
    await reopen();
  } catch (e) {
    fail(e);
  }
}

export function WorkFolder({ data }: { data: StorageInfo }) {
  const t = useText();
  return (
    <div className="field">
      <span className="label">{t("storage.folder")}</span>
      <div className="row">
        <strong className="ellipsis" data-id="work-folder">
          {data.workFolder ?? t("storage.usual")}
        </strong>
        <Button icon="folder" id="move-work" onClick={() => void moveWork(true)}>
          {t("export.change")}
        </Button>
        {data.workFolder && (
          <Button kind="quiet" icon="reset" id="usual-work" onClick={() => void moveWork(false)}>
            {t("storage.back")}
          </Button>
        )}
      </div>
      {data.workFolderMissing && <p className="note warning">{t("storage.missing")}</p>}
      <p className="note">{t("storage.folder_text")}</p>
    </div>
  );
}

export function useStorage() {
  return useFresh("storage", () => call("storage.get", {}));
}

function Storage() {
  const t = useText();
  const { storeLimitBytes } = useSettings().resources;
  const { data, again } = useStorage();
  const computer = useCapabilities();
  const [busy, setBusy] = useState(false);
  const clear = async () => {
    setBusy(true);
    try {
      const before = data?.workBytes ?? 0;
      const after = await call("storage.clear", {});
      const freed = Math.max(0, before - after.workBytes);
      toast(t("storage.cleared", { n: t.bytes(freed) }), "good");
      again();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Panel title={t("storage.work")} id="storage" icon="storage">
        <p className="note">{t("storage.work_text")}</p>
        {data && (
          <>
            <div className="gauge">
              <progress
                className="bar"
                aria-label={t("storage.work")}
                max={data.workLimitBytes || 1}
                value={data.workBytes}
              />
              <p className="ends">
                <span>{t("storage.used", { n: t.bytes(data.workBytes) })}</span>
                <span>{t("storage.limit_now", { n: t.bytes(data.workLimitBytes) })}</span>
              </p>
            </div>
            <Select<number>
              label={t("storage.limit")}
              id="store-limit"
              value={storeLimitBytes ? Math.round(storeLimitBytes / GB) : 0}
              onChange={(n) => {
                change("resources", { storeLimitBytes: n ? n * GB : null });
                setTimeout(again, 300);
              }}
              options={[
                [0, t("storage.auto")],
                ...LIMITS.map((n): [number, string] => [n, t.bytes(n * GB)]),
              ]}
            />
            <WorkFolder data={data} />
            <Button icon="trash" id="clear-work" busy={busy} onClick={() => void clear()}>
              {t("storage.clear")}
            </Button>
          </>
        )}
      </Panel>
      <Panel title={t("storage.rest")} id="storage-rest" icon="album">
        {data && (
          <dl className="facts">
            <dt>{t("storage.catalog")}</dt>
            <dd>{t.bytes(data.catalogBytes)}</dd>
            <dt>{t("section.backup")}</dt>
            <dd>{t.bytes(data.backupBytes)}</dd>
            <dt>{t("settings.disk")}</dt>
            <dd>{t.bytes(data.freeBytes)}</dd>
          </dl>
        )}
        <p className="note">{t("settings.originals")}</p>
      </Panel>
      {computer && <Power ramBytes={computer.ramBytes} />}
      {computer && (
        <Panel title={t("settings.computer")} id="computer-panel" icon="offline">
          <Computer data={computer} />
          <p className="note">{t("settings.gpu_note")}</p>
        </Panel>
      )}
    </>
  );
}

const KINDS: Record<Backup["kind"], Key> = {
  daily: "backup.kind_daily",
  migration: "backup.kind_migration",
  manual: "backup.kind_manual",
  before_restore: "backup.kind_before_restore",
};

/** Une copie vérifiée, et d'où elle vient : de la liste, ou d'un dossier choisi. */
interface Checked {
  backupId: string | null;
  grantId: string | null;
  found: BackupVerifyResponse;
}

/** Ce que contient une copie. Rien n'est remis en place sans l'avoir vu. */
function Verified({ found, backupId, grantId }: Checked) {
  const t = useText();
  return (
    <div className={`guard ${found.intact ? "good" : "bad"}`} data-id="backup-verified">
      <Icon name={found.intact ? "check" : "warning"} />
      <div>
        <strong>{t(found.intact ? "backup.intact" : "backup.refused")}</strong>
        {found.reasonKey && <p>{t.message(found.reasonKey)}</p>}
        {found.intact && (
          <p>
            {t.count("backup.only_in", found.onlyInBackup)}{" "}
            {t.count("backup.only_now", found.onlyNow)}
          </p>
        )}
        {found.intact && <PutBack backupId={backupId} grantId={grantId} />}
      </div>
    </div>
  );
}

function Backups() {
  const t = useText();
  const { daily, keep } = useSettings().backup;
  const { data, again } = useFresh("backups", () => call("backup.list", {}));
  const [busy, setBusy] = useState<string | null>(null);
  const [checked, setChecked] = useState<Checked | null>(null);
  useRestored();
  const run = async (id: string, work: () => Promise<void>) => {
    setBusy(id);
    try {
      await work();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  const folder = async () => {
    const ask = { purpose: "backup_folder", multiple: false } as const;
    return (await call("picker.open", ask)).grants[0]?.grantId ?? null;
  };
  const create = (elsewhere: boolean) =>
    run(elsewhere ? "elsewhere" : "create", async () => {
      const destinationGrantId = elsewhere ? await folder() : null;
      if (elsewhere && !destinationGrantId) return;
      const made = await call("backup.create", { destinationGrantId });
      toast(t.count("backup.made", made.photoCount), "good");
      again();
    });
  const verify = (backupId: string | null) =>
    run(backupId ?? "other", async () => {
      const grantId = backupId ? null : await folder();
      if (!backupId && !grantId) return;
      const found = await call("backup.verify", { backupId, grantId });
      setChecked({ backupId, grantId, found });
    });
  return (
    <>
      <Panel title={t("section.backup")} id="backup" icon="backup">
        <p className="note">{t("backup.text")}</p>
        <Toggle
          label={t("backup.daily")}
          note={t("backup.daily_text")}
          checked={daily}
          onChange={(daily) => change("backup", { daily })}
          id="backup-daily"
        />
        <NumberField
          key={keep}
          label={t("backup.keep")}
          value={keep}
          min={3}
          max={30}
          onChange={(keep) => keep !== null && change("backup", { keep })}
        />
        <div className="row">
          <Button
            kind="primary"
            icon="backup"
            id="backup-now"
            busy={busy === "create"}
            onClick={() => void create(false)}
          >
            {t("backup.now")}
          </Button>
          <Button
            icon="folder"
            id="backup-elsewhere"
            busy={busy === "elsewhere"}
            onClick={() => void create(true)}
          >
            {t("backup.elsewhere")}
          </Button>
        </div>
      </Panel>
      <Panel title={t("backup.list")} id="backups" icon="clock">
        {data?.items.length === 0 && <p className="note">{t("backup.none")}</p>}
        <ul className="backups">
          {data?.items.map((b) => (
            <li key={b.backupId} data-id="backup-item">
              <div className="row">
                <span>
                  <strong>{t.date(b.createdAt)}</strong>
                  <small className="muted">
                    {t(KINDS[b.kind])} · {t.count("library.count", b.photoCount)} ·{" "}
                    {t.bytes(b.sizeBytes)}
                  </small>
                </span>
                <span className="spring" />
                <Button
                  kind="quiet"
                  busy={busy === b.backupId}
                  onClick={() => void verify(b.backupId)}
                >
                  {t("backup.verify")}
                </Button>
                <IconButton
                  label={t("backup.reveal")}
                  icon="folder"
                  onClick={() =>
                    void run("", async () => {
                      await call("backup.reveal", { backupId: b.backupId });
                    })
                  }
                />
              </div>
              {checked?.backupId === b.backupId && <Verified {...checked} />}
            </li>
          ))}
        </ul>
        <Button icon="search" busy={busy === "other"} onClick={() => void verify(null)}>
          {t("backup.verify_other")}
        </Button>
        {checked && !checked.backupId && <Verified {...checked} />}
        <p className="note">{t("backup.how")}</p>
      </Panel>
    </>
  );
}

function Fact({ icon, title, text }: { icon: IconName; title: Key; text: Key }) {
  const t = useText();
  return (
    <div className="promise">
      <span className="badge-icon">
        <Icon name={icon} />
      </span>
      <div>
        <strong>{t(title)}</strong>
        <p className="muted">{t(text)}</p>
      </div>
    </div>
  );
}

export function Promises() {
  return (
    <>
      <Fact icon="offline" title="privacy.local" text="settings.privacy" />
      <Fact icon="folder" title="privacy.originals" text="settings.originals" />
      <Fact icon="shield" title="privacy.strict" text="privacy.strict_text" />
      <Fact icon="analyze" title="privacy.measures" text="privacy.measures_text" />
    </>
  );
}

function About() {
  const t = useText();
  const data = useCapabilities();
  return (
    <>
      <section className="panel about" aria-label={t("settings.about")}>
        <div className="row">
          <Logo />
          <div>
            <h2 className="title">TeraPhoto Studio</h2>
            <p className="muted">{data && t("settings.version", { v: data.appVersion })}</p>
          </div>
        </div>
        <p className="note">{t("settings.licences")}</p>
      </section>
      {data && (
        <Panel title={t("settings.formats")} id="formats" icon="original">
          <ul className="formats">
            {data.formats.map((f) => (
              <li key={f.mediaType} data-ready={f.read}>
                <strong>{FORMATS[f.mediaType] ?? f.mediaType}</strong>
                <span>
                  {!f.read && f.reasonKey
                    ? t.message(f.reasonKey)
                    : t(
                        FORMAT_STATE[Number(f.read) + Number(f.read && f.write)] ??
                          "settings.format_no",
                      )}
                </span>
              </li>
            ))}
          </ul>
        </Panel>
      )}
    </>
  );
}

/** Sections qui ont des valeurs d'origine. */
const RESETS: Partial<Record<Section, "display" | "library" | "resources" | "export" | "backup">> =
  {
    display: "display",
    library: "library",
    storage: "resources",
    export: "export",
    backup: "backup",
  };

export function Settings() {
  const t = useText();
  const now = useStore(section);
  const resets = RESETS[now];
  const bodies: Record<Section, ReactNode> = {
    display: <Display />,
    library: <Photos />,
    storage: <Storage />,
    export: (
      <Panel title={t("settings.export_usual")} id="export-settings" icon="export" hue="export">
        <p className="note">{t("settings.export_text")}</p>
        <ExportChoices />
      </Panel>
    ),
    backup: <Backups />,
    privacy: (
      <>
        <Panel title={t("section.privacy")} id="privacy" icon="shield">
          <Promises />
        </Panel>
        <Diagnostic />
      </>
    ),
    keyboard: (
      <Panel title={t("settings.keyboard")} id="keyboard" icon="keyboard">
        <LettersChoice />
        <Shortcuts />
      </Panel>
    ),
    models: (
      <>
        <Models />
        <Speed />
      </>
    ),
    services: <Services />,
    extensions: <Extensions />,
    updates: <Updates />,
    about: <About />,
  };
  return (
    <div className="settings">
      <nav className="browse sections" aria-label={t("settings.sections")}>
        <h1>{t("nav.settings")}</h1>
        <ul>
          {SECTIONS.map(([s, icon]) => (
            <li key={s} className="place" data-current={s === now}>
              <button
                type="button"
                className="place-open"
                aria-current={s === now ? "page" : undefined}
                data-id={`section-${s}`}
                onClick={() => section.set(s)}
              >
                <Icon name={icon} />
                <span>{t(`section.${s}` as Key)}</span>
              </button>
            </li>
          ))}
        </ul>
      </nav>
      <div className="main scroll">
        <header className="toolbar">
          <h2 className="title">{t(`section.${now}` as Key)}</h2>
          <span className="spring" />
          {resets && (
            <Button
              kind="quiet"
              icon="reset"
              id="reset"
              onClick={() => void reset(resets).then(() => toast(t("settings.reset_done"), "good"))}
            >
              {t("settings.reset")}
            </Button>
          )}
        </header>
        <div className="columns" key={now}>
          {bodies[now]}
        </div>
      </div>
    </div>
  );
}
