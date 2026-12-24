// What a Power BI import brought across and what it didn't, shown once after the
// import (the core keeps it until it's dismissed).
import { AlertTriangle, ArrowRight, CheckCircle2, Info } from "lucide-react";
import type { ImportReport } from "../bridge/generated/ImportReport";
import type { Skipped } from "../bridge/generated/Skipped";
import { msg, useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useApp } from "../state/app";
import { useReport } from "../state/report";
import { IN_QUERY_EDITOR, KEPT, NEXT_STEP } from "./importAdvice";

// The kinds of things an import can skip, in the order they're listed (also their labels).
const KIND_ORDER = [msg("data"), msg("query"), msg("table"), msg("measure"), msg("column"), msg("relationship"), msg("hierarchy"), msg("hierarchy level"), msg("visual"), msg("formatting"), msg("field"), msg("filter"), msg("bookmark"), msg("role"), msg("role filter"), msg("perspective"), msg("culture"), msg("file"), msg("setting")];

function Lines({ lines }: { lines: Skipped[] }) {
  const { t } = useT();
  return (
    <table className="import-report-table">
      <tbody>
        {lines.map((s, i) => (
          <tr key={i}>
            <td className="import-report-kind">{t(s.kind)}</td>
            <td className="import-report-name">{s.name}</td>
            <td>
              {s.reason}
              <div className="import-report-next">
                <ArrowRight size={12} />
                {t(NEXT_STEP[s.code] ?? NEXT_STEP.other)}
              </div>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function ImportReportDialog({ report }: { report: ImportReport }) {
  const { t } = useT();
  const rpc = useApp((s) => s.rpc);
  const close = () => void rpc({ type: "dismissImportReport" });
  const skipped = [...report.skipped].sort((a, b) => (KIND_ORDER.indexOf(a.kind) + 100) % 100 - (KIND_ORDER.indexOf(b.kind) + 100) % 100);
  const kept = skipped.filter((x) => KEPT.includes(x.code));
  const lost = skipped.filter((x) => !KEPT.includes(x.code));
  const name = report.source.split(/[\\/]/).pop() ?? report.source;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("Imported %1", name)}
      width={640}
      footer={
        <>
          {skipped.some((x) => IN_QUERY_EDITOR.includes(x.code)) && (
            <Button
              variant="ghost"
              onPress={() => {
                close();
                useReport.getState().set({ view: "query" });
              }}
            >
              {t("Open Transform data")}
            </Button>
          )}
          <Button variant="primary" onPress={close}>
            {t("Done")}
          </Button>
        </>
      }
    >
      <div className="import-report">
        <p className="import-report-summary">
          <CheckCircle2 size={16} />
          {t("%1 tables (%2 with data), %3 measures, %4 relationships, %5 pages with %6 visuals.", report.tables, report.loaded, report.measures, report.relationships, report.pages, report.visuals)}
        </p>
        {report.notes.map((n) => (
          <p key={n} className="import-report-note">
            <Info size={14} />
            {n}
          </p>
        ))}
        {kept.length > 0 && (
          <>
            <h3 className="import-report-head">
              <Info size={14} />
              {t("Kept for Power BI, but not run here (%1)", kept.length)}
            </h3>
            <p className="import-report-note">{t("charted can't run these queries. It keeps them as they are and gives them back when you export to Power BI.")}</p>
            <Lines lines={kept} />
          </>
        )}
        {lost.length > 0 ? (
          <>
            <h3 className="import-report-head">
              <AlertTriangle size={14} />
              {t("Not imported, or only partly (%1)", lost.length)}
            </h3>
            <p className="import-report-note">{t("Each line says what happened and, after the arrow, what to do next.")}</p>
            <Lines lines={lost} />
          </>
        ) : kept.length === 0 ? (
          <p className="import-report-note">{t("Everything came across.")}</p>
        ) : null}
      </div>
    </Dialog>
  );
}
