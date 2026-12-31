// Leaving a project with unsaved changes: closing it, quitting charted, or replacing it
// with another (new, open, import), or restarting into an update. All ask the same question,
// in one dialog (App.tsx draws it): Save, Don't save, Cancel. Changes in Transform data that
// weren't applied are asked about before that (apply and save, leave without them, cancel),
// as saving doesn't include them. A save (or an edit) that is
// still under way is waited for first: the answer decides whether there is anything to ask.
import { create } from "zustand";
import { transport } from "../bridge";
import type { Request } from "../bridge/generated/Request";
import { useApp } from "../state/app";
import { settle, settled } from "../state/settle";
import { applyDraft, unapplied } from "../query/apply";
import { useQueryDraft } from "../query/state";
import { type Answer, type Intent, leavePlan, nextQuestion } from "./leavePlan";

export type { Answer, Intent };

interface Leave {
  /** The question on screen, and what follows a "switch" or "update" once it is answered.
   * "apply" is about Transform data, "save" about the project. */
  asking: { question: "apply" | "save"; intent: Intent; then?: () => unknown } | null;
  /** "Apply and save" was the answer, and that is under way: the question waits out of sight. */
  applying: boolean;
}

export const useLeave = create<Leave>(() => ({ asking: null, applying: false }));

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

/** "Leave without them" was the answer: the changes in Transform data stay where they are
 * until charted or the project really goes, so that backing out later loses nothing. */
let behind = false;
/** What the shell was last told, or is being told, in order. */
let told: Promise<unknown> = Promise.resolve();
/** Tells the shell whether Transform data has changes to ask about: its close button and
 * the system's Quit don't come by here first. */
function tellShell(): Promise<unknown> {
  told = told.then(() => transport.unapplied?.(unapplied() && !behind)).catch(() => {});
  return told;
}

/** Keeps the shell told from now on (once, from App). */
export function followDraft(): () => void {
  void tellShell();
  let was = unapplied();
  return useQueryDraft.subscribe((s, prev) => {
    if (s.base === prev.base && s.queries === prev.queries) return;
    const is = unapplied();
    // What was changed after the answer is not what the answer was about.
    const again = behind;
    behind = false;
    if (is === was && !again) return;
    was = is;
    void tellShell();
  });
}

/** They were to be left behind, but charted is still here. */
function keepUnapplied() {
  if (!behind) return;
  behind = false;
  void tellShell();
}

/** Asks what there is to ask, and then leaves. */
async function goOn(intent: Intent, then?: () => unknown) {
  const question = nextQuestion({ unapplied: unapplied(), behind, dirty: dirty() });
  if (question) return useLeave.setState({ asking: { question, intent, then } });
  useLeave.setState({ asking: null });
  await go(intent, then);
}

async function go(intent: Intent, then?: () => unknown) {
  if (intent === "close") return void useApp.getState().rpc({ type: "closeProject" });
  // The shell has the last word on these two, and must know the answer first.
  if (intent === "quit" || intent === "update") await tellShell();
  if (intent === "quit") return void transport.quit();
  await then?.();
}

function leave(intent: Intent, then?: () => unknown) {
  judge(() => {
    discardOnSwitch = false;
    keepUnapplied();
    void goOn(intent, then);
  });
}

/** Closes the project (back to the Welcome screen), asking first when it has changes. */
export const closeProject = () => leave("close");

/** Quits charted, asking first when there are changes. The shell has the last word: it
 * quits only when nothing would be lost, and otherwise sends `closeRequested`. */
export const quit = () => leave("quit");

/** The shell stopped the window from closing, or the app from exiting, because there are
 * unsaved or unapplied changes (or the core was busy and couldn't say). The core's state is
 * read anew, so that a state this window hasn't seen yet can't send the two back and forth. */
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
export const beforeSwitch = (then: () => unknown) => leave("switch", then);

/** Restarts charted in its new version with `install`, asking first when there are changes.
 * The shell has the last word here too: it refuses (false) while the core has any, also
 * those this window hasn't heard of yet, and then it is asked about once more. */
export function beforeUpdate(install: () => Promise<boolean>) {
  leave("update", async () => {
    // Still here after an install that failed: nothing is left behind.
    if (await install()) return keepUnapplied();
    await useApp.getState().rpc({ type: "state" });
    // What was said about Transform data still holds.
    judge(() => void goOn("update", async () => (await install(), keepUnapplied())));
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
  // Closing is among the plan's requests.
  if (asking.intent !== "close") await go(asking.intent, asking.then);
}

/** The answer about Transform data: apply the changes and save the project, or leave without
 * them. It stays open if they can't be applied. The question about saving follows when there
 * is still something to save: a save that failed, or other changes when these are left. */
export async function answerUnapplied(apply: boolean) {
  const asking = useLeave.getState().asking;
  if (!asking || answering) return;
  answering = true;
  try {
    if (apply) {
      useLeave.setState({ applying: true });
      if (!(await applyDraft())) return;
      if (dirty()) await useApp.getState().rpc({ type: "save" });
    } else behind = true;
  } finally {
    answering = false;
    useLeave.setState({ applying: false });
  }
  await goOn(asking.intent, asking.then);
}

export const cancelLeave = () => {
  // The app stays: the next quit from the Dock menu asks again.
  if (useLeave.getState().asking?.intent === "quit") void transport.quitQuestion?.(false).catch(() => {});
  keepUnapplied();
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
  if (!(await dropUnsaved()) || !(await useApp.getState().rpc(request, busy))) return false;
  // Another project starts its own draft (followProject). The same one opened again doesn't,
  // and what was left behind must not be there.
  if (behind) useQueryDraft.getState().open(useApp.getState().state?.project?.queries.map((q) => q.definition) ?? []);
  return true;
}
