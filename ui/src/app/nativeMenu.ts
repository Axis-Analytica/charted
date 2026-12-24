// The native menu bar (macOS), as data. It is built here, from the command registry
// (shortcuts.ts), because everything a menu has to follow lives in the UI: which
// commands exist in the view that is open, whether each is enabled, the labels in the
// user's language, the commands a layout profile hides. The shell only draws what it is
// sent (crates/core/src/shell.rs, src-tauri/src/menu.rs) and sends back the id of the
// item that was chosen; `menuAction` says what that id does.
//
// Who owns a key: the page. A key press reaches the page first, and a shortcut that runs
// there ends the event (shortcuts.ts), so the menu item with the same accelerator never
// fires as well. The accelerators shown are read from the registry, so they are the keys
// the page handles. A menu item's own accelerator only acts on a key the page left
// alone: Undo and Redo in a text field (the item then undoes the typing), a command
// whose shortcut is not for text fields, and Cut, Copy, Paste and Select All, which are
// the system's items so that they work in every text field and in the editor.
import type { MenuBar } from "../bridge/generated/MenuBar";
import type { MenuBarItem } from "../bridge/generated/MenuBarItem";
import type { SystemItem } from "../bridge/generated/SystemItem";
import { msg } from "../i18n";
import type { Shortcut } from "./shortcuts";

/** What the menu bar is built from. */
export interface MenuInput {
  t(text: string, ...args: (string | number)[]): string;
  shortcuts: ReadonlyMap<string, Shortcut>;
  /** The commands the layout profile hides (app/commands.ts). */
  hidden: readonly string[];
  project: { name: string; dirty: boolean; undoLabel: string | null; redoLabel: string | null } | null;
  recent: readonly { name: string; path: string; exists: boolean }[];
  view: "report" | "data" | "model" | "query";
  profiles: readonly { id: string; name: string }[];
  activeProfile: string | null;
  /** The report's panes that are shown, by id ("fields", "filters"…). */
  panes: ReadonlySet<string>;
  /** The keyboard is in a text field or the editor. */
  typing: boolean;
  /** While typing: whether the field has typing to redo. Null when the web view can't
   * say; Redo then stays enabled, as a Redo that is wrongly off would also turn off
   * its key in the field (the item's accelerator is what redoes there). */
  textRedo: boolean | null;
  /** The window is in full screen. */
  fullscreen: boolean;
}

/** Ids of items that are not a registered command's id. */
export const QUIT = "quit";
export const MINIMIZE = "window-minimize";
export const UNDO = "edit:undo";
export const REDO = "edit:redo";
export const DELETE = "edit:delete";
export const VIEW_THEMES = "view:themes";
export const RECENT = "recent:";
export const PROFILE = "profile:";

/** At most this many projects under Open recent. */
const RECENT_MAX = 10;

const NAMED_KEYS: Record<string, string> = { Enter: "Enter", ArrowLeft: "ArrowLeft", ArrowRight: "ArrowRight", ArrowUp: "ArrowUp", ArrowDown: "ArrowDown", ",": "Comma", ".": "Period", "/": "Slash", "=": "Equal", "-": "Minus" };

/** A shortcut as the menu toolkit reads accelerators: "Ctrl+Shift+Z" is
 * "CmdOrCtrl+Shift+Z". Null for keys that must stay text in a text field: a menu's
 * accelerator acts everywhere, so only keys with Ctrl (⌘ on a Mac) and the function
 * keys get one ("?", Delete and the arrows don't). */
export function accelerator(keys: string): string | null {
  const parts = keys.split("+");
  const key = parts.pop();
  if (!key) return null;
  const fn = /^F([1-9]|1[0-2])$/.test(key);
  if (!fn && !parts.includes("Ctrl")) return null;
  const name = fn || /^[A-Z0-9]$/.test(key) ? key : NAMED_KEYS[key];
  if (!name || parts.some((m) => !["Ctrl", "Alt", "Shift"].includes(m))) return null;
  return [...parts.map((m) => (m === "Ctrl" ? "CmdOrCtrl" : m)), name].join("+");
}

const SEPARATOR: MenuBarItem = { kind: "separator" };

/** Drops separators that would be doubled or at an end (after hidden items went). */
function tidy(items: (MenuBarItem | null)[]): MenuBarItem[] {
  const out: MenuBarItem[] = [];
  for (const i of items) {
    if (!i) continue;
    if (i.kind === "separator" && (!out.length || out[out.length - 1]!.kind === "separator")) continue;
    out.push(i);
  }
  while (out.length && out[out.length - 1]!.kind === "separator") out.pop();
  return out;
}

const alias = (item: MenuBarItem | null, id: string): MenuBarItem | null => (item?.kind === "command" ? { ...item, id } : item);

