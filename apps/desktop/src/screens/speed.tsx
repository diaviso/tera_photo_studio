/** Vitesse mesurée sur cet ordinateur. Aucun nombre ne vient d'ailleurs. */

import type { BenchmarkRun } from "@teraphoto/contracts";
import { useState } from "react";
import { call } from "../api.ts";
import { jobs, refreshJob } from "../data.ts";
import { type Key, useText } from "../i18n.ts";
import { isOver } from "../model.ts";
import { fail } from "../notices.ts";
import { useStore } from "../store.ts";
import { Button, Panel, useReply } from "../ui.tsx";

function Run({ run }: { run: BenchmarkRun }) {
  const t = useText();
  return (
    <>
      <p className="note">
        {t.date(run.at)} · {run.cpuName}
      </p>
      <dl className="facts">
        {run.parts.map((p) => (
          <div className="contents" key={p.task}>
            <dt>
              {t(`bench.${p.task}` as Key)}
              <span className="note"> {t.pixels(p.size)}</span>
            </dt>
            <dd>
              {p.elapsedMs == null
                ? p.reasonKey && t.message(p.reasonKey)
                : t("bench.seconds", { n: Math.round(p.elapsedMs / 10) / 100 })}
              {p.chip && ` · ${p.chip}`}
            </dd>
          </div>
        ))}
      </dl>
    </>
  );
}

export function Speed() {
  const t = useText();
  const all = useStore(jobs);
  const mine = all.filter((j) => j.kind === "benchmark");
  const over = mine.filter(isOver).length;
  const [asking, setAsking] = useState(false);
  const known = useReply(`speed-${over}`, () => call("system.benchmark", { run: false }));
  const working = mine.some((j) => !isOver(j));
  const start = async () => {
    setAsking(true);
    try {
      const { jobId } = await call("system.benchmark", { run: true });
      if (jobId) await refreshJob(jobId);
    } catch (e) {
      fail(e);
    } finally {
      setAsking(false);
    }
  };
  const [last, ...before] = known.data?.runs ?? [];
  return (
    <Panel title={t("bench.title")} id="speed" icon="benchmark">
      <p className="note">{t("bench.text")}</p>
      {last && <Run run={last} />}
      {before.length > 0 && (
        <details>
          <summary>{t("bench.before", { n: before.length })}</summary>
          {before.map((run) => (
            <Run key={run.at} run={run} />
          ))}
        </details>
      )}
      <div className="row" aria-live="polite">
        <Button id="speed-start" busy={asking || working} onClick={() => void start()}>
          {t(working ? "bench.working" : "bench.start")}
        </Button>
      </div>
    </Panel>
  );
}
