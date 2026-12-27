// A click on a selected visual with a hand that isn't quite still. Moveable takes any
// movement between press and release for a drag: a pixel lost the click on a bar or a row
// without a word, and two moved the visual. Movements this small are kept from it (and from
// the marquee), so a drag begins only when the pointer has really gone somewhere.
import { type RefObject, useEffect } from "react";

/** In pixels on the screen; a drag that goes further starts from where it was pressed. */
export const STEADY = 4;

export function useSteadyClicks(canvas: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    let from: { x: number; y: number } | null = null;
    const down = (e: MouseEvent) => void (from = e.button === 0 ? { x: e.clientX, y: e.clientY } : null);
    const move = (e: MouseEvent) => {
      if (!from) return;
      // Released where the page couldn't see it.
      if (!(e.buttons & 1) || Math.hypot(e.clientX - from.x, e.clientY - from.y) >= STEADY) from = null;
      else e.stopImmediatePropagation();
    };
    const up = () => void (from = null);
    el.addEventListener("mousedown", down, true);
    window.addEventListener("mousemove", move, true);
    window.addEventListener("mouseup", up, true);
    return () => {
      el.removeEventListener("mousedown", down, true);
      window.removeEventListener("mousemove", move, true);
      window.removeEventListener("mouseup", up, true);
    };
  }, [canvas]);
}
