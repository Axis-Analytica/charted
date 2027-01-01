// A toolbar's contents as data, and how it gives way in a narrow window. Pure, so that
// "nothing is clipped and nothing is lost" can be tested without a browser.
//
// A toolbar is a row of groups. When it doesn't fit, it goes through its steps one at a
// time, in the order its view lists them (what is used least goes first): a group loses
// its words, becomes one menu button, or an item moves into the More menu at the end.
// Whatever the step, every item is still in exactly one place.
import type { LucideIcon } from "lucide-react";

export interface ToolbarItem {
  /** The command's id (app/catalog.ts), or for a menu an id of its own. */
  id: string;
  /** Drawn with its name beside the icon. Without, the name is the tooltip. */
  text?: boolean;
  /** Its id among the buttons people can hide, when it isn't the command's own. */
  hide?: string;
  /** A button that opens a menu: its name, icon and what it lists. */
  menu?: { label: string; icon?: LucideIcon; entries: ToolbarEntry[]; columns?: boolean };
}

/** Something a toolbar's menu lists: a command by its id, or an entry of its own. */
export type ToolbarEntry = string | null | { id: string; label: string; icon?: LucideIcon; disabled?: boolean; run(): void };

export interface ToolbarGroup {
  id: string;
  /** What the group is for: said by a screen reader, drawn when `caption` is set, and
   * the button's name when the group becomes a menu. */
  label: string;
  caption?: boolean;
  /** Tells the group's look: toggles in a tray, or tools for what is selected. */
  look?: "tray" | "context";
  items: ToolbarItem[];
  /** Pushed to the end of the row. */
  end?: boolean;
}

export type Step =
  /** Drop the words of a group's buttons (their names become tooltips). */
  | { icons: string }
  /** Turn a group into one menu button. */
  | { fold: string }
  /** Drop a group whose items are all in a menu that stays on the toolbar. */
  | { drop: string }
  /** Move an item into the More menu. */
  | { more: string }
  /** Move a whole group's items into the More menu. */
  | { tuck: string };

export interface PlacedGroup extends ToolbarGroup {
  as: "buttons" | "icons" | "menu";
}
export interface Placed {
  groups: PlacedGroup[];
  more: ToolbarItem[];
}

/** The toolbar after its first `level` steps, without the hidden items. */
export function placeToolbar(groups: ToolbarGroup[], steps: readonly Step[], level: number, isHidden: (item: ToolbarItem) => boolean = () => false): Placed {
  const done = steps.slice(0, level);
  const has = (kind: "icons" | "fold" | "drop" | "more" | "tuck", id: string) => done.some((s) => (s as Record<string, string>)[kind] === id);
  const more: ToolbarItem[] = [];
  const out: PlacedGroup[] = [];
  for (const g of groups) {
    if (has("drop", g.id)) continue;
    const items = g.items.filter((i) => {
      if (isHidden(i)) return false;
      if (!has("more", i.id) && !has("tuck", g.id)) return true;
      more.push(i);
      return false;
    });
    if (items.length) out.push({ ...g, items, as: has("fold", g.id) ? "menu" : has("icons", g.id) ? "icons" : "buttons" });
  }
  // In the order they gave way last first, so the menu starts with what is used most.
  const order = done.flatMap((s) => ("more" in s ? [s.more] : []));
  more.sort((a, b) => order.indexOf(b.id) - order.indexOf(a.id));
  return { groups: out, more };
}

/** Which level a toolbar of `available` pixels shows. `needs[i]` is the width level i
 * took when it was last drawn (levels are measured in order). The first that fits, else
 * the next one to try. */
export function fitLevel(needs: readonly number[], available: number, max: number): number {
  const fits = needs.findIndex((n) => n <= available);
  return fits >= 0 ? fits : Math.min(max, needs.length);
}
