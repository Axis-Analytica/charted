import { describe, expect, it } from "vitest";
import type { MenuBarItem } from "../bridge/generated/MenuBarItem";
import { accelerator, buildMenuBar, DELETE, type MenuInput, menuAction, MINIMIZE, PROFILE, QUIT, RECENT, REDO, UNDO, VIEW_THEMES } from "./nativeMenu";
import type { Shortcut } from "./shortcuts";

// The registry as the app has it with a project open on the report view (the ids and
// keys the components register), reduced to what the menus read.
let canUndo = true;
let selected = false;
const reg = (id: string, keys: string, o: Partial<Shortcut> = {}): Shortcut => ({ id, keys, label: id, group: "General", run: () => {}, ...o });
const PROJECT = [
  reg("new-project", "Ctrl+N", { global: true }),
  reg("open", "Ctrl+O", { global: true }),
  reg("open-file", ""),
  reg("sample", ""),
  reg("save", "Ctrl+S", { global: true }),
  reg("save-bundle", ""),
  reg("import-pbip", ""),
  reg("export-pdf", ""),
  reg("close", "Ctrl+W", { global: true }),
  reg("quit", "Ctrl+Q", { global: true }),
  reg("undo", "Ctrl+Z", { enabled: () => canUndo }),
  reg("redo", "Ctrl+Shift+Z", { also: "Ctrl+Y", enabled: () => false }),
  reg("visual-delete", "Delete", { also: "Backspace", enabled: () => selected }),
  reg("visual-duplicate", "Ctrl+D", { enabled: () => selected }),
  reg("report-view", "Ctrl+1", { global: true }),
  reg("data-view", "Ctrl+2", { global: true }),
  reg("toolbar-pane-fields", ""),
  reg("toolbar-pane-agent", ""),
  reg("palette", "Ctrl+K", { global: true }),
  reg("themes", "", { global: true }),
  reg("ai-setup", ""),
  reg("about", ""),
  reg("help", "?"),
  reg("report-problem", ""),
  reg("new-measure", "Ctrl+M"),
];
const registry = (items: Shortcut[]) => new Map(items.map((s) => [s.id, s]));
const base: MenuInput = {
  t: (text, ...args) => text.replace(/%(\d)/g, (_, n: string) => String(args[Number(n) - 1])),
  shortcuts: registry(PROJECT),
  hidden: [],
  project: { name: "Sales", dirty: false, undoLabel: "Move visual", redoLabel: null },
  recent: [
    { name: "Harbor & Pine", path: "/docs/harbor", exists: true },
    { name: "Gone", path: "/docs/gone", exists: false },
  ],
  view: "report",
  profiles: [
    { id: "p1", name: "Standard" },
    { id: "p2", name: "Report + model" },
  ],
  activeProfile: "p1",
  panes: new Set(["fields", "filters"]),
  typing: false,
  textRedo: null,
  fullscreen: false,
};
const bar = (patch: Partial<MenuInput> = {}) => buildMenuBar({ ...base, ...patch });

// Plain text: wrapped so that the string extractor doesn't take these for labels to translate.
function L(text: string) {
  return text;
}

type Command = Extract<MenuBarItem, { kind: "command" }>;
type Submenu = Extract<MenuBarItem, { kind: "submenu" }>;
/** Every item of the bar, menus included, flattened. */
const flat = (items: MenuBarItem[]): MenuBarItem[] => items.flatMap((i) => (i.kind === "submenu" ? [i, ...flat(i.items)] : [i]));
const commands = (b = bar()) => flat(b.menus).filter((i): i is Command => i.kind === "command");
const item = (id: string, b = bar()) => commands(b).find((c) => c.id === id);
const menu = (id: string, b = bar()) => flat(b.menus).find((i): i is Submenu => i.kind === "submenu" && i.id === id)!;

