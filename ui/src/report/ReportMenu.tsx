// The right-click menus of the report: on a visual, on the canvas and on a page tab.
// They list commands from the catalog (what the toolbar, the palette and the Mac's menu
// bar show), so an item is called the same and can run under the same conditions here.
import { ArrowDown, ArrowUp, CornerDownRight } from "lucide-react";
import { create } from "zustand";
import { commandEntry, useCommands } from "../app/commandViews";
import type { CommandId } from "../app/catalog";
import { errorMessage, transport } from "../bridge";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { Projection } from "../bridge/generated/Projection";
import type { Visual } from "../bridge/generated/Visual";
import { t as translate, useT } from "../i18n";
import { ContextMenu, type ContextMenuItem } from "../kit/ContextMenu";
import type { MenuEntry } from "../kit/Menu";
import { useApp } from "../state/app";
import { drillInto, drillUp, hierarchy } from "../state/drill";
import { drillTargets, drillThrough } from "../state/drillthrough";
import { useReport, visualTitle } from "../state/report";
import { isDataVisual, selectionEffect, useSelection } from "../state/selection";
import { toast } from "../state/toasts";
import { useViewAs, viewedRoles } from "../state/viewas";
import { visualDef } from "./registry";

/** A data point that was right-clicked: its fields and their values. */
export interface MenuPoint {
  fields: Projection[];
  tuple: (string | null)[];
}

interface Target {
  x: number;
  y: number;
  slot: 0 | 1;
  kind: "visual" | "canvas" | "page";
  visual?: string;
  point?: MenuPoint | null;
  /** The visual fills the canvas (focus mode): nothing to edit there. */
  standalone?: boolean;
}

export const useReportMenu = create<{ target: Target | null; show(target: Target): void; close(): void }>((set) => ({
  target: null,
  show: (target) => set({ target }),
  close: () => set({ target: null }),
}));

/** Opens the menu of whatever the keyboard is on (Shift+F10, the Menu key), as a right-
 * click in the middle of it would: the visual in focus mode, the selected one, or the canvas. */
export function openMenuByKey(root: Element | null) {
  if (!root) return;
  const { selected } = useReport.getState();
  const visual = root.querySelector("[data-focus-visual]") ?? (selected.length ? root.querySelector(`[data-visual="${CSS.escape(selected[0]!)}"]`) : null);
  const scroller = root.querySelector(".canvas-scroller");
  const el = visual ?? scroller;
  if (!el || !scroller) return;
  const r = el.getBoundingClientRect();
  const s = scroller.getBoundingClientRect();
  // At the corner of a visual, but on screen: it may be scrolled or zoomed partly out of view.
  const rtl = document.documentElement.dir === "rtl";
  const x = visual ? (rtl ? r.right - 24 : r.left + 24) : (s.left + s.right) / 2;
  const y = visual ? r.top + 24 : (s.top + s.bottom) / 2;
  el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: Math.max(s.left, Math.min(s.right, x)), clientY: Math.max(s.top, Math.min(s.bottom, y)) }));
}

/** Whether there are data behind a visual to show as a table or export. */
export const showsData = (v: Visual) => isDataVisual(v.visualType) && Object.values(v.roles).some((r) => r && r.length > 0);

/** Saves a visual's data, as it is filtered now, as a CSV file. */
export async function exportVisualData(model: Model, page: Page, visual: Visual) {
  const t = translate;
  const title = visualTitle(model, visual, t) || t(visualDef(visual.visualType)?.label ?? "Visual");
  const path = await transport.pick({ title: t("Export data"), saveAs: `${title.replace(/[/\\?%*:|"<>]/g, "-")}.csv`, filters: [{ name: "CSV", extensions: ["csv"] }] });
  if (!path) return;
  const filters = selectionEffect(useSelection.getState().selection, page, visual).filters;
  const roles = viewedRoles(useViewAs.getState(), useApp.getState().state?.project?.path);
  try {
    await transport.rpc({ type: "exportVisualCsv", visual: visual.id, path, filters, roles });
    toast({ kind: "success", title: t("Exported the data"), detail: path });
  } catch (e) {
    toast({ kind: "error", title: errorMessage(e) });
  }
}

