// Leaving a project with unsaved changes: closing it, quitting charted, or replacing it
// with another (new, open, import), or restarting into an update. All ask the same question,
// in one dialog (App.tsx draws it): Save, Don't save, Cancel. A save (or an edit) that is
// still under way is waited for first: the answer decides whether there is anything to ask.
import { create } from "zustand";
import { transport } from "../bridge";
import type { Request } from "../bridge/generated/Request";
import { useApp } from "../state/app";
import { settle, settled } from "../state/settle";
import { type Answer, type Intent, leavePlan } from "./leavePlan";

export type { Answer, Intent };

interface Leave {
  /** The question on screen, and what follows a "switch" or "update" once it is answered. */
  asking: { intent: Intent; then?: () => unknown } | null;
}

export const useLeave = create<Leave>(() => ({ asking: null }));

/** "Don't save" was the answer for the project about to be replaced. */
let discardOnSwitch = false;
const dirty = () => !!useApp.getState().state?.project?.dirty;

/** Counts the times the user asked to leave: only the last one goes on after a wait. */
let leaving = 0;
/** Judges now if it can, or else once what is under way has been answered (a save that
 * fails leaves the project with its changes, and the question is asked as ever). */
function judge(then: () => void) {
  const mine = ++leaving;
  if (settled()) then();
  else void settle().then(() => mine === leaving && then());
}

/** Closes the project (back to the Welcome screen), asking first when it has changes. */
export function closeProject() {
  judge(() => {
    if (dirty()) useLeave.setState({ asking: { intent: "close" } });
    else void useApp.getState().rpc({ type: "closeProject" });
  });
}

/** Quits charted, asking first when the project has changes. The shell has the last
 * word: it quits only when nothing is unsaved, and otherwise sends `closeRequested`. */
export function quit() {
  judge(() => {
    if (dirty()) useLeave.setState({ asking: { intent: "quit" } });
    else void transport.quit();
  });
}

/** The shell stopped the window from closing, or the app from exiting, because the core
 * has unsaved changes (or was busy and couldn't say). The core's state is read anew, so
 * that a state this window hasn't seen yet can't send the two back and forth. */
export async function closeRequested() {
  // First of all, so the shell knows somebody is here to ask: a quit that macOS asked
  // for goes ahead by itself after a few seconds without this (the core may be busy
  // for longer than that before it answers below).
  void transport.quitQuestion?.(true).catch(() => {});
  await useApp.getState().rpc({ type: "state" });
  quit();
}

/** Runs `then` (which replaces the project: new, open, import), asking first when the
 * open project has changes. */
export function beforeSwitch(then: () => unknown) {
  judge(() => {
    discardOnSwitch = false;
    if (dirty()) useLeave.setState({ asking: { intent: "switch", then } });
    else void then();
  });
}

/** Runs `then` (which restarts charted in its new version), asking first when the project
 * has changes. The shell has the last word here too, and refuses while it has any. */
export function beforeUpdate(then: () => unknown) {
  judge(() => {
    if (dirty()) useLeave.setState({ asking: { intent: "update", then } });
    else void then();
  });
}

/** An answer is being carried out (a second press of the button must not send it again). */
let answering = false;

/** The dialog's Save or Don't save. It stays open if the core refuses (a failed save). */
export async function answer(a: Answer) {
  const asking = useLeave.getState().asking;
  if (!asking || answering) return;
  answering = true;
  try {
    const plan = leavePlan(asking.intent, a);
    for (const type of plan.requests) if (!(await useApp.getState().rpc({ type }))) return;
    useLeave.setState({ asking: null });
    discardOnSwitch = plan.discardLater;
  } finally {
    answering = false;
  }
  if (asking.intent === "quit") return void transport.quit();
  await asking.then?.();
}

export const cancelLeave = () => {
  // The app stays: the next quit from the Dock menu asks again.
  if (useLeave.getState().asking?.intent === "quit") void transport.quitQuestion?.(false).catch(() => {});
  useLeave.setState({ asking: null });
};

/** Call right before a request that replaces the project: gives up the changes if that
 * was the answer. False when the core refused. */
export async function dropUnsaved(): Promise<boolean> {
  if (!discardOnSwitch) return true;
  discardOnSwitch = false;
  return dirty() ? useApp.getState().rpc({ type: "discardAndClose" }) : true;
}

/** Sends a request that replaces the open project. */
export async function replaceProject(request: Request, busy?: string): Promise<boolean> {
  return (await dropUnsaved()) && useApp.getState().rpc(request, busy);
}
