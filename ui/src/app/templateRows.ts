// What a template's dialog decides about rows, apart from how it looks.
import type { TemplateCheck } from "../bridge/generated/TemplateCheck";
import type { TemplateRows } from "../bridge/generated/TemplateRows";

/** What goes in for tables with real rows. */
export type RowChoice = "madeUp" | "empty" | "real";

/** The tables whose rows are the project's own. One with none has nothing to give away;
 * how many are inside Power Query isn't known (0 of 0, without a source). */
export const realTables = (check: TemplateCheck) => check.tables.filter((t) => !t.madeUp && (t.kept > 0 || (t.all === 0 && !t.source)));

/** What the core is asked for. Real rows only of the tables that were shown. */
export function rowsOf(check: TemplateCheck, choice: RowChoice): TemplateRows {
  if (choice === "real") return { kind: "real", agreed: realTables(check).map((t) => t.id) };
  return { kind: choice === "madeUp" && check.noMadeUp ? "empty" : choice };
}

/** The folder of a path on any system. */
export const folderOf = (path: string) => path.slice(0, Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);

/** A name typed without its ending gets it: Power BI knows a template by that. */
export const withEnding = (path: string) => (/\.pbit$/i.test(path) ? path : `${path}.pbit`);
