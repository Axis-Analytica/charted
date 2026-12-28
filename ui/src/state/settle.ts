// What has been sent to the core that decides whether the project has unsaved changes and
// has not been answered yet. Until it is, `project.dirty` tells how things were: leaving
// right after a save must wait for the save, not ask about changes that are being saved.
import type { Request } from "../bridge/generated/Request";

/** A save (a bundle starts with one), and what changes the project: the edits that may still
 * be under way with it. A refresh or an import can take minutes, and leaving doesn't wait
 * for those. */
const DECIDES: ReadonlySet<Request["type"]> = new Set<Request["type"]>(["save", "saveBundle", "commit", "undo", "redo", "undoGroup"]);
export const decides = (request: Pick<Request, "type">) => DECIDES.has(request.type);

const under = new Set<Promise<unknown>>();

/** Counts `work` as under way until it ends, well or not. */
export function track<T>(work: Promise<T>): Promise<T> {
  under.add(work);
  const done = () => void under.delete(work);
  work.then(done, done);
  return work;
}

/** Whether nothing is under way: what the state says holds. */
export const settled = () => under.size === 0;

/** Waits until nothing is under way, counting what was started while it waited. */
export async function settle(): Promise<void> {
  while (under.size) await Promise.allSettled([...under]);
}
