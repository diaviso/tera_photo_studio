import type { ArtifactRef, PixelSize } from "@teraphoto/contracts";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call } from "../api.ts";
import { jobs } from "../data.ts";
import { Filmstrip } from "../filmstrip.tsx";
import { useText } from "../i18n.ts";
import { Facts } from "../library/details.tsx";
import { mark, rate, revealPhoto } from "../library.ts";
import { go, opened, type Tab, tab } from "../nav.ts";
import { fail } from "../notices.ts";
import { CropFrame, CropPanel } from "../panels/crop.tsx";
import { EnlargePanel } from "../panels/enlarge.tsx";
import { ExportPanel } from "../panels/export.tsx";
import { GuardCard } from "../panels/guard.tsx";
import { OutsidePanel } from "../panels/outside.tsx";
import { PeopleFrame, PeoplePanel } from "../panels/people.tsx";
import { RepairFrame, RepairPanel } from "../panels/repair.tsx";
import { RetouchBar, RetouchPanel } from "../panels/retouch.tsx";
import { marked, marking, ZonesFrame, ZonesPanel } from "../panels/zones.tsx";
import { closePeople, openPeople } from "../people/session.ts";
import type { Shot } from "../preview.ts";
import { measure } from "../retouch/histogram.tsx";
import { FRAMING, without } from "../retouch/recipe.ts";
import { closeRecipe, openRecipe, useSession } from "../retouch/session.ts";
import { picking, WhitePicker } from "../retouch/white.tsx";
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
import { type Mode, type Place, Viewer } from "../viewer.tsx";

const MADE = ["completed" as const, "needs_review" as const];

interface Results {
  list: ArtifactRef[];
  /** Arrivé pendant que la photo est ouverte. */
  fresh: string | null;
  /** Ceux qui attendent l'avis de l'utilisateur. */
  waiting: Set<string>;
}

