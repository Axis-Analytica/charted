// Draws text smaller when it doesn't fit its box, because the font it was laid out for
// isn't on this computer. Only what is drawn changes, never the stored size.
import { useLayoutEffect, useRef } from "react";

export type Fit = {
  /** The text's own size, in pixels. */
  size: number;
  on: boolean;
  /** The smallest it may get, as a share of `size`. */
  floor: number;
  /** Room under the text that it may run into (its box's padding). */
  spare?: number;
  /** Whether to scroll what doesn't fit at the smallest size. */
  scroll?: boolean;
};

/** Text never gets smaller than this, unless it was. */
const SMALLEST = 8;

/** The largest size from `size` down to its floor at which `fits`, in tenths of a pixel. */
export function fitSize(size: number, floor: number, fits: (size: number) => boolean): { size: number; fits: boolean } {
  if (!(size > 0) || fits(size)) return { size, fits: true };
  const min = Math.min(size, Math.max(SMALLEST, size * floor));
  if (!fits(min)) return { size: min, fits: false };
  let lo = min;
  let hi = size;
  while (hi - lo > 0.1) {
    const mid = (lo + hi) / 2;
    if (fits(mid)) lo = mid;
    else hi = mid;
  }
  return { size: Math.floor(lo * 10) / 10 >= min ? Math.floor(lo * 10) / 10 : min, fits: true };
}

/** For the element whose text must fit it: `ref` goes on it. Its box must not grow with
 * its text (a set size, or a maximum with its overflow hidden). */
export function useFit<E extends HTMLElement>({ size, on, floor, spare = 0, scroll }: Fit) {
  const ref = useRef<E>(null);
  // After every render: the text, its font or the box may have changed.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (!on) {
      el.style.fontSize = size > 0 ? `${size}px` : "";
      return;
    }
    const fit = () => {
      el.style.overflow = "";
      const fits = (s: number) => {
        el.style.fontSize = `${s}px`;
        return el.scrollWidth <= el.clientWidth + 1 && el.scrollHeight <= el.clientHeight + 1 + spare;
      };
      // Whole words first; a word is broken only if it's too long at the smallest size.
      el.classList.add("whole-words");
      let found = fitSize(size, floor, fits);
      if (!found.fits) {
        el.classList.remove("whole-words");
        found = fitSize(size, floor, fits);
      }
      el.style.fontSize = `${found.size}px`;
      if (!found.fits && scroll) el.style.overflow = "auto";
      el.dataset.fit = found.size === size ? "" : found.fits ? "smaller" : "cut";
    };
    fit();
    // A font that arrives later has other widths.
    document.fonts?.addEventListener("loadingdone", fit);
    const box = new ResizeObserver(fit);
    box.observe(el.parentElement ?? el);
    return () => {
      document.fonts?.removeEventListener("loadingdone", fit);
      box.disconnect();
      el.style.overflow = "";
      el.classList.remove("whole-words");
      delete el.dataset.fit;
    };
  });
  return ref;
}
