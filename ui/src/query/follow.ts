// The query editor's draft belongs to the project it was made in. It outlives the editor
// (going to the report and back keeps it), so another project must not find it: Close &
// Apply there would put the first project's queries in place of its own.
import { useApp } from "../state/app";
import { useQueryDraft } from "./state";

/** Starts the draft afresh whenever another project opens or this one closes (once, from
 * App). Before anything is drawn, so that no view sees one project with the other's draft. */
export function followProject(): () => void {
  return useApp.subscribe((s, prev) => {
    const project = s.state?.project;
    if (project?.path === prev.state?.project?.path) return;
    useQueryDraft.setState({ selected: null });
    useQueryDraft.getState().open(project?.queries.map((q) => q.definition) ?? []);
  });
}
