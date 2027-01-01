// The shortcut registry. Every binding is declared here once; the keyboard handler and
// the `?` overlay both read it, so the overlay can never drift from what is bound.
import { useEffect } from "react";
import { create } from "zustand";

export interface Shortcut {
  id: string;
  /** e.g. "Ctrl+Z", "Ctrl+Shift+Z", "?", "Q", "F6". */
  keys: string;
  /** A second binding for the same thing (Backspace for Delete, Ctrl+Y for redo). */
  also?: string;
  /** English label; translated when shown. */
  label: string;
  group: "General" | "Edit" | "File" | "View" | "Navigate";
  run(): void;
  /** When false the shortcut is listed but inactive. */
  enabled?: () => boolean;
  /** Whether it makes sense now, whatever has the keyboard: what a toolbar button goes
   * by. `enabled` can also ask where the focus is, which is about the key. */
  available?: () => boolean;
  /** Whether its key is for it now, where several commands share one and the focus decides.
   * Menus and the palette don't ask: there the command was chosen by name. */
  key?: () => boolean;
  /** For a command that turns something on and off: whether it is on. */
  pressed?: () => boolean;
  /** Fire even while typing in a text field. A global shortcut is taken before the
   * focused control sees the key (capture phase), so no input, dialog or editor can
   * swallow it; the others wait for the control to decline it (bubble phase). */
  global?: boolean;
}

interface Registry {
  shortcuts: Map<string, Shortcut>;
}

export const useShortcuts = create<Registry>(() => ({ shortcuts: new Map() }));

/** Registers shortcuts for the lifetime of the calling component. */
export function useShortcut(...items: Shortcut[]) {
  useEffect(() => {
    const map = new Map(useShortcuts.getState().shortcuts);
    for (const s of items) map.set(s.id, s);
    useShortcuts.setState({ shortcuts: map });
    return () => {
      const m = new Map(useShortcuts.getState().shortcuts);
      for (const s of items) if (m.get(s.id) === s) m.delete(s.id);
      useShortcuts.setState({ shortcuts: m });
    };
  });
}

export function eventKeys(e: Pick<KeyboardEvent, "ctrlKey" | "metaKey" | "altKey" | "shiftKey" | "key"> & { code?: string }): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  // On a Mac ⌥ turns a letter into another character (⌥⌘P arrives as "π"): with ⌘ held
  // the key that was pressed is what counts.
  const key = e.metaKey && e.altKey && /^(Key[A-Z]|Digit[0-9])$/.test(e.code ?? "") ? e.code!.slice(-1) : e.key;
  const printable = key.length === 1;
  // Shift is part of the character for printable symbols like "?".
  if (e.shiftKey && (!printable || /[a-z]/i.test(key))) parts.push("Shift");
  parts.push(printable ? key.toUpperCase() : key);
  return parts.join("+");
}

/** Whether the keyboard is in a text field or an editor, where keys are text first. */
export function isTyping(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || typeof el.closest !== "function") return false;
  return el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) || !!el.closest(".monaco-editor");
}

const bound = (s: Shortcut, keys: string) => [s.keys, s.also].some((k) => !!k && k.toUpperCase() === keys.toUpperCase()) && (!s.key || s.key());

/** The shortcut `keys` runs now, if any. With `typing`, only the global ones. */
export function shortcutFor(keys: string, typing: boolean, shortcuts: Iterable<Shortcut> = useShortcuts.getState().shortcuts.values()): Shortcut | null {
  for (const s of shortcuts) {
    if (!bound(s, keys)) continue;
    if (typing && !s.global) continue;
    if (s.enabled && !s.enabled()) continue;
    return s;
  }
  return null;
}

/** Runs what `keys` is bound to (a menu item or a clipboard event standing in for the
 * key press). Returns whether anything ran. */
export function runKeys(keys: string, typing = isTyping(document.activeElement)): boolean {
  const s = shortcutFor(keys, typing);
  s?.run();
  return !!s;
}

/** Runs a command by its id, if it is registered and enabled. */
export function runCommand(id: string): boolean {
  const s = useShortcuts.getState().shortcuts.get(id);
  if (!s || (s.enabled && !s.enabled())) return false;
  s.run();
  return true;
}

/** What a key press does, by the phase it is seen in. Global shortcuts are decided while
 * the event travels down to the focused control: a control that stops the key from
 * bubbling (most text inputs here do, and the DAX editor) cannot keep Ctrl+Q, Ctrl+W or
 * Ctrl+S from the app. Everything else is decided on the way back up, after the control
 * has had its say. */
export function keyAction(phase: "capture" | "bubble", keys: string, typing: boolean, handled: boolean, shortcuts: Iterable<Shortcut>): Shortcut | null {
  if (phase === "bubble" && (handled || typing)) return null;
  for (const s of shortcuts) {
    if (!!s.global !== (phase === "capture")) continue;
    if (!bound(s, keys)) continue;
    if (s.enabled && !s.enabled()) continue;
    return s;
  }
  return null;
}

export function installShortcutHandler(): () => void {
  const on = (phase: "capture" | "bubble") => (e: KeyboardEvent) => {
    // Keys that compose a character (an input method) are text.
    if (e.isComposing) return;
    const s = keyAction(phase, eventKeys(e), isTyping(e.target), e.defaultPrevented, useShortcuts.getState().shortcuts.values());
    if (!s) return;
    // One owner per key: nothing else acts on it, neither the control nor (in the
    // desktop app) a native menu item with the same accelerator.
    e.preventDefault();
    if (phase === "capture") e.stopPropagation();
    s.run();
  };
  const capture = on("capture");
  const bubble = on("bubble");
  window.addEventListener("keydown", capture, true);
  window.addEventListener("keydown", bubble);
  return () => {
    window.removeEventListener("keydown", capture, true);
    window.removeEventListener("keydown", bubble);
  };
}
