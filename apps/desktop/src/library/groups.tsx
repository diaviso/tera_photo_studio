/** Copies, photos ressemblantes, rafales : des propositions. Rien ne s'efface tout seul. */

import type { AssetSummary, DuplicateGroup, DuplicateKind } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call, noteThumbnails } from "../api.ts";
import { analyze } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import {
  dismiss,
  keepOnly,
  mark,
  overview,
  query,
  rate,
  remove,
  revealPhoto,
  revision,
} from "../library.ts";
import { openPhoto } from "../nav.ts";
import { fail } from "../notices.ts";
import { useStore } from "../store.ts";
import { Button, Empty, Stars, Thumb } from "../ui.tsx";
import { survey } from "./survey.tsx";

const PAGE = 20;

/** Les groupes lus se relisent ensemble quand le catalogue change. */
function useGroups(kind: DuplicateKind) {
  const { projectId } = useStore(query);
  const at = useStore(revision);
  const [wanted, setWanted] = useState(PAGE);
  const [found, setFound] = useState<{ items: DuplicateGroup[]; total: number } | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `at` signale un catalogue changé.
  useEffect(() => {
    let current = true;
    const read = async () => {
      const items: DuplicateGroup[] = [];
      let total = 0;
      do {
        const limit = Math.min(50, wanted - items.length);
        const request = { projectId, kind, offset: items.length, limit };
        const got = await call("duplicates.list", request);
        total = got.total;
        for (const g of got.items) noteThumbnails(g.assets);
        items.push(...got.items);
        if (got.items.length === 0) break;
      } while (items.length < Math.min(wanted, total));
      if (current) setFound({ items, total });
    };
    read().catch(fail);
    return () => {
      current = false;
    };
  }, [projectId, kind, wanted, at]);
  return { found, more: () => setWanted((n) => n + PAGE) };
}

function Photo({ photo, best }: { photo: AssetSummary; best: boolean }) {
  const t = useText();
  return (
    <li className="twin" data-flag={photo.flag} data-best={best}>
      <button
        type="button"
        className="tile-photo"
        aria-label={t("groups.open", { name: photo.fileName })}
        title={t("library.open")}
        onClick={() => openPhoto(photo.assetId)}
      >
        <Thumb assetId={photo.assetId} />
        {best && (
          <span className="chip" data-hue="sort">
            <Icon name="star" />
            {t("groups.best")}
          </span>
        )}
        {photo.flag !== "unmarked" && (
          <span className="flag" data-flag={photo.flag}>
            <Icon name={photo.flag} />
          </span>
        )}
      </button>
      <span className="name" title={photo.fileName}>
        {photo.fileName}
      </span>
      <span className="size">
        <span>
          {photo.size.width} × {photo.size.height}
        </span>
        <span>{t.bytes(photo.fileBytes)}</span>
      </span>
      <span className="size">
        <Stars value={photo.rating} onChange={(n) => rate([photo.assetId], n)} />
      </span>
    </li>
  );
}

function Card({ group }: { group: DuplicateGroup }) {
  const t = useText();
  const { kind, assets, places } = group;
  const [best, ...others] = assets;
  if (!best) return null;
  if (kind === "copies")
    return (
      <li className="card group-card" data-id="group" data-hue="sort">
        <div className="twin">
          <button
            type="button"
            className="tile-photo"
            aria-label={t("groups.open", { name: best.fileName })}
            onClick={() => openPhoto(best.assetId)}
          >
            <Thumb assetId={best.assetId} />
          </button>
        </div>
        <div className="card-body">
          <h2 className="ellipsis">{best.fileName}</h2>
          <p className="muted">{t("groups.copies_n", { n: places.length })}</p>
          <ul className="places">
            {places.map((p, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: deux dossiers peuvent porter le même nom.
              <li key={i} data-lost={!p.available}>
                <Icon name={p.available ? "folder" : "warning"} />
                <strong className="ellipsis">{p.folderName}</strong>
                <span className="muted ellipsis">{p.fileName}</span>
              </li>
            ))}
          </ul>
          <div className="row">
            <Button icon="folder" onClick={() => void revealPhoto(best.assetId)}>
              {t("actions.reveal")}
            </Button>
          </div>
        </div>
      </li>
    );
  const rest = others.map((a) => a.assetId);
  const ids = assets.map((a) => a.assetId);
  return (
    <li className="card group-card wide" data-id="group" data-hue="sort">
      <ul className="twins">
        {assets.map((a, i) => (
          <Photo key={a.assetId} photo={a} best={i === 0} />
        ))}
      </ul>
      <div className="row">
        <Button
          icon="picked"
          hue="sort"
          id="keep-best"
          onClick={() => void keepOnly(best.assetId, rest)}
        >
          {t("groups.keep_best")}
        </Button>
        <Button icon="compare" id="compare-group" onClick={() => survey.set(ids.slice(0, 4))}>
          {t("survey.open")}
        </Button>
        <Button icon="trash" id="remove-others" onClick={() => void remove(rest)}>
          {t.count("groups.remove_others", rest.length)}
        </Button>
        {assets.some((a) => a.flag !== "unmarked") && (
          <Button kind="quiet" icon="unmarked" onClick={() => mark(ids, "unmarked")}>
            {t("flag.unmark")}
          </Button>
        )}
        <span className="spring" />
        <Button kind="quiet" icon="close" id="dismiss" onClick={() => void dismiss(ids)}>
          {t("groups.dismiss")}
        </Button>
      </div>
    </li>
  );
}

export function Groups({ kind }: { kind: DuplicateKind }) {
  const t = useText();
  const { found, more } = useGroups(kind);
  const left = useStore(overview)?.counts.unanalyzed ?? 0;
  return (
    <>
      <p className="note padded">{t(`group.${kind}_text` as Key)}</p>
      {left > 0 && (
        <div className="advice inline">
          <Icon name="analyze" />
          <span>{t.count("groups.unanalyzed", left)}</span>
          <Button hue="sort" onClick={() => void analyze([])}>
            {t("actions.analyze")}
          </Button>
        </div>
      )}
      <div className="scroll groups" aria-busy={!found}>
        {found?.total === 0 && (
          <Empty icon={kind} title={t("groups.none")} text={t("groups.none_text")} />
        )}
        <ul className="job-list">
          {found?.items.map((g) => (
            <Card key={`${g.kind}-${g.assets[0]?.assetId}`} group={g} />
          ))}
        </ul>
        {found && found.items.length < found.total && (
          <div className="padded">
            <Button id="more-groups" onClick={more}>
              {t("groups.more")}
            </Button>
          </div>
        )}
      </div>
    </>
  );
}
