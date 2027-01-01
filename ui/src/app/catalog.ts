// What each command is called and looks like: one entry per command, read by the
// toolbars, the menus in the window, the native menu bar, the command palette and the
// shortcut overlay, so that a command has the same name, icon and key wherever it shows.
// What a command does, and when it can run, is registered by the component that owns it:
//   useShortcut(cmd("save", { run: save, enabled: () => … }))
import {
  AArrowDown,
  AArrowUp,
  ALargeSmall,
  AlignCenterHorizontal,
  AlignCenterVertical,
  AlignEndHorizontal,
  AlignEndVertical,
  AlignHorizontalDistributeCenter,
  AlignStartHorizontal,
  AlignStartVertical,
  AlignVerticalDistributeCenter,
  ArrowLeftToLine,
  ArrowRightToLine,
  BookOpen,
  Bookmark,
  Bug,
  BringToFront,
  CalendarDays,
  ChartNoAxesColumn,
  ChartPie,
  ClipboardPaste,
  Check,
  CircleArrowUp,
  Code2,
  Command,
  Copy,
  CopyPlus,
  Database,
  Download,
  Eye,
  EyeOff,
  FileArchive,
  FileDown,
  FileInput,
  FilePlus2,
  FileStack,
  FileText,
  FileUp,
  Filter,
  Focus,
  FolderCog,
  FolderOpen,
  FolderOutput,
  Info,
  Keyboard,
  Layers,
  LayoutGrid,
  LayoutTemplate,
  Lightbulb,
  Link2,
  ListFilter,
  ListTree,
  type LucideIcon,
  Maximize,
  MessagesSquare,
  Minus,
  MousePointerClick,
  Network,
  Paintbrush,
  PaintRoller,
  Palette,
  PanelRight,
  Pencil,
  Plus,
  Presentation,
  Redo2,
  RefreshCw,
  RotateCcw,
  Save,
  Scissors,
  Search,
  SendToBack,
  Settings,
  Shapes,
  Sheet,
  ShieldCheck,
  Sparkles,
  SquareDashedMousePointer,
  SquareFunction,
  StickyNote,
  TableProperties,
  Trash2,
  Undo2,
  Workflow,
  X,
  ZoomIn,
  ZoomOut,
  Zap,
} from "lucide-react";
import { msg } from "../i18n";
import { VISUALS } from "../report/registry";
import type { Shortcut } from "./shortcuts";

export interface CommandDef {
  /** The full name: the palette, menus, tooltips and what a screen reader says. */
  label: string;
  /** The name on a toolbar button, where the full one is longer than it needs to be. */
  short?: string;
  /** The name in a menu, where the full one says what the menu already does. */
  menu?: string;
  icon?: LucideIcon;
  keys?: string;
  also?: string;
  group: Shortcut["group"];
  global?: boolean;
  /** Its id among the buttons and menu items people can hide (app/commands.ts). */
  hide?: string;
}

const defs = <T extends Record<string, CommandDef>>(d: T): Record<keyof T, CommandDef> => d;

