// Loading the query editor's draft into the project: Close & Apply, and "Apply them" when
// the project is about to be left with changes in Transform data that weren't applied.
import type { Query } from "../bridge/generated/Query";
import { t } from "../i18n";
import { useApp } from "../state/app";
import { isDirty, useQueryDraft } from "./state";

/** Whether Transform data has changes the project doesn't have. */
export const unapplied = () => {
  const { base, queries } = useQueryDraft.getState();
  return isDirty(base, queries);
};

let applying: Promise<boolean> | null = null;

/** Applies the draft; false when the core refused, and the draft is then as it was. Asked
 * again while it loads, it is the same load. */
export function applyDraft(): Promise<boolean> {
  applying ??= load().finally(() => (applying = null));
  return applying;
}

async function load(): Promise<boolean> {
  const { base, queries } = useQueryDraft.getState();
  const path = useApp.getState().state?.project?.path;
  if (!(await sendQueries(base, queries, queries.filter((q) => !q.noLoad)))) return false;
  const project = useApp.getState().state?.project;
  // Another project's draft is its own (followProject).
  if (project?.path !== path) return true;
  const now = useQueryDraft.getState();
  if (now.queries === queries) now.open(project?.queries.map((q) => q.definition) ?? queries);
  // Changed while it loaded: what was sent is applied, and the rest still isn't.
  else useQueryDraft.setState({ base: queries });
  return true;
}

/** Has the core replace the queries `base` with `queries`. Every change to the project's
 * queries goes through here, with what it was begun from: the core keeps what the project got
 * meanwhile, and refuses where both changed one query. */
export function sendQueries(base: Query[], queries: Query[], loading: Query[]): Promise<boolean> {
  const names = loading.map((q) => q.name);
  return useApp.getState().rpc({ type: "applyQueries", base, queries }, t("Loading %1…", names.slice(0, 3).join(", ") + (names.length > 3 ? "…" : "")));
}
