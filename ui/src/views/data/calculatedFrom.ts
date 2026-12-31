// Whether the rows of a table with calculated parts may be others now: they follow its own
// expression, and those of every measure, column and table it could read.
import type { Model } from "../../bridge/generated/Model";
import type { Table } from "../../bridge/generated/Table";

const expression = (c: Table["columns"][number]) => (c.kind.kind === "calculated" ? c.kind.expression : "");

/** What the rows of `table` are worked out from, as text ("" when nothing in it is
 * calculated: its rows change only when they are loaded). */
export function calculatedFrom(model: Model, table: Table): string {
  if (!table.calculated && !table.columns.some(expression)) return "";
  return JSON.stringify([
    model.tables.map((x) => [x.name, x.calculated?.expression, x.measures.map((m) => [m.name, m.expression]), x.columns.map((c) => [c.name, expression(c)])]),
    model.relationships,
  ]);
}
