import type { ExportNote } from "../bridge/generated/ExportNote";

/** Notes by page, in the report's order: those of the whole report first. */
export function groupNotes(notes: ExportNote[]): { page: string | null; notes: ExportNote[] }[] {
  const out: { page: string | null; notes: ExportNote[] }[] = [];
  for (const n of [...notes.filter((x) => x.page === null), ...notes.filter((x) => x.page !== null)]) {
    const last = out.at(-1);
    if (last && last.page === n.page) last.notes.push(n);
    else out.push({ page: n.page, notes: [n] });
  }
  return out;
}
