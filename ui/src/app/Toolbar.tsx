// The toolbar every view has: labelled groups of commands in one row, that give way step
// by step in a narrow window (toolbarModel.ts) and never clip. What doesn't fit is in the
// More menu, by name. The row is one Tab stop (kit/roving.ts); right-clicking a button
// offers to hide it.
import { ChevronDown, Ellipsis } from "lucide-react";
import { Fragment, type ReactNode, useContext, useRef, useState } from "react";
import { useT } from "../i18n";
import { ContextMenu, type ContextMenuState } from "../kit/ContextMenu";
import { Menu, type MenuEntry, type MenuGroup } from "../kit/Menu";
import { useRoving } from "../kit/roving";
import { useFit } from "../kit/useFit";
import { commandDef, plain } from "./catalog";
import { hideable } from "./commands";
import { CommandButton, commandEntry, useCommands } from "./commandViews";
import { setLayout, useLayout, withHidden } from "./layout";
import { placeToolbar, type Step, type ToolbarEntry, type ToolbarGroup, type ToolbarItem } from "./toolbarModel";
import { ViewClose } from "./viewClose";
import "./toolbar.css";

const hideId = (i: ToolbarItem) => i.hide ?? commandDef(i.id)?.hide ?? i.id;

export interface ToolbarProps {
  /** What the toolbar is, to a screen reader. */
  label: string;
  groups: ToolbarGroup[];
  /** How it gives way, in order. */
  steps: readonly Step[];
  /** Commands that are always under More (used too seldom for a button of their own). */
  extra?: string[];
  /** Said before a group's buttons in place of its caption (how many are selected). */
  lead?: Record<string, string>;
  /** A control of the view's own at the end of the row (the model view's zoom). As a function
   * it is told when its words have to go (the step `{ icons: "end" }`). */
  end?: ReactNode | ((small: boolean) => ReactNode);
  /** The commands of `end` that are under More when it is small. */
  endMore?: string[];
}

