// What Power BI will show differently, leave out or refuse of a project, in the export
// dialog: by page and visual, with what to do about it. Nothing when there is nothing to
// say. The core finds it (crates/tmdl/src/pbir/check.rs); its sentences are translated here.
import { AlertTriangle, ArrowRight } from "lucide-react";
import type { ExportNote } from "../bridge/generated/ExportNote";
import { useT } from "../i18n";
import { groupNotes } from "./exportNotes";

export function ExportReport({ notes }: { notes: ExportNote[] }) {
  const { t } = useT();
  const refused = notes.filter((n) => n.level === "refused");
  const rest = notes.filter((n) => n.level !== "refused");
  if (!notes.length) return null;
  return (
    <section className="import-report export-report" aria-label={t("What Power BI does differently")}>
      {refused.length > 0 && (
        <>
          <h3 className="import-report-head is-refused">
            <AlertTriangle size={14} />
            {t("Power BI won't open this until it is changed (%1)", refused.length)}
          </h3>
          <Notes notes={refused} />
        </>
      )}
      {rest.length > 0 && (
        <>
          <h3 className="import-report-head">
            <AlertTriangle size={14} />
            {t("Different in Power BI, or left out (%1)", rest.length)}
          </h3>
          <Notes notes={rest} />
        </>
      )}
    </section>
  );
}

function Notes({ notes }: { notes: ExportNote[] }) {
  const { t } = useT();
  return (
    <>
      {groupNotes(notes).map((page) => (
        <div key={page.page ?? ""} className="export-report-page">
          {page.page !== null && <h4>{page.page}</h4>}
          <table className="import-report-table">
            <tbody>
              {page.notes.map((n, i) => (
                <tr key={i}>
                  {page.page !== null && (
                    <td className="export-report-visual">
                      {n.visual ? (
                        <>
                          {t(n.visual.label)}
                          {n.visual.title && <span>{n.visual.title}</span>}
                        </>
                      ) : (
                        t("The page")
                      )}
                    </td>
                  )}
                  <td>
                    <span className="export-report-what">{t(n.what)}</span>
                    {n.names.length > 0 && <span className="export-report-names">{n.names.join(", ")}</span>}
                    <div>{t(n.happens)}</div>
                    <div className="import-report-next">
                      <ArrowRight size={12} />
                      {t(n.advice)}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ))}
    </>
  );
}
