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
  const data = notes.filter((n) => n.level === "data");
  const rest = notes.filter((n) => n.level === "different");
  if (!notes.length) return null;
  return (
    <section className="import-report export-report" aria-label={t("What Power BI does differently")}>
      {refused.length > 0 && (
        <>
          <h3 className="import-report-head is-refused">
            <AlertTriangle size={14} />
            {t("Power BI won't open this until it is changed (%1)", count(refused))}
          </h3>
          <Notes notes={refused} />
        </>
      )}
      {data.length > 0 && (
        <>
          <h3 className="import-report-head">
            <AlertTriangle size={14} />
            {t("Before you hand it over")}
          </h3>
          <Notes notes={data} />
        </>
      )}
      {rest.length > 0 && (
        <>
          <h3 className="import-report-head">
            <AlertTriangle size={14} />
            {t("Different in Power BI, or left out (%1)", count(rest))}
          </h3>
          <Notes notes={rest} />
        </>
      )}
    </section>
  );
}

/** How many things there are to say, however many visuals each is about. */
const count = (notes: ExportNote[]) => groupNotes(notes).reduce((n, g) => n + g.lines.length, 0);

function Notes({ notes }: { notes: ExportNote[] }) {
  const { t } = useT();
  return (
    <>
      {groupNotes(notes).map(({ page, lines }) => (
        <div key={page ?? ""} className="export-report-page">
          {page !== null && <h4>{page}</h4>}
          <ul>
            {lines.map((n) => (
              <li key={n.what}>
                <p className="export-report-what">
                  <strong>{t(n.what)}</strong>
                  {n.visuals.map((v) => (
                    <span key={v.id} className="export-report-visual">
                      {t(v.label)}
                      {v.title && ` "${v.title}"`}
                    </span>
                  ))}
                  {/* A visual's own name mostly says which field it is. */}
                  {n.names.length > 0 && n.visuals.length < 2 && <span className="export-report-visual">{n.names.join(", ")}</span>}
                </p>
                <p>{t(n.happens)}</p>
                <p className="import-report-next">
                  <ArrowRight size={12} />
                  {t(n.advice)}
                </p>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </>
  );
}