export function buildMenuBar(input: MenuInput): MenuBar {
  const { t, shortcuts, typing } = input;
  const enabledNow = (s: Shortcut | undefined) => !!s && (!s.enabled || s.enabled());
  /** A registered command. Its accelerator and whether it is enabled come from the
   * registry; a command the open view doesn't register is shown disabled. `hide` is its
   * id among the commands a layout can hide. */
  const command = (id: string, label: string, o: { hide?: string; checked?: boolean; off?: boolean } = {}): MenuBarItem | null => {
    if (o.hide && input.hidden.includes(o.hide)) return null;
    const s = shortcuts.get(id);
    return { kind: "command", id, label: t(label), accelerator: s ? accelerator(s.keys) : null, enabled: !o.off && enabledNow(s), checked: o.checked ?? null };
  };
  const system = (role: SystemItem, label: string, ...args: string[]): MenuBarItem => ({ kind: "system", role, label: t(label, ...args) });
  const menu = (id: string, label: string, items: (MenuBarItem | null)[], role: "window" | "help" | null = null): MenuBarItem => ({ kind: "submenu", id, label, enabled: true, role, items: tidy(items) });
  /** The first enabled command bound to `keys` outside a text field. */
  const boundTo = (keys: string) => [...shortcuts.values()].find((s) => [s.keys, s.also].includes(keys) && enabledNow(s));

  // Undo and Redo: in a text field they undo the typing; in the query editor its draft;
  // otherwise the project's last change, which the label names. In a text field Undo is
  // always on (it costs nothing when there is nothing to undo, and its key must work);
  // Redo is on when the field has something to redo, or can't say.
  const history = (id: string, keys: string, plain: string, named: string, last: string | null | undefined): MenuBarItem => {
    const s = boundTo(keys);
    const label = typing || !last || !s || s.id.startsWith("query-") ? t(plain) : t(named, t(last));
    const enabled = typing ? id !== REDO || input.textRedo !== false : !!s;
    return { kind: "command", id, label, accelerator: accelerator(keys), enabled, checked: null };
  };

  const recent = input.recent.slice(0, RECENT_MAX);
  // The report toolbar's pane buttons, as the registry lists them (ReportView.tsx).
  const paneItem = (pane: string, label: string) => command(`toolbar-pane-${pane}`, label, { hide: `pane-${pane}`, checked: input.panes.has(pane) });
  const viewItem = (id: string, label: string, view: MenuInput["view"]) => command(id, label, { checked: !!input.project && input.view === view });

  return {
    menus: [
      menu("menu:app", "charted", [
        system("about", msg("About %1"), "charted"),
        SEPARATOR,
        command("ai-setup", msg("AI setup…")),
        command("themes", msg("Themes…")),
        SEPARATOR,
        system("services", msg("Services")),
        SEPARATOR,
        system("hide", msg("Hide %1"), "charted"),
        system("hideOthers", msg("Hide others")),
        system("showAll", msg("Show all")),
        SEPARATOR,
        // The shell runs this one through its quit guard; it is never the system's own
        // Quit item, which would exit without asking about unsaved changes.
        { kind: "command", id: QUIT, label: t("Quit %1", "charted"), accelerator: "CmdOrCtrl+Q", enabled: true, checked: null },
      ]),
      menu("menu:file", t("File"), [
        command("new-project", msg("New project…"), { hide: "file-new" }),
        command("open", msg("Open project…")),
        command("open-file", msg("Open a bundle or Power BI project…")),
        {
          kind: "submenu",
          id: "menu:recent",
          label: t("Open recent"),
          enabled: recent.length > 0,
          role: null,
          items: recent.map((r, i): MenuBarItem => ({ kind: "command", id: `${RECENT}${i}`, label: r.name, accelerator: null, enabled: r.exists, checked: null })),
        },
        command("sample", msg("Open the sample project")),
        SEPARATOR,
        // The key always saves (and says so); the item, like the File menu's in the
        // window, is off when there is nothing to save.
        command("save", msg("Save"), { off: !input.project?.dirty }),
        command("save-bundle", msg("Save as bundle…"), { hide: "file-save-bundle" }),
        SEPARATOR,
        command("get-data", msg("Get data…"), { hide: "file-get-data" }),
        command("import-pbip", msg("Import Power BI project…"), { hide: "file-import-pbip" }),
        command("import-ossie", msg("Import Apache Ossie model…"), { hide: "file-import-ossie" }),
        SEPARATOR,
        command("export-pbip", msg("Export Power BI project…"), { hide: "file-export-pbip" }),
        command("export-ossie", msg("Export Apache Ossie model…"), { hide: "file-export-ossie" }),
        command("export-pdf", msg("Export to PDF…"), { hide: "file-export-pdf" }),
        SEPARATOR,
        // One item, one key (⌘W): the project when one is open, the window otherwise.
        command("close", input.project ? msg("Close project") : msg("Close window")),
      ]),
      menu("menu:edit", t("Edit"), [
        history(UNDO, "Ctrl+Z", msg("Undo"), msg("Undo %1"), input.project?.undoLabel),
        history(REDO, "Ctrl+Shift+Z", msg("Redo"), msg("Redo %1"), input.project?.redoLabel),
        SEPARATOR,
        system("cut", msg("Cut")),
        system("copy", msg("Copy")),
        system("paste", msg("Paste")),
        system("selectAll", msg("Select all")),
        SEPARATOR,
        // No accelerator: Delete and Backspace are text keys in a text field.
        { kind: "command", id: DELETE, label: t("Delete"), accelerator: null, enabled: typing || !!boundTo("Delete"), checked: null },
        command("visual-duplicate", msg("Duplicate")),
        SEPARATOR,
        command("find", msg("Find in table")),
      ]),
      menu("menu:view", t("View"), [
        viewItem("report-view", msg("Report view"), "report"),
        viewItem("data-view", msg("Data view"), "data"),
        viewItem("model-view", msg("Model view"), "model"),
        viewItem("query-view", msg("Transform data"), "query"),
        SEPARATOR,
        menu("menu:panes", t("Panes"), [
          paneItem("fields", msg("Fields pane")),
          paneItem("visualizations", msg("Visualizations pane")),
          paneItem("filters", msg("Filters pane")),
          paneItem("bookmarks", msg("Bookmarks pane")),
          paneItem("selection", msg("Selection pane")),
          paneItem("sync", msg("Sync slicers pane")),
          paneItem("agent", msg("Agent pane")),
        ]),
        menu("menu:layout", t("Layout"), [
          ...input.profiles.map((p): MenuBarItem => ({ kind: "command", id: `${PROFILE}${p.id}`, label: t(p.name), accelerator: null, enabled: true, checked: p.id === input.activeProfile })),
          SEPARATOR,
          command("layout-undo", msg("Undo layout change")),
          command("layout-redo", msg("Redo layout change")),
          command("layout-new", msg("New layout profile…")),
        ]),
        SEPARATOR,
        command("model-zoom-in", msg("Zoom in"), { hide: "model-zoom" }),
        command("model-zoom-out", msg("Zoom out"), { hide: "model-zoom" }),
        command("model-fit", msg("Fit diagram"), { hide: "model-fit" }),
        SEPARATOR,
        // The same command as in the app menu; a menu bar's ids are unique.
        alias(command("themes", msg("Themes…")), VIEW_THEMES),
        command("palette", msg("Command palette")),
        SEPARATOR,
        // The system's item (it works with the green button and the system's own
        // shortcut), but the wording is charted's to keep right: the menu toolkit turns
        // off the validation by which macOS would reword it.
        system("fullscreen", input.fullscreen ? msg("Exit full screen") : msg("Enter full screen")),
      ]),
      menu(
        "menu:window",
        t("Window"),
        [
          // charted's own item, without ⌘M: that key is New measure, and the system's
          // Minimize item would take it whenever the page left it alone.
          { kind: "command", id: MINIMIZE, label: t("Minimize"), accelerator: null, enabled: true, checked: null },
          system("zoom", msg("Zoom")),
          SEPARATOR,
          system("bringAllToFront", msg("Bring all to front")),
        ],
        "window",
      ),
      menu(
        "menu:help",
        t("Help"),
        [
          command("help", msg("Keyboard shortcuts")),
          command("docs", msg("Documentation"), { hide: "file-docs" }),
          SEPARATOR,
          command("report-problem", msg("Report a problem…"), { hide: "file-report-problem" }),
          command("discussions", msg("Ideas and questions…"), { hide: "file-discussions" }),
        ],
        "help",
      ),
    ],
  };
}