export const focusVisual = (v: Visual, table: boolean) => useReport.getState().set({ focus: { visual: v.id, table } });

export function ReportMenu({ model, page, slot }: { model: Model; page: Page; slot: 0 | 1 }) {
  const target = useReportMenu((s) => (s.target?.slot === slot ? s.target : null));
  return target ? <Open target={target} model={model} page={page} /> : null;
}

function Open({ target, model, page }: { target: Target; model: Model; page: Page }) {
  const { t } = useT();
  const commands = useCommands();
  const close = useReportMenu((s) => s.close);
  const reading = useReport((s) => s.reading);
  const several = useReport((s) => s.selected.length > 1);
  const command = (id: CommandId, shortcut?: string): MenuEntry => ({ ...commandEntry(id, commands, t), ...(shortcut ? { shortcut } : {}) });

  if (target.kind === "page") {
    const items = [command("new-page"), command("page-rename", "F2"), command("page-hide"), null, command("page-earlier"), command("page-later"), null, command("page-delete", "Delete")];
    return <ContextMenu menu={{ x: target.x, y: target.y, label: page.name, items }} onClose={close} />;
  }

  const zoom = [command("zoom-in"), command("zoom-out"), command("zoom-actual"), command("zoom-fit")];
  if (target.kind === "canvas") {
    const items = reading
      ? [...zoom, null, command("toolbar-reading-view")]
      : [command("visual-paste"), command("visual-all"), null, ...zoom, null, command("toolbar-edit-interactions"), command("toolbar-reading-view"), null, command("new-page"), command("themes")];
    return <ContextMenu menu={{ x: target.x, y: target.y, label: t("Canvas"), items }} onClose={close} />;
  }

  const visual = page.visuals.find((v) => v.id === target.visual);
  if (!visual) return null;
  const point = target.point ? pointItems(target.point, visual, page, model, t) : [];
  // These are about the visual itself, selected or not (reading view selects nothing).
  const own = (id: CommandId, run: () => void): MenuEntry => ({ ...command(id), disabled: false, run });
  const about: ContextMenuItem[] =
    showsData(visual) && !several
      ? [
          ...(target.standalone ? [] : [own("visual-focus", () => focusVisual(visual, false))]),
          own("visual-table", () => focusVisual(visual, true)),
          own("visual-export", () => void exportVisualData(model, page, visual)),
        ]
      : [];
  const edit: ContextMenuItem[] =
    reading || target.standalone
      ? []
      : [
          command("visual-cut"),
          command("visual-copy"),
          command("visual-paste"),
          command("visual-duplicate"),
          command("visual-delete"),
          null,
          command("format-copy"),
          command("format-paste"),
          null,
          command("toolbar-bring-front"),
          command("toolbar-send-back"),
        ];
  const items = [...point, null, ...edit, null, ...about];
  if (!items.some(Boolean)) return null;
  const name = visualTitle(model, visual, t) || t(visualDef(visual.visualType)?.label ?? "Visual");
  return <ContextMenu menu={{ x: target.x, y: target.y, label: target.point ? t("Data point") : name, items }} onClose={close} />;
}

/** What a data point adds: drill down into it, up from it, or through to a page about it. */
function pointItems(point: MenuPoint, visual: Visual, page: Page, model: Model, t: (s: string) => string): ContextMenuItem[] {
  const h = hierarchy(visual);
  // The point's values at the hierarchy levels shown.
  const keys = h ? h.shown.map((i) => point.tuple[point.fields.findIndex((f) => f === h.fields[i])] ?? null) : [];
  const pages = drillTargets(model, page, point.fields);
  return [
    ...(h?.canDown ? [{ id: "drill-down", label: t("Drill down"), icon: <ArrowDown size={14} />, run: () => void drillInto(page.id, visual, keys) }] : []),
    ...(h?.canUp ? [{ id: "drill-up", label: t("Drill up"), icon: <ArrowUp size={14} />, run: () => void drillUp(page.id, visual) }] : []),
    ...(pages.length
      ? [{ label: t("Drill through"), items: pages.map((p) => ({ id: `drill-through:${p.id}`, label: p.name, icon: <CornerDownRight size={14} />, run: () => drillThrough(page, visual, point.fields, point.tuple, p) })) }]
      : []),
  ];
}
