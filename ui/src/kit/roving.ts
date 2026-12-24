// One Tab stop for a row of buttons: Tab reaches the row once, the arrow keys move along
// it (mirrored right to left), Home and End go to its ends, and Tab comes back to the
// button last used.
import { type KeyboardEvent, type RefObject, useEffect, useRef } from "react";

const buttons = (row: HTMLElement) => [...row.querySelectorAll<HTMLElement>("button")];
const usable = (b: HTMLElement) => !(b as HTMLButtonElement).disabled && b.offsetParent !== null;

export function useRoving(row: RefObject<HTMLElement | null>) {
  const last = useRef<HTMLElement | null>(null);
  const settle = () => {
    if (!row.current) return;
    const all = buttons(row.current);
    const stop = last.current && all.includes(last.current) && usable(last.current) ? last.current : all.find(usable);
    for (const b of all) {
      const tab = b === stop ? "0" : "-1";
      if (b.getAttribute("tabindex") !== tab) b.setAttribute("tabindex", tab);
    }
  };
  // Buttons come, go and turn on and off with every render.
  useEffect(settle);
  return {
    onFocus: (e: { target: EventTarget }) => {
      const b = (e.target as HTMLElement).closest<HTMLElement>("button");
      if (!b || !row.current?.contains(b)) return;
      last.current = b;
      settle();
    },
    // On the way down: a button's own handling of the keyboard must not end it first.
    onKeyDownCapture: (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || !row.current?.contains(e.target as Node)) return;
      const forward = document.documentElement.dir === "rtl" ? "ArrowLeft" : "ArrowRight";
      const by = e.key === forward ? 1 : e.key === "ArrowLeft" || e.key === "ArrowRight" ? -1 : e.key === "Home" ? "first" : e.key === "End" ? "last" : null;
      if (by === null) return;
      const all = buttons(row.current).filter(usable);
      const i = all.indexOf((e.target as HTMLElement).closest("button") as HTMLElement);
      if (!all.length) return;
      e.preventDefault();
      e.stopPropagation();
      all[by === "first" ? 0 : by === "last" ? all.length - 1 : (i + by + all.length) % all.length]?.focus();
    },
  };
}
