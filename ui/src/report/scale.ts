import { createContext, useSyncExternalStore } from "react";

/** The canvas zoom, so charts can render at enough pixels to stay sharp. */
export const CanvasScale = createContext(1);

/** How much larger than the report's own pixels the page is laid out (`layoutScale`); the
 * rest of the zoom is a transform. */
export const LayoutScale = createContext(1);

/** Whether text on a zoomed page has to be laid out at its size to be sharp. The page is
 * enlarged with a transform, and WebKit on a Mac draws a layer of its own at the screen's
 * pixels before any transform: a page that is one (it is as soon as something on it is: a
 * chart's canvas, a list that scrolls, the frame around the chosen visual, a header fading
 * in) is then a stretched picture. The other web views draw such layers at the size they
 * are seen. `?layout=zoom` and `?layout=transform` in the address choose for the tests. */
const laysOut = (() => {
  if (typeof document === "undefined" || typeof location === "undefined") return false;
  const asked = new URLSearchParams(location.search).get("layout");
  if (asked === "transform" || (asked !== "zoom" && !(/Mac/.test(navigator.platform) && /Apple/.test(navigator.vendor)))) return false;
  // `zoom` as it is standardized (Safari 26 has it, and Chromium): an element's sizes stay
  // its own, and its place in the window is what is seen. The code counts on that.
  const outer = document.createElement("div");
  outer.style.cssText = "position:absolute;visibility:hidden;zoom:2";
  const inner = outer.appendChild(document.createElement("div"));
  inner.style.cssText = "width:10px;height:10px";
  document.documentElement.append(outer);
  const ok = inner.offsetWidth === 10 && Math.abs(inner.getBoundingClientRect().width - 20) < 0.5;
  outer.remove();
  return ok;
})();

/** The scale to lay the page out at, for charts drawn at `scale`. A page made smaller is
 * never soft, and its text would run into the least size a web view draws. */
export const layoutScale = (scale: number) => (laysOut && scale > 1 ? scale : 1);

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

/** The pixels of the screen for one of the page. It changes with the size of the interface
 * (the web view's own zoom) and when the window moves to another screen. WebKit says the
 * first only by a resize, and a move between screens may change nothing but the media query. */
function watchScreen(changed: () => void): () => void {
  let query: MediaQueryList | null = null;
  let last = window.devicePixelRatio;
  const arm = () => {
    query?.removeEventListener("change", look);
    query = matchMedia(`(resolution: ${last}dppx)`);
    query.addEventListener("change", look);
  };
  const look = () => {
    if (window.devicePixelRatio === last) return;
    last = window.devicePixelRatio;
    arm();
    holdMotion();
    changed();
  };
  arm();
  window.addEventListener("resize", look);
  return () => {
    query?.removeEventListener("change", look);
    window.removeEventListener("resize", look);
  };
}
export const useScreenRatio = () => useSyncExternalStore(watchScreen, () => window.devicePixelRatio || 1);
