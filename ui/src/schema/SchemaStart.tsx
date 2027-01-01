// Start from a schema, in one dialog: paste CREATE TABLE statements or a list of tables
// and columns, see what charted read (and the line of anything it couldn't), correct
// types and relationships, name the project, create it. Its tables then hold made-up
// rows that fit, and say so (StatusBar.tsx).
//
// The text is read by the core (crates/schema) as it is typed. Nothing is run, and
// nothing exists until Create.
import { ChevronRight, CircleAlert, CircleCheck, FlaskConical, Info, KeyRound, Link2, Plus, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { dropUnsaved } from "../app/leave";
import { keepFolder, ProjectFolder, USUAL_FOLDER } from "../app/ProjectFolder";
import { errorMessage, transport } from "../bridge";
import type { DataType } from "../bridge/generated/DataType";
import type { Schema } from "../bridge/generated/Schema";
import type { SchemaCheck } from "../bridge/generated/SchemaCheck";
import type { SchemaRead } from "../bridge/generated/SchemaRead";
import type { SchemaRelationship } from "../bridge/generated/SchemaRelationship";
import type { SchemaTable } from "../bridge/generated/SchemaTable";
import type { TemplateFit } from "../bridge/generated/TemplateFit";
import { sampleOf } from "../gallery/samples";
import { ideaOf } from "../ideas/ideas";
import { useIdeaStart } from "../ideas/state";
import { msg, useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { Badge, Spinner } from "../kit/misc";
import { TYPES } from "../query/transforms";
import { useApp } from "../state/app";
import { dataJson } from "../state/dataview";
import { useReport } from "../state/report";
import { toast } from "../state/toasts";
import { addRelationship, applyEdits, type Edits, isEdited, mismatches, NO_EDITS, relationshipKey, removeRelationship, setType } from "./edits";
import { messageText } from "./messages";
import { useSchemaStart } from "./state";
import "../query/query.css";
import "./schema.css";

/** Typing settles this long before the text is read. */
const PAUSE_MS = 250;
/** With more tables than this only the first start open. */
const OPEN_TABLES = 6;

/** A small star schema, to see what to paste. */
const EXAMPLE = `CREATE TABLE dim_date (
  date_key     INT PRIMARY KEY,
  full_date    DATE NOT NULL,
  year         INT,
  month_name   VARCHAR(12),
  month_number INT
);
CREATE TABLE customer (
  customer_id INT PRIMARY KEY,
  name        VARCHAR(80),
  city        VARCHAR(60),
  segment     VARCHAR(30)
);
CREATE TABLE product (
  product_id INT PRIMARY KEY,
  name       VARCHAR(80),
  category   VARCHAR(40)
);
CREATE TABLE sales (
  sale_id     BIGINT PRIMARY KEY,
  date_key    INT REFERENCES dim_date (date_key),
  customer_id INT REFERENCES customer (customer_id),
  product_id  INT REFERENCES product (product_id),
  quantity    INT,
  amount      DECIMAL(12,2)
);
`;

/** The types a column can be given here, and the two that only a schema gives. */
const MORE_TYPES: { value: DataType; label: string }[] = [
  { value: "DateTimeTz", label: msg("Date/Time with time zone") },
  { value: "Binary", label: msg("Binary") },
];
const typeLabel = (type: DataType) => [...TYPES, ...MORE_TYPES].find((x) => x.value === type)?.label ?? type;

export function SchemaStartDialog() {
  const open = useSchemaStart((s) => s.open);
  // Mounted per opening, so each starts clean.
  return open ? <SchemaStart /> : null;
}

function SchemaStart() {
  const { t, tn } = useT();
  const close = useSchemaStart((s) => s.close);
  const template = useSchemaStart((s) => s.template);
  const ready = useSchemaStart((s) => s.idea);
  const sample = template ? (ready ? ideaOf(template) : sampleOf(template)) : undefined;
  const back = () => {
    close();
    useIdeaStart.getState().show();
  };
  const [text, setText] = useState("");
  const [read, setRead] = useState<SchemaRead | null>(null);
  const [reading, setReading] = useState(false);
  const [edits, setEdits] = useState<Edits>(NO_EDITS);
  const [checked, setChecked] = useState<{ of: Schema; result: SchemaCheck } | null>(null);
  const [name, setName] = useState(() => (sample ? t(sample.title) : ""));
  const [folder, setFolder] = useState(USUAL_FOLDER);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);

  // A template starts with the sample's own tables, to be changed.
  useEffect(() => {
    if (!template) return;
    let live = true;
    dataJson<string>({ type: "templateSchema", sample: template }).then(
      (sql) => live && setText((now) => now || sql),
      (e) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
    };
  }, [template]);

  useEffect(() => {
    if (!text.trim()) {
      setRead(null);
      setReading(false);
      return;
    }
    let live = true;
    setReading(true);
    const timer = setTimeout(async () => {
      try {
        const found = await dataJson<SchemaRead>({ type: "readSchema", text });
        if (!live) return;
        setRead(found);
        setError(null);
      } catch (e) {
        if (live) setError(errorMessage(e));
      }
      if (live) setReading(false);
    }, PAUSE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [text]);

  // What is shown: what was read, with the corrections on it. Which relationships can be
  // active depends on all of them, so the core looks at them again after a correction.
  const draft = useMemo(() => (read ? applyEdits(read.schema, edits) : null), [read, edits]);
  useEffect(() => {
    if (!draft || !isEdited(edits)) return;
    let live = true;
    dataJson<SchemaCheck>({ type: "checkSchema", schema: draft }).then(
      (result) => live && setChecked({ of: draft, result }),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [draft, edits]);
  const schema = checked && checked.of === draft && !checked.result.error ? checked.result.schema : draft;
  const wrong = useMemo(() => (schema ? mismatches(schema) : []), [schema]);
  // What the sample's page keeps on these tables.
  const [fit, setFit] = useState<TemplateFit | null>(null);
  useEffect(() => {
    if (!template || !schema) return setFit(null);
    let live = true;
    dataJson<TemplateFit>({ type: "checkTemplate", sample: template, schema }).then(
      (found) => live && setFit(found),
      () => live && setFit(null),
    );
    return () => {
      live = false;
    };
  }, [template, schema]);
  // Anything else the core refuses is said in its own words.
  const refused = checked && checked.of === draft && checked.result.error && !wrong.length ? checked.result.error : null;
  const tables = schema?.tables ?? [];
  const done = tables.length > 0 && !reading && !wrong.length && !refused && !busy && !!name.trim();

  const create = async () => {
    if (!schema || !done) return;
    setBusy(true);
    setError(null);
    try {
      // "Don't save" for the project this one replaces takes effect now.
      if (!(await dropUnsaved())) return;
      const made = await transport.rpc({ type: "startFromSchema", name: name.trim(), dir: folder.dir, schema, template });
      const state = await keepFolder(folder, made);
      useApp.setState({ state });
      useReport.getState().set({ view: "report", page: null, selected: [] });
      toast({ kind: "success", title: t("Created %1 with made-up data", state.project?.name ?? name.trim()), detail: template ? t("The page shows made-up rows until you point the tables at your data, in Transform data.") : t("Tick fields in the Fields pane to build a visual, or ask the agent for a page.") });
      // The idea is a project now.
      if (ready) useIdeaStart.getState().say("");
      close();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  /** Puts the keyboard on a line of the text. */
  const goTo = (line: number) => {
    const el = area.current;
    if (!el) return;
    const lines = text.split("\n");
    const start = lines.slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0);
    el.focus();
    el.setSelectionRange(start, start + (lines[line - 1]?.length ?? 0));
    // A text area scrolls to the caret on its own only when typing.
    el.scrollTop = Math.max(0, (line - 4) * (el.scrollHeight / Math.max(1, lines.length)));
  };

  const problems = read?.messages.filter((m) => m.problem) ?? [];
  const notes = read?.messages.filter((m) => !m.problem) ?? [];

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={sample ? (ready ? t("Start with %1", t(sample.title)) : t("Use %1 as a template", t(sample.title))) : t("Start from a schema")}
      width={1080}
      modal
      footer={
        <>
          <span className="ss-foot-note">
            <FlaskConical size={13} />
            {t("charted makes up rows that fit. They stay marked as made up.")}
          </span>
          {ready && (
            <Button variant="ghost" onPress={back}>
              {t("Back to your idea")}
            </Button>
          )}
          <Button variant="ghost" onPress={close}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" isDisabled={!done} onPress={create}>
            {busy ? t("Creating…") : t("Create")}
          </Button>
        </>
      }
    >
      <div className="ss">
        <div className="ss-side">
          <label className="field ss-paste">
            <span className="field-label">{t("Tables and columns")}</span>
            <textarea
              ref={area}
              className="input"
              // SQL reads from left to right in every language.
              dir="ltr"
              // biome-ignore lint/a11y/noAutofocus: the dialog opens to paste a schema
              autoFocus
              spellCheck={false}
              autoComplete="off"
              autoCapitalize="off"
              wrap="off"
              value={text}
              placeholder={"CREATE TABLE sales (\n  sale_id INT PRIMARY KEY,\n  …\n);\n\nSales: SaleID, CustomerID, Amount\nCustomer: CustomerID, Name, City"}
              aria-label={t("Tables and columns")}
              aria-describedby="ss-paste-hint"
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => e.key !== "Escape" && e.stopPropagation()}
            />
          </label>
          <p className="field-hint ss-hint" id="ss-paste-hint">
            {ready
              ? t("These are the model's tables. Rename, add and take away what you like, or go on as it is: the page finds its fields by the names of tables and columns.")
              : sample
              ? t("These are the sample's tables. Change them to yours, or paste your own: a visual finds its fields by the names of tables and columns.")
              : t("Paste CREATE TABLE statements, or a list like the one above. The text is only read, on this computer, and never run.")}{" "}
            {!text.trim() && !sample && (
              <button type="button" className="link-btn" onClick={() => setText(EXAMPLE)}>
                {t("Try an example")}
              </button>
            )}
          </p>
          <form
            className="ss-project"
            onSubmit={(e) => {
              e.preventDefault();
              void create();
            }}
          >
            <label className="field">
              <span className="field-label">{t("Project name")}</span>
              <input className="input" value={name} placeholder={t("e.g. Sales 2026")} aria-label={t("Project name")} onChange={(e) => setName(e.target.value)} />
            </label>
            <ProjectFolder name={name} choice={folder} onChoice={setFolder} />
          </form>
        </div>
        <div className="ss-main" role="region" aria-label={t("What charted read")}>
          {error && (
            <p className="qe-error ss-error" role="alert">
              {error}
            </p>
          )}
          {!schema ? (
            <div className="ss-empty">
              {reading ? (
                <Spinner size={18} />
              ) : (
                <>
                  <strong>{t("Design the report before you have the data")}</strong>
                  <p>{t("The tables, types and relationships charted finds appear here, for you to check and correct.")}</p>
                </>
              )}
            </div>
          ) : (
            <div className="ss-scroll">
              <p className="ss-found" role="status">
                <strong>{tn("%n tables", tables.length, "%n table")}</strong>
                {" · "}
                {tn("%n columns", tables.reduce((n, x) => n + x.columns.length, 0), "%n column")}
                {" · "}
                {tn("%n relationships", schema.relationships.length, "%n relationship")}
                {reading && <Spinner size={12} />}
              </p>
              {fit && <Fit fit={fit} ready={ready} />}
              {(problems.length > 0 || wrong.length > 0 || refused) && (
                <ul className="ss-messages is-problem" aria-label={t("Problems")}>
                  {refused && (
                    <li>
                      <CircleAlert size={13} />
                      <span>{refused}</span>
                    </li>
                  )}
                  {wrong.map((w) => (
                    <li key={relationshipKey(w.relationship)}>
                      <CircleAlert size={13} />
                      <span>
                        {t(
                          "%1 is %2 and %3 is %4. Give them the same type, or remove the relationship.",
                          `${w.relationship.fromTable}[${w.relationship.fromColumn}]`,
                          t(typeLabel(w.from)),
                          `${w.relationship.toTable}[${w.relationship.toColumn}]`,
                          t(typeLabel(w.to)),
                        )}
                      </span>
                    </li>
                  ))}
                  {problems.map((m, i) => (
                    <Message key={i} line={m.line} text={messageText(m, t)} problem onLine={goTo} />
                  ))}
                </ul>
              )}
              {notes.length > 0 && (
                <ul className="ss-messages" aria-label={t("Notes")}>
                  {notes.map((m, i) => (
                    <Message key={i} line={m.line} text={messageText(m, t)} onLine={goTo} />
                  ))}
                </ul>
              )}
              {tables.length > 0 && (
                <section aria-labelledby="ss-tables">
                  <h3 id="ss-tables">{t("Tables")}</h3>
                  {tables.map((x, i) => (
                    <TableCard key={x.name} table={x} schema={schema} start={i < OPEN_TABLES} onType={(column, type) => setEdits((e) => setType(e, x.name, column, type))} />
                  ))}
                </section>
              )}
              {tables.length > 1 && (
                <section aria-labelledby="ss-relationships">
                  <h3 id="ss-relationships">{t("Relationships")}</h3>
                  <Relationships schema={schema} onRemove={(r) => setEdits((e) => removeRelationship(e, r))} onAdd={(r) => setEdits((e) => addRelationship(e, r))} />
                </section>
              )}
            </div>
          )}
        </div>
      </div>
    </Dialog>
  );
}

/** How many of the missing columns are named. */
const NAMED = 8;

/** What the sample's page finds in these tables, before anything is created. */
function Fit({ fit, ready }: { fit: TemplateFit; ready: boolean }) {
  const { t, tn } = useT();
  const all = fit.whole === fit.visuals;
  const over = fit.missing.length - NAMED;
  return (
    <div className="ss-fit" role="status">
      {all ? <CircleCheck size={14} /> : <Info size={14} />}
      <div>
        <p>{all ? (ready ? t("Every visual of the page finds its fields in these tables.") : t("Every visual of the sample finds its fields in these tables.")) : ready ? t("%1 of the page's %2 visuals find all their fields. The others keep their place, for you to fill.", String(fit.whole), String(fit.visuals)) : t("%1 of the sample's %2 visuals find all their fields. The others keep their place on the page, for you to fill.", String(fit.whole), String(fit.visuals))}</p>
        {!all && fit.missing.length > 0 && (
          <p className="ss-fit-missing">
            {t("Not in these tables:")} <bdi>{fit.missing.slice(0, NAMED).join(", ")}</bdi>
            {over > 0 && ` ${tn("and %n more", over, "and %n more")}`}
          </p>
        )}
      </div>
    </div>
  );
}

function Message({ line, text, problem, onLine }: { line?: number; text: string; problem?: boolean; onLine(line: number): void }) {
  const { t } = useT();
  return (
    <li>
      {problem ? <CircleAlert size={13} /> : <Info size={13} />}
      <span>
        {line !== undefined && (
          <button type="button" className="link-btn ss-line" onClick={() => onLine(line)}>
            {t("Line %1", line)}
          </button>
        )}{" "}
        {text}
      </span>
    </li>
  );
}

function TableCard({ table, schema, start, onType }: { table: SchemaTable; schema: Schema; start: boolean; onType(column: string, type: DataType): void }) {
  const { t, tn } = useT();
  const [open, setOpen] = useState(start);
  const from = [table.database, table.schema].filter(Boolean).join(".");
  const related = (column: string) => schema.relationships.some((r) => r.fromTable === table.name && r.fromColumn === column);
  return (
    <div className="ss-table">
      <button type="button" className="ss-table-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        <ChevronRight size={13} className={open ? "is-open" : ""} />
        <strong dir="auto">{table.name}</strong>
        {from && <span className="ss-from">{from}</span>}
        <span className="ss-count">{tn("%n columns", table.columns.length, "%n column")}</span>
      </button>
      {open && (
        <ul className="ss-columns" aria-label={t("Columns of %1", table.name)}>
          {table.columns.map((c) => {
            const types = TYPES.some((x) => x.value === c.dataType) ? TYPES : [...TYPES, ...MORE_TYPES.filter((x) => x.value === c.dataType)];
            return (
              <li key={c.name}>
                <span className="ss-column" dir="auto" title={c.name}>
                  {c.name}
                </span>
                <span className="ss-marks">
                  {table.key.includes(c.name) && (
                    <span title={t("Key")}>
                      <KeyRound size={12} aria-label={t("Key")} />
                    </span>
                  )}
                  {related(c.name) && (
                    <span title={t("Related to another table")}>
                      <Link2 size={12} aria-label={t("Related to another table")} />
                    </span>
                  )}
                  {c.guessed && <Badge>{t("from its name")}</Badge>}
                </span>
                <span className="ss-sql" title={c.sqlType}>
                  {c.sqlType}
                </span>
                <select className="select" aria-label={t("Type of %1", `${table.name}[${c.name}]`)} value={c.dataType} onChange={(e) => onType(c.name, e.target.value as DataType)}>
                  {types.map((o) => (
                    <option key={o.value} value={o.value}>
                      {t(o.label)}
                    </option>
                  ))}
                </select>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function Relationships({ schema, onRemove, onAdd }: { schema: Schema; onRemove(r: SchemaRelationship): void; onAdd(r: SchemaRelationship): void }) {
  const { t } = useT();
  const [adding, setAdding] = useState(false);
  const label = (r: SchemaRelationship) => [`${r.fromTable}[${r.fromColumn}]`, `${r.toTable}[${r.toColumn}]`] as const;
  return (
    <>
      {schema.relationships.length === 0 ? (
        <p className="ss-none">{t("None were found. Without them a filter on one table doesn't reach another.")}</p>
      ) : (
        <ul className="ss-rels">
          {schema.relationships.map((r) => {
            const [from, to] = label(r);
            return (
              <li key={relationshipKey(r)}>
                <span className="ss-rel">
                  <span dir="auto">{from}</span>
                  <span className="ss-arrow" role="img" aria-label={t("many to one")}>
                    →
                  </span>
                  <span dir="auto">{to}</span>
                </span>
                {r.guessed && <Badge tone="accent">{t("suggested")}</Badge>}
                {!r.active && (
                  <span title={t("Filters already reach this table another way, so this one starts switched off. DAX can still use it.")}>
                    <Badge>{t("inactive")}</Badge>
                  </span>
                )}
                <button type="button" className="gd-forget ss-remove" aria-label={t("Remove the relationship %1 to %2", from, to)} title={t("Remove")} onClick={() => onRemove(r)}>
                  <X size={13} />
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {adding ? (
        <AddRelationship
          schema={schema}
          onDone={(r) => {
            setAdding(false);
            if (r) onAdd(r);
          }}
        />
      ) : (
        <Button size="sm" variant="ghost" icon={<Plus size={13} />} onPress={() => setAdding(true)}>
          {t("Add relationship")}
        </Button>
      )}
    </>
  );
}

function AddRelationship({ schema, onDone }: { schema: Schema; onDone(r: SchemaRelationship | null): void }) {
  const { t } = useT();
  const columnsOf = (table: string) => schema.tables.find((x) => x.name === table)?.columns ?? [];
  const keyOf = (table: string) => schema.tables.find((x) => x.name === table)?.key[0] ?? columnsOf(table)[0]?.name ?? "";
  // The last table tends to be the one that refers to the others.
  const [from, setFrom] = useState(() => {
    const table = schema.tables[schema.tables.length - 1]!.name;
    return { table, column: columnsOf(table)[0]?.name ?? "" };
  });
  const [to, setTo] = useState(() => ({ table: schema.tables[0]!.name, column: keyOf(schema.tables[0]!.name) }));
  const r: SchemaRelationship = { fromTable: from.table, fromColumn: from.column, toTable: to.table, toColumn: to.column, guessed: false, active: true };
  const there = schema.relationships.some((o) => relationshipKey(o) === relationshipKey(r));
  const why = from.table === to.table ? t("Choose two different tables.") : there ? t("These columns are already related.") : null;
  const side = (legend: string, value: typeof from, set: (v: typeof from) => void, first: (table: string) => string) => (
    <fieldset className="ss-side-of">
      <legend>{legend}</legend>
      <select className="select" aria-label={t("%1: table", legend)} value={value.table} onChange={(e) => set({ table: e.target.value, column: first(e.target.value) })}>
        {schema.tables.map((x) => (
          <option key={x.name}>{x.name}</option>
        ))}
      </select>
      <select className="select" aria-label={t("%1: column", legend)} value={value.column} onChange={(e) => set({ ...value, column: e.target.value })}>
        {columnsOf(value.table).map((c) => (
          <option key={c.name}>{c.name}</option>
        ))}
      </select>
    </fieldset>
  );
  return (
    <div className="ss-add">
      <div className="ss-add-sides">
        {side(t("From (many side)"), from, setFrom, (table) => columnsOf(table)[0]?.name ?? "")}
        {side(t("To (one side)"), to, setTo, keyOf)}
      </div>
      <div className="ss-add-actions">
        <span className="field-hint">{why}</span>
        <Button size="sm" variant="ghost" onPress={() => onDone(null)}>
          {t("Cancel")}
        </Button>
        <Button size="sm" isDisabled={!!why} onPress={() => onDone(r)}>
          {t("Add")}
        </Button>
      </div>
    </div>
  );
}
