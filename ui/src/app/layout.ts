// The user's layout of charted (crates/core/src/workspace.rs): where each pane goes, a
// second view beside the first, and the commands hidden from toolbars and menus. It lives
// in the core (so the agent can change it too) and is read here from the app state.
import type { Layout } from "../bridge/generated/Layout";
import { msg } from "../i18n";
import { useApp } from "../state/app";
import { useReport, type View } from "../state/report";

/** The built-in profiles' names (the core names them; translated when shown). */
export const BUILTIN_NAMES = [msg("Standard"), msg("Report + model"), msg("Two report pages")];

/** Counts uses of the commands people click (anything marked `data-command`). */
export function installUseCounter(): () => void {
  const click = (e: MouseEvent) => {
    const el = (e.target as HTMLElement | null)?.closest<HTMLElement>("[data-command]");
    if (el?.dataset.command) countUse(el.dataset.command);
  };
  document.addEventListener("click", click, true);
  return () => document.removeEventListener("click", click, true);
}

export { PANE_IDS, type PaneId, activeLayout, frontOf, paneOf, spotsAt, withPanes, withHidden, withoutPanes } from "./layoutModel";
import { create } from "zustand";
import type { FloatRect } from "../bridge/generated/FloatRect";
import type { Near } from "../bridge/generated/Near";
import type { Place } from "../bridge/generated/Place";
import { activeLayout, frontOf, type PaneId, paneOf, spotsAt } from "./layoutModel";

export const useLayout = () => useApp((s) => activeLayout(s.state?.workspace));
export const useWorkspace = () => useApp((s) => s.state?.workspace ?? null);

let under: Promise<unknown> = Promise.resolve();
/** Resolves once the layout changes asked for so far are there, or were refused. */
export const layoutSettled = () => under;

/** Changes the active profile's layout (one layout-undo step). */
export function setLayout(change: (l: Layout) => Layout): Promise<boolean> {
  const l = activeLayout(useApp.getState().state?.workspace);
  const done = useApp.getState().rpc({ type: "setLayout", layout: change(l) });
  under = Promise.allSettled([under, done]);
  return done;
}

/** The view that Undo, Redo and the like are about: the one last used of those shown. */
export function activeView(split: Layout["split"] = activeLayout(useApp.getState().state?.workspace).split, { view, active } = useReport.getState()): View {
  return active === split?.view ? active : view;
}
export const useActiveView = (): View => {
  const { split } = useLayout();
  return useReport((s) => activeView(split, s));
};

/** The tabbed column a narrow window puts the panes at the sides in (null when there is
 * room for them), and its tab in front: the window's own, not the layout's. */
export const useColumn = create<{ panes: PaneId[] | null; tab: PaneId }>(() => ({ panes: null, tab: "visualizations" }));

export const columnTab = (c: { panes: PaneId[] | null; tab: PaneId }) => [c.tab, "visualizations" as const, ...(c.panes ?? [])].find((p) => c.panes?.includes(p));

/** Whether a pane is open and not behind another tab. */
export function paneInView(l: Layout, pane: PaneId): boolean {
  const { place } = paneOf(l, pane);
  if (place === "hidden") return false;
  const column = useColumn.getState();
  if (column.panes?.includes(pane)) return columnTab(column) === pane;
  return frontOf(l, spotsAt(l, place).find((s) => s.includes(pane))!) === pane;
}

/** Moves a pane to a place, or beside another pane (one layout-undo step). */
export const movePane = (pane: PaneId, place: Place, more: { near?: Near; float?: FloatRect } = {}) => useApp.getState().rpc({ type: "movePane", pane, place, ...more });

/** Opens a pane where it was last, and in front of the tabs it shares a spot with. */
export function showPane(pane: PaneId): Promise<boolean> {
  useColumn.setState({ tab: pane });
  return useApp.getState().rpc({ type: "showPane", pane });
}

/** Closes a pane that is in view; opens it or brings it forward otherwise. */
export const togglePane = (pane: PaneId) => (paneInView(activeLayout(useApp.getState().state?.workspace), pane) ? movePane(pane, "hidden") : showPane(pane));

// How often each hideable command is used on this machine (for "hide what I never use").
const USES = "charted.commandUses";

export function commandUses(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem(USES) ?? "{}") as Record<string, number>;
  } catch {
    return {};
  }
}

/** Counts a use of a command (a click on an element with `data-command`). */
export function countUse(id: string) {
  try {
    const u = commandUses();
    u[id] = (u[id] ?? 0) + 1;
    localStorage.setItem(USES, JSON.stringify(u));
  } catch {
    // Storage can be unavailable; counting is only a hint.
  }
}
