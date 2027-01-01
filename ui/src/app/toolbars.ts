// What each view's toolbar holds, and how it gives way in a narrow window (Toolbar.tsx
// draws it, toolbarModel.ts places it; the query editor's is in QueryEditor.tsx, since
// its menus are its transforms). A toolbar starts with what people do first. In the
// report, the middle follows the selection: the report's own tools with nothing selected,
// the tools for the selected visuals otherwise. Panes are at the end, above where they open.
import { PanelsRightBottom, Plus, ShieldCheck } from "lucide-react";
import { msg } from "../i18n";
import { VISUALS } from "../report/registry";
import type { Step, ToolbarGroup } from "./toolbarModel";

/** What every view's toolbar starts with: data in. */
export const DATA_GROUP: ToolbarGroup = {
  id: "data",
  label: "Data",
  items: [
    { id: "get-data", text: true, hide: "tool-get-data" },
    { id: "refresh", text: true, hide: "tool-refresh" },
  ],
};

// The report view

/** The panes in the order they dock; the four used most have a toggle of their own. */
const PANES = ["filters", "visualizations", "fields", "agent", "bookmarks", "selection", "sync"].map((p) => `toolbar-pane-${p}`);
const text = (...ids: string[]) => ids.map((id) => ({ id, text: true }));
const icons = (...ids: string[]) => ids.map((id) => ({ id }));

const ADD: ToolbarGroup = {
  id: "add",
  label: msg("Add"),
  items: [
    { id: "new-visual", text: true, menu: { label: msg("New visual"), icon: Plus, columns: true, entries: VISUALS.map((d) => `add-visual-${d.type}`) } },
    { id: "new-measure", text: true },
  ],
};
const REPORT: ToolbarGroup = {
  id: "report",
  label: msg("Report"),
  items: [
    ...text("themes", "toolbar-edit-interactions"),
    { id: "security", text: true, menu: { label: msg("Security"), icon: ShieldCheck, entries: ["manage-roles", "view-as", "stop-viewing"] } },
    ...text("toolbar-reading-view"),
  ],
};
const PANE_GROUPS: ToolbarGroup[] = [
  { id: "panes", label: msg("Panes"), end: true, items: [{ id: "panes-menu", text: true, menu: { label: msg("Panes"), icon: PanelsRightBottom, entries: [...PANES, null, "reset-panes"] } }] },
  { id: "pane-toggles", label: msg("Show panes"), end: true, look: "tray", items: text(...PANES.slice(0, 4)) },
];
const ALIGN: ToolbarGroup = {
  id: "align",
  label: msg("Align"),
  caption: true,
  look: "context",
  items: icons("toolbar-align-left", "toolbar-align-center", "toolbar-align-right", "toolbar-align-top", "toolbar-align-middle", "toolbar-align-bottom", "toolbar-distribute-h", "toolbar-distribute-v"),
};
const ORDER: ToolbarGroup = { id: "order", label: msg("Order"), caption: true, look: "context", items: icons("toolbar-bring-front", "toolbar-send-back") };

/** With `selected` visuals chosen: what the toolbar holds, and how it gives way. */
export function reportToolbar(selected: number, interactions: boolean): { groups: ToolbarGroup[]; steps: Step[]; extra: string[] } {
  const start = [DATA_GROUP, ADD];
  if (!selected)
    return {
      groups: [...start, REPORT, ...PANE_GROUPS],
      steps: [{ icons: "pane-toggles" }, { more: "toolbar-reading-view" }, { more: "security" }, { drop: "pane-toggles" }, { more: "toolbar-edit-interactions" }, { more: "refresh" }, { more: "themes" }, { more: "new-measure" }, { icons: "data" }, { icons: "add" }, { icons: "panes" }],
      extra: ["new-quick-measure"],
    };
  const chosen: ToolbarGroup = {
    id: "selected",
    label: msg("Selected visuals"),
    look: "context",
    // Which visual affects which is set from one visual, so the button is there for one.
    items: text("visual-duplicate", ...(selected === 1 ? ["toolbar-format-painter"] : []), ...(selected === 1 || interactions ? ["toolbar-edit-interactions"] : [])),
  };
  const groups = [...start, chosen, ...(selected > 1 ? [ALIGN] : []), ORDER, ...PANE_GROUPS];
  const steps: Step[] = [
    { icons: "pane-toggles" },
    { fold: "order" },
    { drop: "pane-toggles" },
    { more: "refresh" },
    { more: "toolbar-edit-interactions" },
    { fold: "align" },
    { more: "new-measure" },
    { more: "visual-duplicate" },
    { icons: "data" },
    { icons: "add" },
    { icons: "panes" },
    { more: "toolbar-format-painter" },
    { tuck: "order" },
    { tuck: "align" },
  ];
  return {
    groups,
    // Only the steps about something this selection has.
    steps: steps.filter((s) => ("more" in s ? groups.some((g) => g.items.some((i) => i.id === s.more)) : groups.some((g) => Object.values(s).includes(g.id)))),
    // The report's own tools step aside for the selection, not out of reach.
    extra: ["new-quick-measure", "themes", ...(selected > 1 && !interactions ? ["toolbar-edit-interactions"] : []), "manage-roles", "view-as", "toolbar-reading-view"],
  };
}

// The agent, beside a view that isn't a report

export const AGENT_GROUP: ToolbarGroup = { id: "agent", label: msg("Show panes"), look: "tray", end: true, items: text("toolbar-pane-agent") };
export const AGENT_STEP: Step = { icons: "agent" };

// The data view

const TABLE: ToolbarGroup = { id: "table", label: msg("Table"), items: ["new-column", "find"].map((id) => ({ id, text: true })) };
const COLUMN: ToolbarGroup = { id: "column", label: msg("Show panes"), look: "tray", end: true, items: ["load-query", "stats", "props"].map((id) => ({ id, text: true })) };
export const DATA_GROUPS = [DATA_GROUP, TABLE, COLUMN];
/** The agent's toggle beside those of the column's panes. */
export const withAgent = (groups: ToolbarGroup[]) => groups.map((g) => (g.id === "column" ? { ...g, items: [...g.items, ...AGENT_GROUP.items] } : g));
export const DATA_STEPS: Step[] = [{ icons: "column" }, { more: "refresh" }, { more: "find" }, { icons: "data" }, { icons: "table" }, { more: "load-query" }, { more: "stats" }];

// The model view (its zoom is a control of its own, ModelView.tsx)

export const MODEL_GROUP: ToolbarGroup = {
  id: "model",
  label: msg("Model"),
  items: ["model-new-relationship", "model-date-table", "model-arrange"].map((id) => ({ id, text: true })),
};
export const MODEL_STEPS: Step[] = [{ more: "model-arrange" }, { more: "refresh" }, { more: "model-date-table" }, { icons: "data" }, { icons: "model" }, { icons: "end" }];
