/** Un enchaînement vu comme un dessin : placer les étapes, en ajouter, en retirer. */

import type { Edge, Node, Workflow } from "@teraphoto/contracts";

export type Kind = Node["type"];
/** Étapes que l'on peut ajouter à la main. Les autres viennent avec elles. */
export type Added = "COLOR" | "CLASSIC_DENOISE" | "RESAMPLE" | "MODEL_ENHANCE";

type Port =
  "asset" | "image" | "metrics" | "context" | "mask" | "pending" | "approved" | "receipt" | "flow";

const OUT: Record<Kind, [name: string, type: Port][]> = {
  INPUT: [
    ["asset", "asset"],
    ["mask", "mask"],
  ],
  PROBE: [["metrics", "metrics"]],
  DECODE: [["image", "image"]],
  RAW_DEVELOP: [["image", "image"]],
  ANALYZE: [["metrics", "metrics"]],
  PROTECT: [["context", "context"]],
  COLOR: [["image", "image"]],
  CLASSIC_DENOISE: [["image", "image"]],
  MASK_EDIT: [["image", "image"]],
  REMOVE: [["image", "image"]],
  RESAMPLE: [["image", "image"]],
  MODEL_ENHANCE: [["image", "image"]],
  RESTORE: [["image", "image"]],
  COMPOSE: [["image", "image"]],
  QC: [
    ["approved", "approved"],
    ["pending", "pending"],
  ],
  REVIEW: [["approved", "approved"]],
  EXPORT: [["receipt", "receipt"]],
  BRANCH: [
    ["yes", "flow"],
    ["no", "flow"],
    ["unknown", "flow"],
  ],
};

const GATED: Kind[] = ["COLOR", "CLASSIC_DENOISE", "MODEL_ENHANCE", "RESTORE"];
/** Étapes qui portent la photo : on peut en glisser une autre derrière elles. */
const CARRIES: Kind[] = ["DECODE", "RAW_DEVELOP", "COLOR", "CLASSIC_DENOISE"];

export function split(port: string): [node: string, port: string] {
  const at = port.indexOf(".");
  return [port.slice(0, at), port.slice(at + 1)];
}

export const typeOut = (kind: Kind, port: string): Port | undefined =>
  OUT[kind].find(([name]) => name === port)?.[1];

const typeIn = (port: string): Port =>
  port === "when"
    ? "flow"
    : port === "reference" || port === "candidate"
      ? "image"
      : (port as Port);

export function find(w: Workflow, id: string): Node | undefined {
  return w.nodes.find((n) => n.id === id);
}

export interface Placed {
  id: string;
  x: number;
  y: number;
}

export const BOX = { width: 216, height: 62, gapX: 28, gapY: 40 };

/** De haut en bas : chaque étape sous celles dont elle dépend, au plus près d'elles. */
export function layout(w: Workflow): { boxes: Placed[]; width: number; height: number } {
  const depth = new Map<string, number>(w.nodes.map((n) => [n.id, 0]));
  // Un brouillon peut contenir un cycle : le nombre de tours est borné.
  for (let i = 0; i < w.nodes.length; i++)
    for (const e of w.edges) {
      const [from] = split(e.from);
      const [to] = split(e.to);
      const next = Math.min((depth.get(from) ?? 0) + 1, w.nodes.length);
      if (depth.has(to) && (depth.get(to) ?? 0) < next) depth.set(to, next);
    }
  const rows = new Map<number, string[]>();
  for (const n of w.nodes) {
    const d = depth.get(n.id) ?? 0;
    rows.set(d, [...(rows.get(d) ?? []), n.id]);
  }
  const widest = Math.max(1, ...[...rows.values()].map((r) => r.length));
  const width = widest * (BOX.width + BOX.gapX) - BOX.gapX;
  const boxes = [...rows.entries()]
    .sort(([a], [b]) => a - b)
    .flatMap(([, ids], row) => {
      const across = ids.length * (BOX.width + BOX.gapX) - BOX.gapX;
      return ids.map((id, i) => ({
        id,
        x: (width - across) / 2 + i * (BOX.width + BOX.gapX),
        y: row * (BOX.height + BOX.gapY),
      }));
    });
  return { boxes, width, height: rows.size * (BOX.height + BOX.gapY) - BOX.gapY };
}

/** D'où peut venir cette entrée : les sorties du même type, sauf celles qui en dépendent. */
export function sources(w: Workflow, id: string, port: string): string[] {
  const after = new Set([id]);
  for (let i = 0; i < w.nodes.length; i++)
    for (const e of w.edges) if (after.has(split(e.from)[0])) after.add(split(e.to)[0]);
  return w.nodes
    .filter((n) => !after.has(n.id))
    .flatMap((n) =>
      OUT[n.type].filter(([, type]) => type === typeIn(port)).map(([name]) => `${n.id}.${name}`),
    );
}

