// What a visual renderer can do with its own data points: choose them (which filters or
// highlights the rest of the page) and ask whether one is chosen (to dim the others).
import type { Projection } from "../../bridge/generated/Projection";

export interface Interact {
  /** Chooses a point given by its group values; `additive` (Ctrl) adds or removes it. */
  choose(fields: Projection[], tuple: (string | null)[], additive: boolean): void;
  /** Clears this visual's choice (a click on empty space). */
  clear(): void;
  /** Whether a point is chosen: null when nothing in this visual is. */
  chosen(tuple: (string | null)[]): boolean | null;
  /** In drill mode: drills into a member, given its values at the levels shown. */
  drill?(keys: (string | null)[]): void;
  /** A point's context menu (drill through, drill down), at a pointer position; `value`
   * is the value that was under the pointer, where a point has several. */
  menu?(fields: Projection[], tuple: (string | null)[], at: { x: number; y: number }, value?: Projection): void;
  /** Set when the visual shows a report page as its tooltip: the point under the
   * pointer (null when it leaves), at a pointer position. */
  hover?(fields: Projection[] | null, tuple: (string | null)[], at: { x: number; y: number }): void;
}

export const noInteract: Interact = { choose() {}, clear() {}, chosen: () => null };

/** Whether a pointer event asks to add to the selection. */
export const additive = (e: { ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean } | undefined) => !!(e && (e.ctrlKey || e.metaKey));

/** The place in its row of the table cell an event is in, or -1. */
export const cellIndex = (e: { target: EventTarget }) => (e.target as Element).closest<HTMLTableCellElement>("td, th")?.cellIndex ?? -1;