describe("accelerators", () => {
  it("are written as the menu toolkit reads them", () => {
    expect(accelerator("Ctrl+S")).toBe("CmdOrCtrl+S");
    expect(accelerator("Ctrl+Shift+Z")).toBe("CmdOrCtrl+Shift+Z");
    expect(accelerator("Ctrl+Alt+ArrowRight")).toBe("CmdOrCtrl+Alt+ArrowRight");
    expect(accelerator("Ctrl+Alt+Enter")).toBe("CmdOrCtrl+Alt+Enter");
    expect(accelerator("Ctrl+1")).toBe("CmdOrCtrl+1");
    expect(accelerator("F6")).toBe("F6");
    expect(accelerator("Shift+F6")).toBe("Shift+F6");
  });
  it("are left off keys that are text in a text field", () => {
    // A menu's accelerator acts wherever the keyboard is.
    for (const keys of ["?", "Delete", "Backspace", "Enter", "Escape", "ArrowLeft", "Shift+ArrowLeft", "F2x", ""]) expect(accelerator(keys)).toBeNull();
  });
});

describe("the menu bar", () => {
  it("has the Mac's menus in order, with the Window and Help menus marked for the system", () => {
    const b = bar();
    expect(b.menus.map((m) => (m.kind === "submenu" ? m.label : m.kind))).toEqual(["charted", "File", "Edit", "View", "Insert", "Arrange", "Window", "Help"]);
    expect(b.menus.map((m) => (m.kind === "submenu" ? m.role : null))).toEqual([null, null, null, null, null, null, "window", "help"]);
  });
  it("leaves the keys that are the page's alone while typing", () => {
    expect(item("new-measure")).toMatchObject({ accelerator: "CmdOrCtrl+M", enabled: true });
    expect(item("new-measure", bar({ typing: true }))).toMatchObject({ accelerator: null, enabled: true });
  });
  it("gives every item its own id", () => {
    for (const patch of [{}, { project: null, shortcuts: registry([]) }, { typing: true }]) {
      const ids = flat(bar(patch).menus).flatMap((i) => (i.kind === "command" || i.kind === "submenu" ? [i.id] : []));
      expect(new Set(ids).size).toBe(ids.length);
      expect(ids.every((id) => id.length > 0)).toBe(true);
    }
  });
  it("quits through charted's own item, last in the app menu, and has no system Quit or Close", () => {
    const app = menu("menu:app").items;
    expect(app[app.length - 1]).toEqual({ kind: "command", id: QUIT, label: L("Quit charted"), accelerator: "CmdOrCtrl+Q", enabled: true, checked: null });
    expect(app[0]).toEqual({ kind: "command", id: "about", label: L("About charted"), accelerator: null, enabled: true, checked: null });
    const system = flat(bar().menus).flatMap((i) => (i.kind === "system" ? [i.role] : []));
    expect(system).toEqual(["services", "hide", "hideOthers", "showAll", "cut", "copy", "paste", "selectAll", "fullscreen", "zoom", "bringAllToFront"]);
  });
  it("has Check for updates only in a build that has updates", () => {
    const ids = (b = bar()) => menu("menu:app", b).items.map((i) => (i.kind === "command" ? i.id : i.kind));
    expect(ids()).not.toContain("check-updates");
    expect(ids(bar({ shortcuts: registry([...PROJECT, reg("check-updates", "")]) })).slice(0, 3)).toEqual(["about", "check-updates", "separator"]);
  });
  it("takes accelerators and enabled states from the registry", () => {
    // Save is off until there is something to save.
    expect(item("save")).toMatchObject({ label: L("Save"), accelerator: "CmdOrCtrl+S", enabled: false });
    expect(item("save", bar({ project: { ...base.project!, dirty: true } }))).toMatchObject({ enabled: true });
    expect(item("new-project")).toMatchObject({ label: L("New project…"), accelerator: "CmdOrCtrl+N", enabled: true });
    expect(item("help")).toMatchObject({ label: L("Keyboard shortcuts"), accelerator: null, enabled: true });
    expect(item("close")).toMatchObject({ label: L("Close project"), accelerator: "CmdOrCtrl+W" });
    // Registered without keys: listed, no accelerator.
    expect(item("export-pdf")).toMatchObject({ accelerator: null, enabled: true });
  });
  it("shows a command the open view doesn't have as disabled", () => {
    // The data view's Find and the model view's Arrange, with the report open.
    expect(item("find")).toMatchObject({ enabled: false, accelerator: null });
    expect(item("model-arrange")).toMatchObject({ enabled: false });
  });
  it("has one set of zoom items: the diagram's in the model view, else the canvas's", () => {
    const zooms = (b = bar()) => commands(b).map((c) => c.id).filter((id) => id.includes("zoom") && !id.startsWith("window"));
    expect(zooms()).toEqual(["zoom-in", "zoom-out", "zoom-actual", "zoom-fit"]);
    expect(zooms(bar({ view: "model" }))).toEqual(["model-zoom-in", "model-zoom-out"]);
    // The interface's size has the same keys, by the focus, so its items show none.
    const size = menu("menu:view", bar({ shortcuts: registry([...PROJECT, ...["larger", "smaller", "usual"].map((s) => reg(`interface-${s}`, "Ctrl+=", { global: true, key: () => false }))]) })).items.find((i) => i.kind === "submenu" && i.id === "menu:interface-size");
    expect(size).toMatchObject({ label: L("Interface size"), items: [{ id: "interface-larger", label: L("Larger"), accelerator: null, enabled: true }, { id: "interface-smaller", enabled: true }, { id: "interface-usual", label: L("Usual size"), accelerator: null }] });
    const shortcuts = registry([...PROJECT, reg("zoom-in", "Ctrl+=", { also: "Ctrl++", global: true }), reg("zoom-out", "Ctrl+-", { global: true })]);
    // As the menu toolkit writes them, also in a text field: they are not text.
    expect(item("zoom-in", bar({ shortcuts, typing: true }))).toMatchObject({ accelerator: "CmdOrCtrl+Equal", enabled: true });
    expect(item("zoom-out", bar({ shortcuts }))).toMatchObject({ accelerator: "CmdOrCtrl+Minus" });
  });
  it("on the Welcome screen closes the window and keeps the project's commands disabled", () => {
    const welcome = bar({ project: null, shortcuts: registry(PROJECT.filter((s) => ["new-project", "open", "close", "quit", "palette", "help"].includes(s.id))) });
    expect(item("close", welcome)).toMatchObject({ label: L("Close window"), accelerator: "CmdOrCtrl+W", enabled: true });
    expect(item("save", welcome)).toMatchObject({ enabled: false });
    expect(item(UNDO, welcome)).toMatchObject({ label: L("Undo"), enabled: false });
    expect(item("report-view", welcome)).toMatchObject({ enabled: false, checked: false });
    expect(item("open", welcome)).toMatchObject({ enabled: true });
  });
  it("names the change Undo would undo, and undoes typing in a text field", () => {
    canUndo = true;
    expect(item(UNDO)).toEqual({ kind: "command", id: UNDO, label: L("Undo Move visual"), accelerator: "CmdOrCtrl+Z", enabled: true, checked: null });
    expect(item(REDO)).toMatchObject({ label: L("Redo"), accelerator: "CmdOrCtrl+Shift+Z", enabled: false });
    canUndo = false;
    expect(item(UNDO)).toMatchObject({ label: L("Undo"), enabled: false });
    // In a text field both act on the text, whatever the project could undo.
    const typing = bar({ typing: true });
    expect(item(UNDO, typing)).toMatchObject({ label: L("Undo"), enabled: true });
    expect(item(REDO, typing)).toMatchObject({ label: L("Redo"), enabled: true });
    // Redo follows the field when it can say: off with nothing to redo, on after an
    // undo. Undo stays on either way, and so does its key.
    const nothing = bar({ typing: true, textRedo: false });
    expect(item(REDO, nothing)).toMatchObject({ label: L("Redo"), enabled: false, accelerator: "CmdOrCtrl+Shift+Z" });
    expect(item(UNDO, nothing)).toMatchObject({ enabled: true });
    expect(item(REDO, bar({ typing: true, textRedo: true }))).toMatchObject({ enabled: true });
    // Outside a text field the field's answer means nothing.
    expect(item(REDO, bar({ textRedo: true }))).toMatchObject({ enabled: false });
    canUndo = true;
    // The query editor's own undo is not the project's last change.
    const query = bar({ view: "query", shortcuts: registry([...PROJECT.filter((s) => s.id !== "undo"), reg("query-undo", "Ctrl+Z")]) });
    expect(item(UNDO, query)).toMatchObject({ label: L("Undo"), enabled: true });
  });
  it("says Exit full screen while the window is in full screen", () => {
    const system = (b: ReturnType<typeof bar>) => flat(b.menus).find((i) => i.kind === "system" && i.role === "fullscreen");
    expect(system(bar())).toEqual({ kind: "system", role: "fullscreen", label: L("Enter full screen") });
    expect(system(bar({ fullscreen: true }))).toEqual({ kind: "system", role: "fullscreen", label: L("Exit full screen") });
  });
  it("enables Delete and Duplicate with a selection, and Delete while typing", () => {
    selected = false;
    expect(item(DELETE)).toMatchObject({ label: L("Delete"), accelerator: null, enabled: false });
    expect(item("visual-duplicate")).toMatchObject({ label: L("Duplicate"), accelerator: "CmdOrCtrl+D", enabled: false });
    expect(item(DELETE, bar({ typing: true }))).toMatchObject({ enabled: true });
    selected = true;
    expect(item(DELETE)).toMatchObject({ enabled: true });
    expect(item("visual-duplicate")).toMatchObject({ enabled: true });
    selected = false;
  });
  it("ticks the view, the panes shown and the layout profile in use", () => {
    expect(item("report-view")).toMatchObject({ checked: true, accelerator: "CmdOrCtrl+1" });
    expect(item("data-view")).toMatchObject({ checked: false });
    expect(item("toolbar-pane-fields")).toMatchObject({ checked: true, enabled: true });
    expect(item("toolbar-pane-agent")).toMatchObject({ checked: false });
    expect(menu("menu:layout").items.slice(0, 2)).toEqual([
      { kind: "command", id: `${PROFILE}p1`, label: L("Standard"), accelerator: null, enabled: true, checked: true },
      { kind: "command", id: `${PROFILE}p2`, label: L("Report + model"), accelerator: null, enabled: true, checked: false },
    ]);
  });
  it("lists recent projects, with a missing one disabled", () => {
    expect(menu("menu:recent")).toMatchObject({ enabled: true });
    expect(menu("menu:recent").items).toEqual([
      { kind: "command", id: `${RECENT}0`, label: L("Harbor & Pine"), accelerator: null, enabled: true, checked: null },
      { kind: "command", id: `${RECENT}1`, label: L("Gone"), accelerator: null, enabled: false, checked: null },
    ]);
    const none = bar({ recent: [] });
    expect(menu("menu:recent", none)).toMatchObject({ enabled: false, items: [] });
    const many = bar({ recent: Array.from({ length: 25 }, (_, i) => ({ name: `P${i}`, path: `/p/${i}`, exists: true })) });
    expect(menu("menu:recent", many).items).toHaveLength(10);
  });
  it("leaves out the commands a layout profile hides, and the separators they leave", () => {
    const hidden = bar({ hidden: ["file-new", "file-save-bundle", "file-import-pbip", "file-import-ossie", "file-export-pbip", "file-export-pbit", "file-export-ossie", "file-export-pdf", "pane-agent", "model-zoom", "model-fit", "file-report-problem", "file-discussions", "file-docs", "file-get-data", "file-start-from-idea", "file-start-from-schema", "file-samples"] });
    for (const id of ["new-project", "start-from-idea", "start-from-schema", "samples", "save-bundle", "import-pbip", "get-data", "docs", "export-pdf", "toolbar-pane-agent", "model-zoom-in", "model-fit", "report-problem"]) expect(item(id, hidden)).toBeUndefined();
    expect(item("save", hidden)).toBeDefined();
    for (const m of flat(hidden.menus)) {
      if (m.kind !== "submenu") continue;
      const kinds = m.items.map((i) => i.kind);
      expect(kinds[0]).not.toBe("separator");
      expect(kinds[kinds.length - 1]).not.toBe("separator");
      expect(kinds.some((k, i) => k === "separator" && kinds[i + 1] === "separator")).toBe(false);
    }
    // Help keeps its one item, without a separator hanging under it.
    expect(menu("menu:help", hidden).items.map((i) => i.kind)).toEqual(["command"]);
  });
  it("is in the user's language", () => {
    const DA: Record<string, string> = { File: "Fil", Save: "Gem", "Undo %1": "Fortryd: %1", "Move visual": "Flyt visual", "Quit %1": "Afslut %1", Copy: "Kopiér", Standard: "Standard-layout" };
    const danish = bar({ t: (text, ...args) => (DA[text] ?? text).replace(/%(\d)/g, (_, n: string) => String(args[Number(n) - 1])) });
    expect(menu("menu:file", danish).label).toBe("Fil");
    expect(item("save", danish)?.label).toBe("Gem");
    expect(item(UNDO, danish)?.label).toBe("Fortryd: Flyt visual");
    expect(item(QUIT, danish)?.label).toBe("Afslut charted");
    expect(item(`${PROFILE}p1`, danish)?.label).toBe("Standard-layout");
    expect(flat(danish.menus)).toContainEqual({ kind: "system", role: "copy", label: L("Kopiér") });
    // A project's name is not translated.
    expect(item(`${RECENT}0`, danish)?.label).toBe("Harbor & Pine");
  });
  it("keeps its shape while only labels and states change, so the shell can change it in place", () => {
    const shape = (b = bar()) => JSON.stringify(flat(b.menus).map((i) => (i.kind === "command" ? [i.id, i.checked === null] : i.kind === "submenu" ? [i.id, i.role] : i)));
    const before = shape();
    canUndo = false;
    selected = true;
    expect(shape(bar({ typing: true, view: "data", panes: new Set(), activeProfile: "p2", project: { name: "Sales", dirty: true, undoLabel: null, redoLabel: "Paste visual" } }))).toBe(before);
    canUndo = true;
    selected = false;
  });
});

