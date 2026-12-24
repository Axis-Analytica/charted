// What a dropped file is and which of several to take: the part of file drop that
// needs no window (dropFiles.ts has the rest).

/** What a dropped file is, by its name. */
export type DropKind = "data" | "project" | "other";

/** The data files Get data reads from one file (`sources::DROP_EXTENSIONS` in the core). */
export const DATA_EXTENSIONS = ["csv", "tsv", "txt", "xlsx", "xlsm", "xls", "ods", "json", "jsonl", "ndjson", "parquet"];
/** Files that are, or stand for, a whole project. */
export const PROJECT_EXTENSIONS = ["pbip", "bim", "pbix", "pbit", "charted", "chartedz"];
/** Those of them that are whole in one file and become a project of their own, so their
 * bytes are enough to open them. */
export const REPORT_EXTENSIONS = ["pbix", "pbit"];
/** The most a dropped file may hold (`sources::DROP_MAX` in the core). */
export const DROP_MAX = 256 * 1024 * 1024;

export const extension = (name: string) => (/\.([^./\\]+)$/.exec(name)?.[1] ?? "").toLowerCase();

export function dropKind(name: string): DropKind {
  const ext = extension(name);
  if (DATA_EXTENSIONS.includes(ext)) return "data";
  if (PROJECT_EXTENSIONS.includes(ext)) return "project";
  return "other";
}

/** What to do with what was dropped: the first project file wins, else the first data
 * file; `left` counts the files not taken. */
export function dropPlan(names: string[]): { take: "project" | "data"; index: number; left: number } | { take: "none" } {
  const project = names.findIndex((n) => dropKind(n) === "project");
  if (project >= 0) return { take: "project", index: project, left: names.length - 1 };
  const data = names.findIndex((n) => dropKind(n) === "data");
  if (data >= 0) return { take: "data", index: data, left: names.length - 1 };
  return { take: "none" };
}
