/** Scènes : des photos prises ensemble, à accorder sur la meilleure d'entre elles. */

import type { Cohort, CohortListResponse, CohortMember } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call, noteThumbnails } from "../api.ts";
import { type Translate, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { mergeScenes, query, referTo, revision, splitScene, spread } from "../library.ts";
import { openPhoto, sceneCount } from "../nav.ts";
import { fail } from "../notices.ts";
import { useStore } from "../store.ts";
import { Button, Empty, MenuButton, Thumb } from "../ui.tsx";

const PAGE = 5;

function useScenes() {
  const { projectId } = useStore(query);
  const at = useStore(revision);
  const [wanted, setWanted] = useState(PAGE);
  const [found, setFound] = useState<CohortListResponse | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `at` signale un catalogue changé.
  useEffect(() => {
    let current = true;
    const read = async () => {
      const items: Cohort[] = [];
      let last: CohortListResponse;
      do {
        last = await call("cohort.list", { projectId, offset: items.length, limit: PAGE });
        for (const s of last.items) noteThumbnails(s.members.map((m) => m.photo));
        items.push(...last.items);
      } while (last.items.length > 0 && items.length < Math.min(wanted, last.total));
      if (!current) return;
      setFound({ ...last, items });
      sceneCount.set(last.total);
    };
    read().catch(fail);
    return () => {
      current = false;
    };
  }, [projectId, wanted, at]);
  return { found, more: () => setWanted((n) => n + PAGE) };
}

/** Écart avec la référence, en mots simples. Trop petit pour se voir : rien. */
function gapText(t: Translate, gap: CohortMember["gap"]): string {
  if (!gap) return t("scene.unmeasured");
  const said: string[] = [];
  if (Math.abs(gap.exposure) >= 0.2)
    said.push(t(gap.exposure < 0 ? "scene.darker" : "scene.lighter"));
  if (Math.abs(gap.warmth) >= 6) said.push(t(gap.warmth > 0 ? "scene.warmer" : "scene.cooler"));
  return said.join(", ") || t("scene.alike");
}

function Scene({ scene, next }: { scene: Cohort; next: Cohort | undefined }) {
  const t = useText();
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const { members, referenceId } = scene;
  const chosen = members.map((m) => m.photo.assetId).filter((id) => picked.has(id));
  const others = members.map((m) => m.photo.assetId).filter((id) => id !== referenceId);
  const first = members[0]?.photo;
  const flip = (id: string) =>
    setPicked((now) => {
      const after = new Set(now);
      if (!after.delete(id)) after.add(id);
      return after;
    });
  return (
    <li className="card group-card wide" data-id="scene" data-hue="sort">
      <div className="row">
        <h2 className="ellipsis">{first?.takenAt ? t.date(first.takenAt) : t("scene.undated")}</h2>
        <span className="muted">{t.count("library.count", members.length)}</span>
        {scene.manual && <span className="pill">{t("scene.manual")}</span>}
      </div>
      <ul className="twins">
        {members.map(({ photo, gap }) => {
          const reference = photo.assetId === referenceId;
          return (
            <li
              key={photo.assetId}
              className="twin"
              data-best={reference}
              data-picked={picked.has(photo.assetId)}
            >
              <button
                type="button"
                className="tile-photo"
                aria-pressed={picked.has(photo.assetId)}
                aria-label={t("scene.pick", { name: photo.fileName })}
                onClick={() => flip(photo.assetId)}
                onDoubleClick={() => openPhoto(photo.assetId)}
              >
                <Thumb assetId={photo.assetId} />
                {reference && (
                  <span className="chip" data-hue="sort">
                    <Icon name="star" />
                    {t("scene.reference")}
                  </span>
                )}
                {picked.has(photo.assetId) && (
                  <span className="flag" data-flag="picked">
                    <Icon name="picked" />
                  </span>
                )}
              </button>
              <span className="row pack">
                <span className="muted spring ellipsis">
                  {reference ? photo.fileName : gapText(t, gap)}
                </span>
                <MenuButton
                  label={t("style.actions", { name: photo.fileName })}
                  icon="more"
                  items={[
                    {
                      id: "scene-refer",
                      label: t("scene.refer"),
                      icon: "star",
                      disabled: reference,
                      run: () => void referTo(scene, photo.assetId),
                    },
                    {
                      id: "scene-open",
                      label: t("library.open"),
                      icon: "studio",
                      run: () => openPhoto(photo.assetId),
                    },
                  ]}
                />
              </span>
            </li>
          );
        })}
      </ul>
      <div className="row">
        <Button
          kind="primary"
          hue="sort"
          icon="smart"
          id="scene-match"
          busy={busy}
          onClick={() => {
            setBusy(true);
            void spread(others, { kind: "match", assetId: referenceId }).finally(() =>
              setBusy(false),
            );
          }}
        >
          {t("scene.match")}
        </Button>
        <Button
          icon="split"
          id="scene-split"
          disabled={chosen.length === 0 || chosen.length === members.length}
          title={t("scene.split_text")}
          onClick={() => void splitScene(scene, chosen).then(() => setPicked(new Set()))}
        >
          {t("scene.split")}
        </Button>
        {next && (
          <Button
            kind="quiet"
            icon="down"
            id="scene-merge"
            onClick={() => void mergeScenes(scene, next)}
          >
            {t("scene.merge")}
          </Button>
        )}
      </div>
    </li>
  );
}

export function Scenes() {
  const t = useText();
  const { found, more } = useScenes();
  return (
    <>
      <p className="note padded">{t("group.scenes_text")}</p>
      <div className="scroll groups" aria-busy={!found}>
        {found?.total === 0 && (
          <Empty icon="album" title={t("scene.none")} text={t("scene.none_text")} />
        )}
        <ul className="job-list">
          {found?.items.map((s, i) => (
            <Scene key={s.cohortId} scene={s} next={found.items[i + 1]} />
          ))}
        </ul>
        {found && found.undated > 0 && (
          <p className="note padded">{t.count("scene.without_date", found.undated)}</p>
        )}
        {found && found.items.length < found.total && (
          <div className="padded">
            <Button id="more-groups" onClick={more}>
              {t("scene.more")}
            </Button>
          </div>
        )}
      </div>
    </>
  );
}
