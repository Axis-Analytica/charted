// Fits a row of controls to its width: the caller draws level 0 (everything), 1, 2… up
// to `max`, each needing less room, and this finds the first that fits, before anything
// is painted. A child marked `data-spacer` takes the free space and doesn't count.
import { type RefObject, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { fitLevel } from "../app/toolbarModel";

function needed(row: HTMLElement): number {
  const parts = [...row.children].map((c) => c.getBoundingClientRect()).filter((r) => r.width > 0);
  if (!parts.length) return 0;
  const spacer = row.querySelector(":scope > [data-spacer]")?.getBoundingClientRect().width ?? 0;
  return Math.max(...parts.map((r) => r.right)) - Math.min(...parts.map((r) => r.left)) - spacer;
}

const room = (row: HTMLElement) => {
  const s = getComputedStyle(row);
  return row.clientWidth - parseFloat(s.paddingInlineStart) - parseFloat(s.paddingInlineEnd);
};

/** `contents` is what the row holds, as text: when it changes the widths are measured anew. */
export function useFit(row: RefObject<HTMLElement | null>, max: number, contents: string): number {
  const [level, setLevel] = useState(0);
  const [fonts, setFonts] = useState(0);
  const needs = useRef<number[]>([]);
  const measured = useRef("");
  const now = useRef({ level, max });
  now.current = { level, max };
  const key = `${fonts}\n${max}\n${contents}`;
  useLayoutEffect(() => {
    const el = row.current;
    if (!el) return;
    if (measured.current !== key) {
      measured.current = key;
      needs.current = [];
      if (level !== 0) return setLevel(0);
    }
    needs.current[level] = needed(el) - 0.5; // widths are fractions, the room is not
    setLevel(fitLevel(needs.current, room(el), max));
  });
  useLayoutEffect(() => {
    const el = row.current;
    if (!el) return;
    // At once, or the row is painted for a frame at the level of its old width.
    const ro = new ResizeObserver(() => flushSync(() => setLevel(fitLevel(needs.current, room(el), now.current.max))));
    ro.observe(el);
    // Text measured before its font arrived has other widths.
    const onFonts = () => setFonts((n) => n + 1);
    document.fonts?.addEventListener?.("loadingdone", onFonts);
    return () => {
      ro.disconnect();
      document.fonts?.removeEventListener?.("loadingdone", onFonts);
    };
  }, [row]);
  return Math.min(level, max);
}
