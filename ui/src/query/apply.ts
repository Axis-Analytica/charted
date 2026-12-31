// Loading the query editor's draft into the project: Close & Apply, and "Apply them" when
// the project is about to be left with changes in Transform data that weren't applied.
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
  const { queries } = useQueryDraft.getState();
  const names = queries.filter((q) => !q.noLoad).map((q) => q.name);
  const ok = await useApp.getState().rpc({ type: "applyQueries", queries }, t("Loading %1…", names.slice(0, 3).join(", ") + (names.length > 3 ? "…" : "")));
  if (ok) useQueryDraft.getState().open(useApp.getState().state?.project?.queries.map((q) => q.definition) ?? queries);
  return ok;
}
