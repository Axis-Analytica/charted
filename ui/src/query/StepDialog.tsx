// A dialog for adding or editing one step, generated from its transform's fields.
import { Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { errorMessage } from "../bridge";
import type { Aggregate } from "../bridge/generated/Aggregate";
import type { Condition } from "../bridge/generated/Condition";
import type { Query } from "../bridge/generated/Query";
import type { Rule } from "../bridge/generated/Rule";
import type { Step } from "../bridge/generated/Step";
import type { StructureInfo } from "../bridge/generated/StructureInfo";
import { useT } from "../i18n";
import { Button, IconButton } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { queryInfo } from "./data";
import { type Extraction, type FieldRow, fieldRows } from "./json";
import { AGGS, type BuildContext, type Field, missing, OPS, type Transform, TYPES, type Values } from "./transforms";

interface Props {
  transform: Transform;
  /** The step being edited (its gear), or null for a new one. */
  step: Step | null;
  /** The column the transform was started from. */
  column: string | null;
  ctx: BuildContext;
  onDone(step: Step | null): void;
  /** The transform made a new query instead of a step. */
  onExtract?(x: Extraction): void;
}

function ColumnPicker({ columns, value, onChange, label }: { columns: string[]; value: string | null; onChange(v: string): void; label: string }) {
  const { t } = useT();
  return (
    <select className="select" aria-label={label} value={value ?? ""} onChange={(e) => onChange(e.target.value)}>
      <option value="" disabled>
        {t("Choose a column")}
      </option>
      {columns.map((c) => (
        <option key={c} value={c}>
          {c}
        </option>
      ))}
    </select>
  );
}

function ColumnsPicker({ columns, value, onChange, label }: { columns: string[]; value: string[]; onChange(v: string[]): void; label: string }) {
  const { t } = useT();
  return (
    <div className="qe-columns" role="group" aria-label={label}>
      <div className="qe-columns-tools">
        <button type="button" className="link-btn" onClick={() => onChange(columns)}>
          {t("Select all")}
        </button>
        <button type="button" className="link-btn" onClick={() => onChange([])}>
          {t("Clear")}
        </button>
      </div>
      <div className="qe-columns-list">
        {columns.map((c) => (
          <label key={c} className="check">
            <input
              type="checkbox"
              checked={value.includes(c)}
              onChange={(e) => onChange(e.target.checked ? [...value, c].sort((a, b) => columns.indexOf(a) - columns.indexOf(b)) : value.filter((x) => x !== c))}
            />
            {c}
          </label>
        ))}
      </div>
    </div>
  );
}

const needsValue = (op: Condition["op"]) => op !== "isBlank" && op !== "isNotBlank";

/** What a column of JSON holds, as the core read it, and the fields to take from its
 * objects: a row each, with a tick, the type, a sample and the new column's name. */
function StructurePanel({ column, info, all, rows, fields, label, onAll, onRows }: { column: string; info: StructureInfo | null; all: boolean; rows: FieldRow[]; fields: boolean; label: string; onAll(): void; onRows(r: FieldRow[]): void }) {
  const { t } = useT();
  if (!column) return <p className="qe-hint">{t("Choose a column")}</p>;
  if (!info) return <p className="qe-hint">{t("Reading the column…")}</p>;
  const setRow = (i: number, r: Partial<FieldRow>) => onRows(rows.map((x, j) => (j === i ? { ...x, ...r } : x)));
  const note =
    info.shape === "objects"
      ? t("Each ticked field becomes a column. Nested objects and lists stay as JSON text, which you can parse again.")
      : info.shape === "arrays"
        ? fields
          ? t("The values are lists. Each item gets a row of its own, and the ticked fields of the items become columns.")
          : t("The values are lists. OK gives each item a row of its own; run Parse JSON again on the column to expand the items.")
        : info.shape === "mixed"
          ? t("Some rows hold objects and others hold lists, so there is no single way to expand this column. Filter the rows first.")
          : t("This column doesn't hold JSON objects or lists, so there is nothing to expand.");
  return (
    <div className="qe-structure">
      <p className="qe-structure-status" role="status">
        <span>{info.complete ? t("Read all %1 rows:", info.rows) : t("Read the first %1 rows:", info.rows)}</span> <span>{t("%1 objects, %2 lists, %3 other values, %4 not JSON, %5 blank.", info.objects, info.arrays, info.scalars, info.invalid, info.blank)}</span>{" "}
        {!info.complete && !all && (
          <button type="button" className="link-btn" onClick={onAll}>
            {t("Scan all rows")}
          </button>
        )}
      </p>
      <p className="qe-hint">{note}</p>
      {fields && (
        <div className="qe-columns" role="group" aria-label={label}>
          <div className="qe-columns-tools">
            <button type="button" className="link-btn" onClick={() => onRows(rows.map((r) => ({ ...r, on: true })))}>
              {t("Select all")}
            </button>
            <button type="button" className="link-btn" onClick={() => onRows(rows.map((r) => ({ ...r, on: false })))}>
              {t("Clear")}
            </button>
          </div>
          <div className="qe-fields">
            <div className="qe-fields-head">
              <span>{t("Field")}</span>
              <span>{t("Type")}</span>
              <span>{t("Sample")}</span>
              <span>{t("New column name")}</span>
            </div>
            {rows.map((r, i) => (
              <div key={r.key} className="qe-field-row">
                <label className="check" title={r.share === null ? t("Not in the rows that were read") : t("In %1% of the objects", Math.round(r.share * 100))}>
                  <input type="checkbox" checked={r.on} onChange={(e) => setRow(i, { on: e.target.checked })} />
                  <span className="qe-field-key">{r.key}</span>
                </label>
                <select className="select" aria-label={t("Type of %1", r.key)} value={r.dataType} disabled={!r.on} onChange={(e) => setRow(i, { dataType: e.target.value as FieldRow["dataType"] })}>
                  {TYPES.map((o) => (
                    <option key={o.value} value={o.value}>
                      {t(o.label)}
                    </option>
                  ))}
                </select>
                <span className="qe-field-sample" title={r.sample ?? undefined}>
                  {r.kind === "object" ? <em>{t("Object")}</em> : r.kind === "array" ? <em>{t("List")}</em> : null} {r.sample ?? ""}
                </span>
                <input className="input" aria-label={t("Column name for %1", r.key)} value={r.name} disabled={!r.on} onChange={(e) => setRow(i, { name: e.target.value })} onKeyDown={(e) => e.stopPropagation()} />
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export function StepDialog({ transform, step, column, ctx, onDone, onExtract }: Props) {
  const { t } = useT();
  const [v, setV] = useState<Values>(() => transform.init(step, column));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [other, setOther] = useState<Record<string, string[]>>({});
  const set = (k: string, x: unknown) => setV((o) => ({ ...o, [k]: x }));

  // Columns of the query chosen to merge with.
  const otherId = typeof v.query === "string" ? v.query : null;
  useEffect(() => {
    if (!otherId || other[otherId]) return;
    const q = ctx.queries.find((x) => x.id === otherId);
    if (!q) return;
    queryInfo(q, ctx.queries, q.steps.length)
      .then((info) => setOther((o) => ({ ...o, [otherId]: info.columns.map((c) => c.name) })))
      .catch((e) => setError(errorMessage(e)));
  }, [otherId, other, ctx.queries]);

  // What the column to parse holds: asked of the core when the column (or how much of
  // it to read) changes. The fields found become the list to tick.
  const structure = transform.fields.find((f) => f.type === "structure");
  const structureColumn = structure?.type === "structure" && typeof v[structure.of] === "string" ? (v[structure.of] as string) : null;
  const all = !!v.all;
  useEffect(() => {
    if (!structure || !structureColumn) return;
    let live = true;
    setV((o) => ({ ...o, info: null }));
    ctx
      .analyze({ kind: "structure", column: structureColumn, format: "json", all })
      .then((x) => {
        if (!live) return;
        const info = x as StructureInfo;
        setError(null);
        setV((o) => ({ ...o, info, [structure.key]: fieldRows(structureColumn, info, o.step ? (o.step as Extract<Step, { op: "expandJsonColumns" }>).fields : null) }));
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
    // The analysis depends on the column and the rows read; ctx is rebuilt every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [structure?.key, structureColumn, all]);

  const save = async () => {
    const problem = transform.check ? transform.check(v) : null;
    if (problem) return setError(t(problem));
    const gap = transform.check ? null : missing(transform, v);
    if (gap) return setError(t("Fill in “%1”.", t(gap)));
    setBusy(true);
    setError(null);
    try {
      const x = transform.extract?.(v, ctx);
      if (x && onExtract) onExtract(x);
      else onDone(await transform.build(v, ctx));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const field = (f: Field) => {
    const label = t(f.label);
    switch (f.type) {
      case "column":
        return <ColumnPicker columns={ctx.columns} value={(v[f.key] as string) ?? null} onChange={(x) => set(f.key, x)} label={label} />;
      case "columns":
        // The keys kept beside a JSON column: any column but that one.
        return <ColumnsPicker columns={transform.id === "parseJson" ? ctx.columns.filter((c) => c !== v.column) : ctx.columns} value={(v[f.key] as string[]) ?? []} onChange={(x) => set(f.key, x)} label={label} />;
      case "otherColumns":
        return <ColumnsPicker columns={otherId ? (other[otherId] ?? []) : []} value={(v[f.key] as string[]) ?? []} onChange={(x) => set(f.key, x)} label={label} />;
      case "text":
        return <input className="input" aria-label={label} value={(v[f.key] as string) ?? ""} placeholder={f.placeholder ? t(f.placeholder) : undefined} onChange={(e) => set(f.key, e.target.value)} onKeyDown={(e) => e.stopPropagation()} />;
      case "number":
        return <input className="input" type="number" aria-label={label} min={f.min} value={String(v[f.key] ?? "")} onChange={(e) => set(f.key, e.target.value === "" ? "" : Number(e.target.value))} onKeyDown={(e) => e.stopPropagation()} />;
      case "select":
        return (
          <select className="select" aria-label={label} value={String(v[f.key] ?? "")} onChange={(e) => set(f.key, e.target.value)}>
            {f.options.map((o) => (
              <option key={o.value} value={o.value}>
                {t(o.label)}
              </option>
            ))}
          </select>
        );
      case "bool":
        return (
          <label className="check">
            <input type="checkbox" checked={!!v[f.key]} onChange={(e) => set(f.key, e.target.checked)} />
            {label}
          </label>
        );
      case "query": {
        const others = ctx.queries.filter((q) => q.id !== ctx.query.id);
        if (f.multi) {
          const chosen = (v[f.key] as string[]) ?? [];
          return (
            <div className="qe-columns-list" role="group" aria-label={label}>
              {others.map((q) => (
                <label key={q.id} className="check">
                  <input type="checkbox" checked={chosen.includes(q.id)} onChange={(e) => set(f.key, e.target.checked ? [...chosen, q.id] : chosen.filter((x) => x !== q.id))} />
                  {q.name}
                </label>
              ))}
            </div>
          );
        }
        return (
          <select className="select" aria-label={label} value={(v[f.key] as string) ?? ""} onChange={(e) => (set(f.key, e.target.value), set("right", []), set("columns", []))}>
            <option value="" disabled>
              {t("Choose a query")}
            </option>
            {others.map((q) => (
              <option key={q.id} value={q.id}>
                {q.name}
              </option>
            ))}
          </select>
        );
      }
      case "formula":
        return (
          <div className="qe-formula">
            <textarea className="input mono" rows={4} aria-label={label} value={(v[f.key] as string) ?? ""} onChange={(e) => set(f.key, e.target.value)} onKeyDown={(e) => e.stopPropagation()} spellCheck={false} />
            <div className="qe-formula-help">
              <span>{t("Available columns (click to insert):")}</span>
              <div className="qe-chips">
                {ctx.columns.map((c) => (
                  <button key={c} type="button" className="qe-chip" onClick={() => set(f.key, `${(v[f.key] as string) ?? ""}[${c}]`)}>
                    {c}
                  </button>
                ))}
              </div>
              <span className="qe-hint">{t("Like Power Query: [Quantity] * [Price], if [Region] = \"EU\" then \"Europe\" else [Region], Text.Upper([Name]).")}</span>
            </div>
          </div>
        );
      case "conditions": {
        const conds = (v[f.key] as Condition[]) ?? [];
        const setCond = (i: number, c: Partial<Condition>) => set(f.key, conds.map((x, j) => (j === i ? { ...x, ...c } : x)));
        return (
          <div className="qe-rules">
            {conds.map((c, i) => (
              <div key={i} className="qe-rule">
                {i > 0 && (
                  <select className="select qe-andor" aria-label={t("And or or")} value={v.or ? "or" : "and"} onChange={(e) => set("or", e.target.value === "or")}>
                    <option value="and">{t("and")}</option>
                    <option value="or">{t("or")}</option>
                  </select>
                )}
                <select className="select" aria-label={t("Condition")} value={c.op} onChange={(e) => setCond(i, { op: e.target.value as Condition["op"] })}>
                  {OPS.map((o) => (
                    <option key={o.value} value={o.value}>
                      {t(o.label)}
                    </option>
                  ))}
                </select>
                {needsValue(c.op) && <input className="input" aria-label={t("Value")} value={c.value ?? ""} onChange={(e) => setCond(i, { value: e.target.value })} onKeyDown={(e) => e.stopPropagation()} />}
                {conds.length > 1 && <IconButton label={t("Remove condition")} icon={<Trash2 size={13} />} onPress={() => set(f.key, conds.filter((_, j) => j !== i))} />}
              </div>
            ))}
            {conds.length < 2 && (
              <Button size="sm" variant="ghost" icon={<Plus size={13} />} onPress={() => set(f.key, [...conds, { op: "equals", value: "", value2: null }])}>
                {t("Add condition")}
              </Button>
            )}
          </div>
        );
      }
      case "rules": {
        const rules = (v[f.key] as Rule[]) ?? [];
        const setRule = (i: number, r: Partial<Rule>) => set(f.key, rules.map((x, j) => (j === i ? { ...x, ...r } : x)));
        return (
          <div className="qe-rules">
            {rules.map((r, i) => (
              <div key={i} className="qe-rule qe-rule-wide">
                <span className="qe-rule-word">{i === 0 ? t("If") : t("Else if")}</span>
                <ColumnPicker columns={ctx.columns} value={r.column || null} onChange={(x) => setRule(i, { column: x })} label={t("Column")} />
                <select className="select" aria-label={t("Condition")} value={r.op} onChange={(e) => setRule(i, { op: e.target.value as Rule["op"] })}>
                  {OPS.map((o) => (
                    <option key={o.value} value={o.value}>
                      {t(o.label)}
                    </option>
                  ))}
                </select>
                {needsValue(r.op) && <input className="input" aria-label={t("Value")} value={r.value ?? ""} onChange={(e) => setRule(i, { value: e.target.value })} onKeyDown={(e) => e.stopPropagation()} />}
                <span className="qe-rule-word">{t("Then")}</span>
                <input className="input" aria-label={t("Output")} value={r.output} onChange={(e) => setRule(i, { output: e.target.value })} onKeyDown={(e) => e.stopPropagation()} />
                {rules.length > 1 && <IconButton label={t("Remove rule")} icon={<Trash2 size={13} />} onPress={() => set(f.key, rules.filter((_, j) => j !== i))} />}
              </div>
            ))}
            <Button size="sm" variant="ghost" icon={<Plus size={13} />} onPress={() => set(f.key, [...rules, { column: rules.at(-1)?.column ?? "", op: "equals", value: "", output: "" }])}>
              {t("Add clause")}
            </Button>
          </div>
        );
      }
      case "structure": {
        const info = (v.info as StructureInfo | null) ?? null;
        // Lists have fields to tick only when their items go to a table of their own.
        const fields = !!info && (!!v.step || info.shape === "objects" || (info.shape === "arrays" && !!v.extract && info.itemObjects > 0));
        return <StructurePanel column={structureColumn ?? ""} info={info} all={all} rows={(v[f.key] as FieldRow[]) ?? []} fields={fields} label={label} onAll={() => set("all", true)} onRows={(r) => set(f.key, r)} />;
      }
      case "aggregates": {
        const aggs = (v[f.key] as Aggregate[]) ?? [];
        const setAgg = (i: number, a: Partial<Aggregate>) => set(f.key, aggs.map((x, j) => (j === i ? { ...x, ...a } : x)));
        return (
          <div className="qe-rules">
            {aggs.map((a, i) => (
              <div key={i} className="qe-rule">
                <input className="input" aria-label={t("New column name")} value={a.name} onChange={(e) => setAgg(i, { name: e.target.value })} onKeyDown={(e) => e.stopPropagation()} />
                <select className="select" aria-label={t("Operation")} value={a.op} onChange={(e) => setAgg(i, { op: e.target.value as Aggregate["op"] })}>
                  {AGGS.map((o) => (
                    <option key={o.value} value={o.value}>
                      {t(o.label)}
                    </option>
                  ))}
                </select>
                {a.op !== "countRows" && <ColumnPicker columns={ctx.columns} value={a.column} onChange={(x) => setAgg(i, { column: x })} label={t("Column")} />}
                {aggs.length > 1 && <IconButton label={t("Remove aggregation")} icon={<Trash2 size={13} />} onPress={() => set(f.key, aggs.filter((_, j) => j !== i))} />}
              </div>
            ))}
            <Button size="sm" variant="ghost" icon={<Plus size={13} />} onPress={() => set(f.key, [...aggs, { name: t("Sum"), op: "sum", column: null }])}>
              {t("Add aggregation")}
            </Button>
          </div>
        );
      }
    }
  };

  // Parse JSON shows what suits the column: a step being edited keeps its column; lists
  // have nothing to keep; a new table asks for its keys.
  const info = (v.info as StructureInfo | null) ?? null;
  const expandable = !!info && (info.shape === "objects" || info.shape === "arrays");
  // Extract shows only the fields its kind uses.
  const shown = transform.fields.filter((f) => {
    if (transform.id === "parseJson") {
      if (f.key === "column") return !v.step;
      if (f.key === "keep") return !v.extract && (!!v.step || info?.shape === "objects");
      if (f.key === "extract") return !v.step && expandable;
      if (f.key === "keys" || f.key === "remove") return !v.step && expandable && !!v.extract;
      return true;
    }
    if (transform.id !== "extractText") return true;
    const k = v.kind;
    if (f.key === "count") return k === "first" || k === "last" || k === "range";
    if (f.key === "start") return k === "range";
    if (f.key === "delimiter") return k === "beforeDelimiter" || k === "afterDelimiter";
    return true;
  });

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onDone(null)}
      title={t(transform.label)}
      width={transform.fields.some((f) => f.type === "rules" || f.type === "structure") ? 760 : 520}
      footer={
        <>
          <Button variant="ghost" onPress={() => onDone(null)}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" isDisabled={busy} onPress={save}>
            {t("OK")}
          </Button>
        </>
      }
    >
      <form
        className="qe-form"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        {shown.map((f) => (
          <div key={f.key} className="field">
            {f.type !== "bool" && f.type !== "structure" && <span className="field-label">{t(f.label)}</span>}
            {field(f)}
          </div>
        ))}
        {error && (
          <p className="qe-error" role="alert">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}

export type { Query };
