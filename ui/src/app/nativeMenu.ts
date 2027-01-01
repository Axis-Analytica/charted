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
import { VISUALS } from "../report/registry";
import { commandDef } from "./catalog";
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
  /** A registered command. Its name comes from the catalog (catalog.ts); its accelerator
   * and whether it is enabled from the registry. `page`: its key is the page's only, so
   * the menu gives it up while a text field has the keyboard. */
  const command = (id: string, o: { hide?: string; label?: string; checked?: boolean; off?: boolean; page?: boolean } = {}): MenuBarItem | null => {
    if (o.hide && input.hidden.includes(o.hide)) return null;
    const s = shortcuts.get(id);
    const def = commandDef(id);
    const label = o.label ?? def?.menu ?? def?.label ?? id;
    return { kind: "command", id, label: t(label), accelerator: s && !(o.page && input.typing) ? accelerator(s.keys) : null, enabled: !o.off && enabledNow(s), checked: o.checked ?? null };
  };
  const keyless = (id: string) => ({ ...(command(id) as Extract<MenuBarItem, { kind: "command" }>), accelerator: null });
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
  const paneItem = (pane: string) => command(`toolbar-pane-${pane}`, { hide: `pane-${pane}`, checked: input.panes.has(pane) });
  /** Something that is on or off, as its command says (off where it isn't registered). */
  const toggle = (id: string, hide?: string) => command(id, { hide, page: true, checked: !!shortcuts.get(id)?.pressed?.() });
  const viewItem = (id: string, view: MenuInput["view"]) => command(id, { checked: !!input.project && input.view === view });

  return {
    menus: [
      menu("menu:app", "charted", [
        // charted's own About, the same on every system: the system's panel would show the
        // notice about Power BI in English only.
        command("about"),
        // Not there at all in a build without updates.
        shortcuts.has("check-updates") ? command("check-updates") : null,
        SEPARATOR,
        command("settings"),
        command("ai-setup"),
        command("themes"),
        command("projects-folder"),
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
        command("new-project", { hide: "file-new" }),
        command("start-from-idea", { hide: "file-start-from-idea" }),
        command("start-from-schema", { hide: "file-start-from-schema" }),
        command("open"),
        command("open-file"),
        {
          kind: "submenu",
          id: "menu:recent",
          label: t("Open recent"),
          enabled: recent.length > 0,
          role: null,
          items: recent.map((r, i): MenuBarItem => ({ kind: "command", id: `${RECENT}${i}`, label: r.name, accelerator: null, enabled: r.exists, checked: null })),
        },
        command("samples", { hide: "file-samples" }),
        command("sample"),
        SEPARATOR,
        // The key always saves (and says so); the item, like the File menu's in the
        // window, is off when there is nothing to save.
        command("save", { off: !input.project?.dirty }),
        command("save-bundle", { hide: "file-save-bundle" }),
        SEPARATOR,
        command("get-data", { hide: "file-get-data" }),
        command("refresh", { hide: "file-refresh" }),
        command("query-apply"),
        command("query-discard"),
        SEPARATOR,
        command("import-pbip", { hide: "file-import-pbip" }),
        command("import-ossie", { hide: "file-import-ossie" }),
        SEPARATOR,
        command("export-pbip", { hide: "file-export-pbip" }),
        command("export-pbit", { hide: "file-export-pbit" }),
        command("export-ossie", { hide: "file-export-ossie" }),
        command("export-pdf", { hide: "file-export-pdf" }),
        command("visual-export"),
        SEPARATOR,
        // One item, one key (⌘W): the project when one is open, the window otherwise.
        command("close", { label: input.project ? msg("Close project") : msg("Close window") }),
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
        command("visual-duplicate"),
        SEPARATOR,
        command("format-copy"),
        command("format-paste"),
        SEPARATOR,
        menu("menu:page", t("Page"), [
          command("page-rename"),
          toggle("page-hide"),
          SEPARATOR,
          command("page-earlier"),
          command("page-later"),
          SEPARATOR,
          command("page-delete"),
        ]),
        SEPARATOR,
        command("find"),
        SEPARATOR,
        command("manage-roles"),
      ]),
      menu("menu:view", t("View"), [
        viewItem("report-view", "report"),
        viewItem("data-view", "data"),
        viewItem("model-view", "model"),
        viewItem("query-view", "query"),
        SEPARATOR,
        menu("menu:panes", t("Panes"), [
          paneItem("fields"),
          paneItem("visualizations"),
          paneItem("filters"),
          paneItem("bookmarks"),
          paneItem("selection"),
          paneItem("sync"),
          paneItem("agent"),
          command("reset-panes"),
        ]),
        menu("menu:layout", t("Layout"), [
          ...input.profiles.map((p): MenuBarItem => ({ kind: "command", id: `${PROFILE}${p.id}`, label: t(p.name), accelerator: null, enabled: true, checked: p.id === input.activeProfile })),
          SEPARATOR,
          command("layout-undo"),
          command("layout-redo"),
          command("layout-new"),
        ]),
        SEPARATOR,
        // One set of zoom items: the diagram's while the Model view is open.
        ...(input.view === "model"
          ? [command("model-zoom-in", { hide: "model-zoom" }), command("model-zoom-out", { hide: "model-zoom" }), command("model-fit", { hide: "model-fit" })]
          : [command("zoom-in"), command("zoom-out"), command("zoom-actual"), command("zoom-fit")]),
        // Without keys: in the menu these would act whatever the focus is, and the page
        // takes them first anyway.
        menu("menu:interface-size", t("Interface size"), [keyless("interface-larger"), keyless("interface-smaller"), keyless("interface-usual")]),
        SEPARATOR,
        toggle("toolbar-reading-view"),
        command("visual-focus"),
        command("visual-table"),
        command("visual-sql"),
        SEPARATOR,
        command("view-as"),
        command("stop-viewing"),
        SEPARATOR,
        toggle("stats"),
        toggle("props"),
        toggle("load-query"),
        SEPARATOR,
        command("model-arrange"),
        SEPARATOR,
        // The same command as in the app menu; a menu bar's ids are unique.
        alias(command("themes"), VIEW_THEMES),
        command("palette"),
        SEPARATOR,
        // The system's item (it works with the green button and the system's own
        // shortcut), but the wording is charted's to keep right: the menu toolkit turns
        // off the validation by which macOS would reword it.
        system("fullscreen", input.fullscreen ? msg("Exit full screen") : msg("Enter full screen")),
      ]),
      // What the toolbars add and arrange. Hiding a button there doesn't take it from here.
      menu("menu:insert", t("Insert"), [
        menu(
          "menu:new-visual",
          t("New visual"),
          VISUALS.map((v) => command(`add-visual-${v.type}`)),
        ),
        command("new-page"),
        SEPARATOR,
        command("new-measure", { page: true }),
        command("new-quick-measure"),
        command("new-column"),
        SEPARATOR,
        command("model-new-relationship"),
        command("model-date-table"),
      ]),
      menu("menu:arrange", t("Arrange"), [
        ...["left", "center", "right"].map((how) => command(`toolbar-align-${how}`)),
        SEPARATOR,
        ...["top", "middle", "bottom"].map((how) => command(`toolbar-align-${how}`)),
        SEPARATOR,
        command("toolbar-distribute-h"),
        command("toolbar-distribute-v"),
        SEPARATOR,
        command("toolbar-bring-front"),
        command("toolbar-send-back"),
        SEPARATOR,
        toggle("toolbar-format-painter"),
        toggle("toolbar-edit-interactions"),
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
          command("help"),
          command("docs", { hide: "file-docs" }),
          SEPARATOR,
          command("report-problem", { hide: "file-report-problem" }),
          command("discussions", { hide: "file-discussions" }),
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
