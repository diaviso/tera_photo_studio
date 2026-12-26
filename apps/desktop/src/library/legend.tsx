/** Légende : ce que l'auteur a écrit dans le fichier de la photo. Lue, jamais modifiée. */

import { call } from "../api.ts";
import { useText } from "../i18n.ts";
import { cleanName, tagAll } from "../library.ts";
import { Button, usePhoto, useReply } from "../ui.tsx";

export function LegendCard({ assetId }: { assetId: string }) {
  const t = useText();
  const there = usePhoto(assetId)?.summary.status === "available";
  // Le fichier est relu : pas à chaque photo que l'on ne fait que survoler aux flèches.
  const { data, error } = useReply(
    there ? assetId : null,
    () => call("asset.legend", { assetId }),
    400,
  );
  if (error) {
    return (
      <p className="note">
        {t("legend.unread")} {t.message(error)}
      </p>
    );
  }
  if (!data) return null;
  const { title, caption, creators, rights, keywords } = data;
  const lines = [
    [t("legend.name"), title],
    [t("legend.caption"), caption],
    [t("legend.creators"), creators.join(", ")],
    [t("legend.rights"), rights],
    [t("legend.keywords"), keywords.join(", ")],
  ].filter((l): l is [string, string] => !!l[1]);
  // Deux mots qui ne diffèrent que par les majuscules font une seule étiquette.
  const names = new Map(
    keywords.flatMap((k) => {
      const name = cleanName(k);
      return name ? [[name.toLowerCase(), name] as const] : [];
    }),
  );
  return (
    <section className="block" data-id="legend">
      <h3>{t("legend.title")}</h3>
      {lines.length === 0 ? (
        <p className="note">{t("legend.none")}</p>
      ) : (
        <dl className="legend">
          {lines.map(([name, text]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{text}</dd>
            </div>
          ))}
        </dl>
      )}
      {names.size > 0 && (
        <Button icon="tag" id="legend-tags" onClick={() => tagAll([assetId], [...names.values()])}>
          {t("legend.to_tags")}
        </Button>
      )}
    </section>
  );
}
