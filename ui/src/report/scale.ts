import { createContext } from "react";

/** The canvas zoom, so charts can render at enough pixels to stay sharp. */
export const CanvasScale = createContext(1);

/** Changes when the report theme does, so canvas charts re-read its colours. */
export const ThemeKey = createContext("");

/** The charts' canvas has the screen's pixels times the zoom, so that text on it stays
 * sharp when zoomed in; a chart as large as the page at 400% on a sharp screen would take
 * hundreds of megabytes that way, so there is a most (in pixels) for one canvas. */
const MOST = 24_000_000;
export function canvasRatio(el: Pick<HTMLElement, "clientWidth" | "clientHeight">, scale: number, screen = window.devicePixelRatio || 1): number {
  const area = Math.max(1, el.clientWidth * el.clientHeight);
  return Math.max(Math.min(1, screen), Math.min(screen * Math.max(1, scale), Math.sqrt(MOST / area)));
}

let still = 0;
/** After a zoom the charts are made anew: for a moment they are drawn at once, as they
 * would otherwise grow from nothing again. */
export const holdMotion = () => void (still = performance.now() + 500);

/** Whether charts move into place: as the desktop and the system ask, and not after a zoom. */
export const chartMotion = () => document.documentElement.dataset.motion !== "off" && performance.now() > still;
