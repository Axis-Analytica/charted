// Export as a Power BI template (.pbit): one file to hand to others. The dialog says what
// Power BI does differently, whose rows the file holds, and what it asks whoever opens it.
//
// Rows of the project's own stay out unless they are asked for twice, each time anew: the
// choice is never remembered, the button waits for the tick, and the core is told which
// tables were shown and refuses any other (crates/core/src/pbit.rs).
import { AlertTriangle, ShieldCheck } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { errorMessage, isApiError, transport } from "../bridge";
import type { ExportNote } from "../bridge/generated/ExportNote";
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import type { TemplateAsk } from "../bridge/generated/TemplateAsk";
import type { TemplateCheck } from "../bridge/generated/TemplateCheck";
import type { TemplateOptions } from "../bridge/generated/TemplateOptions";
import type { TemplateRows } from "../bridge/generated/TemplateRows";
import type { TemplateTable } from "../bridge/generated/TemplateTable";
import { t as translate, useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { dataJson } from "../state/dataview";
import { newId } from "../state/report";
import { toast, useToasts } from "../state/toasts";
import { cmd } from "./catalog";
import { ExportReport } from "./ExportReport";
import { useShortcut } from "./shortcuts";
import { groupNotes } from "./exportNotes";
import { folderOf, realTables, type RowChoice, rowsOf, withEnding } from "./templateRows";

/** The folder the last template went to. Only that: what was chosen about rows is asked
 * again each time. */
const FOLDER = "charted.template.folder";
const remembered = () => {
  try {
    return localStorage.getItem(FOLDER) ?? undefined;
  } catch {
    return undefined;
  }
};
const remember = (path: string) => {
  try {
    localStorage.setItem(FOLDER, folderOf(path));
  } catch {
    // Only a convenience.
  }
};

interface Plan {
  path: string;
  tag: string;
  check: TemplateCheck | null;
  notes: ExportNote[];
  choice: RowChoice;
  /** The second yes to real rows. */
  sure: boolean;
}

export function ExportTemplate({ project, theme }: { project: ProjectSnapshot; theme: () => TemplateOptions["theme"] | null }) {
  const { t } = useT();
  const [plan, setPlan] = useState<Plan | null>(null);
  const looking = useRef<string | null>(null);

  const stopLooking = () => {
    if (looking.current) void transport.data({ type: "cancel", tags: [looking.current] }).catch(() => {});
    looking.current = null;
  };
  const close = () => {
    stopLooking();
    setPlan(null);
  };
  // The dialog goes with the project it is about.
  useEffect(() => close, [project.path]);

  const pick = async () => {
    const path = await transport.pick({
      title: t("Export a Power BI template"),
      saveAs: `${project.name.replace(/[/\\?%*:|"<>]/g, "-")}.pbit`,
      folder: remembered(),
      filters: [{ name: t("Power BI template"), extensions: ["pbit"] }],
    });
    return path && withEnding(path);
  };
  const start = async () => {
    const path = await pick();
    if (!path) return;
    stopLooking();
    const tag = `template-check:${newId()}`;
    looking.current = tag;
    setPlan({ path, tag, check: null, notes: [], choice: "madeUp", sure: false });
    try {
      const [check, notes] = await Promise.all([dataJson<TemplateCheck>({ type: "templateCheck", tag }), dataJson<ExportNote[]>({ type: "exportCheck", themed: theme() !== null })]);
      setPlan((p) => p?.tag === tag ? { ...p, check, notes: notes.filter((n) => n.level !== "data"), choice: check.noMadeUp ? "empty" : "madeUp" } : p);
    } catch (e) {
      if (isApiError(e) && e.code === "cancelled") return;
      setPlan((p) => (p?.tag === tag ? null : p));
      toast({ kind: "error", title: errorMessage(e) });
    }
  };
  useShortcut(cmd("export-pbit", { run: () => void start() }));
  if (!plan) return null;

  const { check, choice, sure } = plan;
  const real = check ? realTables(check) : [];
  const withReal = real.length > 0 && choice === "real";
  const run = () => {
    if (!check || (withReal && !sure)) return;
    const rows = rowsOf(check, choice);
    close();
    remember(plan.path);
    void write(plan.path, rows, { rows, theme: theme() ?? undefined });
  };
  const refused = plan.notes.some((n) => n.level === "refused");
  const things = groupNotes(plan.notes).reduce((n, g) => n + g.lines.length, 0);

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("Export Power BI template")}
      width={640}
      footer={
        <>
          <Button variant="ghost" onPress={close}>
            {t("Cancel")}
          </Button>
          <Button variant={withReal ? "danger" : "primary"} onPress={run} isDisabled={!check || (withReal && !sure)}>
            {withReal ? t("Export with the real rows") : t("Export")}
          </Button>
        </>
      }
    >
      <div className="import-report template-export">
        <div className="template-path">
          <p className="dialog-message mono"><bdi dir="ltr">{plan.path}</bdi></p>
          <Button variant="ghost" size="sm" onPress={() => void pick().then((path) => path && setPlan((p) => p && { ...p, path }))}>
            {t("Change…")}
          </Button>
        </div>
        {!check && <p className="dialog-message">{t("Looking at what the file would hold…")}</p>}
        {check && (
          <>
            {plan.notes.length > 0 && (
              <details className="template-report" open={refused}>
                <summary>{refused ? t("Power BI won't open this until something is changed") : t("What looks different in Power BI (%1)", things)}</summary>
                <ExportReport notes={plan.notes} />
              </details>
            )}
            <Rows check={check} real={real} plan={plan} onChoice={(choice) => setPlan({ ...plan, choice, sure: false })} onSure={(sure) => setPlan({ ...plan, sure })} />
            <AlsoInside check={check} real={real.length > 0} />
            <Asked asks={check.asks} sample={!(real.length > 0 && choice === "empty" && real.length === check.tables.length)} />
          </>
        )}
      </div>
    </Dialog>
  );
}

