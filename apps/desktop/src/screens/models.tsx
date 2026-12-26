/** Modèles d'IA : ceux de l'application, ceux que l'on ajoute, et ce qu'ils ont le droit de faire. */

import type { ModelPlan, ModelRef, ModelView } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { downloads, modelsAt } from "../data.ts";
import { type Key, type Translate, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { fail, toast } from "../notices.ts";
import { useStore } from "../store.ts";
import { Button, Confirm, Dialog, Panel, useReply } from "../ui.tsx";

const nameOf = (m: ModelRef) => `${m.modelId} ${m.release}`;
const WORKING = ["queued", "downloading", "verifying", "staged", "self_testing"];

const said = (t: Translate, text: { fr: string; en: string }) => text[t.language];

/** Tout ce qu'il faut lire avant de dire oui. Rien n'a encore été demandé à Internet. */
function Install(props: { model: ModelRef; onClose: () => void }) {
  const t = useText();
  const [plan, setPlan] = useState<ModelPlan | null>(null);
  const [busy, setBusy] = useState(false);
  const { model, onClose } = props;
  useEffect(() => {
    let current = true;
    call("model.probe", model)
      .then((p) => current && setPlan(p))
      .catch((e) => {
        fail(e);
        onClose();
      });
    return () => {
      current = false;
    };
  }, [model, onClose]);
  if (!plan) return null;
  const install = async () => {
    setBusy(true);
    try {
      // La question définitive est posée par Windows, pas par cette page.
      const { accepted } = await call("model.install", { model, planHash: plan.planHash });
      if (accepted) onClose();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog title={said(t, plan.model.name)} onClose={onClose}>
      <p>{said(t, plan.model.summary)}</p>
      <dl className="facts">
        <dt>{t("models.site")}</dt>
        <dd>{plan.host}</dd>
        <dt>{t("models.download")}</dt>
        <dd>{t.bytes(plan.downloadBytes)}</dd>
        <dt>{t("models.author")}</dt>
        <dd>{plan.model.publisher}</dd>
      </dl>
      {plan.texts.map((text) => (
        <details key={text.id}>
          <summary>{text.title}</summary>
          <pre className="license">{text.body}</pre>
        </details>
      ))}
      {plan.blockers.map((k) => (
        <p className="note warning" key={k}>
          {t.message(k)}
        </p>
      ))}
      <div className="row end">
        <Button onClick={onClose}>{t("dialog.cancel")}</Button>
        <Button
          kind="primary"
          icon="import"
          id="model-install"
          busy={busy}
          disabled={plan.blockers.length > 0}
          onClick={() => void install()}
        >
          {t("models.install_action")}
        </Button>
      </div>
    </Dialog>
  );
}

function Card(props: { m: ModelView; onInstall: () => void }) {
  const t = useText();
  const { m } = props;
  const live = useStore(downloads).get(nameOf(m.model));
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const task = m.task;
  const state = live?.state ?? task?.state ?? m.state;
  const done = live?.bytesDone ?? task?.bytesDone ?? 0;
  const total = live?.bytesTotal ?? task?.bytesTotal ?? 0;
  const why = live?.errorKey ?? task?.errorKey ?? m.reasonKey;
  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await work();
      modelsAt.update((n) => n + 1);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const test = () =>
    run(async () => {
      const found = await call("model.selfTest", m.model);
      if (found.reasonKey) toast(t.message(found.reasonKey), "bad");
      else toast(t("models.tested", { time: t.duration(found.elapsedUs / 1000) }), "good");
    });
  const taskId = task?.taskId;
  const working = WORKING.includes(state);
  // Un fichier refusé le sera encore : on en choisit un autre.
  const refused = state === "failed" && m.model.modelId.startsWith("import.");
  return (
    <li className="model" data-model={m.model.modelId} data-state={state}>
      <span className="badge-icon">
        <Icon name={m.kind === "super_resolution" ? "upscale" : "smart"} />
      </span>
      <div className="stack">
        <p className="verdict">
          <strong>{said(t, m.name)}</strong>
          <span className="pill">{t(`modelstate.${state}` as Key)}</span>
          {m.licenseLabel !== "free" && (
            <span className="pill warn">{t(`license.${m.licenseLabel}` as Key)}</span>
          )}
        </p>
        <p className="note">{said(t, m.summary)}</p>
        <p className="note">
          {m.publisher} · {m.licenses?.weights ?? t("models.rights_unknown")} ·{" "}
          {t.bytes(m.sizeBytes)}
          {m.operationClass === "D" && ` · ${t("models.may_invent")}`}
        </p>
        {(working || state === "paused") && total > 0 && (
          <div className="gauge">
            <progress className="bar" aria-label={said(t, m.name)} max={total} value={done} />
            <p className="ends">
              <span>{t.bytes(done)}</span>
              <span>{t.bytes(total)}</span>
            </p>
          </div>
        )}
        {why && <p className="note warning">{t.message(why)}</p>}
        <div className="row wrap">
          {!m.installedAt && !task && state === "not_installed" && (
            <Button icon="import" id={`install-${m.model.modelId}`} onClick={props.onInstall}>
              {t("models.install_action")}
            </Button>
          )}
          {taskId && (state === "downloading" || state === "queued") && (
            <Button onClick={() => void run(() => call("model.pause", { taskId }))}>
              {t("models.pause")}
            </Button>
          )}
          {taskId && !refused && (state === "paused" || state === "failed") && (
            <Button icon="reset" onClick={() => void run(() => call("model.resume", { taskId }))}>
              {t("models.resume")}
            </Button>
          )}
          {taskId && !m.installedAt && (
            <Button
              kind="quiet"
              busy={busy}
              id="model-cancel"
              onClick={() => void run(() => call("model.cancel", { taskId }))}
            >
              {t(refused ? "models.remove" : "dialog.cancel")}
            </Button>
          )}
          {m.installedAt && (
            <>
              <Button busy={busy} id="model-test" onClick={() => void test()}>
                {t("models.test")}
              </Button>
              <Button
                kind="quiet"
                icon="trash"
                id="model-remove"
                disabled={busy || m.inUse}
                onClick={() => setLeaving(true)}
              >
                {t("models.remove")}
              </Button>
            </>
          )}
        </div>
      </div>
      {leaving && (
        <Confirm
          title={t("models.remove_title", { name: said(t, m.name) })}
          text={t("models.remove_text")}
          action={t("models.remove")}
          onConfirm={() => void run(() => call("model.remove", m.model))}
          onClose={() => setLeaving(false)}
        />
      )}
    </li>
  );
}

export function Models() {
  const t = useText();
  const at = useStore(modelsAt);
  const [asked, setAsked] = useState<ModelRef | null>(null);
  const [busy, setBusy] = useState(false);
  const catalog = useReply(`catalog-${at}`, () => call("model.catalog", {}));
  const mine = useReply(`installed-${at}`, () => call("model.installed", {}));
  const installed = mine.data?.items ?? [];
  const known = new Set(installed.map((m) => nameOf(m.model)));
  const offered = (catalog.data?.items ?? []).filter((m) => !known.has(nameOf(m.model)));
  const add = async () => {
    setBusy(true);
    try {
      const { grants } = await call("picker.open", { purpose: "model_file", multiple: false });
      const grantId = grants[0]?.grantId;
      if (!grantId) return;
      await call("model.import", { grantId });
      modelsAt.update((n) => n + 1);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Panel title={t("models.shipped")} id="models-shipped" icon="shield">
        <ul className="models-in">
          <li>
            <strong>{t("models.shipped_upscale")}</strong>
            <span className="note">PULSE ×2, ×4 · Philip Hofmann · MIT</span>
          </li>
          <li>
            <strong>{t("models.shipped_people")}</strong>
            <span className="note">BlazeFace, Multiclass Selfie, YOLOX · Apache-2.0</span>
          </li>
        </ul>
        <p className="note">{t("models.shipped_text")}</p>
      </Panel>
      <Panel title={t("models.mine")} id="models-mine" icon="smart">
        {installed.length === 0 && <p className="note">{t("models.none")}</p>}
        <ul className="models-list">
          {installed.map((m) => (
            <Card key={nameOf(m.model)} m={m} onInstall={() => setAsked(m.model)} />
          ))}
        </ul>
        <div className="row">
          <Button icon="import" id="model-import" busy={busy} onClick={() => void add()}>
            {t("models.import")}
          </Button>
        </div>
        <p className="note">{t("models.import_text")}</p>
      </Panel>
      <Panel title={t("models.offered")} id="models-offered" icon="import">
        {catalog.data?.reasonKey ? (
          <p className="note" data-id="catalog-closed">
            {t.message(catalog.data.reasonKey)}
          </p>
        ) : (
          <ul className="models-list">
            {offered.map((m) => (
              <Card key={nameOf(m.model)} m={m} onInstall={() => setAsked(m.model)} />
            ))}
          </ul>
        )}
      </Panel>
      {asked && <Install model={asked} onClose={() => setAsked(null)} />}
    </>
  );
}
