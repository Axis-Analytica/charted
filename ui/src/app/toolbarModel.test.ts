import { describe, expect, it } from "vitest";
import { COMMANDS, commandDef } from "./catalog";
import { HIDEABLE } from "./commands";
import { buildMenuBar } from "./nativeMenu";
import { fitLevel, placeToolbar, type Step, type ToolbarGroup } from "./toolbarModel";
import { DATA_GROUP, DATA_GROUPS, DATA_STEPS, MODEL_GROUP, MODEL_STEPS, reportToolbar } from "./toolbars";

const TOOLBARS: [string, ToolbarGroup[], Step[], string[]][] = [
  ...([[0, false], [1, false], [1, true], [2, false], [3, true]] as const).map(([n, on]): [string, ToolbarGroup[], Step[], string[]] => {
    const { groups, steps, extra } = reportToolbar(n, on);
    return [`report, ${n} selected, interactions ${on ? "on" : "off"}`, groups, steps, extra];
  }),
  ["data", DATA_GROUPS, DATA_STEPS, []],
  ["model", [DATA_GROUP, MODEL_GROUP], MODEL_STEPS, []],
];
/** The commands of a group, a menu's own entries included. */
const commandsOf = (groups: { items: ToolbarGroup["items"] }[]) => groups.flatMap((g) => g.items.flatMap((i) => (i.menu ? i.menu.entries.filter((e): e is string => typeof e === "string") : [i.id])));

describe.each(TOOLBARS)("the toolbar: %s", (_, groups, steps, extra) => {
  const all = new Set(commandsOf(groups));
  it("keeps every command at every step, and shows no item twice", () => {
    for (let level = 0; level <= steps.length; level++) {
      const { groups: placed, more } = placeToolbar(groups, steps, level);
      expect(new Set(commandsOf([...placed, { items: more }]))).toEqual(all);
      const ids = [...placed.flatMap((g) => g.items), ...more].map((i) => i.id);
      expect(new Set(ids).size).toBe(ids.length);
    }
  });
  it("gives something away at every step", () => {
    const shape = (level: number) => JSON.stringify(placeToolbar(groups, steps, level), (k, v) => (k === "icon" ? undefined : v));
    // The control at the end of the row is the view's own: the last step is for it.
    const own = steps.at(-1);
    const last = own && "icons" in own && own.icons === "end" ? steps.length - 1 : steps.length;
    for (let level = 1; level <= last; level++) expect(shape(level)).not.toBe(shape(level - 1));
  });
  it("names commands the catalog has, with an icon", () => {
    for (const id of [...all, ...extra]) expect(commandDef(id)?.icon, id).toBeTruthy();
  });
  it("leaves out what people hid, wherever it went", () => {
    for (let level = 0; level <= steps.length; level++) {
      const { groups: placed, more } = placeToolbar(groups, steps, level, (i) => i.id === "refresh");
      expect([...placed.flatMap((g) => g.items), ...more].some((i) => i.id === "refresh")).toBe(false);
    }
  });
});

describe("the report toolbar", () => {
  it("has every report command, on it or under More, whatever is selected", () => {
    const report = ["get-data", "refresh", "new-measure", "new-quick-measure", "themes", "toolbar-edit-interactions", "manage-roles", "view-as", "toolbar-reading-view", ...["filters", "visualizations", "fields", "agent", "bookmarks", "selection", "sync"].map((p) => `toolbar-pane-${p}`)];
    for (const n of [0, 1, 2, 3]) {
      const { groups, extra } = reportToolbar(n, false);
      const has = [...commandsOf(groups), ...extra];
      for (const id of report) expect(has, `${id} with ${n} selected`).toContain(id);
    }
  });
});

describe("the native menu bar", () => {
  it("has every command the toolbars and window menus have", () => {
    const items = (list: ReturnType<typeof buildMenuBar>["menus"]): string[] => list.flatMap((i) => (i.kind === "submenu" ? items(i.items) : i.kind === "command" ? [i.id] : []));
    // Registered only in a build that has updates (nativeMenu.test.ts).
    const shortcuts = new Map([["check-updates", { id: "check-updates", keys: "", label: "", group: "General" as const, run: () => {} }]]);
    const bar = (["report", "model"] as const).flatMap((view) => items(
      buildMenuBar({ t: (s) => s, shortcuts, hidden: [], project: { name: "Sales", dirty: false, undoLabel: null, redoLabel: null }, recent: [], view, profiles: [], activeProfile: "", panes: new Set(), typing: false, textRedo: null, fullscreen: false }).menus,
    ));
    // The menu bar's own Undo and Redo stand for these: they follow what has the keyboard.
    const own = new Set(["undo", "redo", "query-undo", "query-redo"]);
    // So do the system's Cut, Copy, Paste and Select all, and the bar's Delete.
    for (const id of ["visual-cut", "visual-copy", "visual-paste", "visual-all", "visual-delete"]) own.add(id);
    for (const id of Object.keys(COMMANDS)) if (!own.has(id)) expect(bar, id).toContain(id);
  });
});

describe("what can be hidden", () => {
  it("has an id and a name of its own", () => {
    for (const c of HIDEABLE) expect(c.id && c.label, JSON.stringify(c)).toBeTruthy();
    expect(new Set(HIDEABLE.map((c) => c.id)).size).toBe(HIDEABLE.length);
  });
});

describe("the level a toolbar shows", () => {
  it("is the first that fits, and otherwise the next to try", () => {
    expect(fitLevel([900], 1000, 3)).toBe(0);
    expect(fitLevel([900], 800, 3)).toBe(1);
    expect(fitLevel([900, 700], 800, 3)).toBe(1);
    expect(fitLevel([900, 700, 500], 1000, 3)).toBe(0);
    // Nothing fits: the narrowest there is.
    expect(fitLevel([900, 700, 500, 400], 300, 3)).toBe(3);
  });
});
