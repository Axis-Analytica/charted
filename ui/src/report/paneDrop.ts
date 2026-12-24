// Where a dragged pane lands: the pure geometry behind dragging panes (paneDrag.tsx). The
// pointer over an open pane shares its spot as tabs, or near its sides goes before or
// after it; at an edge of the page the pane docks there; anywhere else it floats.
import type { FloatRect } from "../bridge/generated/FloatRect";
import type { Near } from "../bridge/generated/Near";
import type { Place } from "../bridge/generated/Place";
import type { PaneId } from "../app/layoutModel";

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface Spot {
  place: Place;
  /** The panes in it, the one in front first. */
  panes: PaneId[];
  box: Box;
  /** The one tabbed column of a narrow window. */
  column?: boolean;
}

export interface Floor {
  /** The report area, and in it what is between the panes at the sides. */
  body: Box;
  middle: Box;
  /** What is open, on top first. */
  spots: Spot[];
  rtl: boolean;
  /** In a narrow window the sides are one column at the reading end. */
  narrow: boolean;
  pane: PaneId;
  /** How big it is at a side, along the bottom and floating. */
  width: number;
  height: number;
  float: { width: number; height: number };
  /** Where in a floating pane the pointer holds it. */
  grip: { x: number; y: number };
}

export interface Drop {
  place: Place;
  near?: Near;
  float?: FloatRect;
  /** Where it will be on screen. */
  box: Box;
}

/** How close to the page's edge docks there. */
const EDGE = 64;
const BOTTOM_EDGE = 96;
/** The part of an open pane at either side that means before or after it. */
const BESIDE = 0.25;
const HEAD = 34;

const within = (x: number, y: number, b: Box) => x >= b.left && x <= b.right && y >= b.top && y <= b.bottom;
const clamp = (n: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, n));

/** Where the pane goes when it is let go at (`px`, `py`); null where it already is. */
export function dropAt(px: number, py: number, f: Floor): Drop | null {
  const x = clamp(px, f.body.left, f.body.right);
  const y = clamp(py, f.body.top, f.body.bottom);
  // A floating pane alone doesn't get in its own way.
  const spot = f.spots.find((s) => !(s.place === "float" && s.panes.length === 1 && s.panes[0] === f.pane) && within(x, y, s.box));
  if (spot) {
    const others = spot.panes.filter((p) => p !== f.pane);
    const mine = others.length < spot.panes.length;
    // Its panes are of both sides, so it has no order to keep.
    if (spot.column) return mine ? null : { place: "right", box: spot.box };
    if (!others.length) return null;
    const { left, right } = spot.box;
    const across = (x - left) / (right - left);
    // Its header and tabs always mean "in here".
    const first = across < BESIDE;
    if (spot.place !== "float" && y > spot.box.top + HEAD && (first || across > 1 - BESIDE)) {
      const half = (left + right) / 2;
      return { place: spot.place, near: { pane: others[0]!, how: first !== f.rtl ? "before" : "after" }, box: { ...spot.box, ...(first ? { right: half } : { left: half }) } };
    }
    return mine ? null : { place: spot.place, near: { pane: others[0]!, how: "tabs" }, box: spot.box };
  }
  const m = f.middle;
  const side = x < m.left + EDGE ? "start" : x > m.right - EDGE ? "end" : null;
  const place = side && ((side === "start") !== f.rtl ? "left" : "right");
  if (place && !(f.narrow && place === "left")) {
    const width = Math.min(f.width, (m.right - m.left) * 0.45);
    return { place, box: side === "start" ? { ...m, right: m.left + width } : { ...m, left: m.right - width } };
  }
  if (y > m.bottom - BOTTOM_EDGE) return { place: "bottom", box: { ...m, top: m.bottom - Math.min(f.height, (m.bottom - m.top) * 0.6) } };
  const width = Math.min(f.float.width, f.body.right - f.body.left);
  const height = Math.min(f.float.height, f.body.bottom - f.body.top);
  const left = clamp(x - f.grip.x, f.body.left, f.body.right - 80);
  const top = clamp(y - f.grip.y, f.body.top, f.body.bottom - HEAD);
  return { place: "float", float: { x: left - f.body.left, y: top - f.body.top, width, height }, box: { left, top, right: left + width, bottom: top + height } };
}
