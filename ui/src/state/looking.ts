// What the user has open in the Data, Model and Transform data views, for the agent: it
// goes with a request, as the page and the selected visuals do in the report.
import { create } from "zustand";
import type { Looking } from "../bridge/generated/Looking";
import type { Model } from "../bridge/generated/Model";
import type { Query } from "../bridge/generated/Query";
import { isDirty, uptoOf } from "../query/state";

/** The table shown in the Data view and the relationship selected in the diagram. */
export const useOpenItems = create<{ table: string | null; relationship: string | null }>(() => ({ table: null, relationship: null }));

/** The Data view's table, with its selected column. */
export function lookingAtData(table: string | null, selected: Record<string, string | undefined>): Looking {
  return { view: "data", table, column: (table && selected[table]) || null };
}

/** The query editor's query. Its steps are counted only while they are the project's own. */
export function lookingAtQuery(d: { base: Query[]; queries: Query[]; selected: string | null; upto: Record<string, number> }): Looking {
  const q = d.queries.find((x) => x.id === d.selected) ?? d.queries[0];
  const unapplied = isDirty(d.base, d.queries);
  const step = q && !unapplied ? uptoOf(q, d.upto) : null;
  return { view: "query", query: q?.id ?? null, step: step === q?.steps.length ? null : step, unapplied };
}

/** What is open, in the few words a chip has room for; null when it is only the view. */
export function lookingLabel(l: Looking, model: Model, queries: Query[]): string | null {
  const table = (id: string | null) => model.tables.find((x) => x.id === id);
  if (l.view === "query") return queries.find((q) => q.id === l.query)?.name ?? null;
  if (l.view === "data") {
    const t = table(l.table);
    const c = t?.columns.find((x) => x.id === l.column);
    return t ? (c ? `${t.name} · ${c.name}` : t.name) : null;
  }
  const r = model.relationships.find((x) => x.id === l.relationship);
  if (!r) return null;
  const end = (id: string, column: string) => `${table(id)?.name ?? "?"}[${table(id)?.columns.find((c) => c.id === column)?.name ?? "?"}]`;
  return `${end(r.fromTable, r.fromColumn)} → ${end(r.toTable, r.toColumn)}`;
}
