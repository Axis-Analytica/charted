// The layout's pure logic (app/layout.ts reads and changes it in the app state).
import type { Layout } from "../bridge/generated/Layout";
import type { PaneLayout } from "../bridge/generated/PaneLayout";
import type { Place } from "../bridge/generated/Place";
import type { Workspace } from "../bridge/generated/Workspace";

export const PANE_IDS = ["bookmarks", "selection", "sync", "filters", "visualizations", "fields", "agent"] as const;
export type PaneId = (typeof PANE_IDS)[number];

const EMPTY: Layout = { panes: {}, hidden: [] };

/** A pane when the layout doesn't say (as the core's `default_pane`, which moves panes). */
export function defaultPane(pane: string): PaneLayout {
  if (pane === "filters") return { place: "left", slot: 0 };
  if (pane === "visualizations") return { place: "left", slot: 0, front: true };
  if (pane === "fields") return { place: "right", slot: 0 };
  if (pane === "agent") return { place: "bottom", slot: 0 };
  return { place: "hidden", home: "right", slot: 0 };
}

export function activeLayout(w: Workspace | null | undefined): Layout {
  if (!w) return EMPTY;
  return (w.profiles.find((p) => p.id === w.active) ?? w.profiles[0])?.layout ?? EMPTY;
}

export function paneOf(l: Layout, pane: string): PaneLayout {
  const p = l.panes[pane];
  return p ? { ...p, slot: p.slot ?? defaultPane(pane).slot } : defaultPane(pane);
}

/** The spots of a place in reading order, each with the panes that show in it: more than
 * one are tabs. */
export function spotsAt(l: Layout, place: Place): PaneId[][] {
  const by = new Map<number, PaneId[]>();
  for (const id of PANE_IDS) {
    const p = paneOf(l, id);
    if (p.place === place) by.set(p.slot!, [...(by.get(p.slot!) ?? []), id]);
  }
  return [...by.entries()].sort((a, b) => a[0] - b[0]).map(([, panes]) => panes);
}

/** The tab in front of the panes that share a spot. */
export const frontOf = (l: Layout, panes: PaneId[]): PaneId => panes.find((p) => paneOf(l, p).front) ?? panes[0]!;

/** `l` with each of `panes` (which share a spot, so a size) changed by `patch`. */
export function withPanes(l: Layout, panes: string[], patch: Partial<PaneLayout>): Layout {
  return { ...l, panes: { ...l.panes, ...Object.fromEntries(panes.map((p) => [p, { ...paneOf(l, p), ...patch }])) } };
}

/** `l` with every pane back where charted puts it; hidden buttons and a second view stay. */
export const withoutPanes = (l: Layout): Layout => ({ ...l, panes: {}, bottomHeight: undefined });

// Narrow windows

/** In a report narrower than this the panes at the sides give way to one tabbed column, if
 * they would leave the page less than `PAGE_MIN`. */
const NARROW = 1240;
const PAGE_MIN = 520;
export const COLUMN_WIDTH = 272;
const SIDES: ReadonlySet<Place> = new Set<Place>(["left", "right"]);

/** How wide a spot at a side is, when nobody resized it. */
export function spotWidth(l: Layout, panes: PaneId[]): number {
  const set = paneOf(l, frontOf(l, panes)).width;
  return set ?? Math.max(panes.length > 1 ? 264 : 232, ...panes.map((p) => (p === "agent" ? 340 : p === "fields" ? 248 : 232)));
}

/** The panes that share one tabbed column when the report is `width` wide, or null when
 * each can stand in its own spot. The agent is a conversation: it stays beside the column
 * while there is room for both. */
export function columnAt(l: Layout, width: number): PaneId[] | null {
  const spots = [...spotsAt(l, "left"), ...spotsAt(l, "right")];
  if (!spots.length || width >= NARROW || width - spots.reduce((sum, s) => sum + spotWidth(l, s), 0) >= PAGE_MIN) return null;
  const all = PANE_IDS.filter((p) => SIDES.has(paneOf(l, p).place));
  const others = all.filter((p) => p !== "agent");
  return others.length < all.length && others.length && width - COLUMN_WIDTH - spotWidth(l, ["agent"]) >= 360 ? others : all;
}

export function withHidden(l: Layout, ids: string[], hide: boolean): Layout {
  const set = new Set(l.hidden);
  for (const id of ids) {
    if (hide) set.add(id);
    else set.delete(id);
  }
  return { ...l, hidden: [...set].sort() };
}

