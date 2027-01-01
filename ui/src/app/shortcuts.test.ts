import { describe, expect, it } from "vitest";
import { eventKeys, keyAction, type Shortcut, shortcutFor } from "./shortcuts";

const ran: string[] = [];
const shortcut = (id: string, keys: string, o: Partial<Shortcut> = {}): Shortcut => ({ id, keys, label: id, group: "General", run: () => void ran.push(id), ...o });
const SHORTCUTS = [
  shortcut("quit", "Ctrl+Q", { global: true }),
  shortcut("save", "Ctrl+S", { global: true, enabled: () => saveEnabled }),
  shortcut("undo", "Ctrl+Z"),
  shortcut("redo", "Ctrl+Shift+Z", { also: "Ctrl+Y" }),
  shortcut("delete", "Delete", { also: "Backspace" }),
  shortcut("themes", "", { global: true }),
];
let saveEnabled = true;
const id = (s: Shortcut | null) => s?.id ?? null;

describe("which phase a key is decided in", () => {
  it("takes global shortcuts on the way down, whatever has the keyboard", () => {
    // In a text field, and before the field could stop the key or call it handled.
    expect(id(keyAction("capture", "Ctrl+Q", true, false, SHORTCUTS))).toBe("quit");
    expect(id(keyAction("capture", "Ctrl+S", true, false, SHORTCUTS))).toBe("save");
    expect(id(keyAction("capture", "Ctrl+Q", false, false, SHORTCUTS))).toBe("quit");
    // Not a second time on the way back up.
    expect(keyAction("bubble", "Ctrl+Q", false, false, SHORTCUTS)).toBeNull();
  });
  it("leaves the other keys to the control first", () => {
    expect(keyAction("capture", "Ctrl+Z", false, false, SHORTCUTS)).toBeNull();
    expect(id(keyAction("bubble", "Ctrl+Z", false, false, SHORTCUTS))).toBe("undo");
    // Typing: Ctrl+Z and Backspace belong to the text.
    expect(keyAction("bubble", "Ctrl+Z", true, false, SHORTCUTS)).toBeNull();
    expect(keyAction("bubble", "Backspace", true, false, SHORTCUTS)).toBeNull();
    // A control that handled the key keeps it.
    expect(keyAction("bubble", "Delete", false, true, SHORTCUTS)).toBeNull();
  });
  it("matches a second binding, ignores case, and skips what is disabled or unbound", () => {
    expect(id(keyAction("bubble", "Ctrl+Y", false, false, SHORTCUTS))).toBe("redo");
    expect(id(keyAction("bubble", "ctrl+shift+z", false, false, SHORTCUTS))).toBe("redo");
    saveEnabled = false;
    expect(keyAction("capture", "Ctrl+S", false, false, SHORTCUTS)).toBeNull();
    saveEnabled = true;
    // A command without keys is never run by a key (an empty binding matches nothing).
    expect(keyAction("capture", "", false, false, SHORTCUTS)).toBeNull();
  });
});

describe("what a key is bound to", () => {
  it("only global shortcuts while typing", () => {
    expect(id(shortcutFor("Ctrl+Z", false, SHORTCUTS))).toBe("undo");
    expect(shortcutFor("Ctrl+Z", true, SHORTCUTS)).toBeNull();
    expect(id(shortcutFor("Ctrl+Q", true, SHORTCUTS))).toBe("quit");
  });
  it("reads ⌘ as Ctrl and keeps Shift out of symbols", () => {
    const key = (key: string, mods: Partial<Record<"ctrlKey" | "metaKey" | "altKey" | "shiftKey", boolean>> = {}) => eventKeys({ ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, key, ...mods });
    expect(key("q", { metaKey: true })).toBe("Ctrl+Q");
    expect(key("Z", { ctrlKey: true, shiftKey: true })).toBe("Ctrl+Shift+Z");
    expect(key("?", { shiftKey: true })).toBe("?");
    expect(key("F6", { shiftKey: true })).toBe("Shift+F6");
    expect(key("ArrowRight", { ctrlKey: true, altKey: true })).toBe("Ctrl+Alt+ArrowRight");
    // ⌥ on a Mac composes another character; with ⌘ held the physical key is read.
    expect(eventKeys({ ctrlKey: false, metaKey: true, altKey: true, shiftKey: false, key: "π", code: "KeyP" })).toBe("Ctrl+Alt+P");
    // AltGr (Ctrl+Alt on Windows) keeps the character it types.
    expect(eventKeys({ ctrlKey: true, metaKey: false, altKey: true, shiftKey: false, key: "ć", code: "KeyC" })).toBe("Ctrl+Alt+Ć");
  });
});

describe("one key for several commands", () => {
  let on = "page";
  const keys = [
    shortcut("interface-larger", "Ctrl+=", { also: "Ctrl++", global: true, key: () => on === "interface" }),
    shortcut("zoom-in", "Ctrl+=", { also: "Ctrl++", global: true, key: () => on === "page", enabled: () => room }),
    shortcut("model-zoom-in", "Ctrl+=", { key: () => on === "model" }),
  ];
  let room = true;
  const press = () => (["capture", "bubble"] as const).map((p) => id(keyAction(p, "Ctrl+=", false, false, keys))).find(Boolean) ?? null;
  it("is for what the keyboard is on", () => {
    for (const [where, ran] of [["page", "zoom-in"], ["interface", "interface-larger"], ["model", "model-zoom-in"]] as const) {
      on = where;
      expect(press()).toBe(ran);
    }
    expect(id(shortcutFor("Ctrl++", true, keys))).toBeNull();
    on = "interface";
    expect(id(shortcutFor("Ctrl++", true, keys))).toBe("interface-larger");
  });
  it("doesn't go to another command when its own can't do more", () => {
    on = "page";
    room = false;
    expect(press()).toBeNull();
    room = true;
  });
});