export const COMMANDS = defs({
  // The app
  "new-project": { label: "New project…", icon: FilePlus2, keys: "Ctrl+N", group: "File", global: true, hide: "file-new" },
  "start-from-idea": { label: "Start from an idea…", icon: Lightbulb, group: "File", hide: "file-start-from-idea" },
  "start-from-schema": { label: "Start from a schema…", icon: TableProperties, group: "File", hide: "file-start-from-schema" },
  open: { label: "Open project", menu: msg("Open project…"), icon: FolderOpen, keys: "Ctrl+O", group: "File", global: true },
  "open-file": { label: "Open a bundle or Power BI project…", group: "File" },
  samples: { label: "Sample reports…", icon: LayoutTemplate, group: "File", hide: "file-samples" },
  "projects-folder": { label: "Folder for new projects…", icon: FolderCog, group: "File" },
  sample: { label: "Open the sample project", group: "File" },
  save: { label: "Save", icon: Save, keys: "Ctrl+S", group: "File", global: true },
  "save-bundle": { label: "Save as bundle…", icon: FileArchive, group: "File", hide: "file-save-bundle" },
  close: { label: "Close project", icon: X, keys: "Ctrl+W", group: "File", global: true },
  quit: { label: "Quit", keys: "Ctrl+Q", group: "General", global: true },
  undo: { label: "Undo", icon: Undo2, keys: "Ctrl+Z", group: "Edit" },
  redo: { label: "Redo", icon: Redo2, keys: "Ctrl+Shift+Z", also: "Ctrl+Y", group: "Edit" },
  palette: { label: "Command palette", icon: Command, keys: "Ctrl+K", group: "General", global: true },
  help: { label: "Show keyboard shortcuts", menu: msg("Keyboard shortcuts"), icon: Keyboard, keys: "?", group: "General" },
  docs: { label: "Documentation", icon: BookOpen, group: "General", hide: "file-docs" },
  "report-problem": { label: "Report a problem…", icon: Bug, group: "General", hide: "file-report-problem" },
  discussions: { label: "Ideas and questions…", icon: MessagesSquare, group: "General", hide: "file-discussions" },
  "check-updates": { label: "Check for updates…", icon: CircleArrowUp, group: "General" },
  settings: { label: "Settings…", short: msg("Settings"), icon: Settings, keys: "Ctrl+,", group: "General", global: true },
  about: { label: "About charted", short: msg("About"), icon: Info, group: "General" },
  "ai-setup": { label: "AI setup…", icon: Sparkles, group: "General" },
  themes: { label: "Themes…", icon: Palette, group: "View", global: true, hide: "theme" },
  // Data in, reports out
  "get-data": { label: "Get data…", icon: Database, group: "File", hide: "file-get-data" },
  refresh: { label: "Refresh data", short: msg("Refresh"), icon: RefreshCw, group: "File", hide: "file-refresh" },
  "import-pbip": { label: "Import Power BI project…", icon: FileInput, group: "File", hide: "file-import-pbip" },
  "import-ossie": { label: "Import Apache Ossie model…", icon: FileUp, group: "File", hide: "file-import-ossie" },
  "export-pbip": { label: "Export Power BI project…", icon: FolderOutput, group: "File", hide: "file-export-pbip" },
  "export-pbit": { label: "Export Power BI template (.pbit)…", icon: FileStack, group: "File", hide: "file-export-pbit" },
  "export-ossie": { label: "Export Apache Ossie model…", icon: FileDown, group: "File", hide: "file-export-ossie" },
  "export-pdf": { label: "Export to PDF…", icon: FileText, group: "File", hide: "file-export-pdf" },
  // Views
  "report-view": { label: "Report view", short: msg("Report"), icon: ChartPie, keys: "Ctrl+1", group: "View", global: true },
  "data-view": { label: "Data view", short: msg("Data"), icon: Sheet, keys: "Ctrl+2", group: "View", global: true },
  "model-view": { label: "Model view", short: msg("Model"), icon: Network, keys: "Ctrl+3", group: "View", global: true },
  "query-view": { label: "Transform data", short: msg("Transform"), icon: Workflow, keys: "Ctrl+4", group: "View", global: true },
  "layout-undo": { label: "Undo layout change", group: "View" },
  "layout-redo": { label: "Redo layout change", group: "View" },
  "layout-new": { label: "New layout profile…", group: "View" },
  // The report
  "new-measure": { label: "New measure", icon: SquareFunction, keys: "Ctrl+M", group: "Edit", hide: "new-measure" },
  "new-quick-measure": { label: "New quick measure…", icon: Zap, group: "Edit" },
  "new-page": { label: "New page", icon: StickyNote, group: "Edit" },
  // The page's: they act on the page shown, and are in its tab's menu.
  "page-rename": { label: "Rename page", menu: msg("Rename"), icon: Pencil, group: "Edit" },
  "page-hide": { label: "Hide page", icon: EyeOff, group: "Edit" },
  "page-earlier": { label: "Move page earlier", menu: msg("Move earlier"), icon: ArrowLeftToLine, group: "Edit" },
  "page-later": { label: "Move page later", menu: msg("Move later"), icon: ArrowRightToLine, group: "Edit" },
  "page-delete": { label: "Delete page", icon: Trash2, group: "Edit" },
  // The selected visuals'
  "visual-cut": { label: "Cut selected visuals", menu: msg("Cut"), icon: Scissors, keys: "Ctrl+X", group: "Edit" },
  "visual-copy": { label: "Copy selected visuals", menu: msg("Copy"), icon: Copy, keys: "Ctrl+C", group: "Edit" },
  "visual-paste": { label: "Paste visuals", menu: msg("Paste"), icon: ClipboardPaste, keys: "Ctrl+V", group: "Edit" },
  "visual-delete": { label: "Delete selected visuals", menu: msg("Delete"), icon: Trash2, keys: "Delete", also: "Backspace", group: "Edit" },
  "visual-all": { label: "Select all visuals", icon: SquareDashedMousePointer, keys: "Ctrl+A", group: "Edit" },
  "format-copy": { label: "Copy formatting", icon: Paintbrush, keys: "Ctrl+Alt+C", group: "Edit" },
  "format-paste": { label: "Paste formatting", icon: PaintRoller, keys: "Ctrl+Alt+V", group: "Edit" },
  "visual-focus": { label: "Focus mode", icon: Focus, group: "View" },
  "visual-table": { label: "Show as a table", icon: Sheet, group: "View" },
  "visual-sql": { label: "Show SQL…", icon: Code2, group: "View" },
  "visual-export": { label: "Export data…", icon: Download, group: "File" },
  // The canvas. Their keys are the web view's own for zooming the whole window, so they
  // are taken first, wherever the keyboard is. "+" is Shift and "=" on many keyboards.
  // The same keys, for the whole interface: the focus decides (interfaceSize.ts).
  "interface-larger": { label: "Larger interface", menu: msg("Larger"), icon: AArrowUp, keys: "Ctrl+=", also: "Ctrl++", group: "View", global: true },
  "interface-smaller": { label: "Smaller interface", menu: msg("Smaller"), icon: AArrowDown, keys: "Ctrl+-", group: "View", global: true },
  "interface-usual": { label: "Usual interface size", menu: msg("Usual size"), icon: ALargeSmall, keys: "Ctrl+0", group: "View", global: true },
  "zoom-in": { label: "Zoom in", icon: ZoomIn, keys: "Ctrl+=", also: "Ctrl++", group: "View", global: true },
  "zoom-out": { label: "Zoom out", icon: ZoomOut, keys: "Ctrl+-", group: "View", global: true },
  "zoom-actual": { label: "Actual size", icon: Search, keys: "Ctrl+0", group: "View", global: true },
  "zoom-fit": { label: "Fit to window", icon: Maximize, keys: "Ctrl+9", group: "View", global: true },
  "visual-duplicate": { label: "Duplicate selected visuals", short: msg("Duplicate"), menu: msg("Duplicate"), icon: CopyPlus, keys: "Ctrl+D", group: "Edit", hide: "duplicate" },
  "toolbar-align-left": { label: "Align left", icon: AlignStartVertical, group: "View", hide: "align-left" },
  "toolbar-align-center": { label: "Align center", icon: AlignCenterVertical, group: "View", hide: "align-center" },
  "toolbar-align-right": { label: "Align right", icon: AlignEndVertical, group: "View", hide: "align-right" },
  "toolbar-align-top": { label: "Align top", icon: AlignStartHorizontal, group: "View", hide: "align-top" },
  "toolbar-align-middle": { label: "Align middle", icon: AlignCenterHorizontal, group: "View", hide: "align-middle" },
  "toolbar-align-bottom": { label: "Align bottom", icon: AlignEndHorizontal, group: "View", hide: "align-bottom" },
  "toolbar-distribute-h": { label: "Distribute horizontally", icon: AlignHorizontalDistributeCenter, group: "View", hide: "distribute-h" },
  "toolbar-distribute-v": { label: "Distribute vertically", icon: AlignVerticalDistributeCenter, group: "View", hide: "distribute-v" },
  "toolbar-bring-front": { label: "Bring to front", icon: BringToFront, group: "View", hide: "bring-front" },
  "toolbar-send-back": { label: "Send to back", icon: SendToBack, group: "View", hide: "send-back" },
  "toolbar-format-painter": { label: "Format painter", icon: Paintbrush, group: "View", hide: "format-painter" },
  "toolbar-edit-interactions": { label: "Edit interactions", icon: MousePointerClick, group: "View", hide: "edit-interactions" },
  "toolbar-reading-view": { label: "Reading view", icon: Presentation, group: "View", hide: "reading-view" },
  "manage-roles": { label: "Manage roles…", icon: ShieldCheck, group: "Edit" },
  "view-as": { label: "View as roles…", icon: Eye, group: "View" },
  "stop-viewing": { label: "Stop viewing", menu: msg("Stop viewing as roles"), icon: EyeOff, group: "View" },
  "toolbar-pane-filters": { label: "Filters pane", short: msg("Filters"), icon: Filter, group: "View", hide: "pane-filters" },
  "toolbar-pane-visualizations": { label: "Visualizations pane", short: msg("Visualizations"), icon: Shapes, group: "View", hide: "pane-visualizations" },
  "toolbar-pane-fields": { label: "Fields pane", short: msg("Fields"), icon: ListTree, group: "View", hide: "pane-fields" },
  "toolbar-pane-bookmarks": { label: "Bookmarks pane", short: msg("Bookmarks"), icon: Bookmark, group: "View", hide: "pane-bookmarks" },
  "toolbar-pane-selection": { label: "Selection pane", short: msg("Selection"), icon: Layers, group: "View", hide: "pane-selection" },
  "toolbar-pane-sync": { label: "Sync slicers pane", short: msg("Sync slicers"), icon: ListFilter, group: "View", hide: "pane-sync" },
  // Its key is agent-pane's, which also puts the keyboard in the pane.
  "toolbar-pane-agent": { label: "Agent pane", short: msg("Agent"), icon: Sparkles, group: "View", hide: "pane-agent" },
  "reset-panes": { label: "Reset pane layout", icon: RotateCcw, group: "View" },
  // The data view
  "new-column": { label: "New column", icon: SquareFunction, group: "Edit", hide: "data-new-column" },
  find: { label: "Find in table", icon: Search, keys: "Ctrl+F", group: "Edit", global: true, hide: "data-find" },
  stats: { label: "Column statistics", icon: ChartNoAxesColumn, keys: "Ctrl+Shift+I", group: "View", hide: "data-stats" },
  props: { label: "Column properties", icon: PanelRight, keys: "Ctrl+Alt+Enter", group: "View", hide: "data-props" },
  "load-query": { label: "Load query", icon: Code2, group: "View", hide: "data-load-query" },
  // The model view
  "model-new-relationship": { label: "New relationship…", icon: Link2, group: "Edit", hide: "model-new-relationship" },
  "model-date-table": { label: "New date table", icon: CalendarDays, group: "Edit", hide: "model-date-table" },
  "model-arrange": { label: "Arrange the diagram", short: msg("Arrange"), icon: LayoutGrid, group: "View", hide: "model-arrange" },
  "model-zoom-in": { label: "Zoom in", icon: Plus, keys: "Ctrl+=", also: "Ctrl++", group: "View", hide: "model-zoom" },
  "model-zoom-out": { label: "Zoom out", icon: Minus, keys: "Ctrl+-", group: "View", hide: "model-zoom" },
  "model-fit": { label: "Fit diagram", icon: Maximize, keys: "Ctrl+0", also: "Ctrl+9", group: "View", hide: "model-fit" },
  // Transform data
  "query-undo": { label: "Undo in the query editor", icon: Undo2, keys: "Ctrl+Z", group: "Edit", hide: "query-undo" },
  "query-redo": { label: "Redo in the query editor", icon: Redo2, keys: "Ctrl+Shift+Z", also: "Ctrl+Y", group: "Edit", hide: "query-redo" },
  "query-apply": { label: "Close & Apply", icon: Check, group: "File" },
  "query-discard": { label: "Discard changes", menu: msg("Discard query changes…"), group: "File" },
});

export type CommandId = keyof typeof COMMANDS;

/** Each visual type is a command too (New visual, the palette), as the registry names it. */
const VISUAL_COMMANDS = new Map<string, CommandDef>(VISUALS.map((d) => [`add-visual-${d.type}`, { label: d.label, icon: d.icon, group: "Edit" }]));

export const commandDef = (id: string): CommandDef | undefined => (COMMANDS as Record<string, CommandDef>)[id] ?? VISUAL_COMMANDS.get(id);

/** What a command does and when: the part its owner registers. */
export type Behaviour = Pick<Shortcut, "run" | "enabled" | "available" | "key" | "pressed"> & { label?: string };

/** A catalog command with its behaviour, to register with `useShortcut`. */
export function cmd(id: CommandId, behaviour: Behaviour): Shortcut {
  const { label, keys = "", also, group, global } = COMMANDS[id];
  return { id, label, keys, group, ...(also ? { also } : {}), ...(global ? { global } : {}), ...behaviour };
}

/** A toolbar button's name: a menu's "…" (it asks for more first) is not drawn there. */
export const plain = (label: string) => label.replace(/\s*(…|\.\.\.)$/, "");