/** Résultats de la photo, relus à chaque travail terminé et à chaque avis donné. */
function useResults(assetId: string): Results {
  const all = useStore(jobs);
  const mine = all.filter((j) => j.assetId === assetId && MADE.some((s) => s === j.state));
  const count = mine.map((j) => j.jobId + j.state).join();
  const [found, setFound] = useState<Results>({ list: [], fresh: null, waiting: new Set() });
  const known = useRef<Set<string> | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `count` signale un résultat de plus.
  useEffect(() => {
    let current = true;
    call("queue.list", { assetId, batchId: null, states: MADE, cursor: null, limit: 100 })
      .then(({ items }) => {
        if (!current) return;
        const list = items.flatMap((j) => (j.artifact ? [j.artifact] : []));
        // Nouveau seulement s'il arrive pendant que la photo est ouverte.
        const before = known.current;
        const fresh = before && list.find((r) => !before.has(r.artifactId))?.artifactId;
        known.current = new Set(list.map((r) => r.artifactId));
        const asked = items.flatMap((j) => (j.state === "needs_review" ? [j.artifact] : []));
        const waiting = new Set(asked.flatMap((r) => (r ? [r.artifactId] : [])));
        setFound({ list, fresh: fresh ?? null, waiting });
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [assetId, count]);
  return found;
}

function ResultList(props: {
  results: ArtifactRef[];
  waiting: Set<string>;
  chosen: string | null;
  /** Recette d'aujourd'hui : un résultat plus ancien le dit. */
  current: string | undefined;
  onChoose: (artifactId: string | null) => void;
  /** Taille de la photo elle-même, si on peut la choisir aussi. */
  own?: PixelSize;
}) {
  const t = useText();
  const { own, chosen, current } = props;
  return (
    <div className="choices">
      {own && (
        <label>
          <input
            type="radio"
            name="result"
            checked={chosen === null}
            data-id="own-size"
            onChange={() => props.onChoose(null)}
          />
          <span>{t.pixels(own)}</span>
          <span className="note under">{t("export.own_size")}</span>
        </label>
      )}
      {props.results.map((r) => (
        <label key={r.artifactId}>
          <input
            type="radio"
            name="result"
            checked={r.artifactId === chosen}
            onChange={() => props.onChoose(r.artifactId)}
          />
          <span>{t.pixels(r.size)}</span>
          <span className={r.revisionId === current ? "muted" : "problem under"}>
            {r.revisionId === current ? t.megapixels(r.size) : t("studio.stale")}
          </span>
          {props.waiting.has(r.artifactId) && (
            <span className="problem under">{t("guard.review")}</span>
          )}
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
      <div className="judge">
        <Stars value={photo.summary.rating} onChange={(n) => rate([assetId], n)} />
        <Flags value={photo.summary.flag} onChange={(f) => mark([assetId], f)} />
      </div>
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

/** Taille de la photo d'où vient ce résultat, retouchée comme à ce moment-là. */
function useOrigin(assetId: string, result: ArtifactRef | null): PixelSize | null {
  const { data } = useReply(result?.artifactId ?? null, () =>
    call("compare.resolve", { assetId, artifactIds: result ? [result.artifactId] : [] }),
  );
  const found = data?.items[0];
  if (!found) return null;
  const { size } = found.artifact;
  const { scaleX, scaleY } = found.transform;
  return {
    width: Math.round(size.width / scaleX),
    height: Math.round(size.height / scaleY),
  };
}

const SHOWN = {
  artifactId: null,
  revisionId: null,
  draft: null,
  uncropped: false,
  untouched: false,
};

/** Versions de la photo à montrer, selon l'onglet et le résultat choisi. */
function useShots(assetId: string, result: ArtifactRef | null, shown: Tab, whole?: PixelSize) {
  const t = useText();
  const s = useSession();
  const origin = useOrigin(assetId, result);
  const [cropping, people] = [shown === "crop", shown === "people"];
  const { seen: recipe, check } = s ?? {};
  const lit = useStore(marking) && shown === "zones";
  // La zone choisie change avec la recette : la même recette remontre la même zone.
  const seen = useMemo(() => recipe && marked(recipe, lit), [recipe, lit]);
  return useMemo((): { before: Shot | null; after: Shot } | null => {
    if (!seen || !check) return null;
    // Les personnes se cherchent sur la photo d'origine, entière.
    if (people) {
      if (!whole) return null;
      const ask = { ...SHOWN, draft: {}, uncropped: true };
      const label = t("studio.photo");
      return { before: null, after: { key: "whole", version: "", size: whole, label, ask } };
    }
    if (cropping) {
      const draft = without(seen, ["crop"]);
      const version = JSON.stringify(draft);
      const ask = { ...SHOWN, draft, uncropped: true };
      const label = t("studio.photo");
      return { before: null, after: { key: "frame", version, size: check.frame, label, ask } };
    }
    if (result && origin) {
      const { artifactId, revisionId, size } = result;
      const photo = {
        key: revisionId,
        version: revisionId,
        size: origin,
        label: t("studio.photo"),
        ask: { ...SHOWN, revisionId },
      };
      const made = { key: artifactId, version: "", size, label: t("studio.result") };
      return { before: photo, after: { ...made, ask: { ...SHOWN, artifactId } } };
    }
    const framed = Object.fromEntries(FRAMING.map((n) => [n, seen[n]]));
    const { size } = check;
    const plain = without(seen, FRAMING);
    const edited = Object.keys(plain).length > 0;
    return {
      before: edited
        ? {
            key: "before",
            version: JSON.stringify(framed),
            size,
            label: t("studio.before"),
            ask: { ...SHOWN, draft: seen, untouched: true },
          }
        : null,
      after: {
        key: "photo",
        version: JSON.stringify(seen),
        size,
        label: edited ? t("studio.after") : t("studio.photo"),
        ask: { ...SHOWN, draft: seen },
      },
    };
  }, [t, seen, check, result, origin, cropping, people, whole]);
}

const OVERLAYS: Partial<Record<Tab, (place: Place) => ReactNode>> = {
  crop: (place) => <CropFrame place={place} />,
  zones: (place) => <ZonesFrame place={place} />,
  repair: (place) => <RepairFrame place={place} />,
  people: (place) => <PeopleFrame place={place} />,
};
const pipette = (place: Place) => <WhitePicker place={place} />;

function Open({ assetId }: { assetId: string }) {
  const t = useText();
  const photo = usePhoto(assetId);
  const s = useSession();
  const { list, fresh, waiting } = useResults(assetId);
  /** Résultat choisi à la main ; `null` : la photo elle-même. */
  const [picked, setPicked] = useState<string | null | undefined>(undefined);
  /** Une retouche se regarde seule, un agrandissement se compare. */
  const [alone, setAlone] = useState<Mode>("result");
  const [compared, setCompared] = useState<Mode>("split");
  const [revealed, setRevealed] = useState<string | null>(null);
  const shown = useStore(tab);
  const picks = useStore(picking);
  useEffect(() => {
    void openRecipe(assetId);
    openPeople(assetId).catch(fail);
    return () => {
      void closePeople();
      void closeRecipe();
    };
  }, [assetId]);
  // Un nouveau résultat s'affiche dès qu'il est prêt, en comparaison.
  useEffect(() => {
    if (!fresh) return;
    setPicked(undefined);
    setCompared("split");
  }, [fresh]);
  const onRevealed = useCallback(() => setRevealed(fresh), [fresh]);
  const current = s?.saved.snapshot.revisionId;
  const enlarged = list.filter(
    (r) => !s || !same(r.size, s.check.size) || r.revisionId !== current,
  );
  const latest = enlarged.find((r) => r.revisionId === current) ?? null;
  const chosen =
    picked === undefined ? latest : (enlarged.find((r) => r.artifactId === picked) ?? null);
  const comparing = shown === "enlarge" || shown === "export" || shown === "info";
  const result = comparing ? chosen : null;
  const summary = photo?.summary;
  const shots = useShots(assetId, result, shown, summary?.size);
  const made = shots?.after.key === result?.artifactId;
  /** Photo déjà rendue à sa taille avec la recette d'aujourd'hui. */
  const ready = list.find((r) => s && r.revisionId === current && same(r.size, s.check.size));
  const leaving = chosen ?? ready;
  const undecided = leaving !== undefined && waiting.has(leaving.artifactId);
  return (
    <div className="with-panel">
      <div className="main">
        {shots ? (
          <Viewer
            assetId={assetId}
            {...shots}
            mode={picks ? "result" : made ? compared : alone}
            onMode={made ? setCompared : setAlone}
            reveal={made && fresh !== revealed && fresh === result?.artifactId}
            onRevealed={onRevealed}
            framing={shown === "crop" ? "crop" : "photo"}
            overlay={picks ? pipette : OVERLAYS[shown]}
            handles={!picks}
            onPicture={measure}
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
          <Segments<Tab>
            label={t("studio.tools")}
            id="tab"
            look="tabs"
            value={shown}
            onChange={tab.set}
            options={[
              { value: "retouch", label: t("retouch.tab"), icon: "develop", hue: "sort" },
              { value: "crop", label: t("crop.tab"), icon: "crop", hue: "sort" },
              { value: "zones", label: t("zones.tab"), icon: "gradient", hue: "sort" },
              { value: "repair", label: t("repair.tab"), icon: "heal", hue: "sort" },
              { value: "people", label: t("people.tab"), icon: "people", hue: "sort" },
              { value: "enlarge", label: t("enlarge.title"), icon: "upscale" },
              { value: "export", label: t("export.title"), icon: "export", hue: "export" },
              { value: "info", label: t("studio.info"), icon: "info", hue: "import" },
            ]}
          />
        </header>
        <div className="side-body tabbed" key={shown}>
          {shown === "retouch" && <RetouchPanel />}
          {shown === "crop" && <CropPanel />}
          {shown === "zones" && <ZonesPanel />}
          {shown === "repair" && <RepairPanel />}
          {shown === "people" && <PeoplePanel />}
          {shown === "enlarge" && (
            <>
              {s && <EnlargePanel assetIds={[assetId]} size={s.check.size} />}
              {s && <OutsidePanel assetId={assetId} />}
              <Panel title={t("studio.results")} id="results" icon="result">
                {enlarged.length === 0 && <p className="note">{t("studio.no_result")}</p>}
                {enlarged.length > 0 && (
                  <ResultList
                    results={enlarged}
                    waiting={waiting}
                    chosen={chosen?.artifactId ?? null}
                    current={current}
                    onChoose={setPicked}
                  />
                )}
                {chosen && (
                  <>
                    <GuardCard artifactId={chosen.artifactId} />
                    <Button icon="export" id="to-export" onClick={() => tab.set("export")}>
                      {t("studio.to_export")}
                    </Button>
                  </>
                )}
              </Panel>
            </>
          )}
          {shown === "export" && s && (
            <>
              {enlarged.length > 0 && (
                <Panel title={t("export.result")} id="results" icon="result">
                  <ResultList
                    results={enlarged}
                    waiting={waiting}
                    chosen={chosen?.artifactId ?? null}
                    current={current}
                    onChoose={setPicked}
                    own={s.check.size}
                  />
                </Panel>
              )}
              {leaving && undecided && <GuardCard artifactId={leaving.artifactId} />}
              <ExportPanel
                key={chosen?.artifactId ?? "own"}
                undecided={undecided}
                artifactIds={leaving ? [leaving.artifactId] : []}
                assetIds={[assetId]}
                size={chosen?.size ?? s.check.size}
              />
            </>
          )}
          {shown === "info" && <Info assetId={assetId} />}
        </div>
        {(shown === "retouch" || shown === "crop" || shown === "zones" || shown === "repair") && (
          <RetouchBar />
        )}
      </aside>
    </div>
  );
}

const same = (a: PixelSize, b: PixelSize) => a.width === b.width && a.height === b.height;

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