/** Relie une entrée. `null` : la libère. */
export function connect(w: Workflow, to: string, from: string | null): Workflow {
  const edges = w.edges.filter((e) => e.to !== to);
  return { ...w, edges: from ? [...edges, { from, to }] : edges };
}

function fresh(w: Workflow, base: string): string {
  for (let n = 1; ; n++) {
    const id = n === 1 ? base : `${base}${n}`;
    if (!find(w, id)) return id;
  }
}

const first = (w: Workflow, kind: Kind) => w.nodes.find((n) => n.type === kind)?.id;

const NAMES: Record<Added, string> = {
  COLOR: "look",
  CLASSIC_DENOISE: "clean",
  RESAMPLE: "size",
  MODEL_ENHANCE: "detail",
};

/** Étapes que l'on peut glisser juste après celle-ci. */
export function possible(w: Workflow, id: string): Added[] {
  const kind = find(w, id)?.type;
  const sized = w.nodes.some((n) => n.type === "RESAMPLE");
  if (kind === "RESAMPLE")
    return w.nodes.some((n) => n.type === "MODEL_ENHANCE") ? [] : ["MODEL_ENHANCE"];
  if (!kind || !CARRIES.includes(kind)) return [];
  const last = !w.edges.some((e) => {
    const [from] = split(e.from);
    const to = find(w, split(e.to)[0])?.type;
    return from === id && to && CARRIES.includes(to);
  });
  return ["COLOR", "CLASSIC_DENOISE", ...(last && !sized ? (["RESAMPLE"] as const) : [])];
}

/** Ajoute une étape après une autre, déjà reliée : le graphe reste utilisable. */
export function insert(w: Workflow, after: string, kind: Added): { w: Workflow; id: string } {
  const id = fresh(w, NAMES[kind]);
  const protect = first(w, "PROTECT");
  const guard = (to: string): Edge[] =>
    protect ? [{ from: `${protect}.context`, to: `${to}.context` }] : [];
  // La mesure et la protection regardent toujours la photo d'origine.
  const moves = (e: Edge) => {
    const [to, port] = split(e.to);
    const target = find(w, to)?.type;
    if (target === "ANALYZE" || target === "PROTECT") return false;
    return e.from === `${after}.image` && (port !== "reference" || kind !== "MODEL_ENHANCE");
  };
  if (kind === "MODEL_ENHANCE") {
    const size = find(w, after);
    const source = w.edges.find((e) => e.to === `${after}.image`)?.from;
    if (size?.type !== "RESAMPLE" || !source) return { w, id: after };
    const blend = fresh(w, "blend");
    const { dimension, upscaleOnly } = size.params;
    const params = {
      dimension,
      upscaleOnly,
      detailStrength: "policy_default" as const,
      ifUnavailable: "skip" as const,
    };
    return {
      id,
      w: {
        ...w,
        nodes: [
          ...w.nodes,
          { id, type: "MODEL_ENHANCE", params },
          { id: blend, type: "COMPOSE", params: {} },
        ],
        edges: [
          ...w.edges.map((e) => (moves(e) ? { ...e, from: `${blend}.image` } : e)),
          { from: source, to: `${id}.image` },
          ...guard(id),
          { from: `${after}.image`, to: `${blend}.reference` },
          { from: `${id}.image`, to: `${blend}.candidate` },
          ...guard(blend),
        ],
      },
    };
  }
  const node: Node =
    kind === "COLOR"
      ? { id, type: "COLOR", params: { preset: "natural-01" } }
      : kind === "CLASSIC_DENOISE"
        ? { id, type: "CLASSIC_DENOISE", params: { luma: 0.3, chroma: 0.5 } }
        : {
            id,
            type: "RESAMPLE",
            params: {
              dimension: { mode: "long_edge", pixels: 3840 },
              mode: "fidelity",
              upscaleOnly: true,
            },
          };
  return {
    id,
    w: {
      ...w,
      nodes: [...w.nodes, node],
      edges: [
        ...w.edges.map((e) => (moves(e) ? { ...e, from: `${id}.image` } : e)),
        { from: `${after}.image`, to: `${id}.image` },
        ...(kind === "RESAMPLE" ? [] : guard(id)),
      ],
    },
  };
}

/** Une étape qui se retire sans défaire l'enchaînement. */
export function removable(w: Workflow, id: string): boolean {
  const kind = find(w, id)?.type;
  if (kind === "EXPORT") return w.nodes.filter((n) => n.type === "EXPORT").length > 1;
  return (
    !!kind &&
    ["COLOR", "CLASSIC_DENOISE", "MASK_EDIT", "REMOVE", "RESAMPLE", "BRANCH"]
      .concat("MODEL_ENHANCE", "RESTORE")
      .includes(kind)
  );
}

