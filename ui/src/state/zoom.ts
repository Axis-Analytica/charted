// The canvas zoom: how large the report page is drawn. It belongs to the view, not to
// the report: nothing here is saved or undone. Each report view (two can stand side by
// side) has its own.
import { create } from "zustand";

/** A set size (1 is 100%), or as large as the window has room for. */
export type Zoom = number | "fit";

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 4;

/** Where the zoom commands stop, and what the percent menu offers. */
const STOPS = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4];
export const ZOOM_MENU = [0.25, 0.5, 0.75, 1, 1.5, 2, 4];

export const clampZoom = (z: number) => Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, z));

/** The stop after `scale`, going in (1) or out (-1). A scale all but on a stop counts as on it. */
export function nextStop(scale: number, dir: 1 | -1): number {
  const near = 0.005;
  if (dir > 0) return STOPS.find((s) => s > scale + near) ?? MAX_ZOOM;
  return [...STOPS].reverse().find((s) => s < scale - near) ?? MIN_ZOOM;
}

/** How much a turn of the wheel zooms by. A pinch on a trackpad arrives as many small
 * steps and a mouse wheel as few large ones, so a step counts for only so much. */
export function wheelFactor(e: Pick<WheelEvent, "deltaY" | "deltaMode">): number {
  const px = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 100 : 1);
  return Math.exp(-Math.max(-25, Math.min(25, px)) * 0.01);
}

/** The scale at which a page fits. One much taller than a screen (a long dashboard) fits
 * its width and scrolls, so that its visuals stay readable. */
export function fitScale(page: { width: number; height: number }, room: { width: number; height: number }): number {
  const across = room.width / page.width;
  const s = page.height > page.width * 0.6 ? across : Math.min(across, room.height / page.height);
  return Math.max(0.2, Math.min(MAX_ZOOM, Math.floor(s * 100) / 100));
}

export type Slot = 0 | 1;

interface ZoomState {
  /** The project these are about: another one starts at "fit". */
  project: string | null;
  zoom: [Zoom, Zoom];
  /** What is drawn now, "fit" worked out. */
  scale: [number, number];
  setZoom(slot: Slot, zoom: Zoom): void;
  setScale(slot: Slot, scale: number): void;
  openProject(path: string | null): void;
}

const put = <T,>(pair: [T, T], slot: Slot, v: T): [T, T] => (slot ? [pair[0], v] : [v, pair[1]]);

export const useZoom = create<ZoomState>((set) => ({
  project: null,
  zoom: ["fit", "fit"],
  scale: [1, 1],
  setZoom: (slot, zoom) => set((s) => (s.zoom[slot] === zoom ? s : { zoom: put(s.zoom, slot, zoom) })),
  setScale: (slot, scale) => set((s) => (s.scale[slot] === scale ? s : { scale: put(s.scale, slot, scale) })),
  openProject: (path) => set((s) => (s.project === path ? s : { project: path, zoom: ["fit", "fit"] })),
}));

/** The canvas on screen in each report view, for the commands: it knows what is in the
 * middle of the window, which a zoom keeps where it is. */
export const canvases: [((zoom: Zoom) => void) | null, ((zoom: Zoom) => void) | null] = [null, null];

/** Zooms a report view about its middle. */
export function zoomTo(slot: Slot, zoom: Zoom) {
  const z = zoom === "fit" ? zoom : clampZoom(zoom);
  if (canvases[slot]) canvases[slot]!(z);
  else useZoom.getState().setZoom(slot, z);
}

export const zoomStep = (slot: Slot, dir: 1 | -1) => zoomTo(slot, nextStop(useZoom.getState().scale[slot], dir));
