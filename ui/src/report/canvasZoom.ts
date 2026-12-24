// Zooming and panning the canvas. The page is drawn at `scale` inside a scroller; at a
// size of the user's own there is room around it, so that any point of it can be brought
// to the middle and a zoom can keep the point under the pointer where it is.
import { type RefObject, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { isTyping } from "../app/shortcuts";
import type { Page } from "../bridge/generated/Page";
import { useApp } from "../state/app";
import { canvases, clampZoom, fitScale, type Slot, useZoom, wheelFactor, type Zoom } from "../state/zoom";
import { holdMotion } from "./scale";

/** The space around a page that fits (the scroller's padding, both sides). */
const PADDING = 32;
/** A pinch or a turn of the wheel is over when nothing came for this long (ms). */
const SETTLE = 160;

type Point = { x: number; y: number };
/** A point of the page (page units) to be drawn at a point of the window. */
interface Anchor {
  page: Point;
  at: Point;
}

/** WebKit's own pinch events: a trackpad pinch on a Mac arrives as these there, and as a
 * wheel with Ctrl held in the other web views. */
type GestureEvent = UIEvent & { scale: number; clientX: number; clientY: number };

export function useCanvasZoom(scroller: RefObject<HTMLDivElement | null>, pageEl: RefObject<HTMLDivElement | null>, page: Page, slot: Slot) {
  const project = useApp((s) => s.state?.project?.path ?? null);
  const zoom = useZoom((s) => (s.project === project ? s.zoom[slot] : "fit"));
  const [view, setView] = useState({ width: 0, height: 0 });
  const fits = zoom === "fit";
  const scale = !fits ? zoom : view.width ? fitScale(page, { width: view.width - PADDING, height: view.height - PADDING }) : 1;
  const room = useMemo(() => (fits ? { x: 0, y: 0 } : { x: Math.round(view.width / 2), y: Math.round(view.height / 2) }), [fits, view.width, view.height]);
  // While a pinch or the wheel is still going, charts keep the canvas they have (it is
  // stretched); they are drawn again, sharp, once it stops.
  const [held, setHeld] = useState<number | null>(null);

  const drawn = useRef(scale);
  // Scroll bars that appear with a new size make the window smaller just after: the same
  // point has to stay then as well.
  const recent = useRef<{ anchor: Anchor; until: number } | null>(null);
  const anchor = useRef<Anchor | null>(null);
  /** The point of the page in the middle of the window, for when the window changes size. */
  const middle = useRef<Point | null>(null);
  const shownPage = useRef(page.id);

  useEffect(() => useZoom.getState().openProject(project), [project]);
  useLayoutEffect(() => useZoom.getState().setScale(slot, scale), [slot, scale]);

  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const measure = () => setView((v) => (v.width === el.clientWidth && v.height === el.clientHeight ? v : { width: el.clientWidth, height: el.clientHeight }));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [scroller]);

  /** The middle of the scroller, in the window. */
  const centre = useCallback((): Point => {
    const el = scroller.current!;
    const r = el.getBoundingClientRect();
    return { x: r.left + el.clientLeft + el.clientWidth / 2, y: r.top + el.clientTop + el.clientHeight / 2 };
  }, [scroller]);
  /** The point of the page drawn at a point of the window. */
  const under = useCallback(
    (at: Point): Point => {
      const r = pageEl.current!.getBoundingClientRect();
      return { x: (at.x - r.left) / drawn.current, y: (at.y - r.top) / drawn.current };
    },
    [pageEl],
  );

  // After the page is drawn at its new size, scroll so that the anchor is where it was.
  useLayoutEffect(() => {
    const el = scroller.current;
    const pg = pageEl.current;
    drawn.current = scale;
    if (!el || !pg || !view.width) return;
    if (fits) {
      anchor.current = null;
      middle.current = null;
      shownPage.current = page.id;
      return;
    }
    const at = centre();
    const other = shownPage.current !== page.id;
    shownPage.current = page.id;
    // A page not seen at this zoom yet: its middle, or its top when it is taller than the window.
    const top = Math.min(page.height / 2, (view.height - PADDING) / 2 / scale);
    if (anchor.current) recent.current = { anchor: anchor.current, until: performance.now() + 250 };
    const kept = recent.current && performance.now() < recent.current.until ? recent.current.anchor : null;
    const a = (!other && (anchor.current ?? kept)) || { page: (!other && middle.current) || { x: page.width / 2, y: top }, at };
    anchor.current = null;
    const r = pg.getBoundingClientRect();
    el.scrollLeft += r.left + a.page.x * scale - a.at.x;
    el.scrollTop += r.top + a.page.y * scale - a.at.y;
    middle.current = under(at);
  }, [scale, fits, room, page.id, page.width, page.height, view.width, view.height, scroller, pageEl, centre, under]);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const onScroll = () => {
      if (useZoom.getState().zoom[slot] !== "fit" && pageEl.current) middle.current = under(centre());
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => el.removeEventListener("scroll", onScroll);
  }, [scroller, pageEl, slot, centre, under]);

  /** Zooms, keeping `keep` (or the middle of the window) where it is. */
  const apply = useCallback(
    (z: Zoom, keep?: Anchor) => {
      holdMotion();
      if (z !== "fit" && scroller.current && pageEl.current) {
        const at = centre();
        anchor.current = keep ?? { page: under(at), at };
      }
      useZoom.getState().setZoom(slot, z);
    },
    [slot, scroller, pageEl, centre, under],
  );

  useEffect(() => {
    canvases[slot] = apply;
    return () => {
      if (canvases[slot] === apply) canvases[slot] = null;
    };
  }, [slot, apply]);

  // The wheel with Ctrl or ⌘, and a pinch, zoom about the pointer.
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    let timer = 0;
    // The point under the pointer is worked out once for as long as it stays: scrolling lands
    // on whole pixels, and over many small steps the page would creep.
    let keep: Anchor | null = null;
    const now = () => {
      const s = useZoom.getState();
      return s.zoom[slot] === "fit" ? drawn.current : (s.zoom[slot] as number);
    };
    const step = (z: number, x: number, y: number) => {
      const p = under({ x, y });
      // The same point still, but for the part of a pixel that scrolling can't do.
      const same = keep && Math.hypot(keep.at.x - x, keep.at.y - y) <= 2 && Math.hypot(keep.page.x - p.x, keep.page.y - p.y) * drawn.current <= 3;
      if (!keep || !same) keep = { page: p, at: { x, y } };
      setHeld((h) => h ?? drawn.current);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        holdMotion();
        setHeld(null);
      }, SETTLE);
      apply(clampZoom(z), keep);
    };
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.deltaY) step(now() * wheelFactor(e), e.clientX, e.clientY);
    };
    let start = 1;
    const onGesture = (ev: Event) => {
      const e = ev as GestureEvent;
      e.preventDefault();
      if (e.type === "gesturestart") start = now();
      else if (e.type === "gesturechange") step(start * e.scale, e.clientX, e.clientY);
    };
    const GESTURES = ["gesturestart", "gesturechange", "gestureend"];
    el.addEventListener("wheel", onWheel, { passive: false, capture: true });
    for (const g of GESTURES) el.addEventListener(g, onGesture, { passive: false });
    return () => {
      window.clearTimeout(timer);
      el.removeEventListener("wheel", onWheel, { capture: true });
      for (const g of GESTURES) el.removeEventListener(g, onGesture);
    };
  }, [scroller, slot, apply, under]);

  // Panning: drag with Space held, or with the middle button. The canvas must not see
  // these drags as its own (a marquee, a visual moving, a click on a chart).
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    let space = false;
    let from: (Point & { pointer: number; moved: boolean; held: Point }) | null = null;
    // Whether the keyboard was last used to go from control to control. After a click on
    // one (or on an item of its menu) Space is for the canvas again.
    let byKey = false;
    const onAny = (e: Event) => {
      if (e.type === "pointerdown") byKey = false;
      else if (/^(Tab|Arrow|Enter$|F6)/.test((e as KeyboardEvent).key)) byKey = true;
    };
    const show = () => {
      if (from) el.dataset.pan = "on";
      else if (space) el.dataset.pan = "ready";
      else delete el.dataset.pan;
    };
    /** Space belongs to a control the keyboard went to. */
    const taken = () => {
      const a = document.activeElement as HTMLElement | null;
      return isTyping(a) || !!a?.closest("[role=menu], [role=dialog], [role=listbox]") || (byKey && !!a?.matches("button, a, [role=button], [role=tab], [role=treeitem], [role=option], input"));
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== " " || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.type === "keyup") {
        if (!space) return;
        // The button under the keyboard would take the release for a click.
        e.preventDefault();
        space = false;
        return show();
      }
      if (!space && (!el.matches(":hover") || taken())) return;
      e.preventDefault();
      e.stopPropagation();
      space = true;
      show();
    };
    const onDown = (e: PointerEvent) => {
      if (from || !(e.button === 1 || (space && e.button === 0))) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      from = { x: e.clientX, y: e.clientY, pointer: e.pointerId, moved: false, held: under({ x: e.clientX, y: e.clientY }) };
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        // The pointer is gone already.
      }
      show();
    };
    const onMove = (e: PointerEvent) => {
      if (!from || e.pointerId !== from.pointer) return;
      e.stopImmediatePropagation();
      if (!from.moved) {
        if (Math.hypot(e.clientX - from.x, e.clientY - from.y) < 3) return;
        from.moved = true;
        // A page that fits has nowhere to go: from here on its size is set, with room around it.
        const still = el.scrollWidth <= el.clientWidth + 1 && el.scrollHeight <= el.clientHeight + 1;
        if (still && useZoom.getState().zoom[slot] === "fit") flushSync(() => apply(drawn.current));
      }
      // The point taken hold of goes to the pointer. (Scrolling lands on whole pixels, and
      // the pointer's steps would add up.)
      const at = { x: e.clientX, y: e.clientY };
      const r = pageEl.current!.getBoundingClientRect();
      el.scrollLeft += r.left + from.held.x * drawn.current - at.x;
      el.scrollTop += r.top + from.held.y * drawn.current - at.y;
      recent.current = { anchor: { page: from.held, at }, until: performance.now() + 250 };
    };
    let swallow = false;
    const onUp = (e: PointerEvent) => {
      if (!from || e.pointerId !== from.pointer) return;
      e.stopImmediatePropagation();
      from = null;
      // The click that follows the release is part of the drag.
      swallow = true;
      window.setTimeout(() => (swallow = false), 0);
      show();
    };
    const onMouse = (e: MouseEvent) => {
      if (!from && !swallow) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const onBlur = () => {
      space = false;
      from = null;
      show();
    };
    const MOUSE = ["mousedown", "mouseup", "click", "auxclick", "dblclick"] as const;
    window.addEventListener("pointerdown", onAny, true);
    window.addEventListener("keydown", onAny, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onKey, true);
    window.addEventListener("blur", onBlur);
    el.addEventListener("pointerdown", onDown, true);
    el.addEventListener("pointermove", onMove, true);
    el.addEventListener("pointerup", onUp, true);
    el.addEventListener("pointercancel", onUp, true);
    for (const m of MOUSE) el.addEventListener(m, onMouse, true);
    return () => {
      window.removeEventListener("pointerdown", onAny, true);
      window.removeEventListener("keydown", onAny, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onKey, true);
      window.removeEventListener("blur", onBlur);
      el.removeEventListener("pointerdown", onDown, true);
      el.removeEventListener("pointermove", onMove, true);
      el.removeEventListener("pointerup", onUp, true);
      el.removeEventListener("pointercancel", onUp, true);
      for (const m of MOUSE) el.removeEventListener(m, onMouse, true);
      delete el.dataset.pan;
    };
  }, [scroller, pageEl, slot, apply, under]);

  return { scale, room, fits, chartScale: held ?? scale };
}