/** Retire une étape ; ce qui la suivait reprend l'image qui la précédait. */
export function remove(w: Workflow, id: string): Workflow {
  const node = find(w, id);
  if (!node || !removable(w, id)) return w;
  const gone = new Set([id]);
  const input = (n: string, port: string) => w.edges.find((e) => e.to === `${n}.${port}`)?.from;
  const instead = new Map<string, string | undefined>([[`${id}.image`, input(id, "image")]]);
  // Une comparaison sans ses deux images n'a plus de sens.
  for (const c of w.nodes.filter((n) => n.type === "COMPOSE")) {
    const [base, candidate] = [input(c.id, "reference"), input(c.id, "candidate")];
    if (candidate !== `${id}.image` && base !== `${id}.image`) continue;
    gone.add(c.id);
    const ai = candidate && split(candidate)[0];
    if (ai && ai !== id) gone.add(ai);
    instead.set(`${c.id}.image`, base === `${id}.image` ? input(id, "image") : base);
  }
  const edges = w.edges.flatMap((e) => {
    if (gone.has(split(e.to)[0])) return [];
    if (!gone.has(split(e.from)[0])) return [e];
    const from = instead.get(e.from);
    return from ? [{ ...e, from }] : [];
  });
  // Une condition qui n'active plus rien part avec son étape.
  const used = new Set(edges.map((e) => split(e.from)[0]));
  const idle = (n: Node) => n.type === "BRANCH" && !used.has(n.id);
  const left = w.nodes.filter((n) => !gone.has(n.id) && !idle(n));
  const kept = new Set(left.map((n) => n.id));
  return { ...w, nodes: left, edges: edges.filter((e) => kept.has(split(e.to)[0])) };
}

/** Condition posée devant une étape : « seulement si le bruit se voit ». */
export function condition(w: Workflow, id: string): { w: Workflow; id: string } | null {
  const kind = find(w, id)?.type;
  const measures = first(w, "ANALYZE");
  if (!kind || !GATED.includes(kind) || !measures) return null;
  if (w.edges.some((e) => e.to === `${id}.when`)) return null;
  const branch = fresh(w, "if");
  const params = { metric: "noise_level", op: "ge", value: 0.012 } as const;
  return {
    id: branch,
    w: {
      ...w,
      nodes: [...w.nodes, { id: branch, type: "BRANCH", params }],
      edges: [
        ...w.edges,
        { from: `${measures}.metrics`, to: `${branch}.metrics` },
        { from: `${branch}.yes`, to: `${id}.when` },
      ],
    },
  };
}

/** Un fichier de plus à écrire, à partir du même résultat. */
export function addFile(w: Workflow, profile: string): { w: Workflow; id: string } {
  const id = fresh(w, "file1");
  const from = w.nodes.filter((n) => n.type === "QC" || n.type === "REVIEW");
  return {
    id,
    w: {
      ...w,
      nodes: [...w.nodes, { id, type: "EXPORT", params: { profile } }],
      edges: [...w.edges, ...from.map((n) => ({ from: `${n.id}.approved`, to: `${id}.approved` }))],
    },
  };
}

/** Change les réglages d'une étape. L'IA vise toujours la même taille que sa référence. */
export function setParams(w: Workflow, id: string, params: object): Workflow {
  const nodes = w.nodes.map((n) => (n.id === id ? ({ ...n, params } as Node) : n));
  const size = nodes.find((n) => n.id === id);
  if (size?.type !== "RESAMPLE") return { ...w, nodes };
  const { dimension, upscaleOnly } = size.params;
  return {
    ...w,
    nodes: nodes.map((n) =>
      n.type === "MODEL_ENHANCE" ? { ...n, params: { ...n.params, dimension, upscaleOnly } } : n,
    ),
  };
}

/** Entrées d'une étape, avec ce qui les alimente. */
export function inputs(w: Workflow, id: string): { port: string; from: string[] }[] {
  const ports: Partial<Record<Kind, string[]>> = {
    PROBE: ["asset"],
    DECODE: ["asset"],
    RAW_DEVELOP: ["asset"],
    ANALYZE: ["image"],
    PROTECT: ["image", "metrics"],
    COLOR: ["image", "context", "when"],
    CLASSIC_DENOISE: ["image", "context", "when"],
    MASK_EDIT: ["image", "mask", "context"],
    REMOVE: ["image", "mask", "context"],
    RESAMPLE: ["image"],
    MODEL_ENHANCE: ["image", "context", "when"],
    RESTORE: ["image", "context", "when"],
    COMPOSE: ["reference", "candidate", "context"],
    QC: ["image", "reference", "context"],
    REVIEW: ["pending"],
    EXPORT: ["approved"],
    BRANCH: ["metrics"],
  };
  const kind = find(w, id)?.type;
  return (kind ? (ports[kind] ?? []) : []).map((port) => ({
    port,
    from: w.edges.filter((e) => e.to === `${id}.${port}`).map((e) => e.from),
  }));
}
