// Windowing for long lists of equal-height rows (the slicer's values): only the rows in
// view, and a few either side, are drawn. The rest of the list's height is padding, so
// the scrollbar is the same as if every row were there.
import { useCallback, useLayoutEffect, useRef, useState } from "react";

/** Rows drawn beyond each edge of the view, so a scroll shows rows before the redraw. */
export const OVERSCAN = 8;

export interface RowWindow {
  /** The first row drawn. */
  start: number;
  /** One past the last row drawn. */
  end: number;
  /** The height standing in for the rows before `start`. */
  before: number;
  /** The height standing in for the rows from `end` on. */
  after: number;
}

/** The rows to draw of `count` rows `rowHeight` tall, in a view `viewport` tall scrolled
 * to `scrollTop`. `offset` is the height of whatever sits above the rows inside the
 * scrolling element (a "Select all" row). */
export function rowWindow(count: number, rowHeight: number, scrollTop: number, viewport: number, overscan = OVERSCAN, offset = 0): RowWindow {
  if (count <= 0 || !(rowHeight > 0)) return { start: 0, end: 0, before: 0, after: 0 };
  const top = Math.max(0, scrollTop - offset);
  const bottom = Math.max(top, scrollTop + Math.max(0, viewport) - offset);
  // Scrolled past the end (the list just got shorter): draw its last rows.
  const first = Math.min(count - 1, Math.floor(top / rowHeight));
  const last = Math.min(count - 1, Math.max(first, Math.ceil(bottom / rowHeight) - 1));
  const start = Math.max(0, first - overscan);
  const end = Math.min(count, last + 1 + overscan);
  return { start, end, before: start * rowHeight, after: (count - end) * rowHeight };
}

/** Where to scroll so that row `index` is wholly in view: the nearest position, or
 * `scrollTop` itself when the row already is. */
export function scrollToRow(index: number, rowHeight: number, scrollTop: number, viewport: number, offset = 0): number {
  const top = offset + index * rowHeight;
  // The first row brings whatever is above the rows into view with it.
  if (index <= 0) return Math.min(scrollTop, 0);
  if (top < scrollTop) return top;
  if (top + rowHeight > scrollTop + viewport) return Math.max(0, top + rowHeight - viewport);
  return scrollTop;
}

/** How many rows a page key moves by: the rows that fit in the view, less one so the
 * last row of one page is the first of the next. */
export function pageRows(rowHeight: number, viewport: number): number {
  return Math.max(1, Math.floor(viewport / rowHeight) - 1);
}

/** The rows between an anchor and a target, both included, in list order. */
export function rangeBetween(anchor: number, target: number): [number, number] {
  return anchor <= target ? [anchor, target] : [target, anchor];
}

/** Tracks a scrolling element's position and height. `ref` goes on the element, and
 * `onScroll` on its scroll event. */
export function useScrollWindow<E extends HTMLElement>() {
  const el = useRef<E | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  // Before the element is measured, assume a tall view: a first frame with too many rows
  // is better than one with a gap.
  const [viewport, setViewport] = useState(600);
  const observer = useRef<ResizeObserver | null>(null);
  const ref = useCallback((node: E | null) => {
    observer.current?.disconnect();
    observer.current = null;
    el.current = node;
    if (!node) return;
    setViewport(node.clientHeight);
    setScrollTop(node.scrollTop);
    if (typeof ResizeObserver === "undefined") return;
    observer.current = new ResizeObserver(() => setViewport(node.clientHeight));
    observer.current.observe(node);
  }, []);
  useLayoutEffect(() => () => observer.current?.disconnect(), []);
  const onScroll = useCallback(() => {
    if (el.current) setScrollTop(el.current.scrollTop);
  }, []);
  return { el, ref, scrollTop, viewport, onScroll };
}
