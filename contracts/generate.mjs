// Produit les types TypeScript à partir des schémas, eux-mêmes issus du Rust.
//   node generate.mjs           écrit generated/protocol.ts et generated/samples.ts
//   node generate.mjs --check   compare sans écrire
import { readFile, writeFile } from "node:fs/promises";
import { compile } from "json-schema-to-typescript";

const here = (p) => new URL(p, import.meta.url);
const json = async (p) => JSON.parse(await readFile(here(p), "utf8"));
const banner = "// Fichier généré par contracts/generate.mjs. Ne pas modifier à la main.\n";

const bundle = await json("schemas/protocol.schema.json");
const index = await json("schemas/commands.json");
const defined = index.commands.filter((c) => c.request);

const types = await compile({ $defs: bundle.$defs }, "TeraPhotoProtocol", {
  additionalProperties: false,
  bannerComment: "",
  format: false,
  ignoreMinAndMaxItems: true,
  unreachableDefinitions: true,
});

// Retire la racine, sans contenu, et les renvois internes de l'outil.
const clean = (text) =>
  text
    .replace(/export interface TeraPhotoProtocol \{[^}]*\}\n*/, "")
    .replace(/( \*\s*\n)? \* This (?:interface|type) was referenced by `TeraPhotoProtocol`'s JSON-Schema\n \* via the `definition` "\w+"\.\n/g, "")
    .replace(/\/\*\*\n \*\/\n/g, "")
    .trim();

const commands = defined.map((c) => `  "${c.name}": { request: ${c.request}; response: ${c.response} };`);
const protocol = `${banner}
${clean(types)}

export const PROTOCOL_VERSION = ${index.protocolVersion};

/** Canal Tauri de tous les événements. */
export const EVENT_CHANNEL = "${index.eventChannel}";

/** Commandes livrées à ce jour. Le nom Tauri remplace le point par \`_\`. */
export interface Commands {
${commands.join("\n")}
}

export type CommandName = keyof Commands;

export interface ApiSuccess<T> {
  protocolVersion: 1;
  correlationId: CorrelationId;
  ok: true;
  data: T;
}

export type ApiResult<T> = ApiSuccess<T> | ApiFailure;
`;

// Les mêmes exemples que les tests Rust, soumis ici au compilateur TypeScript.
const samples = await json("samples/commands.json");
const messages = await json("samples/messages.json");
const lines = [];
for (const c of defined) {
  for (const side of ["request", "response"]) {
    const list = JSON.stringify(samples[c.name][side]);
    lines.push(`export const ${c.name.replace(".", "_")}_${side}: P.Commands["${c.name}"]["${side}"][] = ${list};`);
  }
}
for (const [name, list] of Object.entries(messages)) {
  lines.push(`export const ${name}_samples: P.${name}[] = ${JSON.stringify(list)};`);
}
lines.push(
  "",
  "// Chaque ligne suivante doit être une erreur : sinon, le compilateur le signale.",
  "// @ts-expect-error champ inconnu",
  'export const no_1: P.AssetGetRequest = { assetId: "x", path: "C:/" };',
  "// @ts-expect-error champ obligatoire absent",
  "export const no_2: P.AssetGetRequest = {};",
  "// @ts-expect-error facteur non proposé",
  'export const no_3: P.DimensionSpec = { mode: "scale", factor: 5 };',
  "// @ts-expect-error événement inconnu",
  'export const no_4: P.EventBody["event"] = "job.finished";',
  "// @ts-expect-error commande pas encore livrée",
  'export const no_5: P.CommandName = "consent.create";',
  "",
);
const files = {
  "generated/protocol.ts": protocol,
  "generated/samples.ts": `${banner}import type * as P from "./protocol.ts";\n\n${lines.join("\n")}`,
};

let stale = 0;
for (const [path, text] of Object.entries(files)) {
  if (!process.argv.includes("--check")) {
    await writeFile(here(path), text);
    console.log(`écrit contracts/${path}`);
  } else if ((await readFile(here(path), "utf8").catch(() => "")) !== text) {
    console.error(`périmé : contracts/${path}`);
    stale++;
  }
}
process.exitCode = stale ? 1 : 0;
