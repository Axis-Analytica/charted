// Following the pointer from a press to where it is let go, for what is dragged by a header,
// a tab or a button. Pointer events, since HTML drag and drop misbehaves in the Mac web view
// (docs/GOTCHAS.md, "Platform").

export interface Follow {
  /** The press became a drag. */
  start?(): void;
  move(e: PointerEvent): void;
  /** Let go after a drag; false when it was a click after all. */
  drop(e: PointerEvent): boolean | void;
  /** Over, let go or not (Escape, another window). Called before `drop`. */
  end(): void;
}

/** Starts following. A press that doesn't move stays a click. */
export function followPointer(e: React.PointerEvent, f: Follow) {
  const [sx, sy] = [e.clientX, e.clientY];
  const id = e.pointerId;
  let dragging = false;
  const move = (m: PointerEvent) => {
    if (m.pointerId !== id) return;
    if (!dragging) {
      if (Math.hypot(m.clientX - sx, m.clientY - sy) < 5) return;
      dragging = true;
      f.start?.();
      document.documentElement.classList.add("is-moving-pane");
      window.getSelection()?.removeAllRanges();
    }
    f.move(m);
  };
  const end = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", end);
    window.removeEventListener("blur", end);
    window.removeEventListener("keydown", key, true);
    document.documentElement.classList.remove("is-moving-pane");
    f.end();
  };
  const up = (m: PointerEvent) => {
    if (m.pointerId !== id) return;
    end();
    if (!dragging || f.drop(m) === false) return;
    // The press was a drag, not a click on the tab or button it started on.
    const swallow = (c: MouseEvent) => {
      c.preventDefault();
      c.stopPropagation();
    };
    window.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", swallow, true), 0);
  };
  const key = (k: KeyboardEvent) => {
    if (k.key !== "Escape" || !dragging) return;
    k.preventDefault();
    k.stopPropagation();
    end();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", end);
  window.addEventListener("blur", end);
  window.addEventListener("keydown", key, true);
}
