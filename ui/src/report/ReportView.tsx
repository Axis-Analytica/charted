import { ArrowLeft, Sheet } from "lucide-react";
import { useContext, useEffect, useMemo, useRef, useState } from "react";
import type { Change } from "../bridge/generated/Change";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { Place } from "../bridge/generated/Place";
import type { Visual } from "../bridge/generated/Visual";
import { cmd } from "../app/catalog";
import { zoomTarget } from "../app/interfaceSize";
import { type Shortcut, useShortcut } from "../app/shortcuts";
import { msg, useT } from "../i18n";
import { IconButton } from "../kit/Button";
import { useApp } from "../state/app";
import { canvasPointer, currentPage, newId, newVisual, pageSettings, updateVisual, useReport } from "../state/report";
import { Canvas, usePageTheme } from "./Canvas";
import { modelSignature, useViewedRoles, useVisualData } from "./data";
import { CanvasScale, ThemeKey } from "./scale";
import { copyPayload, pasteVisuals, readClipboard, writeClipboard } from "./clipboard";
import { paint, usePainter } from "./painter";
import { toast } from "../state/toasts";
import { DataTable, VisualContainer } from "./VisualContainer";
import { Button } from "../kit/Button";
import { useSelection } from "../state/selection";
import { drillBack, useDrillThrough } from "../state/drillthrough";
import { BookmarksPane, useBookmarkShortcuts } from "./BookmarksPane";
import { projectionName } from "../state/report";
import { FieldsPane } from "./FieldsPane";
import { FiltersPane } from "./FiltersPane";
import { FormulaBar } from "./FormulaBar";
import { QuickMeasureDialog } from "./QuickMeasure";
import { PageTabs, useRenaming } from "./PageTabs";
import { PrintLayout } from "./PrintLayout";
import { askExport } from "./ExportDialog";
import { askSql } from "./SqlDialog";
import { focusVisual as showAlone, openMenuByKey, ReportMenu, showsData, useReportMenu } from "./ReportMenu";
import { ManageRolesDialog, useRolesDialog, ViewAsBanner, ViewAsDialog } from "./Roles";
import { ThemeEditor } from "./ThemeEditor";
import { SelectionPane } from "./SelectionPane";
import { SyncSlicersPane } from "./SyncSlicersPane";
import { VISUALS } from "./registry";
import { VisualizationsPane } from "./VisualizationsPane";
import "./report.css";
import { AgentPane } from "../agent/AgentPane";
import { focusAgent } from "../agent/focus";
import { columnTab, frontOf, type PaneId, paneInView, spotsAt, togglePane, setLayout, useColumn, useLayout, withoutPanes } from "../app/layout";
import { columnAt } from "../app/layoutModel";
import { PaneDragLayer } from "./paneDrag";
import { PaneBottom, PaneSpot } from "./PaneHost";
import { ReportSlot } from "./slot";
import { useViewAs } from "../state/viewas";
import { MAX_ZOOM, MIN_ZOOM, useZoom, zoomStep, zoomTo } from "../state/zoom";

type Align = "left" | "center" | "right" | "top" | "middle" | "bottom";

/** Aligns or distributes visuals within their combined bounds. */
function arrange(visuals: Visual[], how: Align | "distributeH" | "distributeV"): Visual[] {
  const left = Math.min(...visuals.map((v) => v.position.x));
  const top = Math.min(...visuals.map((v) => v.position.y));
  const right = Math.max(...visuals.map((v) => v.position.x + v.position.width));
  const bottom = Math.max(...visuals.map((v) => v.position.y + v.position.height));
  const at = (v: Visual, x: number, y: number) => ({ ...v, position: { ...v.position, x: Math.round(x), y: Math.round(y) } });
  if (how === "distributeH" || how === "distributeV") {
    const h = how === "distributeH";
    const sorted = [...visuals].sort((a, b) => (h ? a.position.x - b.position.x : a.position.y - b.position.y));
    const total = sorted.reduce((s, v) => s + (h ? v.position.width : v.position.height), 0);
    const gap = ((h ? right - left : bottom - top) - total) / Math.max(1, sorted.length - 1);
    let cursor = h ? left : top;
    return sorted.map((v) => {
      const out = h ? at(v, cursor, v.position.y) : at(v, v.position.x, cursor);
      cursor += (h ? v.position.width : v.position.height) + gap;
      return out;
    });
  }
  return visuals.map((v) => {
    const p = v.position;
    switch (how) {
      case "left": return at(v, left, p.y);
      case "center": return at(v, (left + right) / 2 - p.width / 2, p.y);
      case "right": return at(v, right - p.width, p.y);
      case "top": return at(v, p.x, top);
      case "middle": return at(v, p.x, (top + bottom) / 2 - p.height / 2);
      case "bottom": return at(v, p.x, bottom - p.height);
    }
  });
}

