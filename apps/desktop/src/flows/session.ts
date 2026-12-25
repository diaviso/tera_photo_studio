/** Enchaînements : la galerie, celui que l'on regarde, celui que l'on modifie. */

import type { Workflow, WorkflowEntry } from "@teraphoto/contracts";
import { call } from "../api.ts";
import { current, type Key, type Translate } from "../i18n.ts";
import { go, kept } from "../nav.ts";
import { fail, toast } from "../notices.ts";
import { value } from "../store.ts";

export const flows = value<WorkflowEntry[] | null>(null);
/** Enchaînement montré. */
export const shown = kept<string>("flow", "4k-upgrade");

export interface Draft {
  /** Enchaînement personnel à compléter d'une version ; `null` : en créer un. */
  from: string | null;
  name: string;
  description: string;
  workflow: Workflow;
  /** Étape choisie. */
  at: string | null;
}
export const draft = value<Draft | null>(null);

const undone: Workflow[] = [];

export const idOf = (e: WorkflowEntry) => e.workflow.workflowId;

export function flowName(t: Translate, e: WorkflowEntry): string {
  return e.shipped ? t(`flow.${idOf(e)}` as Key) : e.name;
}

export function flowText(t: Translate, e: WorkflowEntry): string {
  return e.shipped ? t(`flow.${idOf(e)}_text` as Key) : e.description;
}

export async function readFlows(): Promise<void> {
  flows.set((await call("workflow.list", {})).items);
}

/** Ouvre un enchaînement, par exemple depuis une commande rapide. Rien n'est lancé. */
export function openFlow(id: string): void {
  draft.set(null);
  shown.set(id);
  go("flows");
}

export function edit(e: WorkflowEntry): void {
  const t = current();
  undone.length = 0;
  draft.set({
    from: e.shipped ? null : idOf(e),
    name: e.shipped ? t("flow.copy_of", { name: flowName(t, e) }) : e.name,
    description: e.shipped ? flowText(t, e) : e.description,
    workflow: e.workflow,
    at: null,
  });
}

export function rework(to: Workflow, at?: string | null): void {
  const now = draft.get();
  if (!now) return;
  undone.push(now.workflow);
  if (undone.length > 100) undone.shift();
  draft.set({ ...now, workflow: to, at: at === undefined ? now.at : at });
}

export function stepBack(): void {
  const now = draft.get();
  const before = undone.pop();
  if (now && before) draft.set({ ...now, workflow: before, at: null });
}

export async function save(): Promise<void> {
  const now = draft.get();
  if (!now) return;
  try {
    const { name, description, workflow } = now;
    const done = await call("workflow.save", { name, description: description || "-", workflow });
    await readFlows();
    shown.set(done.workflowId);
    draft.set(null);
    toast(current()("flow.saved", { name, version: done.version }), "good");
  } catch (e) {
    fail(e);
  }
}

export async function removeFlow(e: WorkflowEntry): Promise<void> {
  try {
    await call("workflow.delete", { workflowId: idOf(e) });
    await readFlows();
    shown.set("4k-upgrade");
  } catch (error) {
    fail(error);
  }
}

export async function addFlows(): Promise<void> {
  const t = current();
  try {
    const { grants } = await call("picker.open", { purpose: "workflows", multiple: true });
    if (grants.length === 0) return;
    const got = await call("workflow.import", { grantIds: grants.map((g) => g.grantId) });
    for (const r of got.refused) toast(`${r.name} : ${t.message(r.reasonKey)}`, "bad");
    await readFlows();
    const first = got.added[0];
    if (!first) return;
    shown.set(first);
    toast(t.count("flow.added", got.added.length), "good");
  } catch (e) {
    fail(e);
  }
}

export async function giveFlow(e: WorkflowEntry): Promise<void> {
  try {
    const { grants } = await call("picker.open", { purpose: "export_folder", multiple: false });
    const folder = grants[0];
    if (!folder) return;
    const request = { workflowId: idOf(e), folderGrantId: folder.grantId };
    const done = await call("workflow.export", request);
    toast(current()("style.given", { name: done.fileName }), "good");
  } catch (error) {
    fail(error);
  }
}

/** « 4k-upgrade » s'écrit « 4KUpgrade ». */
export function commandName(id: string): string {
  return id
    .split("-")
    .map((w) => (/^\d+k$/.test(w) ? w.toUpperCase() : w.slice(0, 1).toUpperCase() + w.slice(1)))
    .join("");
}