export function Toolbar({ label, groups, steps, extra = [], lead = {}, end, endMore = [] }: ToolbarProps) {
  const { t } = useT();
  const commands = useCommands();
  const hidden = useLayout().hidden;
  const close = useContext(ViewClose);
  const row = useRef<HTMLDivElement>(null);
  const [menu, setMenu] = useState<ContextMenuState | null>(null);
  const isHidden = (i: ToolbarItem) => hidden.includes(hideId(i));
  // Everything a width depends on, as text.
  const contents = JSON.stringify([groups.map((g) => [g.id, lead[g.id], t(g.label), g.items.filter((i) => !isHidden(i)).map((i) => [i.id, i.text && t(i.menu?.label ?? commandDef(i.id)?.short ?? commandDef(i.id)?.label ?? "")])]), extra.length > 0, !!end, !!close]);
  const level = useFit(row, steps.length, contents);
  const roving = useRoving(row);
  const placed = placeToolbar(groups, steps, level, isHidden);
  const small = steps.slice(0, level).some((s) => "icons" in s && s.icons === "end");

  const entry = (e: ToolbarEntry & object): MenuEntry => ({ id: e.id, label: e.label, icon: e.icon && <e.icon size={14} />, disabled: e.disabled, run: e.run });
  /** What an item's menu lists, without the hidden entries. */
  const entries = (list: ToolbarEntry[]): (MenuEntry | null)[] =>
    list.flatMap((e) => (e === null ? [null] : typeof e !== "string" ? [entry(e)] : hidden.includes(commandDef(e)?.hide ?? "") ? [] : [commandEntry(e, commands, t)]));
  const asGroups = (i: ToolbarItem): MenuGroup => (i.menu ? { label: t(i.menu.label), items: entries(i.menu.entries).filter((e): e is MenuEntry => !!e) } : { items: [commandEntry(i.id, commands, t)] });

  // More: the items that gave way and what always lives there, then each menu that gave
  // way as a group of its own.
  const single = placed.more.filter((i) => !i.menu).map((i) => commandEntry(i.id, commands, t));
  const always = [...extra, ...(small ? endMore : [])].filter((id) => !hidden.includes(commandDef(id)?.hide ?? "") && !placed.more.some((i) => i.id === id)).map((id) => commandEntry(id, commands, t));
  // A tick and a plain command are said differently, so they are not mixed in one group.
  const parted = (list: MenuEntry[]): MenuGroup[] => [{ items: list.filter((e) => e.checked === undefined) }, { items: list.filter((e) => e.checked !== undefined) }];
  const [plainOnes, toggles] = parted([...single, ...always]);
  const more = [plainOnes!, toggles!, ...placed.more.filter((i) => i.menu).map(asGroups)].filter((g) => g.items.length);

  const item = (i: ToolbarItem, bare: boolean) => {
    if (!i.menu) return <CommandButton key={i.id} id={i.id} text={i.text && !bare} hide={hideId(i)} />;
    const Icon = i.menu.icon;
    const words = i.text && !bare;
    return (
      <Menu
        key={i.id}
        label={plain(t(i.menu.label))}
        className={`tool ${words ? "has-text" : ""}`}
        tooltip={!words}
        columns={i.menu.columns}
        command={hideId(i)}
        items={entries(i.menu.entries)}
        trigger={
          <>
            {Icon && <Icon size={15} />}
            {words && <span className="tool-text">{plain(t(i.menu.label))}</span>}
            <ChevronDown size={12} className="tool-chevron" />
          </>
        }
      />
    );
  };

  const drawn = placed.groups.map((g, n) => {
    const first = placed.groups.findIndex((x) => x.end) === n;
    const body =
      g.as === "menu" ? (
        <Menu
          label={t(g.label)}
          className="tool has-text"
          groups={parted(g.items.map((i) => commandEntry(i.id, commands, t)))}
          trigger={
            <>
              <span className="tool-text">{t(g.label)}</span>
              <ChevronDown size={12} className="tool-chevron" />
            </>
          }
        />
      ) : (
        <>
          {g.caption && (
            <span className="toolbar-caption" aria-hidden>
              {t(g.label)}
            </span>
          )}
          {g.items.map((i) => item(i, g.as === "icons"))}
        </>
      );
    return (
      <Fragment key={g.id}>
        {first && moreMenu()}
        {first && <span className="toolbar-space" data-spacer />}
        <div role="group" aria-label={lead[g.id] ?? t(g.label)} data-group={g.id} className={`toolbar-group ${g.look ? `is-${g.look}` : ""}`}>
          {lead[g.id] && <span className="toolbar-lead">{lead[g.id]}</span>}
          {body}
        </div>
      </Fragment>
    );
  });
  function moreMenu() {
    if (!more.length) return null;
    return (
      <div className="toolbar-group is-more" data-group="more">
        <Menu label={t("More")} className="tool" tooltip groups={more} trigger={<Ellipsis size={16} />} />
      </div>
    );
  }
  const hasEnd = placed.groups.some((g) => g.end);

  return (
    <>
    <div
      ref={row}
      className="toolbar"
      role="toolbar"
      aria-label={label}
      data-level={level}
      {...roving}
      onContextMenu={(e) => {
        const id = (e.target as HTMLElement).closest<HTMLElement>("[data-command]")?.dataset.command;
        const known = id && hideable(id);
        if (!known) return;
        e.preventDefault();
        setMenu({
          x: e.clientX,
          y: e.clientY,
          label: t("Toolbar"),
          items: [{ id: "hide", label: t("Hide %1 from the toolbar", plain(t(known.label))), run: () => void setLayout((l) => withHidden(l, [id], true)) }],
        });
      }}
    >
      {drawn}
      {!hasEnd && moreMenu()}
      {!hasEnd && <span className="toolbar-space" data-spacer />}
      {typeof end === "function" ? end(small) : end}
      {close}
    </div>
    {menu && <ContextMenu menu={menu} onClose={() => setMenu(null)} />}
    </>
  );
}
