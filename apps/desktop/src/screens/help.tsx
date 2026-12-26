/** Aide sur place, sans Internet. */

import { type ReactNode, useState } from "react";
import { plain } from "../commands.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon, type IconName } from "../icons.tsx";
import { go, goSettings, type Section } from "../nav.ts";
import { welcomed } from "../settings.ts";
import { Button } from "../ui.tsx";

const TOPICS: {
  id: string;
  icon: IconName;
  hue?: string;
  to?: Section | "library" | "studio" | "flows" | "jobs";
}[] = [
  { id: "start", icon: "library", to: "library" },
  { id: "import", icon: "import", hue: "import", to: "library" },
  { id: "sort", icon: "star", hue: "sort", to: "library" },
  { id: "albums", icon: "album", hue: "sort", to: "library" },
  { id: "find", icon: "search", hue: "sort", to: "library" },
  { id: "groups", icon: "similar", hue: "sort", to: "library" },
  { id: "scenes", icon: "album", hue: "sort", to: "library" },
  { id: "flows", icon: "flows", hue: "sort", to: "flows" },
  { id: "moved", icon: "relink", hue: "sort", to: "library" },
  { id: "retouch", icon: "develop", hue: "sort", to: "studio" },
  { id: "assistant", icon: "analyze", hue: "sort", to: "studio" },
  { id: "styles", icon: "smart", hue: "sort", to: "studio" },
  { id: "crop", icon: "crop", hue: "sort", to: "studio" },
  { id: "zones", icon: "brush", hue: "sort", to: "studio" },
  { id: "repair", icon: "heal", hue: "sort", to: "studio" },
  { id: "compare", icon: "split", hue: "sort", to: "studio" },
  { id: "people", icon: "people", hue: "sort", to: "studio" },
  { id: "enlarge", icon: "upscale", hue: "upscale", to: "studio" },
  { id: "ai", icon: "smart", hue: "upscale", to: "models" },
  { id: "outside", icon: "remote", to: "services" },
  { id: "export", icon: "export", hue: "export", to: "studio" },
  { id: "marks", icon: "tag", hue: "export", to: "studio" },
  { id: "jobs", icon: "jobs", to: "jobs" },
  { id: "faces", icon: "shield", to: "privacy" },
  { id: "backup", icon: "backup", to: "backup" },
  { id: "space", icon: "storage", to: "storage" },
  { id: "settings", icon: "settings", to: "display" },
  { id: "keyboard", icon: "keyboard", to: "keyboard" },
  { id: "updates", icon: "reset", to: "updates" },
  { id: "trouble", icon: "warning", to: "storage" },
];

export function Shortcuts() {
  const t = useText();
  const groups: [Key, [string, Key][]][] = [
    [
      "keys.everywhere",
      [
        ["Ctrl K", "palette.title"],
        ["Ctrl F", "search.title"],
        ["Ctrl O", "library.import"],
        [`Ctrl ${t("keys.shift")} O`, "library.import_folder"],
        ["Ctrl Z", "palette.undo"],
        ["Ctrl Y", "keys.redo"],
        [`Ctrl ${t("keys.shift")} Z`, "keys.redo_too"],
        ["Ctrl E", "export.title"],
        ["G", "nav.library"],
        ["E", "nav.studio"],
        ["F1", "nav.help"],
      ],
    ],
    [
      "nav.library",
      [
        ["1 – 5", "keys.stars"],
        ["0", "keys.no_star"],
        ["P", "flag.pick"],
        ["X", "flag.reject"],
        ["U", "flag.unmark"],
        [t("keys.space"), "keys.toggle"],
        [t("keys.enter"), "library.open"],
        ["Ctrl A", "library.select_all"],
        [t("keys.delete_key"), "actions.remove"],
        [t("keys.escape"), "keys.select_none"],
        [`${t("keys.shift")} F10`, "keys.menu"],
      ],
    ],
    [
      "nav.studio",
      [
        ["0", "keys.fit"],
        ["1", "keys.actual"],
        ["+ –", "keys.zoom"],
        ["P", "keys.compare"],
        ["B", "white.pick"],
        [t("keys.pages"), "keys.strip"],
      ],
    ],
  ];
  return (
    <div className="shortcuts">
      {groups.map(([title, keys]) => (
        <section key={title}>
          <h3>{t(title)}</h3>
          <dl className="facts">
            {keys.map(([k, label]) => (
              <div key={label} className="fact">
                <dt>{t(label)}</dt>
                <dd>
                  {k.split(" ").map((one, i) =>
                    one === "–" && k.includes(" – ") ? (
                      // biome-ignore lint/suspicious/noArrayIndexKey: liste figée.
                      <span key={i}>–</span>
                    ) : (
                      // biome-ignore lint/suspicious/noArrayIndexKey: liste figée.
                      <kbd key={i}>{one.replace("_", " ")}</kbd>
                    ),
                  )}
                </dd>
              </div>
            ))}
          </dl>
        </section>
      ))}
    </div>
  );
}

function Card(props: { icon: IconName; hue?: string; title: string; children: ReactNode }) {
  return (
    <section className="panel" data-hue={props.hue}>
      <h2>
        <span className="badge-icon">
          <Icon name={props.icon} />
        </span>
        {props.title}
      </h2>
      {props.children}
    </section>
  );
}

export function Help() {
  const t = useText();
  const [text, setText] = useState("");
  const words = plain(text).split(/\s+/).filter(Boolean);
  const texts = (id: string): [string, string] => [
    t(`help.${id}` as Key),
    t(`help.${id}_text` as Key),
  ];
  const found = TOPICS.filter(({ id }) => {
    const whole = plain(texts(id).join(" "));
    return words.every((w) => whole.includes(w));
  });
  return (
    <div className="main scroll">
      <header className="toolbar">
        <h1>{t("nav.help")}</h1>
        <span className="spring" />
        <div className="search">
          <Icon name="search" />
          <input
            type="search"
            className="input"
            aria-label={t("help.search")}
            placeholder={t("help.search")}
            value={text}
            data-id="help-search"
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <Button icon="smart" id="again" onClick={() => welcomed(false)}>
          {t("help.again")}
        </Button>
      </header>
      <div className="columns">
        {found.map(({ id, icon, hue, to }) => {
          const [title, body] = texts(id);
          return (
            <Card key={id} icon={icon} title={title} {...(hue ? { hue } : {})}>
              {body.split("\n").map((line) => (
                <p key={line}>{line}</p>
              ))}
              {to && (
                <div className="row">
                  <Button
                    icon="open"
                    onClick={() =>
                      to === "library" || to === "studio" || to === "flows" || to === "jobs"
                        ? go(to)
                        : goSettings(to)
                    }
                  >
                    {t("help.go")}
                  </Button>
                </div>
              )}
            </Card>
          );
        })}
        {words.length === 0 && (
          <Card icon="keyboard" title={t("settings.keyboard")}>
            <Shortcuts />
          </Card>
        )}
      </div>
      {found.length === 0 && <p className="note padded">{t("help.none")}</p>}
    </div>
  );
}
