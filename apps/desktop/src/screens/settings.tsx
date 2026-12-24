import { call } from "../api.ts";
import { type Key, type Language, language, useText } from "../i18n.ts";
import { Logo } from "../icons.tsx";
import { type Motion, motion } from "../motion.ts";
import { type Theme, theme } from "../settings.ts";
import { useStore } from "../store.ts";
import { Panel, Segments, useReply } from "../ui.tsx";

const FORMATS: Record<string, string> = {
  "image/jpeg": "JPEG",
  "image/png": "PNG",
  "image/tiff": "TIFF",
  "image/webp": "WebP",
  "image/heic": "HEIC (iPhone)",
  "image/x-raw": "RAW",
};

const KEYS: [string[], Key][] = [
  [["Ctrl", "O"], "keys.import"],
  [["Ctrl", "Maj", "O"], "keys.folder"],
  [["Ctrl", "E"], "keys.export"],
  [["G"], "keys.library"],
  [["E"], "keys.studio"],
  [["0"], "keys.fit"],
  [["1"], "keys.actual"],
  [["P"], "keys.compare"],
];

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

export function Settings() {
  const t = useText();
  const chosen = useStore(theme);
  const moves = useStore(motion);
  const { data } = useReply("capabilities", () => call("system.capabilities", {}));
  const english = t.language === "en";
  const cap = (key: string) => (english && key === "Maj" ? "Shift" : key);
  return (
    <div className="main scroll">
      <header className="toolbar">
        <h1>{t("nav.settings")}</h1>
      </header>
      <div className="columns">
        <Panel title={t("settings.display")} id="display" icon="settings">
          <Segments<Theme>
            label={t("settings.theme")}
            look="cards"
            value={chosen}
            onChange={theme.set}
            options={[
              { value: "dark", label: t("settings.dark"), extra: <Mini look="dark" /> },
              { value: "light", label: t("settings.light"), extra: <Mini look="light" /> },
              { value: "auto", label: t("settings.auto"), extra: <Mini look="auto" /> },
            ]}
          />
          <Segments<Language>
            label={t("settings.language")}
            value={t.language}
            onChange={language.set}
            options={[
              { value: "fr", label: "Français" },
              { value: "en", label: "English" },
            ]}
          />
          <Segments<Motion>
            label={t("settings.motion")}
            value={moves}
            onChange={motion.set}
            options={[
              { value: "full", label: t("settings.motion_full") },
              { value: "less", label: t("settings.motion_less") },
            ]}
          />
        </Panel>
        <section className="panel about" aria-label={t("settings.about")}>
          <div className="row">
            <Logo />
            <div>
              <h2 className="title">TeraPhoto Studio</h2>
              <p className="muted">{data && t("settings.version", { v: data.appVersion })}</p>
            </div>
          </div>
          <p>{t("settings.privacy")}</p>
          <p className="muted">{t("settings.originals")}</p>
          <p className="note">{t("settings.licences")}</p>
        </section>
        <Panel title={t("settings.keyboard")} id="keyboard" icon="pointer">
          <dl className="facts">
            {KEYS.map(([keys, label]) => (
              <div key={label} className="fact">
                <dt>{t(label)}</dt>
                <dd>
                  {keys.map((k) => (
                    <kbd key={k}>{cap(k)}</kbd>
                  ))}
                </dd>
              </div>
            ))}
            <div className="fact">
              <dt>{t("keys.strip")}</dt>
              <dd>
                <kbd>{english ? "PgUp" : "Page haut"}</kbd>
                <kbd>{english ? "PgDn" : "Page bas"}</kbd>
              </dd>
            </div>
          </dl>
        </Panel>
        {data && (
          <Panel title={t("settings.formats")} id="formats" icon="original">
            <ul className="formats">
              {data.formats.map((f) => (
                <li key={f.mediaType} data-ready={f.read}>
                  <strong>{FORMATS[f.mediaType] ?? f.mediaType}</strong>
                  <span>{f.read ? t("settings.format_yes") : t("settings.format_no")}</span>
                </li>
              ))}
            </ul>
          </Panel>
        )}
        {data && (
          <Panel title={t("settings.computer")} id="computer" icon="offline">
            <dl className="facts">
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
            <p className="note">{t("settings.gpu_note")}</p>
          </Panel>
        )}
      </div>
    </div>
  );
}