describe("choosing a menu item", () => {
  const recent = base.recent;
  it("runs the registered command", () => {
    expect(menuAction("save", false, recent)).toEqual({ do: "command", id: "save" });
    expect(menuAction("toolbar-pane-fields", true, recent)).toEqual({ do: "command", id: "toolbar-pane-fields" });
    expect(menuAction(VIEW_THEMES, false, recent)).toEqual({ do: "command", id: "themes" });
  });
  it("undoes the typing in a text field and the report otherwise", () => {
    expect(menuAction(UNDO, true, recent)).toEqual({ do: "text", command: "undo" });
    expect(menuAction(UNDO, false, recent)).toEqual({ do: "keys", keys: "Ctrl+Z" });
    expect(menuAction(REDO, true, recent)).toEqual({ do: "text", command: "redo" });
    expect(menuAction(REDO, false, recent)).toEqual({ do: "keys", keys: "Ctrl+Shift+Z" });
    expect(menuAction(DELETE, true, recent)).toEqual({ do: "text", command: "delete" });
    expect(menuAction(DELETE, false, recent)).toEqual({ do: "keys", keys: "Delete" });
  });
  it("opens a recent project and switches the layout profile", () => {
    expect(menuAction(`${RECENT}0`, false, recent)).toEqual({ do: "recent", path: "/docs/harbor" });
    expect(menuAction(`${RECENT}9`, false, recent)).toEqual({ do: "none" });
    expect(menuAction(`${PROFILE}p2`, false, recent)).toEqual({ do: "profile", id: "p2" });
  });
  it("leaves Quit and Minimize to the shell", () => {
    expect(menuAction(QUIT, false, recent)).toEqual({ do: "none" });
    expect(menuAction(MINIMIZE, false, recent)).toEqual({ do: "none" });
  });
});
