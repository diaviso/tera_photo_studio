/** Bilan d'un lot terminé, et son fichier. */

import type { BatchReport, ReportFormat } from "@teraphoto/contracts";
import { useEffect, useState } from "react";
import { call } from "../api.ts";
import { useText } from "../i18n.ts";
import { fail, toast } from "../notices.ts";
import { Button } from "../ui.tsx";

export function BatchFacts({ batchId, version }: { batchId: string; version: number }) {
  const t = useText();
  const [facts, setFacts] = useState<BatchReport | null>(null);
  const [saving, setSaving] = useState<ReportFormat | null>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `version` signale un lot qui a changé.
  useEffect(() => {
    let current = true;
    call("batch.report", { batchId })
      .then((r) => current && setFacts(r))
      .catch(fail);
    return () => {
      current = false;
    };
  }, [batchId, version]);
  if (!facts) return <div aria-busy="true" />;
  const done = facts.completed + facts.needsReview;
  const save = async (format: ReportFormat) => {
    try {
      const { grants } = await call("picker.open", { purpose: "export_folder", multiple: false });
      const grant = grants[0];
      if (!grant) return;
      setSaving(format);
      const { fileName } = await call("batch.saveReport", {
        batchId,
        format,
        language: t.language,
        destinationGrantId: grant.grantId,
      });
      toast(t("report_file.saved", { name: fileName }));
    } catch (e) {
      fail(e);
    } finally {
      setSaving(null);
    }
  };
  const rows = [
    [t("report_file.done"), t("jobs.progress", { done, total: facts.total })],
    [t("report_file.review"), `${facts.needsReview}`],
    [t("report_file.failed"), `${facts.failed}`],
    [t("report_file.each"), done > 0 ? t.duration(facts.workMs / done) : "–"],
    [t("report_file.enhanced"), `${facts.enhanced}`],
    [t("report_file.files"), `${facts.files}`],
  ] as const;
  return (
    <div className="card-inset" data-id="batch-report">
      <dl className="facts">
        {rows.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      <div className="row">
        <Button icon="export" id="report-csv" busy={saving === "csv"} onClick={() => save("csv")}>
          {t("report_file.csv")}
        </Button>
        <Button icon="export" busy={saving === "json"} onClick={() => save("json")}>
          {t("report_file.json")}
        </Button>
      </div>
      <p className="note">{t("report_file.note")}</p>
    </div>
  );
}
