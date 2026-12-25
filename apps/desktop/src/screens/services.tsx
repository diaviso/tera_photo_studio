/** Services externes : l'interrupteur, le budget, les clés, et tout ce qui est sorti d'ici. */

import type { Provider, RemoteTask } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { type Key, useText } from "../i18n.ts";
import { Icon } from "../icons.tsx";
import { fail, toast } from "../notices.ts";
import { configure, dollars, reloadServices, sentAt, services } from "../services.ts";
import { useStore } from "../store.ts";
import { Button, Confirm, NumberField, Panel, PhotoName, Toggle, useReply } from "../ui.tsx";

const COSTS = ["estimated", "reserved", "actual", "unknown"] as const;

function Budget({ month, used }: { month: number; used: number }) {
  const t = useText();
  const [wanted, setWanted] = useState<number | null>(month / 1e6);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    if (wanted === null) return;
    setBusy(true);
    await configure({ kind: "budget", monthlyMicros: wanted * 1_000_000 });
    setBusy(false);
  };
  return (
    <Panel title={t("services.budget")} id="services-budget" icon="storage">
      <div className="gauge">
        <progress
          className="bar"
          aria-label={t("services.budget")}
          max={Math.max(month, 1)}
          value={used}
        />
        <p className="ends">
          <span>{t("services.used", { n: dollars(t.language, used) })}</span>
          <span>{dollars(t.language, month)}</span>
        </p>
      </div>
      <div className="row">
        <NumberField
          key={month}
          label={t("services.budget_dollars")}
          value={wanted}
          min={0}
          max={1000}
          onChange={setWanted}
        />
        <Button
          id="budget-save"
          busy={busy}
          disabled={wanted === null || wanted * 1e6 === month}
          onClick={() => void save()}
        >
          {t("services.budget_save")}
        </Button>
      </div>
      <p className="note">{t("services.budget_text")}</p>
    </Panel>
  );
}

function Card({ p, localOnly }: { p: Provider; localOnly: boolean }) {
  const t = useText();
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const { providerId } = p;
  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await work();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const test = () =>
    run(async () => {
      services.set(await call("provider.test", { providerId }));
      toast(t("services.key_works"), "good");
    });
  return (
    <li className="model" data-provider={providerId}>
      <span className="badge-icon">
        <Icon name="remote" />
      </span>
      <div className="stack">
        <p className="verdict">
          <strong>{p.name}</strong>
          <span className={p.qualified ? "pill" : "pill warn"}>
            {t(p.qualified ? "services.tried" : "services.not_tried")}
          </span>
        </p>
        {!p.qualified && <p className="note">{t("services.not_tried_text")}</p>}
        <dl className="facts">
          <dt>{t("services.model")}</dt>
          <dd>{p.endpoint}</dd>
          <dt>{t("services.sites")}</dt>
          <dd>{p.hosts.join(", ")}</dd>
          <dt>{t("services.price")}</dt>
          <dd data-id="service-price">
            {p.price
              ? `${dollars(t.language, p.price.unitMicros)} / ${p.price.unitName}`
              : t("services.price_unknown")}
          </dd>
          {p.price && (
            <>
              <dt>{t("services.read_at")}</dt>
              <dd>{t.date(p.price.readAt)}</dd>
            </>
          )}
          <dt>{t("services.documentation")}</dt>
          <dd className="chosen-text">{p.documentation}</dd>
        </dl>
        <div className="row wrap">
          <Button
            id="service-key"
            icon="shield"
            busy={busy}
            onClick={() => void run(() => configure({ kind: "key", providerId }))}
          >
            {t(p.hasKey ? "services.key_change" : "services.key_give")}
          </Button>
          {p.hasKey && (
            <>
              <Button
                id="service-test"
                busy={busy}
                disabled={localOnly}
                onClick={() => void test()}
              >
                {t("services.key_test")}
              </Button>
              <Button
                kind="quiet"
                icon="trash"
                id="service-revoke"
                disabled={busy}
                onClick={() => setLeaving(true)}
              >
                {t("services.key_forget")}
              </Button>
            </>
          )}
        </div>
        <p className="note">{t("services.key_text")}</p>
      </div>
      {leaving && (
        <Confirm
          title={t("services.forget_title", { name: p.name })}
          text={t("services.forget_text")}
          action={t("services.key_forget")}
          onConfirm={() =>
            void run(async () => services.set(await call("provider.revoke", { providerId })))
          }
          onClose={() => setLeaving(false)}
        />
      )}
    </li>
  );
}

