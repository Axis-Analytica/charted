// What leaving a project with unsaved changes sends to the core (leave.ts asks the
// question and carries this out). Pure, so it is tested without a window.

/** Why the project is being left. "switch" replaces it with another project; "update"
 * restarts charted in its new version. */
export type Intent = "close" | "quit" | "switch" | "update";
export type Answer = "save" | "discard";

/** What an answer sends to the core, in order, before the leaving goes ahead.
 * Replacing the project without saving discards nothing yet (`discardLater`): the
 * changes go only when the next project really takes its place, so backing out of the
 * file dialog loses nothing. */
export function leavePlan(intent: Intent, answer: Answer): { requests: ("save" | "closeProject" | "discardAndClose")[]; discardLater: boolean } {
  if (answer === "save") return { requests: intent === "close" ? ["save", "closeProject"] : ["save"], discardLater: false };
  if (intent === "switch") return { requests: [], discardLater: true };
  return { requests: ["discardAndClose"], discardLater: false };
}

/** What to ask next. Changes in Transform data that weren't applied come first: applied,
 * they are the project's, and then "save" is about them too. `behind`: the user said to
 * leave without them. */
export function nextQuestion(s: { unapplied: boolean; behind: boolean; dirty: boolean }): "apply" | "save" | null {
  if (s.unapplied && !s.behind) return "apply";
  return s.dirty ? "save" : null;
}
