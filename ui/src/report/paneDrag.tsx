// Dragging a report pane by its header or tab: a preview shows where it lands
// (paneDrop.ts), letting go moves it, Escape leaves it where it was. Pointer events, since
// HTML drag and drop misbehaves in the Mac web view (docs/GOTCHAS.md, "Platform").
import { create } from "zustand";
import { movePane, type PaneId, paneOf } from "../app/layout";
import { spotWidth } from "../app/layoutModel";
import type { Layout } from "../bridge/generated/Layout";
import type { Place } from "../bridge/generated/Place";
import { msg, useT } from "../i18n";
import { type Box, type Drop, dropAt, type Floor, type Spot } from "./paneDrop";

export const DEFAULT_FLOAT = { x: 24, y: 24, width: 300, height: 460 };
/** How high the bottom edge is: as the user made it, or enough for a conversation, and less in
 * a low window, where the page needs the height. */
export const bottomHeight = (l: Pick<Layout, "bottomHeight">) => l.bottomHeight ?? Math.round(Math.min(260, window.innerHeight * 0.3));

export const PANE_LABELS: Record<PaneId, string> = {
  bookmarks: msg("Bookmarks"),
  selection: msg("Selection"),
  sync: msg("Sync slicers"),
  filters: msg("Filters"),
  visualizations: msg("Visualizations"),
  fields: msg("Fields"),
  agent: msg("Agent"),
};

const rtl = () => document.documentElement.dir === "rtl";
const say = (s: string) => usePaneDrag.setState({ said: s });

/** The drag in progress, and what was last said about a move (for screen readers). */
export const usePaneDrag = create<{ drag: { pane: PaneId; x: number; y: number; drop: Drop | null } | null; said: string }>(() => ({ drag: null, said: "" }));

/** Where a place is on screen: "left" and "right" are the reading start and end. */
export const onScreenSide = (place: Place) => (place === "left" || place === "right" ? ((place === "left") !== rtl() ? "left" : "right") : place);

type T = ReturnType<typeof useT>["t"];

export function sayMoved(t: T, pane: PaneId, place: Place, tabsWith?: PaneId) {
  const name = t(PANE_LABELS[pane]);
  const side = onScreenSide(place);
  if (tabsWith) say(t("%1 is now a tab with %2", name, t(PANE_LABELS[tabsWith])));
  else if (side === "left") say(t("%1 is now on the left", name));
  else if (side === "right") say(t("%1 is now on the right", name));
  else if (side === "bottom") say(t("%1 is now along the bottom", name));
  else if (side === "float") say(t("%1 now floats", name));
  else say(t("%1 is closed", name));
}

/** An element's box as plain numbers (spreading a DOMRect copies nothing). */
function boxOf(el: Element): Box {
  const { left, top, right, bottom } = el.getBoundingClientRect();
  return { left, top, right, bottom };
}

/** What is on screen now, for `pane` held by `e`. */
function floorFor(body: HTMLElement, l: Layout, pane: PaneId, e: { clientX: number; clientY: number }, held: HTMLElement): Floor {
  const spots = [...body.querySelectorAll<HTMLElement>("[data-panes]")].map((el): Spot => ({ place: el.dataset.place as Place, panes: el.dataset.panes!.split(" ") as PaneId[], box: boxOf(el), column: el.dataset.column === "" }));
  const own = held.getBoundingClientRect();
  const float = paneOf(l, pane).place === "float" ? { width: own.width, height: own.height } : (paneOf(l, pane).float ?? DEFAULT_FLOAT);
  return {
    body: boxOf(body),
    middle: boxOf(body.querySelector(".report-middle")!),
    // Floating panes are drawn after, over the docked ones.
    spots: spots.reverse(),
    rtl: rtl(),
    narrow: spots.some((s) => s.column),
    pane,
    width: spotWidth(l, [pane]),
    height: bottomHeight(l),
    float,
    grip: { x: Math.min(e.clientX - own.left, float.width - 40), y: Math.min(e.clientY - own.top, 20) },
  };
}

/** Starts following the pointer. A press that doesn't move stays a click. */
export function startPaneDrag(e: React.PointerEvent, pane: PaneId, l: Layout, t: T) {
  const body = (e.target as HTMLElement).closest<HTMLElement>(".report-body");
  const held = (e.target as HTMLElement).closest<HTMLElement>(".pane-host");
  if (!body || !held || e.button !== 0) return;
  const [sx, sy] = [e.clientX, e.clientY];
  const id = e.pointerId;
  let floor: Floor | null = null;
  const move = (m: PointerEvent) => {
    if (m.pointerId !== id) return;
    if (!floor) {
      if (Math.hypot(m.clientX - sx, m.clientY - sy) < 5) return;
      floor = floorFor(body, l, pane, { clientX: sx, clientY: sy }, held);
      document.documentElement.classList.add("is-moving-pane");
      window.getSelection()?.removeAllRanges();
    }
    usePaneDrag.setState({ drag: { pane, x: m.clientX, y: m.clientY, drop: dropAt(m.clientX, m.clientY, floor) } });
  };
  const end = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", end);
    window.removeEventListener("blur", end);
    window.removeEventListener("keydown", key, true);
    document.documentElement.classList.remove("is-moving-pane");
    usePaneDrag.setState({ drag: null });
  };
  const up = (m: PointerEvent) => {
    if (m.pointerId !== id) return;
    const drop = floor && dropAt(m.clientX, m.clientY, floor);
    if (floor) {
      // The press was a drag, not a click on the tab or button it started on.
      const swallow = (c: MouseEvent) => {
        c.preventDefault();
        c.stopPropagation();
      };
      window.addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener("click", swallow, true), 0);
    }
    end();
    if (!drop) return;
    void movePane(pane, drop.place, { near: drop.near, float: drop.float }).then((ok) => ok && sayMoved(t, pane, drop.place, drop.near?.how === "tabs" ? (drop.near.pane as PaneId) : undefined));
  };
  const key = (k: KeyboardEvent) => {
    if (k.key !== "Escape" || !floor) return;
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

const at = (b: Box) => ({ left: b.left, top: b.top, width: b.right - b.left, height: b.bottom - b.top });

/** Where the dragged pane will land, its name at the pointer, and moves said aloud. */
export function PaneDragLayer() {
  const { t } = useT();
  const { drag, said } = usePaneDrag();
  // The label says what the preview shows.
  const words = (d: Drop | null) => {
    if (!d) return t("Stays here");
    const side = onScreenSide(d.place);
    if (d.near) return d.near.how === "tabs" ? t("As a tab with %1", t(PANE_LABELS[d.near.pane as PaneId])) : t("Beside %1", t(PANE_LABELS[d.near.pane as PaneId]));
    return side === "left" ? t("Dock on the left") : side === "right" ? t("Dock on the right") : side === "bottom" ? t("Dock along the bottom") : t("Float");
  };
  return (
    <>
      <span className="visually-hidden" role="status">
        {said}
      </span>
      {drag?.drop && <div className={`pane-drop is-${drag.drop.place} ${drag.drop.near?.how === "tabs" ? "is-tabs" : ""}`} style={at(drag.drop.box)} aria-hidden />}
      {drag && (
        <div className="pane-drag-chip" style={{ left: Math.min(drag.x + 14, window.innerWidth - 200), top: Math.min(drag.y + 14, window.innerHeight - 60) }} aria-hidden>
          <b>{t(PANE_LABELS[drag.pane])}</b>
          <span>{words(drag.drop)}</span>
        </div>
      )}
    </>
  );
}
