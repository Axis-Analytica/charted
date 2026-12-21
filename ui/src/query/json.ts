// Columns of structured text (JSON): the rows of the Parse JSON dialog's field list, and
// the queries "Extract to new table" makes. The core finds out what a column holds (the
// "structure" analysis); nothing here looks at data.
import type { DataType } from "../bridge/generated/DataType";
import type { JsonField } from "../bridge/generated/JsonField";
import type { Query } from "../bridge/generated/Query";
import type { Step } from "../bridge/generated/Step";
import type { StructureInfo } from "../bridge/generated/StructureInfo";
import type { StructureKind } from "../bridge/generated/StructureKind";
import { msg } from "../i18n";
import { insertStep, tableName, uniqueQueryName } from "./state";

/** One field in the dialog: whether it is taken, and the column it becomes. */
export interface FieldRow {
  key: string;
  on: boolean;
  name: string;
  dataType: DataType;
  /** What the analysis found (absent for a field of the step the data no longer has). */
  kind: StructureKind | null;
  sample: string | null;
  /** The share (0 to 1) of the objects that have the field. */
  share: number | null;
}

/** The field list for a column: every field found, ticked and named `column.key`; when a
 * step is edited, its fields first as it has them, then the others found, unticked. */
export function fieldRows(column: string, info: StructureInfo | null, step: JsonField[] | null): FieldRow[] {
  const found = info?.fields ?? [];
  const rows: FieldRow[] = [];
  const taken = new Set<string>();
  const free = (base: string) => {
    let n = base;
    for (let k = 2; taken.has(n); k++) n = `${base}_${k}`;
    taken.add(n);
    return n;
  };
  for (const f of step ?? []) {
    const x = found.find((y) => y.key === f.key);
    taken.add(f.name);
    rows.push({ key: f.key, on: true, name: f.name, dataType: f.dataType ?? "String", kind: x?.kind ?? null, sample: x?.sample ?? null, share: x?.share ?? null });
  }
  for (const f of found) {
    if (rows.some((r) => r.key === f.key)) continue;
    rows.push({ key: f.key, on: !step, name: free(`${column}.${f.key}`), dataType: f.dataType, kind: f.kind, sample: f.sample, share: f.share });
  }
  return rows;
}

/** The ticked rows as the step's fields. */
export function chosenFields(rows: FieldRow[]): JsonField[] {
  return rows.filter((r) => r.on).map((r) => ({ key: r.key, name: r.name.trim(), dataType: r.dataType }));
}

/** Why the ticked rows can't become columns yet, or null. */
export function fieldProblem(rows: FieldRow[]): string | null {
  const names = chosenFields(rows).map((f) => f.name);
  if (names.length === 0) return msg("Tick at least one field.");
  if (names.some((n) => !n)) return msg("Every ticked field needs a column name.");
  if (new Set(names).size !== names.length) return msg("Two ticked fields have the same column name.");
  return null;
}

export interface Extraction {
  /** The draft's queries afterwards. */
  queries: Query[];
  /** The new query. */
  created: Query;
}

/** Splits a JSON column out into a table of its own: a new query named `<query> <column>`
 * that keeps the `keys` and the column, expands its lists into rows (`rows`) and then
 * its objects into `fields`; with `remove`, the column also goes from the query itself
 * (a step after the selected one).
 *
 * The new query is a reference to this one when it can be: the column is kept and the
 * last step is selected. Otherwise it starts from the same source and the steps up to
 * the selected one, since a reference reads the other query's final result, which no
 * longer has the column (or isn't the step being looked at). */
export function extractJsonTable(o: { query: Query; queries: Query[]; upto: number; column: string; keys: string[]; rows: boolean; fields: JsonField[]; remove: boolean; id: string }): Extraction {
  const { query, queries, upto, column } = o;
  const steps: Step[] = [{ op: "selectColumns", columns: [...o.keys.filter((k) => k !== column), column] }];
  if (o.rows) steps.push({ op: "expandJsonRows", column });
  if (o.fields.length) steps.push({ op: "expandJsonColumns", column, fields: o.fields, keep: false });
  const name = uniqueQueryName(`${query.name} ${column}`, queries);
  const base = { id: o.id, name, table: tableName(name, queries), noLoad: false };
  let created: Query;
  if (!o.remove && upto >= query.steps.length) created = { ...base, source: { kind: "reference", query: query.id }, steps, stepNames: {} };
  else {
    const names: Record<string, string> = {};
    for (const [k, v] of Object.entries(query.stepNames ?? {})) if (Number(k) < upto) names[k] = v as string;
    created = { ...base, source: query.source, steps: [...query.steps.slice(0, upto), ...steps], stepNames: names };
  }
  const changed = o.remove ? insertStep(query, upto, { op: "removeColumns", columns: [column] }) : query;
  return { queries: [...queries.map((q) => (q.id === query.id ? changed : q)), created], created };
}
