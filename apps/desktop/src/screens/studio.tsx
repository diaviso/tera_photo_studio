import type { ArtifactRef } from "@teraphoto/contracts";
import { useCallback, useEffect, useRef, useState } from "react";
import { call } from "../api.ts";
import { jobs } from "../data.ts";
import { Filmstrip } from "../filmstrip.tsx";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { Facts } from "../library/details.tsx";
import { mark, rate, revealPhoto } from "../library.ts";
import { go, opened, type Tab, tab } from "../nav.ts";
import { EnlargePanel } from "../panels/enlarge.tsx";
import { ExportPanel } from "../panels/export.tsx";
import { useStore } from "../store.ts";
import {
  Button,
  Empty,
  Flags,
  IconButton,
  Panel,
  Segments,
  Stars,
  usePhoto,
  useReply,
} from "../ui.tsx";
import { type Mode, Viewer } from "../viewer.tsx";

/** Résultats de la photo, relus à chaque travail terminé. */
function useResults(assetId: string): { list: ArtifactRef[]; fresh: string | null } {
  const all = useStore(jobs);
  const count = all.filter((j) => j.assetId === assetId && j.state === "completed").length;
  const [found, setFound] = useState<{ list: ArtifactRef[]; fresh: string | null }>({
    list: [],
    fresh: null,
  });
  const known = useRef<Set<string> | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `count` signale un résultat de plus.
  useEffect(() => {
    let current = true;
    const states = ["completed" as const];
    call("queue.list", { assetId, batchId: null, states, cursor: null, limit: 100 })
      .then(({ items }) => {
        if (!current) return;
        const list = items.flatMap((j) => (j.artifact ? [j.artifact] : []));
        // Nouveau seulement s'il arrive pendant que la photo est ouverte.
        const before = known.current;
        const fresh = before && list.find((r) => !before.has(r.artifactId))?.artifactId;
        known.current = new Set(list.map((r) => r.artifactId));
        setFound({ list, fresh: fresh ?? null });
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [assetId, count]);
  return found;
}

function Guard({ artifactId }: { artifactId: string }) {
  const t = useText();
  const { data } = useReply(artifactId, () => call("guard.get", { artifactId }));
  if (!data) return null;
  const titles: Record<string, Key> = { PASS: "guard.pass", REVIEW: "guard.review" };
  return (
    <div className={`guard ${data.verdict === "PASS" ? "good" : "bad"}`} data-id="guard">
      <Icon name={data.verdict === "PASS" ? "shield" : "warning"} />
      <div>
        <strong>{t(titles[data.verdict] ?? "guard.reject")}</strong>
        <span className="muted"> · {t("guard.strict")}</span>
        {data.reasonKeys.map((k) => (
          <p key={k}>{t.message(k)}</p>
        ))}
      </div>
    </div>
  );
}

function Results(props: {
  results: ArtifactRef[];
  chosen: ArtifactRef | null;
  onChoose: (artifactId: string) => void;
}) {
  const t = useText();
  return (
    <div className="choices">
      {props.results.map((r) => (
        <label key={r.artifactId}>
          <input
            type="radio"
            name="result"
            checked={r.artifactId === props.chosen?.artifactId}
            onChange={() => props.onChoose(r.artifactId)}
          />
          <span>{t.pixels(r.size)}</span>
          <span className="muted">{t.megapixels(r.size)}</span>
        </label>
      ))}
    </div>
  );
}

function Info({ assetId }: { assetId: string }) {
  const t = useText();
  const photo = usePhoto(assetId);
  if (!photo) return null;
  return (
    <Panel title={t("studio.info")} id="info" icon="info">
      <Facts assetId={assetId} />
      <dl className="facts">
        <dt>{t("studio.depth")}</dt>
        <dd>{t("studio.bits", { n: photo.bitDepth })}</dd>
        <dt>{t("studio.profile")}</dt>
        <dd>{photo.iccName ?? t("studio.profile_none")}</dd>
        <dt>{t("studio.gps")}</dt>
        <dd>{photo.hasGps ? t("studio.gps_yes") : t("studio.gps_no")}</dd>
        <dt>{t("size.print")}</dt>
        <dd>{t.print(photo.summary.size)}</dd>
      </dl>
      <p className="note">{t("settings.originals")}</p>
    </Panel>
  );
}

function Open({ assetId }: { assetId: string }) {
  const t = useText();
  const photo = usePhoto(assetId);
  const { list, fresh } = useResults(assetId);
  const [chosen, setChosen] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("split");
  const [revealed, setRevealed] = useState<string | null>(null);
  const shown = useStore(tab);
  // Un nouveau résultat s'affiche dès qu'il est prêt, en comparaison.
  useEffect(() => {
    if (!fresh) return;
    setChosen(null);
    setMode("split");
  }, [fresh]);
  const onRevealed = useCallback(() => setRevealed(fresh), [fresh]);
  const result = list.find((r) => r.artifactId === chosen) ?? list[0] ?? null;
  const summary = photo?.summary;
  return (
    <div className="with-panel">
      <div className="main">
        {summary ? (
          <Viewer
            assetId={assetId}
            size={summary.size}
            result={result}
            mode={mode}
            onMode={setMode}
            fresh={fresh === revealed ? null : fresh}
            onRevealed={onRevealed}
          />
        ) : (
          <div className="stage" />
        )}
        <Filmstrip assetId={assetId} />
      </div>
      <aside className="side" aria-label={t("studio.tools")}>
        <header className="side-head">
          <div className="row pack">
            <h1 className="ellipsis" title={summary?.fileName}>
              {summary?.fileName ?? "…"}
            </h1>
            <span className="spring" />
            <IconButton
              label={t("actions.reveal")}
              icon="folder"
              onClick={() => void revealPhoto(assetId)}
            />
          </div>
          <div className="judge">
            <Stars value={summary?.rating ?? 0} onChange={(n) => rate([assetId], n)} />
            <Flags value={summary?.flag ?? "unmarked"} onChange={(f) => mark([assetId], f)} />
          </div>
          <Segments<Tab>
            label={t("studio.tools")}
            id="tab"
            value={shown}
            onChange={tab.set}
            options={[
              { value: "enlarge", label: t("enlarge.title"), icon: "upscale" },
              { value: "export", label: t("export.title"), icon: "export", hue: "export" },
              { value: "info", label: t("studio.info"), icon: "info", hue: "import" },
            ]}
          />
        </header>
        <div className="side-body tabbed" key={shown}>
          {shown === "enlarge" && (
            <>
              {summary && <EnlargePanel assetIds={[assetId]} size={summary.size} />}
              <Panel title={t("studio.results")} id="results" icon="result">
                {list.length === 0 && <p className="note">{t("studio.no_result")}</p>}
                {result && (
                  <>
                    <Results results={list} chosen={result} onChoose={setChosen} />
                    <Guard artifactId={result.artifactId} />
                    <Button icon="export" id="to-export" onClick={() => tab.set("export")}>
                      {t("studio.to_export")}
                    </Button>
                  </>
                )}
              </Panel>
            </>
          )}
          {shown === "export" && (
            <>
              {list.length > 1 && (
                <Panel title={t("export.result")} id="results" icon="result">
                  <Results results={list} chosen={result} onChoose={setChosen} />
                </Panel>
              )}
              <ExportPanel
                key={result?.artifactId}
                artifactIds={result ? [result.artifactId] : []}
                onEnlarge={() => tab.set("enlarge")}
              />
            </>
          )}
          {shown === "info" && <Info assetId={assetId} />}
        </div>
      </aside>
    </div>
  );
}

export function Studio() {
  const t = useText();
  const assetId = useStore(opened);
  if (assetId) return <Open key={assetId} assetId={assetId} />;
  return (
    <Empty icon="studio" title={t("studio.empty")} text={t("studio.empty_text")}>
      <Button kind="primary" onClick={() => go("library")}>
        {t("studio.go_library")}
      </Button>
    </Empty>
  );
}
