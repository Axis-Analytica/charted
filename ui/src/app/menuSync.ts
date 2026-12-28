// Keeps the native menu bar (macOS) in step with the app, and runs the item that was
// chosen. The bar is rebuilt as data whenever something it could depend on changed (the
// app's state, the command registry, the language, where the keyboard is) and sent to
// the shell only when it differs from the one last sent; the shell then changes labels
// and states in place (crates/core/src/shell.rs), so there is no flicker.
import { transport } from "../bridge";
import { focusedEditor } from "../dax/focused";
import { t, useLanguage } from "../i18n";
import { useApp } from "../state/app";
import { useReport } from "../state/report";
import { paneInView, useColumn } from "./layout";
import { activeLayout, PANE_IDS, paneOf } from "./layoutModel";
import { buildMenuBar, type MenuInput, menuAction } from "./nativeMenu";
import { openPath } from "./projects";
import { isTyping, runCommand, runKeys, shortcutFor, useShortcuts } from "./shortcuts";

/** Whether the window is in full screen, as the shell last said. */
let fullscreen = false;

/** Whether the text field or editor the keyboard is in has typing to redo; null when
 * that can't be found out. */
export function textRedo(): boolean | null {
  try {
    const editor = focusedEditor();
    if (editor) return editor.getModel?.()?.canRedo() ?? null;
    return typeof document.queryCommandEnabled === "function" ? document.queryCommandEnabled("redo") : null;
  } catch {
    return null;
  }
}

/** What the bar is built from, as the app is now. */
export function menuInput(): MenuInput {
  const state = useApp.getState().state;
  const layout = activeLayout(state?.workspace);
  const typing = isTyping(document.activeElement);
  const report = useReport.getState().view === "report" || layout.split?.view === "report";
  return {
    t,
    shortcuts: useShortcuts.getState().shortcuts,
    hidden: layout.hidden,
    project: state?.project ?? null,
    recent: state?.recent ?? [],
    view: useReport.getState().view,
    profiles: state?.workspace?.profiles ?? [],
    activeProfile: state?.workspace?.active ?? null,
    // Without a report on screen the Agent pane stands alone, never behind a tab.
    panes: new Set(PANE_IDS.filter((p) => (p === "agent" && !report ? paneOf(layout, p).place !== "hidden" : paneInView(layout, p)))),
    typing,
    textRedo: typing ? textRedo() : null,
    fullscreen,
  };
}

/** Undo, Redo and Delete on the text being typed: the DAX editor's own, or the web
 * view's for a plain field. */
function textCommand(command: "undo" | "redo" | "delete") {
  const editor = focusedEditor();
  if (editor) editor.trigger("menu", command === "delete" ? "deleteLeft" : command, null);
  else document.execCommand(command);
}

/** Runs the menu item `id`. */
export function runMenuItem(id: string) {
  const action = menuAction(id, isTyping(document.activeElement), useApp.getState().state?.recent ?? []);
  if (action.do === "command") runCommand(action.id);
  else if (action.do === "keys") runKeys(action.keys, false);
  else if (action.do === "text") textCommand(action.command);
  else if (action.do === "recent") openPath(action.path);
  else if (action.do === "profile") void useApp.getState().rpc({ type: "switchProfile", profile: action.id });
}

/** Edit > Cut, Copy and Paste are the system's items: they act on the text field or the
 * editor that has the keyboard. Chosen with the keyboard on the canvas instead, the web
 * view raises the same clipboard events, and these hand them to the app's own commands
 * for those keys (copy the selected visuals, the selected cells). A key press never
 * gets here: the page takes it first and the system's item is not run. */
function bridgeClipboard(): () => void {
  const keys = { copy: "Ctrl+C", cut: "Ctrl+X", paste: "Ctrl+V" } as const;
  const offs: (() => void)[] = [];
  for (const [type, combo] of Object.entries(keys)) {
    // WebKit asks with a "before" event whether the menu item should be enabled.
    const before = (e: Event) => {
      if (!isTyping(document.activeElement) && shortcutFor(combo, false)) e.preventDefault();
    };
    const on = (e: Event) => {
      if (isTyping(document.activeElement) || !runKeys(combo, false)) return;
      e.preventDefault();
    };
    document.addEventListener(`before${type}`, before);
    document.addEventListener(type, on);
    offs.push(() => document.removeEventListener(`before${type}`, before), () => document.removeEventListener(type, on));
  }
  return () => offs.forEach((off) => off());
}

/** Starts sending the menu bar to the shell, where there is a native one. */
export function installNativeMenu(): () => void {
  const { setMenu, onMenu } = transport;
  if (!setMenu || !onMenu) return () => {};
  let sent = "";
  let timer: ReturnType<typeof setTimeout> | null = null;
  const sync = () => {
    timer = null;
    const bar = buildMenuBar(menuInput());
    const json = JSON.stringify(bar);
    if (json === sent) return;
    sent = json;
    // A bar the shell couldn't draw is sent again with the next change.
    setMenu(bar).catch(() => (sent = ""));
  };
  // Many changes arrive together (a commit re-renders every view): one bar for all.
  const queue = () => {
    timer ??= setTimeout(sync, 30);
  };
  const offs = [
    useApp.subscribe(queue),
    useShortcuts.subscribe(queue),
    useReport.subscribe(queue),
    useLanguage.subscribe(queue),
    useColumn.subscribe(queue),
    // An item that was chosen may change what the next one can do without anything
    // else saying so: Undo in a text field gives Redo something to redo, and no keyup
    // follows a key pressed with ⌘ held.
    onMenu((id) => {
      runMenuItem(id);
      queue();
    }),
    bridgeClipboard(),
    transport.onFullscreen?.((on) => {
      fullscreen = on;
      queue();
    }) ?? (() => {}),
  ];
  // What is enabled also follows the focus, the selection and the typing, which no
  // store holds.
  const events = ["focusin", "focusout", "pointerup", "keyup", "input"] as const;
  for (const e of events) window.addEventListener(e, queue, true);
  queue();
  return () => {
    for (const off of offs) off();
    for (const e of events) window.removeEventListener(e, queue, true);
    if (timer) clearTimeout(timer);
  };
}
