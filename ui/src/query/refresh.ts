// Loading the queries again from their sources: the toolbar's Refresh, the File menu's
// Refresh data, and the banner that says a source changed.
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import { t } from "../i18n";
import { useApp } from "../state/app";
import { toast } from "../state/toasts";
import { clearQueryCache } from "./data";

/** Returns whether the data was loaded. */
export async function refreshData(project: ProjectSnapshot): Promise<boolean> {
  clearQueryCache();
  if (!(await useApp.getState().rpc({ type: "refresh" }, t("Refreshing…")))) return false;
  const kept = project.queries.map((q) => q.definition).filter((q) => q.source.kind === "powerQuery" && !q.noLoad);
  if (kept.length) toast({ kind: "info", title: t("Kept as they were, since charted can't run their Power Query: %1", kept.map((q) => q.name).join(", ")) });
  return true;
}
