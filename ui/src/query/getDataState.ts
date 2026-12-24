// Get data's state: whether the dialog is open and what it starts with, the sources it
// lists, and the files used lately. The dialog itself is GetData.tsx.
import { create } from "zustand";
import { msg } from "../i18n";
import type { SourceKind } from "./NewSource";

/** What Get data opens on: a file at a path (picked, recent, or dropped where the
 * shell gives paths), or a file dropped on the page, which has bytes but no path. */
export type Incoming = { path: string } | { file: File };

interface GetDataState {
  open: boolean;
  incoming: Incoming | null;
  show(incoming?: Incoming): void;
  close(): void;
}

export const useGetData = create<GetDataState>((set) => ({
  open: false,
  incoming: null,
  show: (incoming) => set({ open: true, incoming: incoming ?? null }),
  close: () => set({ open: false, incoming: null }),
}));

export type SourceChoice = SourceKind | "enter";

export interface SourceEntry {
  kind: SourceChoice;
  label: string;
  /** What it reads, in a few words. */
  hint: string;
  /** More words the search finds it by (file extensions, other names). */
  words: string;
}

/** Every source charted reads today (crates/compiler/src/steps.rs, `Source`), in the
 * order the query editor's New source menu lists them. */
export const SOURCES: SourceEntry[] = [
  { kind: "csv", label: msg("Text/CSV"), hint: msg("A delimited text file"), words: "csv tsv txt tab comma semicolon" },
  { kind: "excel", label: msg("Excel workbook"), hint: msg("One or more sheets of a workbook"), words: "xlsx xlsm xls ods spreadsheet sheet" },
  { kind: "json", label: msg("JSON"), hint: msg("A JSON or JSON Lines file"), words: "json jsonl ndjson" },
  { kind: "parquet", label: msg("Parquet"), hint: msg("A Parquet file"), words: "parquet columnar" },
  { kind: "folder", label: msg("Folder"), hint: msg("Every matching CSV file in a folder, combined"), words: "folder directory files combine" },
  { kind: "sqlite", label: msg("SQLite database"), hint: msg("A table of a SQLite file"), words: "sqlite db database sql" },
  { kind: "postgres", label: msg("PostgreSQL database"), hint: msg("A table on a PostgreSQL server"), words: "postgres postgresql database server sql" },
  { kind: "enter", label: msg("Enter data"), hint: msg("A small table you type or paste"), words: "type paste table manual" },
];

/** The sources matching what was typed, in any language the labels are shown in. */
export function searchSources(text: string, t: (s: string) => string, sources: SourceEntry[] = SOURCES): SourceEntry[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return sources;
  return sources.filter((s) => {
    const hay = `${s.label} ${t(s.label)} ${s.hint} ${t(s.hint)} ${s.words}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** A file read lately through Get data. */
export interface RecentFile {
  /** Absolute, as it was picked. */
  path: string;
  at: number;
}

const KEY = "charted.recentFiles";
export const RECENT_FILES_MAX = 6;

/** `path` put first in the list, once, and the list cut to its length. */
export function withRecent(list: RecentFile[], path: string, at: number): RecentFile[] {
  return [{ path, at }, ...list.filter((r) => r.path !== path)].slice(0, RECENT_FILES_MAX);
}

/** The files used lately, newest first. Kept by the web view on this computer; they
 * are only paths and are never sent anywhere. */
export function recentFiles(): RecentFile[] {
  try {
    const list = JSON.parse(localStorage.getItem(KEY) ?? "[]") as unknown;
    return Array.isArray(list) ? list.filter((r): r is RecentFile => typeof (r as RecentFile)?.path === "string").slice(0, RECENT_FILES_MAX) : [];
  } catch {
    return [];
  }
}

function store(list: RecentFile[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {
    // No storage (private mode): nothing is remembered.
  }
}

export const rememberFile = (path: string) => store(withRecent(recentFiles(), path, Date.now()));
export const forgetFile = (path: string) => store(recentFiles().filter((r) => r.path !== path));

/** A name for the project a file starts: the file's own, without what a folder name
 * can't hold. Empty when nothing is left. */
export function projectNameFor(file: string): string {
  const stem = (file.split(/[\\/]/).pop() ?? "").replace(/\.[^.]+$/, "");
  const clean = stem.replace(/[\\/:*?"<>|]/g, " ").replace(/[\u0000-\u001f]/g, "").replace(/^[.\s]+/, "").replace(/\s+/g, " ").trim();
  return clean;
}

/** The dropped file's copy that nothing has been loaded from yet, as the dialog holds
 * it. A copy is the project's once Load or Transform first took it (`keep`); until then
 * it is taken away again when something else is readied (`hold` with another, or with
 * nothing) and when the dialog closes (`release`), so cancelled drops don't pile up in
 * the project's `data` folder as "orders (2).csv", "orders (3).csv". */
export function copyHolder(discard: (upload: string) => void) {
  let held: string | null = null;
  let closed = false;
  const hold = (upload: string | null) => {
    if (held && held !== upload) discard(held);
    held = upload;
    // A copy that arrives after the dialog closed has nobody to load it.
    if (closed && held) hold(null);
  };
  return {
    /** The dialog is open (again: a development double-mount closes it once first). */
    open: () => void (closed = false),
    hold,
    keep: () => void (held = null),
    release: () => {
      closed = true;
      hold(null);
    },
  };
}
