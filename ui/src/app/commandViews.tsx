// Drawing a command: its button and its menu entry, from the catalog (what it is called)
// and the registry (what it does now). A command the open view doesn't have is disabled.
import type { ReactNode } from "react";
import { Button as AriaButton, Tooltip, TooltipTrigger } from "react-aria-components";
import { useT } from "../i18n";
import { Kbd } from "../kit/Kbd";
import type { MenuEntry } from "../kit/Menu";
import { Spinner } from "../kit/misc";
import { commandDef, plain } from "./catalog";
import { type Shortcut, useShortcuts } from "./shortcuts";

type T = (text: string, ...args: (string | number)[]) => string;
type Registered = ReadonlyMap<string, Shortcut>;

const usable = (s: Shortcut | undefined) => !!s && (s.available ?? s.enabled ?? (() => true))();

/** The commands as registered now. Re-renders with them, so a component that registers
 * commands must not use this itself (it would render forever). */
export const useCommands = () => useShortcuts((s) => s.shortcuts);

/** A command as a menu lists it. */
export function commandEntry(id: string, commands: Registered, t: T, o: { label?: string; disabled?: boolean } = {}): MenuEntry {
  const def = commandDef(id)!;
  const s = commands.get(id);
  const Icon = def.icon;
  return {
    id,
    label: o.label ?? t(def.menu ?? def.label),
    icon: Icon && <Icon size={14} />,
    shortcut: def.keys || undefined,
    disabled: o.disabled || !usable(s),
    ...(s?.pressed ? { checked: s.pressed() } : {}),
    command: def.hide,
    run: () => s?.run(),
  };
}

/** A command's button. With `text` its short name is drawn; the tooltip has the full
 * name and the key when they say more than the button does. */
export function CommandButton({ id, text, label, disabled, hide, busy }: { id: string; text?: boolean; label?: string; disabled?: boolean; hide?: string; busy?: string }) {
  const { t } = useT();
  const s = useShortcuts((r) => r.shortcuts.get(id));
  const def = commandDef(id)!;
  const Icon = def.icon;
  // The same button, so that the focus stays where it is.
  if (busy) return <ToolButton name={busy} text={busy} icon={<Spinner size={13} />} command={hide ?? def.hide} onPress={() => {}} />;
  const full = label ?? plain(t(s?.label ?? def.label));
  const short = def.short ? t(def.short) : full;
  // What is drawn must be in the name, so that saying it to voice control works.
  const name = full.toLowerCase().includes(short.toLowerCase()) ? full : short;
  const keys = id === "toolbar-pane-agent" ? "Ctrl+I" : def.keys;
  return (
    <ToolButton name={name} text={text ? short : undefined} icon={Icon && <Icon size={15} />} keys={keys} pressed={s?.pressed?.()} disabled={disabled || !usable(s)} command={hide ?? def.hide} onPress={() => s?.run()} />
  );
}

export function ToolButton({ name, text, icon, keys, pressed, disabled, command, onPress }: { name: string; text?: string; icon?: ReactNode; keys?: string; pressed?: boolean; disabled?: boolean; command?: string; onPress(): void }) {
  const button = (
    <AriaButton className={`tool ${text ? "has-text" : ""}`} aria-label={name} aria-pressed={pressed} isDisabled={disabled} data-command={command} onPress={onPress}>
      {icon}
      {text && <span className="tool-text">{text}</span>}
    </AriaButton>
  );
  if (text && text === name && !keys) return button;
  return (
    <TooltipTrigger delay={500} closeDelay={0}>
      {button}
      <Tooltip className="tooltip" offset={6}>
        {name}
        {keys && <Kbd keys={keys} />}
      </Tooltip>
    </TooltipTrigger>
  );
}