/** Whose rows the file holds, and what else could be in their place. */
function Rows({ check, real, plan, onChoice, onSure }: { check: TemplateCheck; real: TemplateTable[]; plan: Plan; onChoice(c: RowChoice): void; onSure(sure: boolean): void }) {
  const { t, tn } = useT();
  const madeUp = check.tables.filter((x) => x.madeUp);
  const head = <h3 className="template-head">{t("Rows in the file")}</h3>;
  if (!real.length)
    return (
      <section>
        {head}
        <p className="template-safe">
          <ShieldCheck size={14} />
          {madeUp.length ? t("Every row in it is made up. A card on the first page says so.") : t("There are no rows in it.")}
        </p>
      </section>
    );
  const count = real.reduce((n, x) => n + x.kept, 0);
  const options: { id: RowChoice; name: string; about: string; off?: boolean }[] = [
    {
      id: "madeUp",
      name: t("Made-up rows instead"),
      about: check.noMadeUp
        ? t("Not possible for these tables: %1.", check.noMadeUp)
        : t("charted makes them from the names and types of your tables; your own rows aren't used. A visual that asks for one date or value can be empty."),
      off: !!check.noMadeUp,
    },
    { id: "empty", name: t("No rows for these tables"), about: t("Visuals that use them are empty until whoever opens it loads their own data.") },
    { id: "real", name: t("The real rows"), about: tn("%n rows of your data, for anyone who gets the file to read.", count, "%n row of your data, for anyone who gets the file to read.") },
  ];
  return (
    <section>
      {head}
      <p className="template-warning">
        <AlertTriangle size={14} />
        {t("These tables have real rows. A template is made to be passed on, and anyone who gets the file can read every row in it.")}
      </p>
      <ul className="template-tables" aria-label={t("Tables with real rows")}>
        {real.map((x) => (
          <li key={x.id}>
            <span>{x.table}</span>
            <span className="template-count">{x.all === 0 ? t("rows inside its Power Query") : x.kept < x.all ? t("%1 of %2 rows would fit", x.kept, x.all) : tn("%n rows", x.all, "%n row")}</span>
          </li>
        ))}
      </ul>
      <div className="export-formats" role="radiogroup" aria-label={t("What goes in for these tables")}>
        {options.map((o) => (
          <label key={o.id} className={`export-format ${o.id === plan.choice ? "is-on" : ""} ${o.id === "real" ? "is-real" : ""}`}>
            <input type="radio" name="template-rows" checked={o.id === plan.choice} disabled={o.off} onChange={() => onChoice(o.id)} />
            <span>
              <span className="export-format-name">{o.name}</span>
              <span className="export-format-about">{o.about}</span>
            </span>
          </label>
        ))}
      </div>
      {plan.choice === "real" && (
        <label className="check-row template-sure">
          <input type="checkbox" checked={plan.sure} onChange={(e) => onSure(e.target.checked)} />
          <span>{t("Everyone who gets this file may read these rows")}</span>
        </label>
      )}
      {plan.choice !== "real" && check.onlyHere.length > 0 && <p className="field-hint">{t("Typed in here, so the real source has nothing to read for them and they are empty there: %1.", check.onlyHere.join(", "))}</p>}
      {madeUp.length > 0 && <p className="field-hint">{t("Made up already: %1.", madeUp.map((x) => x.table).join(", "))}</p>}
    </section>
  );
}