/** One visual over the whole canvas area (focus mode), with its data below it when
 * shown as a table. */
function FocusView({ model, page, visual, table, signature }: { model: Model; page: Page; visual: Visual; table: boolean; signature: string }) {
  const { t } = useT();
  const set = useReport((s) => s.set);
  const theme = usePageTheme(model);
  const { data } = useVisualData(visual, page, model, signature, visual.visualType === "table");
  const focus = { visual: visual.id, table };
  return (
    <div className="focus-view" role="dialog" aria-label={focus.table ? t("Show as a table") : t("Focus mode")}>
      <div className="focus-bar">
        <Button variant="ghost" size="sm" icon={<ArrowLeft size={14} />} onPress={() => set({ focus: null })}>
          {t("Back to report")}
        </Button>
        <span className="status-fill" />
        <IconButton label={t("Show as a table")} icon={<Sheet size={15} />} pressed={focus.table} onPress={() => set({ focus: { ...focus, table: !focus.table } })} />
      </div>
      <div className={`focus-body ${focus.table ? "with-table" : ""}`} style={theme.style}>
        <CanvasScale.Provider value={1}>
          <ThemeKey.Provider value={theme.key}>
            <VisualContainer visual={visual} page={page} model={model} signature={signature} selected={false} register={() => {}} onPointerDown={() => {}} standalone />
          </ThemeKey.Provider>
        </CanvasScale.Provider>
        {focus.table && data && <DataTable visual={visual} model={model} data={data} />}
      </div>
    </div>
  );
}

