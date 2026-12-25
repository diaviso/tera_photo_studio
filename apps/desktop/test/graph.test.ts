/** Le dessin d'un enchaînement : chaque geste garde un enchaînement qui se tient. */

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Workflow } from "@teraphoto/contracts";
import {
  addFile,
  condition,
  connect,
  find,
  inputs,
  insert,
  layout,
  possible,
  removable,
  remove,
  setParams,
  sources,
  split,
  typeOut,
} from "../src/flows/graph.ts";

const edge = (from: string, to: string) => ({ from, to });
const base = {
  schemaVersion: 1,
  id: "essai",
  version: 1,
  identityMode: "STRICT",
  nodes: [
    { id: "photo", type: "INPUT", params: {} },
    { id: "open", type: "DECODE", params: {} },
    { id: "measure", type: "ANALYZE", params: {} },
    { id: "guard", type: "PROTECT", params: {} },
    { id: "check", type: "QC", params: {} },
    { id: "ask", type: "REVIEW", params: {} },
    { id: "file1", type: "EXPORT", params: { profile: "web-jpeg" } },
  ],
  edges: [
    edge("photo.asset", "open.asset"),
    edge("open.image", "measure.image"),
    edge("open.image", "guard.image"),
    edge("measure.metrics", "guard.metrics"),
    edge("open.image", "check.image"),
    edge("open.image", "check.reference"),
    edge("guard.context", "check.context"),
    edge("check.pending", "ask.pending"),
    edge("check.approved", "file1.approved"),
    edge("ask.approved", "file1.approved"),
  ],
} as unknown as Workflow;

/** Chaque lien part d'une vraie sortie et arrive à une vraie étape. */
function sound(w: Workflow): void {
  for (const e of w.edges) {
    const [from, port] = split(e.from);
    const source = find(w, from);
    assert.ok(source && typeOut(source.type, port), e.from);
    assert.ok(find(w, split(e.to)[0]), e.to);
  }
  assert.equal(new Set(w.nodes.map((n) => n.id)).size, w.nodes.length);
}
const into = (w: Workflow, port: string) => w.edges.filter((e) => e.to === port).map((e) => e.from);

test("chaque étape est dessinée sous celles dont elle dépend, sans recouvrement", () => {
  const { boxes, width, height } = layout(base);
  const y = new Map(boxes.map((b) => [b.id, b.y]));
  for (const e of base.edges)
    assert.ok((y.get(split(e.from)[0]) ?? 0) < (y.get(split(e.to)[0]) ?? 0), `${e.from} ${e.to}`);
  assert.equal(new Set(boxes.map((b) => `${b.x} ${b.y}`)).size, base.nodes.length);
  assert.ok(boxes.every((b) => b.x >= 0 && b.x < width && b.y < height));
});

test("un brouillon qui tourne en rond se dessine quand même", () => {
  const loop = connect(base, "open.asset", "check.approved");
  assert.equal(layout(loop).boxes.length, base.nodes.length);
});

test("une étape glissée porte la photo à toutes les suivantes, et la retirer remet tout", () => {
  assert.ok(possible(base, "open").includes("CLASSIC_DENOISE"));
  const { w, id } = insert(base, "open", "CLASSIC_DENOISE");
  sound(w);
  assert.deepEqual(into(w, `${id}.image`), ["open.image"]);
  assert.deepEqual(into(w, "check.image"), [`${id}.image`]);
  assert.deepEqual(into(w, `${id}.context`), ["guard.context"]);
  // Les personnes se cherchent sur la photo de départ, jamais après une retouche.
  assert.deepEqual(into(w, "guard.image"), ["open.image"]);
  const back = remove(w, id);
  const order = (g: Workflow) => g.edges.map((e) => `${e.from} ${e.to}`).sort();
  assert.deepEqual(order(back), order(base));
});

test("l'IA vient avec sa comparaison, garde la taille de sa référence, et repart avec elle", () => {
  const sized = insert(base, "open", "RESAMPLE");
  sound(sized.w);
  const ai = insert(sized.w, sized.id, "MODEL_ENHANCE");
  sound(ai.w);
  assert.ok(ai.w.nodes.some((n) => n.type === "COMPOSE"));
  const dimension = { mode: "long_edge", pixels: 5000 };
  const grown = setParams(ai.w, sized.id, { dimension, upscaleOnly: true });
  const model = grown.nodes.find((n) => n.type === "MODEL_ENHANCE");
  assert.deepEqual((model?.params as { dimension: unknown } | undefined)?.dimension, dimension);
  for (const id of [ai.id, sized.id]) {
    const left = remove(ai.w, id);
    sound(left);
    assert.ok(!left.nodes.some((n) => n.type === "MODEL_ENHANCE" || n.type === "COMPOSE"));
    assert.equal(into(left, "check.image").length, 1);
  }
});

test("une condition ne se pose qu'une fois, et part avec son étape", () => {
  const { w, id } = insert(base, "open", "CLASSIC_DENOISE");
  const gate = condition(w, id);
  assert.ok(gate);
  sound(gate.w);
  assert.equal(condition(gate.w, id), null);
  assert.equal(condition(w, "guard"), null);
  const left = remove(gate.w, id);
  sound(left);
  assert.ok(!left.nodes.some((n) => n.type === "BRANCH"));
});

test("la protection, le contrôle et le dernier fichier ne se retirent pas", () => {
  for (const id of ["photo", "open", "guard", "check", "ask", "file1"])
    assert.equal(removable(base, id), false, id);
  const { w, id } = addFile(base, "archive-png");
  sound(w);
  assert.deepEqual(into(w, `${id}.approved`).sort(), ["ask.approved", "check.approved"]);
  assert.ok(removable(w, id) && removable(w, "file1"));
});

test("une entrée ne propose que des sorties du même type, jamais une boucle", () => {
  const { w, id } = insert(base, "open", "COLOR");
  assert.deepEqual(sources(w, id, "image"), ["open.image"]);
  assert.deepEqual(sources(w, id, "context"), ["guard.context"]);
  assert.ok(!sources(w, "open", "asset").includes("check.approved"));
  assert.deepEqual(
    inputs(w, id).map((i) => i.port),
    ["image", "context", "when"],
  );
  assert.deepEqual(into(connect(w, `${id}.context`, null), `${id}.context`), []);
});
