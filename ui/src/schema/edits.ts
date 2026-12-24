// What the user corrects in a schema that was read: types, and relationships taken away
// or added. The corrections are kept apart from what was read and put on it again each
// time, so typing on in the text doesn't lose them.
import type { DataType } from "../bridge/generated/DataType";
import type { Schema } from "../bridge/generated/Schema";
import type { SchemaRelationship } from "../bridge/generated/SchemaRelationship";
import type { SchemaTable } from "../bridge/generated/SchemaTable";

export interface Edits {
  /** Types by `fieldKey`. */
  types: Record<string, DataType>;
  /** `relationshipKey` of those taken away. */
  removed: string[];
  added: SchemaRelationship[];
}

export const NO_EDITS: Edits = { types: {}, removed: [], added: [] };

// Names are told apart without regard to case, as the model does. The separator can't be
// in a name.
export const fieldKey = (table: string, column: string) => `${table}\n${column}`.toLowerCase();

/** The same for both directions: two columns are related once. */
export const relationshipKey = (r: Pick<SchemaRelationship, "fromTable" | "fromColumn" | "toTable" | "toColumn">) =>
  [fieldKey(r.fromTable, r.fromColumn), fieldKey(r.toTable, r.toColumn)].sort().join("\n\n");

export const findColumn = (s: Schema, table: string, column: string) =>
  s.tables.find((t) => t.name.toLowerCase() === table.toLowerCase())?.columns.find((c) => c.name.toLowerCase() === column.toLowerCase());

export const isEdited = (e: Edits) => Object.keys(e.types).length + e.removed.length + e.added.length > 0;

/** `read` with the corrections that still fit it: a column or a table that is gone from
 * the text takes its corrections along. */
export function applyEdits(read: Schema, e: Edits): Schema {
  if (!isEdited(e)) return read;
  const tables: SchemaTable[] = read.tables.map((t) => ({
    ...t,
    columns: t.columns.map((c) => {
      const type = e.types[fieldKey(t.name, c.name)];
      return type && type !== c.dataType ? { ...c, dataType: type, guessed: false } : c;
    }),
  }));
  const out: Schema = { tables, relationships: read.relationships.filter((r) => !e.removed.includes(relationshipKey(r))) };
  for (const r of e.added) {
    const there = findColumn(out, r.fromTable, r.fromColumn) && findColumn(out, r.toTable, r.toColumn);
    if (there && !out.relationships.some((o) => relationshipKey(o) === relationshipKey(r))) out.relationships.push(r);
  }
  return out;
}

export function setType(e: Edits, table: string, column: string, type: DataType): Edits {
  return { ...e, types: { ...e.types, [fieldKey(table, column)]: type } };
}

export function removeRelationship(e: Edits, r: SchemaRelationship): Edits {
  const key = relationshipKey(r);
  return { ...e, removed: e.removed.includes(key) ? e.removed : [...e.removed, key], added: e.added.filter((a) => relationshipKey(a) !== key) };
}

export function addRelationship(e: Edits, r: SchemaRelationship): Edits {
  const key = relationshipKey(r);
  return { ...e, removed: e.removed.filter((k) => k !== key), added: [...e.added.filter((a) => relationshipKey(a) !== key), r] };
}

export interface Mismatch {
  relationship: SchemaRelationship;
  from: DataType;
  to: DataType;
}

/** The relationships whose two columns have different types, which can't be created. */
export function mismatches(s: Schema): Mismatch[] {
  return s.relationships.flatMap((r) => {
    const from = findColumn(s, r.fromTable, r.fromColumn)?.dataType;
    const to = findColumn(s, r.toTable, r.toColumn)?.dataType;
    return from && to && from !== to ? [{ relationship: r, from, to }] : [];
  });
}
