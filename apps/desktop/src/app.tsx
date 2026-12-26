import { useEffect, useRef, useState } from "react";
import { onDrag } from "./api.ts";
import { onKey, quietLetters } from "./commands.ts";
import { jobs, progress } from "./data.ts";
import { useText } from "./i18n.ts";
import { Icon, type IconName, Logo } from "./icons.tsx";
import { group, isOver, status } from "./model.ts";
import { go, palette, type Screen, screen } from "./nav.ts";
import { closeToast, type Tone, toasts } from "./notices.ts";
import { Palette } from "./palette.tsx";
import { Flows } from "./screens/flows.tsx";
import { Help } from "./screens/help.tsx";
import { Jobs } from "./screens/jobs.tsx";
import { Library } from "./screens/library.tsx";
import { Settings } from "./screens/settings.tsx";
import { Studio } from "./screens/studio.tsx";
import { Welcome } from "./screens/welcome.tsx";
import { services } from "./services.ts";
import { useSettings } from "./settings.ts";
import { useStore } from "./store.ts";
import { Button, Done, IconButton, PhotoName, Ring } from "./ui.tsx";

const SCREENS: Screen[] = ["library", "studio", "flows", "jobs", "settings", "help"];

/** Toujours visible : ce que l'application fait en ce moment, ou que tout est rangé. */
function Activity() {
  const t = useText();
  const steps = useStore(progress);
  const active = group(useStore(jobs)).filter((g) => !g.jobs.every(isOver));
  // Le plus ancien travail en cours est celui qui avance.
  const current = active.find((g) => g.jobs.some((j) => steps.has(j.jobId))) ?? active.at(-1);
  const now = current && status(current, steps);
  const name = <PhotoName assetId={now?.running?.assetId ?? null} />;
  return (
    <button
      type="button"
      className="activity"
      data-active={!!now}
      data-hue={now?.kind}
      data-id="activity"
      title={now ? t(`jobs.${now.kind}`) : t("activity.idle")}
      onClick={() => go("jobs")}
    >
      {now ? (
        <Ring part={now.part} hue={now.kind}>
          <Icon name={now.kind} />
        </Ring>
      ) : (
        <Done hue="upscale" />
      )}
      <span className="activity-text">
        <strong>{now ? t(`jobs.${now.kind}`) : t("activity.idle")}</strong>
        <span>
          {!now
            ? t("activity.idle_text")
            : now.total > 1
              ? t("jobs.progress", { done: now.over, total: now.total })
              : now.running?.assetId
                ? name
                : now.phase
                  ? t(`phase.${now.phase}`)
                  : t("state.queued")}
        </span>
      </span>
    </button>
  );
}

function Rail() {
  const t = useText();
  const outward = useStore(services)?.localOnly === false;
  const current = useStore(screen);
  const running = useStore(jobs).filter((j) => !isOver(j)).length;
  return (
    <nav className="rail" aria-label={t("nav.label")}>
      <div className="brand">
        <Logo />
        <span>
          TeraPhoto <small>Studio</small>
        </span>
      </div>
      <div className="rail-list">
        {SCREENS.map((s) => (
          <button
            type="button"
            key={s}
            data-id={`nav-${s}`}
            aria-current={s === current ? "page" : undefined}
            title={t(`nav.${s}`)}
            onClick={() => go(s)}
          >
            <Icon name={s as IconName} />
            <span>{t(`nav.${s}`)}</span>
            {s === "jobs" && running > 0 && (
              <strong className="badge">
                <span aria-hidden="true">{running}</span>
                <span className="hidden">{t("nav.running", { n: running })}</span>
              </strong>
            )}
          </button>
        ))}
      </div>
      <span className="spring" />
      <button
        type="button"
        className="quick"
        data-id="open-palette"
        title={t("palette.title")}
        onClick={() => palette.set(true)}
      >
        <Icon name="search" />
        <span>{t("palette.open")}</span>
        <kbd>Ctrl K</kbd>
      </button>
      <Activity />
      <p className="local" title={t("settings.privacy")}>
        <Icon name="shield" />
        <span>{t(outward ? "activity.outward" : "activity.local")}</span>
      </p>
    </nav>
  );
}

const TONES: Record<Tone, IconName> = { good: "check", info: "info", bad: "warning" };

function Toasts() {
  const t = useText();
  const all = useStore(toasts);
  return (
    <div className="toasts" role="status">
      {all.map((m) => (
        <div key={m.id} className="toast" data-tone={m.tone}>
          <span className="toast-icon">
            <Icon name={TONES[m.tone]} />
          </span>
          <span>{m.text}</span>
          {m.action && (
            <Button
              kind="quiet"
              id="toast-action"
              onClick={() => {
                m.action?.run();
                closeToast(m.id);
              }}
            >
              {t(m.action.label)}
            </Button>
          )}
          <IconButton label={t("toast.close")} icon="close" onClick={() => closeToast(m.id)} />
          {m.tone !== "bad" && <i className="life" onAnimationEnd={() => closeToast(m.id)} />}
        </div>
      ))}
    </div>
  );
}

export function App() {
  const t = useText();
  const current = useStore(screen);
  const searching = useStore(palette);
  const { welcomed, display } = useSettings();
  const letters = display.letters ?? true;
  const page = useRef<HTMLElement>(null);
  const before = useRef(current);
  const [over, setOver] = useState(false);
  useEffect(() => {
    onDrag(setOver);
    const noMenu = (e: Event) => {
      const editable = e.target instanceof HTMLElement && e.target.closest("input, textarea");
      if (!editable) e.preventDefault();
    };
    window.addEventListener("contextmenu", noMenu);
    return () => {
      window.removeEventListener("contextmenu", noMenu);
    };
  }, []);
  useEffect(() => {
    // Pendant l'accueil, une seule chose à l'écran.
    if (!welcomed) return;
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [welcomed]);
  useEffect(() => (letters ? undefined : quietLetters()), [letters]);
  useEffect(() => {
    if (before.current === current) return;
    before.current = current;
    // Le bouton qui a changé d'écran a pu disparaître avec l'ancien : le clavier reprend au début
    // du nouveau, et un lecteur d'écran en dit le nom.
    if (document.activeElement === document.body) page.current?.focus({ preventScroll: true });
  }, [current]);
  if (!welcomed)
    return (
      <>
        <Welcome />
        <Toasts />
      </>
    );
  return (
    <>
      <Rail />
      <main
        key={current}
        ref={page}
        className="screen"
        data-screen={current}
        aria-label={t(`nav.${current}`)}
        tabIndex={-1}
      >
        {current === "library" && <Library />}
        {current === "studio" && <Studio />}
        {current === "flows" && <Flows />}
        {current === "jobs" && <Jobs />}
        {current === "settings" && <Settings />}
        {current === "help" && <Help />}
      </main>
      {searching && <Palette />}
      <Toasts />
      {over && (
        <div className="drop">
          <span className="badge-icon large" data-hue="import">
            <Icon name="import" />
          </span>
          <strong>{t("library.drop")}</strong>
        </div>
      )}
    </>
  );
}
