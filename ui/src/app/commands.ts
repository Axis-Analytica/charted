// The buttons and menu items people can hide (app/layout.ts keeps the hidden ids per
// profile): the Layout menu lists them, and the agent's list_commands and hide_commands
// name them by these ids. Hidden ones stay in the command palette (Ctrl+K). Names come
// from the catalog (app/catalog.ts); menus and groups that are not commands name
// themselves here.
import { msg } from "../i18n";
import { type CommandId, COMMANDS } from "./catalog";

export interface Hideable {
  id: string;
  label: string;
  /** Where it is, as the Layout menu groups them. */
  place: string;
}

const at = (place: string, items: (CommandId | { id: string; label: string })[]): Hideable[] =>
  items.map((c) => (typeof c === "object" ? { ...c, place } : { id: COMMANDS[c].hide!, label: COMMANDS[c].label, place }));

export const HIDEABLE: Hideable[] = [
  ...at(msg("Every toolbar"), [
    { id: "tool-get-data", label: msg("Get data") },
    { id: "tool-refresh", label: msg("Refresh data") },
  ]),
  ...at(msg("Report toolbar"), [
    { id: "new-visual", label: msg("New visual") },
    "new-measure",
    "themes",
    { id: "security", label: msg("Security") },
    "toolbar-reading-view",
    "visual-duplicate",
    "toolbar-format-painter",
    "toolbar-edit-interactions",
    "toolbar-bring-front",
    "toolbar-send-back",
    "toolbar-align-left",
    "toolbar-align-center",
    "toolbar-align-right",
    "toolbar-align-top",
    "toolbar-align-middle",
    "toolbar-align-bottom",
    "toolbar-distribute-h",
    "toolbar-distribute-v",
    "toolbar-pane-filters",
    "toolbar-pane-visualizations",
    "toolbar-pane-fields",
    "toolbar-pane-agent",
    "toolbar-pane-bookmarks",
    "toolbar-pane-selection",
    "toolbar-pane-sync",
  ]),
  ...at(msg("Top bar"), [{ id: "export", label: msg("Export") }]),
  ...at(msg("File menu"), ["new-project", "start-from-idea", "start-from-schema", "samples", "save-bundle", "get-data", "refresh", "import-pbip", "export-pbip", "export-pbit", "export-ossie", "export-pdf", "import-ossie"]),
  ...at(msg("Help menu"), ["docs", "report-problem", "discussions"]),
  ...at(msg("Data view toolbar"), ["new-column", "find", "stats", "props", "load-query"]),
  ...at(msg("Model view toolbar"), ["model-new-relationship", "model-date-table", "model-arrange", { id: "model-zoom", label: msg("Zoom") }, "model-fit"]),
  ...at(msg("Transform data toolbar"), [
    { id: "query-new-source", label: msg("New source") },
    ...["Manage columns", "Reduce rows", "Transform", "Add column", "Combine"].map((g) => ({ id: `query-${g.toLowerCase().replace(/ /g, "-")}`, label: g })),
    "query-undo",
    "query-redo",
  ]),
];

export const hideable = (id: string) => HIDEABLE.find((c) => c.id === id);