/** What choosing a menu item does. */
export type MenuAction =
  /** Run the registered command with this id. */
  | { do: "command"; id: string }
  /** Run what these keys are bound to outside a text field (the report's undo, the selected visual's delete…). */
  | { do: "keys"; keys: string }
  /** Do it to the text being typed (`document.execCommand`, or the editor's own). */
  | { do: "text"; command: "undo" | "redo" | "delete" }
  | { do: "recent"; path: string }
  | { do: "profile"; id: string }
  | { do: "none" };

const TEXT: Record<string, { command: "undo" | "redo" | "delete"; keys: string }> = {
  [UNDO]: { command: "undo", keys: "Ctrl+Z" },
  [REDO]: { command: "redo", keys: "Ctrl+Shift+Z" },
  [DELETE]: { command: "delete", keys: "Delete" },
};

/** What the item `id` does now. `typing`: the keyboard is in a text field or the
 * editor, where Undo, Redo and Delete act on the text. */
export function menuAction(id: string, typing: boolean, recent: readonly { path: string }[]): MenuAction {
  const text = TEXT[id];
  if (text) return typing ? { do: "text", command: text.command } : { do: "keys", keys: text.keys };
  if (id.startsWith(RECENT)) {
    const path = recent[Number(id.slice(RECENT.length))]?.path;
    return path ? { do: "recent", path } : { do: "none" };
  }
  if (id.startsWith(PROFILE)) return { do: "profile", id: id.slice(PROFILE.length) };
  if (id === VIEW_THEMES) return { do: "command", id: "themes" };
  // The shell carries these two out itself and never sends them.
  if (id === QUIT || id === MINIMIZE) return { do: "none" };
  return { do: "command", id };
}