/** What Power BI asks whoever opens the file. */
function Asked({ asks, sample }: { asks: TemplateAsk[]; /** Whether there is a sample to choose. */ sample: boolean }) {
  const { t } = useT();
  const say: Record<TemplateAsk["what"], string> = {
    data: t("Sample data shows the rows in this file. Real source reads the data from where it is kept."),
    server: t("The SQL Server to read from, such as sql01.example.com. Only for Real source."),
    database: t("The database on that server. Only for Real source."),
    folder: t("The folder on their computer with the data files, ending in \\. Only for Real source."),
    other: t("A setting of this project's own."),
  };
  // These two words are Power BI's to show, and in English in every file.
  const filled = (a: TemplateAsk) => (a.what === "data" ? (sample ? "Sample data" : "Real source") : a.value);
  return (
    <section>
      <h3 className="template-head">{t("What Power BI asks whoever opens it")}</h3>
      {asks.length === 0 ? (
        <p className="dialog-message">{t("Nothing: it opens at once.")}</p>
      ) : (
        <dl className="template-asks">
          {asks.map((a) => (
            <div key={a.name}>
              <dt>{a.name}</dt>
              <dd>
                {say[a.what]}
                {filled(a) && <span className="template-filled">{t("Filled in: %1", filled(a)!)}</span>}
              </dd>
            </div>
          ))}
        </dl>
      )}
      {asks.some((a) => a.what === "data") && <p className="field-hint">{t("Power BI Desktop has opened such files with their sample rows. Reading the real source hasn't been tried there yet.")}</p>}
    </section>
  );
}

/** What goes along besides rows and could say more than someone wants. */
function AlsoInside({ check, real }: { check: TemplateCheck; real: boolean }) {
  const { t } = useT();
  const values = real ? check.values : [];
  if (!check.places.length && !values.length) return null;
  return (
    <section>
      <h3 className="template-head">{t("Also in the file, whatever you choose")}</h3>
      {values.length > 0 && (
        <>
          <p className="dialog-message">{t("Values picked in filters, slicers, bookmarks and colors:")}</p>
          <ul className="template-values">
            {values.map((v) => (
              <li key={v.field}>
                <strong>{v.field}</strong> {v.values.slice(0, 8).join(", ")}
                {v.values.length > 8 && ` ${t("and %1 more", v.values.length - 8)}`}
              </li>
            ))}
          </ul>
        </>
      )}
      {check.places.length > 0 && (
        <>
          <p className="dialog-message">{t("Where the data is kept:")}</p>
          <ul className="template-values mono">
            {check.places.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

async function write(path: string, rows: TemplateRows, options: TemplateOptions) {
  const t = translate;
  const tag = `template:${newId()}`;
  let stopped = false;
  const cancel = () => {
    stopped = true;
    void transport.data({ type: "cancel", tags: [tag] }).catch(() => {});
  };
  const waiting = toast({ kind: "info", title: t("Making the template…"), detail: path, cancel });
  try {
    const told = await dataJson<TemplateTable[]>({ type: "exportTemplate", path, options, tag });
    const held = told.filter((x) => x.kept > 0 || (rows.kind === "real" && !x.madeUp));
    const real = held.filter((x) => !x.madeUp).map((x) => x.table);
    const about = real.length ? t("Anyone who gets the file can read the real rows of %1.", real.join(", ")) : held.length ? t("Its rows are made up.") : t("It holds no rows.");
    toast({ kind: "success", stay: real.length > 0, title: t("Exported a Power BI template"), detail: `${path}\n${about}` });
  } catch (e) {
    if (isApiError(e) && e.code === "cancelled") {
      // Closing the project stops it too, and says enough by itself.
      if (stopped) toast({ kind: "info", title: t("The export was cancelled. No file was written.") });
    } else toast({ kind: "error", title: t("The template wasn't made"), detail: trouble(e, path) });
  } finally {
    useToasts.getState().dismiss(waiting);
  }
}

/** What went wrong, and what to do about it. */
function trouble(e: unknown, path: string): string {
  const t = translate;
  switch (isApiError(e) ? e.code : "") {
    case "diskFull":
      return t("The disk is full. Free some space, or save on another disk: %1", path);
    case "fileInUse":
      return t("Another program has the file open. Close it there, or save under another name: %1", path);
    case "notAllowed":
      return t("charted may not write there. Choose another folder: %1", path);
    case "cantWrite":
      return t("charted couldn't write there. Choose another folder: %1", path);
    case "realRows":
      return t("The project changed after you were asked, and more of its tables have real rows now. Nothing was written. Export it again to see them.");
    default:
      return errorMessage(e);
  }
}