/** Un envoi, et ce que l'on peut encore faire quand personne ne sait s'il est arrivé. */
function Sent({ task, localOnly }: { task: RemoteTask; localOnly: boolean }) {
  const t = useText();
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const act = async (action: "check" | "abandon") => {
    setBusy(true);
    try {
      await call("provider.reconcile", { taskId: task.taskId, action });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
      sentAt.update((n) => n + 1);
    }
  };
  const over = task.state === "done" || task.state === "failed";
  const billable = over && (task.cost === "estimate" || task.cost === "unknown");
  return (
    <li className="stack" data-task={task.state}>
      <p className="verdict">
        <strong className="ellipsis">
          <PhotoName assetId={task.assetId} />
        </strong>
        <span className={task.state === "unknown" ? "pill warn" : "pill"}>
          {t(`remotestate.${task.state}` as Key)}
        </span>
      </p>
      <p className="note">
        {task.sentAt ? t.date(task.sentAt) : t("services.never_sent")}
        {` · ${t(`cost.${task.cost}` as Key)}`}
        {task.costMicros > 0 && ` : ${dollars(t.language, task.costMicros)}`}
      </p>
      {task.reasonKey && <p className="note warning">{t.message(task.reasonKey)}</p>}
      {(task.state === "unknown" || billable) && (
        <div className="row wrap">
          <Button busy={busy} disabled={localOnly} onClick={() => void act("check")}>
            {t(billable ? "services.ask_cost" : "services.look_there")}
          </Button>
          {task.state === "unknown" && (
            <Button kind="quiet" disabled={busy} onClick={() => setLeaving(true)}>
              {t("services.abandon")}
            </Button>
          )}
        </div>
      )}
      {leaving && (
        <Confirm
          title={t("services.abandon_title")}
          text={t("services.abandon_text")}
          action={t("services.abandon")}
          onConfirm={() => void act("abandon")}
          onClose={() => setLeaving(false)}
        />
      )}
    </li>
  );
}

function History({ localOnly, used }: { localOnly: boolean; used: number }) {
  const t = useText();
  const at = `${useStore(sentAt)}-${used}`;
  const tasks = useReply(`sent-${at}`, () => call("provider.tasks", { assetId: null }));
  const agreed = useReply(`agreed-${at}`, () => call("consent.list", {}));
  const costs = useReply(`costs-${at}`, () =>
    call("cost.list", { month: null, cursor: null, limit: 200 }),
  );
  const log = useReply(`log-${at}`, () => call("provider.log", {}));
  const now = Date.now();
  const open = (agreed.data?.items ?? []).filter(
    (c) => !c.usedAt && !c.revokedAt && Date.parse(c.expiresAt) > now,
  );
  const revoke = async (consentId: string) => {
    try {
      await call("consent.revoke", { consentId });
    } catch (e) {
      fail(e);
    }
    sentAt.update((n) => n + 1);
  };
  const sums = costs.data;
  return (
    <>
      <Panel title={t("services.sent")} id="services-sent" icon="jobs">
        {tasks.data?.items.length === 0 && <p className="note">{t("services.nothing_sent")}</p>}
        <ul className="models-list">
          {tasks.data?.items.map((task) => (
            <Sent key={task.taskId} task={task} localOnly={localOnly} />
          ))}
        </ul>
        {open.length > 0 && (
          <>
            <h3>{t("services.agreements")}</h3>
            <ul className="models-list">
              {open.map((c) => (
                <li className="row" key={c.consentId}>
                  <span className="ellipsis">
                    <PhotoName assetId={c.assetId} />
                  </span>
                  <span className="note">
                    {t("services.agreed_until", { date: t.date(c.expiresAt) })}
                  </span>
                  <span className="spring" />
                  <Button kind="quiet" onClick={() => void revoke(c.consentId)}>
                    {t("services.agreement_revoke")}
                  </Button>
                </li>
              ))}
            </ul>
          </>
        )}
        {sums && (
          <dl className="facts" data-id="month-costs">
            {COSTS.map((kind) => (
              <div className="contents" key={kind}>
                <dt>{t(`services.month_${kind}`)}</dt>
                <dd>{dollars(t.language, sums[`${kind}Micros` as const])}</dd>
              </div>
            ))}
          </dl>
        )}
        <p className="note">{t("services.costs_text")}</p>
      </Panel>
      <Panel title={t("services.log")} id="services-log" icon="list">
        <p className="note">{t("services.log_text")}</p>
        {log.data?.items.length === 0 && <p className="note">{t("services.log_empty")}</p>}
        {log.data && log.data.items.length > 0 && (
          <details>
            <summary>{t("services.log_open", { n: log.data.items.length })}</summary>
            <ul className="notes">
              {log.data.items.map((u, i) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: liste figée, sans numéro propre.
                <li key={i}>
                  {t.date(u.at)} · {u.host} · {t(`network.${u.purpose}` as Key)} ·{" "}
                  {u.status ?? t("services.log_silent")} ·{" "}
                  {t("services.log_bytes", {
                    sent: t.bytes(u.sentBytes),
                    received: t.bytes(u.receivedBytes),
                  })}
                </li>
              ))}
            </ul>
          </details>
        )}
      </Panel>
    </>
  );
}

export function Services() {
  const t = useText();
  const now = useStore(services);
  useEffect(() => {
    reloadServices().catch(fail);
  }, []);
  if (!now) return <div aria-busy="true" />;
  const { localOnly } = now;
  return (
    <>
      <Panel title={t("services.title")} id="services" icon="offline">
        <Toggle
          id="local-only"
          label={t("services.local_switch")}
          note={t(localOnly ? "services.local_on" : "services.local_off")}
          checked={localOnly}
          onChange={(on) => void configure({ kind: "online", allowed: !on })}
        />
        <p className="note">{t("services.what_leaves")}</p>
      </Panel>
      {!localOnly && (
        <Budget
          key={now.monthlyBudgetMicros}
          month={now.monthlyBudgetMicros}
          used={now.monthUsedMicros}
        />
      )}
      <Panel title={t("services.known")} id="services-known" icon="remote">
        <ul className="models-list">
          {now.items.map((p) => (
            <Card key={p.providerId} p={p} localOnly={localOnly} />
          ))}
        </ul>
      </Panel>
      <History localOnly={localOnly} used={now.monthUsedMicros} />
    </>
  );
}
