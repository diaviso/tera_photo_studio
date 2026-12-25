/** Confier l'agrandissement d'une photo à un service externe : une seule, et jamais d'office. */

import type { JobSummary, ProviderEstimateResponse } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call, errorKey } from "../api.ts";
import { jobs, progress, refreshJob } from "../data.ts";
import { useText } from "../i18n.ts";
import { isOver, status } from "../model.ts";
import { goSettings } from "../nav.ts";
import { Dial } from "../retouch/dial.tsx";
import { flush, useSession } from "../retouch/session.ts";
import { dollars, reloadServices, sentAt, services } from "../services.ts";
import { useStore } from "../store.ts";
import { Button, Panel, Segments, Steps } from "../ui.tsx";

type Factor = 2 | 4;

function Going({ job }: { job: JobSummary }) {
  const t = useText();
  const steps = useStore(progress);
  const now = status({ id: job.jobId, jobs: [job] }, steps);
  return (
    <div aria-live="polite" data-id="remote-working">
      <Steps kind="remote" phase={now.phase} part={null} />
      <p className="note">{t("outside.working")}</p>
    </div>
  );
}

export function OutsidePanel({ assetId }: { assetId: string }) {
  const t = useText();
  const now = useStore(services);
  const all = useStore(jobs);
  const open = useSession();
  const [factor, setFactor] = useState<Factor>(2);
  const [strength, setStrength] = useState(100);
  const [plan, setPlan] = useState<ProviderEstimateResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const recipe = open?.saved.snapshot.revisionId;
  // Une estimation ne vaut que pour cette retouche et ces choix.
  // biome-ignore lint/correctness/useExhaustiveDependencies: ce sont eux qui la périment.
  useEffect(() => {
    setPlan(null);
    setError(null);
  }, [recipe, factor, strength]);
  const service = now?.items.find((p) => p.hasKey);
  // Rien à proposer tant que rien n'est autorisé : les réglages expliquent comment faire.
  if (!now || now.localOnly || !service) return null;
  const own = all.find((j) => j.assetId === assetId && j.kind === "remote");
  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (e) {
      setPlan(null);
      setError(errorKey(e));
    } finally {
      setBusy(false);
    }
  };
  const estimate = () =>
    run(async () => {
      await flush();
      const dimension = { mode: "scale", factor } as const;
      const { providerId } = service;
      setPlan(
        await call("provider.estimate", {
          providerId,
          assetId,
          dimension,
          strength: strength / 100,
        }),
      );
    });
  const send = (p: ProviderEstimateResponse) =>
    run(async () => {
      const { planId, planHash } = p;
      // La question est posée par Windows, avec le coût et ce qui part.
      const { consent } = await call("consent.create", { planId, planHash });
      if (!consent) return;
      const { consentId } = consent;
      const { jobId } = await call("provider.submit", { planId, planHash, consentId });
      setPlan(null);
      await refreshJob(jobId);
      await reloadServices();
      sentAt.update((n) => n + 1);
    });
  return (
    <Panel title={t("outside.title", { name: service.name })} id="outside" icon="remote">
      <p className="note">{t("outside.text")}</p>
      {own && !isOver(own) ? (
        <Going job={own} />
      ) : (
        <>
          <Segments<Factor>
            label={t("enlarge.factor")}
            id="outside-factor"
            value={factor}
            onChange={setFactor}
            options={([2, 4] as const).map((n) => ({ value: n, label: `× ${n}` }))}
          />
          <Dial
            id="outside-strength"
            label={t("enhance.strength")}
            value={strength}
            neutral={100}
            range={{ min: 10, max: 100 }}
            onChange={setStrength}
          />
          {plan && (
            <dl className="facts" aria-live="polite" data-id="outside-plan">
              <dt>{t("outside.leaves")}</dt>
              <dd>{t.pixels(plan.sentSize)}</dd>
              <dt>{t("outside.returns")}</dt>
              <dd>{t.pixels(plan.outputSize)}</dd>
              <dt>{t("outside.estimate")}</dt>
              <dd>
                {plan.estimateMicros == null
                  ? t("outside.cost_unknown")
                  : dollars(t.language, plan.estimateMicros)}
              </dd>
              <dt>{t("outside.most")}</dt>
              <dd>{dollars(t.language, plan.maxMicros)}</dd>
              <dt>{t("outside.left")}</dt>
              <dd>{dollars(t.language, plan.leftMicros)}</dd>
            </dl>
          )}
          {error && (
            <p className="note warning" role="alert" data-id="outside-error">
              {t.message(error)}
            </p>
          )}
          {plan ? (
            <Button
              kind="primary"
              icon="remote"
              id="outside-send"
              busy={busy}
              onClick={() => void send(plan)}
            >
              {t("outside.send")}
            </Button>
          ) : (
            <Button id="outside-estimate" busy={busy} onClick={() => void estimate()}>
              {t("outside.ask_estimate")}
            </Button>
          )}
        </>
      )}
      {own?.state === "needs_reconciliation" && (
        <div className="row wrap">
          <p className="note warning">{t("code.REMOTE_UNKNOWN")}</p>
          <Button id="outside-look" onClick={() => goSettings("services")}>
            {t("outside.see")}
          </Button>
        </div>
      )}
      {own?.state === "failed" && (
        <p className="note warning">
          {t("outside.failed")}{" "}
          <button type="button" className="link" onClick={() => goSettings("services")}>
            {t("outside.see")}
          </button>
        </p>
      )}
      <p className="note">{t("outside.honest")}</p>
    </Panel>
  );
}
