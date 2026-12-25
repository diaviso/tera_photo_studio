/** Deux à quatre photos côte à côte, en grand, pour choisir la meilleure. */

import { useEffect, useRef, useState } from "react";
import { thumbnailUrl } from "../api.ts";
import { useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { listing, mark, rate } from "../library.ts";
import { openPhoto } from "../nav.ts";
import { request } from "../preview.ts";
import { useStore, value } from "../store.ts";
import { Button, Flags, IconButton, Stars, usePhoto } from "../ui.tsx";
import { SIGNALS } from "./grid.tsx";

export const survey = value<string[]>([]);

/** L'image à la taille de sa place, calculée par le moteur ; la vignette en attendant. */
function Picture({ assetId }: { assetId: string }) {
  const photo = usePhoto(assetId);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [ready, setReady] = useState(false);
  const size = photo?.summary.size;
  const width = size?.width;
  const height = size?.height;
  useEffect(() => {
    const target = canvas.current;
    const room = target?.parentElement;
    if (!target || !room || !width || !height) return;
    let current = true;
    let timer = 0;
    const draw = async () => {
      const k = Math.min(
        (room.clientWidth * devicePixelRatio) / width,
        (room.clientHeight * devicePixelRatio) / height,
        1,
      );
      const output = {
        width: Math.max(1, Math.round(width * k)),
        height: Math.max(1, Math.round(height * k)),
      };
      const area = { x: 0, y: 0, size: { width, height }, output };
      const picture = await request(assetId, null, area);
      if (!current || !picture) return;
      target.width = output.width;
      target.height = output.height;
      target.getContext("2d")?.drawImage(picture.canvas, 0, 0);
      setReady(true);
    };
    const observer = new ResizeObserver(() => {
      clearTimeout(timer);
      timer = window.setTimeout(() => void draw(), 120);
    });
    observer.observe(room);
    return () => {
      current = false;
      clearTimeout(timer);
      observer.disconnect();
    };
  }, [assetId, width, height]);
  return (
    <div className="survey-photo" data-ready={ready}>
      <img src={thumbnailUrl(assetId)} alt="" draggable={false} />
      <canvas ref={canvas} />
    </div>
  );
}

function Candidate({ assetId, rank }: { assetId: string; rank: number }) {
  const t = useText();
  const photo = usePhoto(assetId);
  const { items } = useStore(listing);
  const quick = [...items.values()].find((a) => a.assetId === assetId);
  const summary = quick ?? photo?.summary;
  return (
    <li className="candidate" data-flag={summary?.flag} data-id="candidate">
      <Picture assetId={assetId} />
      <div className="candidate-bar">
        <kbd>{rank}</kbd>
        <button type="button" className="link ellipsis" onClick={() => openPhoto(assetId)}>
          {summary?.fileName ?? "…"}
        </button>
        <span className="marks">
          {summary?.signals.map((s) => (
            <span key={s} className="mark" title={t(SIGNALS[s])}>
              <Icon name={s} />
              <span className="hidden">{t(SIGNALS[s])}</span>
            </span>
          ))}
        </span>
        <span className="spring" />
        <span className="muted">{summary && t.megapixels(summary.size)}</span>
      </div>
      <div className="candidate-bar">
        <Stars value={summary?.rating ?? 0} onChange={(n) => rate([assetId], n)} />
        <span className="spring" />
        <Flags value={summary?.flag ?? "unmarked"} onChange={(f) => mark([assetId], f)} />
      </div>
    </li>
  );
}

export function Survey() {
  const t = useText();
  const ids = useStore(survey);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.focus(), []);
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: Échap et 1 à 4, en plus des boutons.
    <div
      ref={box}
      className="main survey"
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key === "Escape") survey.set([]);
        const id = ids[Number(e.key) - 1];
        if (id && !e.ctrlKey) mark([id], "picked");
      }}
    >
      <header className="toolbar">
        <Button icon="before" id="survey-close" onClick={() => survey.set([])}>
          {t("survey.back")}
        </Button>
        <h1>{t("survey.title")}</h1>
        <span className="muted">{t("survey.hint", { n: ids.length })}</span>
        <span className="spring" />
        <IconButton label={t("toast.close")} icon="close" onClick={() => survey.set([])} />
      </header>
      <ul className="candidates" data-count={ids.length}>
        {ids.map((id, i) => (
          <Candidate key={id} assetId={id} rank={i + 1} />
        ))}
      </ul>
    </div>
  );
}
