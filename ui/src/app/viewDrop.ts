// A view dragged from the left bar onto the page: where it lands, and what is shown then.
// Pure, so it is tested without a window; viewDrag.tsx follows the pointer.
import type { View } from "../state/report";
import type { Box } from "../report/paneDrop";

/** What the page shows: one view, or two side by side. */
export interface Shown {
  view: View;
  second: View | null;
}
/** What the page shows with `view` open and a layout's `split`: a second view of the same
 * kind only makes sense for reports (two pages). */
export const shownWith = (view: View, split: { view: View } | null | undefined): Shown => ({ view, second: split && (split.view !== view || view === "report") ? split.view : null });

/** The first view is at the reading start. */
export type Side = "first" | "second";

/** What is shown once `dragged` is let go on a side; null when that changes nothing. A view
 * that is already there on the other side changes places with the one it lands on. */
export function placeView({ view, second }: Shown, dragged: View, side: Side): Shown | null {
  if (!second) {
    // Only the report can stand beside itself: two pages.
    if (dragged === view && view !== "report") return null;
    return side === "second" ? { view, second: dragged } : { view: dragged, second: view };
  }
  const [there, other] = side === "second" ? [second, view] : [view, second];
  if (dragged === there) return null;
  if (dragged === other) return { view: second, second: view };
  return side === "second" ? { view, second: dragged } : { view: dragged, second };
}

/** The side of the page under the pointer, and what it will take up; null off the page.
 * `slots`: the two views on screen, first one first, or none; `ratio`: the first's share. */
export function sideAt(x: number, y: number, f: { area: Box; slots: Box[]; ratio: number; rtl: boolean }): { side: Side; box: Box } | null {
  const { area, slots, ratio, rtl } = f;
  if (x < area.left || x > area.right || y < area.top || y > area.bottom) return null;
  const [first, second] = slots;
  if (first && second) {
    const edge = rtl ? (first.left + second.right) / 2 : (first.right + second.left) / 2;
    return x < edge !== rtl ? { side: "first", box: first } : { side: "second", box: second };
  }
  const side: Side = x < (area.left + area.right) / 2 !== rtl ? "first" : "second";
  const width = (area.right - area.left) * (side === "first" ? ratio : 1 - ratio);
  return { side, box: (side === "first") !== rtl ? { ...area, right: area.left + width } : { ...area, left: area.right - width } };
}

/** The pages of the first and second report view once the views are `to`: a report that
 * changed sides takes its page along. */
export function pagesFor(from: Shown, to: Shown, pages: { page: string | null; page2: string | null }): { page: string | null; page2: string | null } {
  const only = (s: Shown) => ((s.view === "report") === (s.second === "report") ? null : s.view === "report" ? 0 : 1);
  const [was, is] = [only(from), only(to)];
  if (was === null || is === null || was === is) return pages;
  return { page: pages.page2, page2: pages.page };
}
