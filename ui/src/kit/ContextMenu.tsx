// A menu opened at the pointer (right-click), or under the focused item (Shift+F10 or
// the Menu key). Arrow keys move, Enter runs, Escape or a click elsewhere closes.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check } from "lucide-react";
import { keyLabel } from "./Kbd";
import type { MenuEntry, MenuGroup } from "./Menu";

/** An item, items under a heading, or a separator (`null`). */
export type ContextMenuItem = MenuEntry | MenuGroup | null;

export interface ContextMenuState {
  x: number;
  y: number;
  label: string;
  items: ContextMenuItem[];
}

const isGroup = (i: MenuEntry | MenuGroup): i is MenuGroup => "items" in i;

/** Without separators that would be doubled or at an end. */
export function tidyMenu(items: ContextMenuItem[]): ContextMenuItem[] {
  const out: ContextMenuItem[] = [];
  for (const i of items) if (i || (out.length && out[out.length - 1])) out.push(i);
  while (out.length && !out[out.length - 1]) out.pop();
  return out;
}

const ITEM = "[role^=menuitem]:not(:disabled)";

export function ContextMenu({ menu, onClose }: { menu: ContextMenuState; onClose(): void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: menu.x, top: menu.y });
  // Kept on screen.
  useLayoutEffect(() => {
    const r = ref.current?.getBoundingClientRect();
    if (r) setPos({ left: Math.max(4, Math.min(menu.x, window.innerWidth - r.width - 4)), top: Math.max(4, Math.min(menu.y, window.innerHeight - r.height - 4)) });
  }, [menu.x, menu.y]);
  useEffect(() => {
    const back = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLElement>(ITEM)?.focus({ preventScroll: true });
    const close = (e: Event) => !ref.current?.contains(e.target as Node) && onClose();
    window.addEventListener("mousedown", close, true);
    return () => {
      window.removeEventListener("mousedown", close, true);
      if (back?.isConnected) back.focus({ preventScroll: true });
    };
  }, [onClose]);
  const move = (by: number | "first" | "last") => {
    const items = [...(ref.current?.querySelectorAll<HTMLElement>(ITEM) ?? [])];
    if (!items.length) return;
    const i = items.indexOf(document.activeElement as HTMLElement);
    items[by === "first" ? 0 : by === "last" ? items.length - 1 : (i + by + items.length) % items.length]?.focus();
  };
  const entry = (i: MenuEntry) => (
    <button
      key={i.id}
      type="button"
      role={i.checked === undefined ? "menuitem" : "menuitemcheckbox"}
      aria-checked={i.checked}
      disabled={i.disabled}
      onClick={() => {
        onClose();
        // Let the menu close before the command opens its own UI.
        setTimeout(() => i.run(), 0);
      }}
    >
      {i.checked ? <Check size={14} /> : i.icon}
      <span className="menu-label">{i.label}</span>
      {i.shortcut && <kbd className="context-menu-key" dir="ltr">{keyLabel(i.shortcut)}</kbd>}
    </button>
  );
  // On the body: a menu in the report page would be zoomed, and placed, with the page.
  return createPortal(
    <div
      ref={ref}
      className="visual-menu context-menu"
      role="menu"
      aria-label={menu.label}
      style={{ left: pos.left, top: pos.top }}
      // React passes these on to what opened the menu, wherever the menu is drawn.
      onPointerDown={(e) => e.stopPropagation()}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      onKeyDown={(e) => {
        if (e.key === "ArrowDown") move(1);
        else if (e.key === "ArrowUp") move(-1);
        else if (e.key === "Home") move("first");
        else if (e.key === "End") move("last");
        else if (e.key === "Escape" || e.key === "Tab") onClose();
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      {tidyMenu(menu.items).map((i, n) =>
        !i ? (
          <div key={`sep-${n}`} className="menu-sep" role="separator" />
        ) : isGroup(i) ? (
          <div key={`group-${n}`} role="group" aria-label={i.label} className="context-menu-group">
            <div className="visual-menu-label">{i.label}</div>
            {i.items.map(entry)}
          </div>
        ) : (
          entry(i)
        ),
      )}
    </div>,
    document.body,
  );
}
