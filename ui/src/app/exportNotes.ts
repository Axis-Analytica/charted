import type { ExportNote } from "../bridge/generated/ExportNote";
import type { ExportedVisual } from "../bridge/generated/ExportedVisual";

/** One thing on a page, with the visuals it is about. */
export interface NoteLine extends Omit<ExportNote, "visual"> {
  visuals: ExportedVisual[];
}

/** Notes by page, in the report's order, those of the whole report first. What several
 * visuals of a page have in common is one line. */
export function groupNotes(notes: ExportNote[]): { page: string | null; lines: NoteLine[] }[] {
  const pages = new Map<string | null, Map<string, NoteLine>>();
  for (const { visual, ...n } of [...notes.filter((x) => x.page === null), ...notes.filter((x) => x.page !== null)]) {
    const lines = pages.get(n.page) ?? new Map<string, NoteLine>();
    pages.set(n.page, lines);
    const line = lines.get(n.what);
    if (!line) lines.set(n.what, { ...n, names: [...n.names], visuals: visual ? [visual] : [] });
    else {
      if (visual) line.visuals.push(visual);
      line.names.push(...n.names.filter((x) => !line.names.includes(x)));
    }
  }
  return [...pages].map(([page, lines]) => ({ page, lines: [...lines.values()] }));
}
