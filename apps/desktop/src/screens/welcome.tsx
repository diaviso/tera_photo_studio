/** Premier lancement : quatre pages courtes, que l'on peut passer. Rien n'est téléchargé. */

import { useEffect, useRef } from "react";
import { importFrom } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon, Logo } from "../icons.tsx";
import { go, kept } from "../nav.ts";
import { welcomed } from "../settings.ts";
import { useStore } from "../store.ts";
import { Button } from "../ui.tsx";
import {
  Computer,
  LanguageChoice,
  Promises,
  ThemeChoice,
  useCapabilities,
  useStorage,
  WorkFolder,
} from "./settings.tsx";

/** Retenue si le dossier de travail change en cours de route : la page se recharge. */
const step = kept("welcome", 0);
const TITLES: Key[] = ["intro.hello", "intro.promises", "intro.computer", "intro.go"];

function Place() {
  const computer = useCapabilities();
  const { data } = useStorage();
  const t = useText();
  return (
    <>
      <p className="lead">{t("intro.computer_text")}</p>
      {computer && <Computer data={computer} />}
      {data && <WorkFolder data={data} />}
    </>
  );
}

export function Welcome() {
  const t = useText();
  const at = Math.min(useStore(step), TITLES.length - 1);
  const title = useRef<HTMLHeadingElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: chaque page annonce son titre.
  useEffect(() => title.current?.focus({ preventScroll: true }), [at]);
  const end = () => {
    step.set(0);
    go("library");
    welcomed(true);
  };
  const start = (purpose: "import_files" | "import_folder") => {
    end();
    void importFrom(purpose);
  };
  return (
    <div className="intro" data-id="intro">
      <div className="aurora" aria-hidden="true" />
      <header className="row">
        <Logo />
        <strong className="title">TeraPhoto Studio</strong>
        <span className="spring" />
        <Button kind="quiet" id="intro-skip" onClick={end}>
          {t("intro.skip")}
        </Button>
      </header>
      <main className="intro-page" key={at}>
        <h1 ref={title} tabIndex={-1}>
          {t(TITLES[at] ?? "intro.hello")}
        </h1>
        {at === 0 && (
          <>
            <p className="lead">{t("library.empty_text")}</p>
            <LanguageChoice />
            <ThemeChoice />
          </>
        )}
        {at === 1 && <Promises />}
        {at === 2 && <Place />}
        {at === 3 && (
          <>
            <p className="lead">{t("intro.go_text")}</p>
            <div className="row center">
              <Button
                kind="primary"
                hue="import"
                icon="import"
                id="intro-import"
                onClick={() => start("import_files")}
              >
                {t("library.import")}
              </Button>
              <Button icon="folder" hue="import" onClick={() => start("import_folder")}>
                {t("library.import_folder")}
              </Button>
            </div>
            <ul className="tips">
              <li>
                <kbd>Ctrl</kbd>
                <kbd>K</kbd> {t("intro.tip_palette")}
              </li>
              <li>
                <kbd>F1</kbd> {t("intro.tip_help")}
              </li>
              <li>
                <kbd>1</kbd>–<kbd>5</kbd> {t("intro.tip_stars")}
              </li>
            </ul>
          </>
        )}
      </main>
      <footer className="row">
        <span className="dots" role="img" aria-label={t("intro.step", { n: at + 1, total: 4 })}>
          {TITLES.map((key, i) => (
            <i key={key} data-on={i === at} />
          ))}
        </span>
        <span className="spring" />
        {at > 0 && (
          <Button icon="before" onClick={() => step.set(at - 1)}>
            {t("intro.back")}
          </Button>
        )}
        {at < 3 ? (
          <Button kind="primary" id="intro-next" onClick={() => step.set(at + 1)}>
            {t("intro.next")}
            <Icon name="after" />
          </Button>
        ) : (
          <Button kind="primary" id="intro-end" icon="check" onClick={end}>
            {t("intro.end")}
          </Button>
        )}
      </footer>
    </div>
  );
}
