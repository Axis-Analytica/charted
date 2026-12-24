import type { ReactNode } from "react";
import { Button as AriaButton, Header, Menu as AriaMenu, MenuItem as AriaMenuItem, MenuSection, MenuTrigger, Popover, Separator, Tooltip, TooltipTrigger } from "react-aria-components";
import { Kbd } from "./Kbd";

export interface MenuEntry {
  id: string;
  label: string;
  icon?: ReactNode;
  shortcut?: string;
  disabled?: boolean;
  /** For something that is on or off: drawn with a tick, and said as one. */
  checked?: boolean;
  /** Its id among the commands people can hide (app/commands.ts); also counts its uses. */
  command?: string;
  run(): void;
}

export interface MenuGroup {
  /** Drawn above its items. */
  label?: string;
  items: MenuEntry[];
}

/** A `null` entry starts a new group. */
const split = (items: (MenuEntry | null)[]): MenuGroup[] =>
  items
    .reduce<MenuGroup[]>(
      (out, i) => {
        if (i) out[out.length - 1]!.items.push(i);
        else out.push({ items: [] });
        return out;
      },
      [{ items: [] }],
    )
    .filter((g) => g.items.length);

/** A button that opens a list of commands. `null` entries draw separators. `tooltip` is
 * for a trigger that is only an icon; `columns` lays a long list out in two. */
export function Menu({ label, trigger, items, groups, className, tooltip, columns, end, command, disabled }: { label: string; trigger: ReactNode; items?: (MenuEntry | null)[]; groups?: MenuGroup[]; className?: string; tooltip?: boolean; columns?: boolean; end?: boolean; command?: string; disabled?: boolean }) {
  const all = groups?.filter((g) => g.items.length) ?? split(items ?? []);
  const entries = all.flatMap((g) => g.items);
  const button = (
    <AriaButton className={className ?? "btn btn-ghost btn-sm menu-trigger"} aria-label={label} data-command={command} isDisabled={disabled}>
      {trigger}
    </AriaButton>
  );
  return (
    <MenuTrigger>
      {tooltip ? (
        <TooltipTrigger delay={500} closeDelay={0}>
          {button}
          <Tooltip className="tooltip" offset={6}>
            {label}
          </Tooltip>
        </TooltipTrigger>
      ) : (
        button
      )}
      <Popover className="menu-popover" placement={end ? "bottom end" : "bottom start"}>
        <AriaMenu
          className={`menu ${columns ? "is-columns" : ""}`}
          disabledKeys={entries.filter((i) => i.disabled).map((i) => i.id)}
          onAction={(key) => {
            const item = entries.find((i) => i.id === key);
            // Let the menu close before the command opens its own UI.
            if (item) setTimeout(() => item.run(), 0);
          }}
        >
          {all.flatMap((g, n) => {
            const ticks = g.items.every((i) => i.checked !== undefined);
            const drawn = g.items.map((i) => (
              <AriaMenuItem key={i.id} id={i.id} className="menu-item" textValue={i.label} shouldCloseOnSelect data-command={i.command}>
                {ticks && <span className="menu-tick" aria-hidden>{i.checked ? "✓" : ""}</span>}
                <span className="menu-icon">{i.icon}</span>
                <span className="menu-label">{i.label}</span>
                {i.shortcut && <Kbd keys={i.shortcut} />}
              </AriaMenuItem>
            ));
            const sep = n > 0 ? [<Separator key={`sep-${n}`} className="menu-sep" />] : [];
            if (!ticks && !g.label) return [...sep, ...drawn];
            return [
              ...sep,
              <MenuSection
                key={`group-${n}`}
                className="menu-section"
                aria-label={g.label ? undefined : label}
                {...(ticks ? { selectionMode: "multiple" as const, selectedKeys: g.items.filter((i) => i.checked).map((i) => i.id) } : {})}
              >
                {g.label ? <Header className="menu-heading">{g.label}</Header> : null}
                {drawn}
              </MenuSection>,
            ];
          })}
        </AriaMenu>
      </Popover>
    </MenuTrigger>
  );
}