export function ReportView({ model }: { model: Model }) {
  const { t } = useT();
  const commit = useApp((s) => s.commit);
  const slot = useContext(ReportSlot);
  const { page: page1, page2, slot: focused, selected, formula, set, select, editInteractions, focus, reading, view } = useReport();
  const pageId = slot ? page2 : page1;
  // The panes live in the first report view, or the second when the first is another view.
  const hostsPanes = slot === 0 || view !== "report";
  // Whether this view is on screen (a second report view is only rendered when shown).
  const makeCurrent = () => useReport.getState().slot !== slot && useReport.getState().set({ slot });
  const onScreen = () => slot === 1 || useReport.getState().view === "report";
  const page = currentPage(model, pageId);
  const layout = useLayout();
  const split = layout.split?.view === "report";
  // The panes act on the report view last used.
  const panePage = (split && focused === 1 ? currentPage(model, page2) : currentPage(model, page1)) ?? page;
  const signature = useMemo(() => modelSignature(model), [model]);
  // Sets the theme's format defaults before the canvas and the format pane read them.
  usePageTheme(model);
  const pageRef = useRef(page);
  pageRef.current = page;
  // In narrow windows (a tiled half screen) the panes at the sides share one tabbed column.
  const body = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(Number.POSITIVE_INFINITY);
  useEffect(() => {
    const el = body.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (page && page.id !== pageId) set(slot ? { page2: page.id } : { page: page.id });
  }, [page, pageId, set, slot]);
  const column = useMemo(() => columnAt(layout, width), [layout, width]);
  useEffect(() => {
    if (hostsPanes) useColumn.setState({ panes: column });
  }, [column, hostsPanes]);
  const tab = useColumn((s) => s.tab);
  // Focus mode ends when its visual goes away (undo, another page).
  const focusVisual = focus ? page?.visuals.find((v) => v.id === focus.visual) : undefined;
  useEffect(() => {
    if (focus && !focusVisual) set({ focus: null });
  }, [focus, focusVisual, set]);
  // A selection belongs to its page.
  useEffect(() => {
    const s = useSelection.getState().selection;
    if (s && s.page !== page?.id) useSelection.getState().clear();
  }, [page?.id]);

  const chosen = page ? page.visuals.filter((v) => selected.includes(v.id)) : [];
  const apply = (label: string, visuals: Visual[]) => page && visuals.length && commit(label, visuals.map((v) => updateVisual(page.id, v)));
  const nudge = (dx: number, dy: number) => {
    const p = pageRef.current;
    if (!p) return;
    const vs = p.visuals.filter((v) => useReport.getState().selected.includes(v.id));
    apply(
      "Move visual",
      vs.map((v) => ({
        ...v,
        position: { ...v.position, x: Math.max(0, Math.min(p.width - v.position.width, v.position.x + dx)), y: Math.max(0, Math.min(p.height - v.position.height, v.position.y + dy)) },
      })),
    );
  };
  // Canvas keys only act when focus is on the canvas, not in a pane or field.
  // The toolbar counts: after a click on Align, Escape and Delete are still about the visuals.
  const canvasFocused = () => {
    const a = document.activeElement;
    return !a || a === document.body || !!a.closest(".report-center, .toolbar");
  };
  const hasSelection = () => useReport.getState().selected.length > 0 && onScreen() && !useReport.getState().reading && canvasFocused();
  /** Something is selected, wherever the keyboard is (an open menu has it). */
  const some = () => chosen.length > 0;
  const one = chosen.length === 1 && showsData(chosen[0]!) ? chosen[0]! : null;
  const at = model.report.pages.findIndex((p) => p.id === page?.id);
  // The diagram beside a report has the same keys while the keyboard is in it.
  const zooms = () => onScreen() && !document.activeElement?.closest(".model-view");
  const forPage = () => zoomTarget() === "page";
  const zOrder = (front: boolean) => {
    if (!page) return;
    const zs = page.visuals.map((v) => v.position.z);
    const edge = front ? Math.max(...zs) + 1 : Math.min(...zs) - 1;
    apply(front ? "Bring to front" : "Send to back", chosen.map((v, i) => ({ ...v, position: { ...v.position, z: edge + (front ? i : -i) } })));
  };

  const painter = usePainter();
  const lastPaintPress = useRef(0);
  /** The toolbar's format painter: copies the one selected visual's look for the next
   * visual clicked; a second press within 400ms (a double-click) keeps it on. */
  const pressPainter = () => {
    const now = Date.now();
    const double = now - lastPaintPress.current < 400;
    lastPaintPress.current = now;
    if (painter.armed && double && !painter.sticky) return painter.set({ sticky: true });
    if (painter.armed) return painter.set({ armed: false, sticky: false });
    const source = chosen.length === 1 ? chosen[0]! : null;
    if (source) painter.set({ source: { visualType: source.visualType, objects: source.objects ?? {} }, armed: true, sticky: false });
  };
  const copyFormat = () => {
    const p = pageRef.current;
    const v = p?.visuals.find((x) => x.id === useReport.getState().selected[0]);
    if (v) usePainter.getState().set({ source: { visualType: v.visualType, objects: v.objects ?? {} } });
  };

  /** Copies the selected visuals to the clipboard (and removes them for a cut). */
  const copyVisuals = async (cut: boolean) => {
    const p = pageRef.current;
    const project = useApp.getState().state?.project;
    if (!p || !project) return;
    const vs = p.visuals.filter((v) => useReport.getState().selected.includes(v.id));
    if (!vs.length) return;
    await writeClipboard(copyPayload(project.model, project.path, p, vs));
    if (cut) await commit("Cut visuals", vs.map((v): Change => ({ op: "removeVisual", page: p.id, visual: v.id })));
  };
  const pasteClipboard = async () => {
    const clip = await readClipboard();
    const p = pageRef.current;
    const project = useApp.getState().state?.project;
    if (!clip || !p || !project) return;
    const { visuals, dropped } = pasteVisuals(project.model, p, clip);
    if (!visuals.length) return;
    if (await commit(visuals.length > 1 ? "Paste visuals" : "Paste visual", visuals.map((v): Change => ({ op: "addVisual", page: p.id, visual: v, index: null })))) select(visuals.map((v) => v.id));
    if (dropped) toast({ kind: "info", title: t("Some fields aren't in this model"), detail: t("%1 fields were left out of the pasted visuals.", dropped) });
  };
  const canPaste = () => onScreen() && !useReport.getState().reading && canvasFocused() && !window.getSelection()?.toString();

  const align = (how: Align | "distributeH" | "distributeV") => apply(how.startsWith("distribute") ? "Distribute visuals" : "Align visuals", arrange(chosen, how));
  const alignment = (id: Parameters<typeof cmd>[0], how: Align | "distributeH" | "distributeV", from = 2) => cmd(id, { run: () => align(how), enabled: () => chosen.length >= from });
  const paneCommand = (id: Parameters<typeof cmd>[0], k: PaneId) => cmd(id, { run: () => void togglePane(k), pressed: () => paneInView(layout, k) });
  const addPage = async () => {
    const names = new Set(model.report.pages.map((p) => p.name.toLowerCase()));
    let n = model.report.pages.length + 1;
    while (names.has(t("Page %1", n).toLowerCase())) n++;
    const id = newId();
    // A new page takes the current page's size, unless that is a (small) tooltip page.
    const small = !page || page.tooltip;
    const p: Page = { id, name: t("Page %1", n), width: small ? 1280 : page.width, height: small ? 720 : page.height, filters: [], interactions: [], visuals: [] };
    if (await commit("Add page", [{ op: "addPage", page: p, index: null }])) set(slot ? { page2: id, selected: [], slot } : { page: id, selected: [], slot });
  };
  const viewing = useViewedRoles();

  useBookmarkShortcuts(model);
  // The report view last used takes the keyboard (a second one beside it shares it), and
  // the toolbar's commands, menus and palette act on it.
  useShortcut(...(slot !== focused ? [] : ([
    alignment("toolbar-align-left", "left"),
    alignment("toolbar-align-center", "center"),
    alignment("toolbar-align-right", "right"),
    alignment("toolbar-align-top", "top"),
    alignment("toolbar-align-middle", "middle"),
    alignment("toolbar-align-bottom", "bottom"),
    alignment("toolbar-distribute-h", "distributeH", 3),
    alignment("toolbar-distribute-v", "distributeV", 3),
    cmd("toolbar-bring-front", { run: () => zOrder(true), enabled: () => chosen.length > 0 }),
    cmd("toolbar-send-back", { run: () => zOrder(false), enabled: () => chosen.length > 0 }),
    cmd("toolbar-format-painter", { ...(painter.sticky ? { label: msg("Format painter (stays on; Esc turns it off)") } : {}), run: pressPainter, enabled: () => painter.armed || chosen.length === 1, pressed: () => painter.armed }),
    cmd("toolbar-edit-interactions", { run: () => set({ editInteractions: !editInteractions }), enabled: () => !reading, pressed: () => editInteractions }),
    cmd("toolbar-reading-view", { run: () => set(reading ? { reading: false } : { reading: true, selected: [], editInteractions: false }), pressed: () => reading }),
    paneCommand("toolbar-pane-filters", "filters"),
    paneCommand("toolbar-pane-visualizations", "visualizations"),
    paneCommand("toolbar-pane-fields", "fields"),
    paneCommand("toolbar-pane-bookmarks", "bookmarks"),
    paneCommand("toolbar-pane-selection", "selection"),
    paneCommand("toolbar-pane-sync", "sync"),
    paneCommand("toolbar-pane-agent", "agent"),
    cmd("reset-panes", { run: () => void setLayout(withoutPanes) }),
    cmd("new-page", { run: () => void addPage(), enabled: () => !reading }),
    cmd("page-rename", { run: () => page && useRenaming.setState({ page: page.id, slot }), enabled: () => !reading && onScreen() }),
    cmd("page-hide", { run: () => page && void commit(page.hidden ? msg("Show page") : msg("Hide page"), [{ op: "setPage", page: page.id, settings: { ...pageSettings(page), hidden: !page.hidden } }]), enabled: () => !reading, pressed: () => !!page?.hidden }),
    cmd("page-earlier", { run: () => page && void commit(msg("Move page"), [{ op: "movePage", page: page.id, index: at - 1 }]), enabled: () => !reading && at > 0 }),
    cmd("page-later", { run: () => page && void commit(msg("Move page"), [{ op: "movePage", page: page.id, index: at + 1 }]), enabled: () => !reading && at < model.report.pages.length - 1 }),
    cmd("page-delete", { run: () => page && void commit(msg("Delete page"), [{ op: "removePage", page: page.id }]), enabled: () => !reading && model.report.pages.length > 1 }),
    cmd("stop-viewing", { run: () => useViewAs.getState().stop(), enabled: () => viewing.length > 0 }),
    {
      id: "agent-pane",
      keys: "Ctrl+I",
      label: "Agent pane",
      group: "View",
      run: () => {
        const opening = !paneInView(layout, "agent");
        void togglePane("agent").then(() => opening && focusAgent());
      },
      enabled: () => onScreen() && !useReport.getState().reading,
    },
    cmd("visual-copy", { run: () => void copyVisuals(false), enabled: () => hasSelection() && !window.getSelection()?.toString(), available: some }),
    cmd("visual-cut", { run: () => void copyVisuals(true), enabled: () => hasSelection() && !window.getSelection()?.toString(), available: some }),
    cmd("visual-paste", { run: () => void pasteClipboard(), enabled: canPaste, available: () => !reading }),
    { id: "painter-off", keys: "Escape", label: "Turn off the format painter", group: "Edit", run: () => usePainter.getState().set({ armed: false, sticky: false }), enabled: () => usePainter.getState().armed },
    cmd("format-copy", { run: copyFormat, enabled: () => useReport.getState().selected.length === 1 && hasSelection(), available: () => chosen.length === 1 }),
    cmd("format-paste", {
      run: () => pageRef.current && void paint(pageRef.current.id, useReport.getState().selected),
      enabled: () => !!usePainter.getState().source && hasSelection(),
      available: () => !!painter.source && some(),
    }),
    cmd("visual-delete", { run: () => page && commit("Remove visuals", useReport.getState().selected.map((id): Change => ({ op: "removeVisual", page: page.id, visual: id }))), enabled: hasSelection, available: some }),
    { id: "visual-left", keys: "ArrowLeft", label: "Nudge left", group: "Edit", run: () => nudge(-1, 0), enabled: hasSelection },
    { id: "visual-right", keys: "ArrowRight", label: "Nudge right", group: "Edit", run: () => nudge(1, 0), enabled: hasSelection },
    { id: "visual-up", keys: "ArrowUp", label: "Nudge up", group: "Edit", run: () => nudge(0, -1), enabled: hasSelection },
    { id: "visual-down", keys: "ArrowDown", label: "Nudge down", group: "Edit", run: () => nudge(0, 1), enabled: hasSelection },
    { id: "visual-left8", keys: "Shift+ArrowLeft", label: "Move left by 8", group: "Edit", run: () => nudge(-8, 0), enabled: hasSelection },
    { id: "visual-right8", keys: "Shift+ArrowRight", label: "Move right by 8", group: "Edit", run: () => nudge(8, 0), enabled: hasSelection },
    { id: "visual-up8", keys: "Shift+ArrowUp", label: "Move up by 8", group: "Edit", run: () => nudge(0, -8), enabled: hasSelection },
    { id: "visual-down8", keys: "Shift+ArrowDown", label: "Move down by 8", group: "Edit", run: () => nudge(0, 8), enabled: hasSelection },
    cmd("visual-all", { run: () => page && select(page.visuals.filter((v) => !v.hidden).map((v) => v.id)), enabled: () => onScreen() && canvasFocused(), available: () => !reading && !!page?.visuals.length }),
    cmd("visual-focus", { run: () => one && showAlone(one, false), enabled: () => !!one && onScreen() }),
    cmd("visual-table", { run: () => one && showAlone(one, true), enabled: () => !!one && onScreen() }),
    cmd("visual-sql", { run: () => one && page && askSql(page, one), enabled: () => !!one && onScreen() }),
    cmd("visual-export", { run: () => one && page && askExport(page, one), enabled: () => !!one && onScreen() }),
    {
      id: "context-menu",
      keys: "Shift+F10",
      also: "ContextMenu",
      label: "Open the right-click menu",
      group: "Edit",
      run: () => openMenuByKey(body.current),
      // In a pane the key is for what the keyboard is on there.
      enabled: () => onScreen() && !useReportMenu.getState().target && (document.activeElement === document.body || !!document.activeElement?.closest(".report-center")),
    },
    cmd("zoom-in", { key: forPage, run: () => zoomStep(slot, 1), enabled: () => zooms() && useZoom.getState().scale[slot] < MAX_ZOOM, available: () => useZoom.getState().scale[slot] < MAX_ZOOM }),
    cmd("zoom-out", { key: forPage, run: () => zoomStep(slot, -1), enabled: () => zooms() && useZoom.getState().scale[slot] > MIN_ZOOM, available: () => useZoom.getState().scale[slot] > MIN_ZOOM }),
    cmd("zoom-actual", { key: forPage, run: () => zoomTo(slot, 1), enabled: zooms, available: () => true }),
    cmd("zoom-fit", { key: forPage, run: () => zoomTo(slot, "fit"), enabled: zooms, available: () => true }),
    {
      id: "visual-none",
      keys: "Escape",
      label: "Clear the selection",
      group: "Edit",
      run: () => {
        if (useReport.getState().focus) return set({ focus: null });
        select([]);
        useSelection.getState().clear();
      },
      enabled: () => onScreen() && canvasFocused() && (useReport.getState().selected.length > 0 || !!useSelection.getState().selection || !!useReport.getState().focus),
    },
    cmd("visual-duplicate", {
      run: async () => {
        if (!page) return;
        const copies = page.visuals
          .filter((v) => useReport.getState().selected.includes(v.id))
          .map((v) => ({ ...v, id: newId(), position: { ...v.position, x: Math.min(page.width - v.position.width, v.position.x + 16), y: Math.min(page.height - v.position.height, v.position.y + 16) } }));
        if (await commit("Duplicate visuals", copies.map((v): Change => ({ op: "addVisual", page: page.id, visual: v, index: null })))) select(copies.map((v) => v.id));
      },
      enabled: hasSelection,
      available: () => chosen.length > 0,
    }),
    cmd("manage-roles", { run: () => useRolesDialog.getState().set("manage"), enabled: () => onScreen() }),
    cmd("view-as", { run: () => useRolesDialog.getState().set("viewAs"), enabled: () => onScreen() && !!model.roles?.length }),
    cmd("new-measure", { run: () => model.tables[0] && set({ formula: `new:${(useReport.getState().field?.table ?? model.tables[0].id)}` }), enabled: () => model.tables.length > 0 }),
    cmd("new-quick-measure", { run: () => model.tables[0] && set({ quick: useReport.getState().field?.table ?? model.tables[0].id }), enabled: () => model.tables.length > 0 }),
    // Every visual type can be added from the command palette.
    ...VISUALS.map((d) => ({
      id: `add-visual-${d.type}`,
      keys: "",
      label: d.label,
      group: "Edit" as const,
      run: async () => {
        if (!page) return;
        const v = newVisual(page, d.type, canvasPointer.at);
        if (await commit("Add visual", [{ op: "addVisual", page: page.id, visual: v, index: null }])) select([v.id]);
      },
      enabled: () => onScreen() && !!page,
    })),
  ] as Shortcut[])));

  if (!page) return <div className="main-empty">{t("This report has no pages.")}</div>;
  const renderPane = (k: PaneId) => {
    const pg = panePage!;
    if (k === "bookmarks") return <BookmarksPane model={model} page={pg} />;
    if (k === "selection") return <SelectionPane model={model} page={pg} />;
    if (k === "sync") return <SyncSlicersPane model={model} page={pg} />;
    if (k === "filters") return <FiltersPane model={model} page={pg} />;
    if (k === "visualizations") return <VisualizationsPane model={model} page={pg} />;
    if (k === "agent") return <AgentPane model={model} page={pg} view={slot === 1 ? view : (layout.split?.view ?? "report")} />;
    return <FieldsPane model={model} page={pg} />;
  };
  const spots = (place: Place) =>
    (reading || !hostsPanes ? [] : spotsAt(layout, place))
      .filter((s) => !s.some((k) => column?.includes(k)))
      .map((s, i) => <PaneSpot key={s[s.length - 1]} panes={s} front={frontOf(layout, s)} place={place} layout={layout} first={i === 0} render={renderPane} />);
  const bottom = spots("bottom");
  return (
    <div className={`report-view ${reading ? "is-reading" : ""}`}>
      {formula && <FormulaBar model={model} />}
      <QuickMeasureDialog model={model} />
      <PrintLayout model={model} />
      <ManageRolesDialog model={model} />
      <ThemeEditor model={model} />
      <ViewAsDialog model={model} />
      <div
        className="report-body"
        ref={body}
      >
        {spots("left")}
        <div className="report-middle">
        {/* Using a canvas (pointer or keyboard) makes its view the one the panes act on; the panes themselves don't. */}
        <div className="report-center" onPointerDownCapture={makeCurrent} onFocusCapture={makeCurrent}>
          <ViewAsBanner model={model} />
          <DrillBar model={model} page={page} />
          <Canvas model={model} page={page} signature={signature} />
          <ReportMenu model={model} page={page} slot={slot} />
          {focusVisual && <FocusView model={model} page={page} visual={focusVisual} table={!!focus?.table} signature={signature} />}
          <PageTabs model={model} page={page} reading={reading} addPage={() => void addPage()} />
        </div>
          {bottom.length > 0 && <PaneBottom height={layout.bottomHeight}>{bottom}</PaneBottom>}
        </div>
        {column && !reading && hostsPanes && <PaneSpot panes={column} front={columnTab({ panes: column, tab })!} place="right" layout={layout} column first render={renderPane} />}
        {spots("right")}
        {spots("float")}
        {hostsPanes && <PaneDragLayer />}
      </div>
    </div>
  );
}

/** On a page drilled through to: what it shows, and the way back. Leaving the page
 * ends the drill through. */
function DrillBar({ model, page }: { model: Model; page: Page }) {
  const { t } = useT();
  const d = useDrillThrough((s) => s.current);
  useEffect(() => {
    const cur = useDrillThrough.getState().current;
    if (cur && cur.target !== page.id) useDrillThrough.getState().set(null);
  }, [page.id]);
  if (!d || d.target !== page.id) return null;
  const from = model.report.pages.find((p) => p.id === d.from);
  return (
    <div className="drill-bar" role="region" aria-label={t("Drill through")}>
      <IconButton label={from ? t("Back to %1", from.name) : t("Back")} icon={<ArrowLeft size={15} />} onPress={drillBack} />
      <span className="drill-bar-point">
        {d.point.map((p, i) => (
          <span key={i}>
            {i > 0 && ", "}
            {projectionName(model, p.field, t)}: <b>{p.value ?? t("(Blank)")}</b>
          </span>
        ))}
      </span>
    </div>
  );
}
