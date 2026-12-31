import { lazy, Suspense, useEffect, useRef, useState } from "react";
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import { useT } from "../i18n";
import { X } from "lucide-react";
import { Button, IconButton } from "../kit/Button";
import { Banner, Spinner } from "../kit/misc";
import { useApp } from "../state/app";
import { toast } from "../state/toasts";
import { cmd } from "../app/catalog";
import { CommandButton } from "../app/commandViews";
import { useShortcut } from "../app/shortcuts";
import { TopBar } from "../app/TopBar";
import { cycleRegion } from "../app/regions";
import { startViewDrag, useHeld, ViewDragLayer } from "../app/viewDrag";
import { preloadDaxEditor } from "../dax/LazyDaxEditor";
import { StatusBar } from "./StatusBar";
import { AgentBeside } from "../agent/AgentBeside";
import { PageSnapshot } from "../agent/PageSnapshot";
// The data, model and query views load on first use, keeping the initial download small.
const DataView = lazy(() => import("./data/DataView").then((m) => ({ default: m.DataView })));
import { useDataView } from "../state/dataview";
import { useOpenItems } from "../state/looking";
import { canvasPointer, type View, useReport } from "../state/report";
import { ReportToolbar } from "../report/ReportToolbar";
import { ReportView } from "../report/ReportView";
import { ReportSlot } from "../report/slot";
import { activeView, setLayout, useLayout } from "../app/layout";
import { ViewClose } from "../app/viewClose";
import { forgetUnfinished } from "../state/unfinished";
import { TablesPanel } from "./TablesPanel";
import { DataToolbar } from "./data/DataToolbar";
import { FileCommands } from "../app/FileMenu";
import { ImportReportDialog } from "../app/ImportReport";
const ModelView = lazy(() => import("../model/ModelView").then((m) => ({ default: m.ModelView })));
const QueryEditor = lazy(() => import("../query/QueryEditor").then((m) => ({ default: m.QueryEditor })));
import { refreshData } from "../query/refresh";
import { SourceBanner } from "../query/SourceBanner";

export function ProjectView({ project }: { project: ProjectSnapshot }) {
  const { t } = useT();
  const { held } = useHeld();
  const open = useReport((s) => s.view);
  const view = held?.view ?? open;
  const setView = (v: View) => useReport.getState().set({ view: v });
  const rpc = useApp((s) => s.rpc);
  const [selected, setSelected] = useState<string | null>(project.model.tables[0]?.id ?? null);
  useEffect(() => {
    if (selected && !project.model.tables.some((x) => x.id === selected)) setSelected(project.model.tables[0]?.id ?? null);
  }, [project, selected]);
  // The Fields pane asks for a table (its properties, or a new column).
  const goTo = useDataView((s) => s.goTo?.table);
  useEffect(() => {
    if (goTo) setSelected(goTo);
  }, [goTo]);
  // Sort, filters and selection belong to the project they were made in.
  useEffect(() => {
    useDataView.getState().reset();
    forgetUnfinished();
    useReport.getState().set({ page: null, selected: [], formula: null, field: null });
    canvasPointer.at = null;
  }, [project.path]);

  const save = async () => {
    if (await rpc({ type: "save" })) toast({ kind: "success", title: t("Saved %1", project.name) });
  };
  const undo = () => rpc({ type: "undo" });
  const redo = () => rpc({ type: "redo" });
  useEffect(preloadDaxEditor, []);
  useShortcut(
    { id: "next-region", keys: "F6", label: "Next region", group: "View", global: true, run: () => cycleRegion(false) },
    { id: "previous-region", keys: "Shift+F6", label: "Previous region", group: "View", global: true, run: () => cycleRegion(true) },
  );
  useShortcut(
    cmd("save", { run: save }),
    // The query editor has its own undo for its draft.
    cmd("refresh", { run: () => void refreshData(project), enabled: () => project.queries.length > 0 }),
    cmd("undo", { run: undo, enabled: () => !!useApp.getState().state?.project?.undoLabel && activeView() !== "query" }),
    cmd("redo", { run: redo, enabled: () => !!useApp.getState().state?.project?.redoLabel && activeView() !== "query" }),
    cmd("report-view", { run: () => setView("report"), pressed: () => view === "report" }),
    cmd("data-view", { run: () => setView("data"), pressed: () => view === "data" }),
    cmd("model-view", { run: () => setView("model"), pressed: () => view === "model" }),
    cmd("query-view", { run: () => setView("query"), pressed: () => view === "query" }),
  );

  const table = project.model.tables.find((x) => x.id === selected) ?? null;
  // For the agent: "this table" is the one shown.
  useEffect(() => useOpenItems.setState({ table: table?.id ?? null }), [table?.id]);
  const slot = useReport((s) => s.slot);
  const split = useLayout().split;
  // A second view of the same kind only makes sense for reports (two pages).
  const second = held ? held.second : split && (split.view !== view || view === "report") ? split.view : null;
  // A view that was just opened is the one in use, until the other is. One that was there
  // already and only changed sides is as much in use as it was.
  const before = useRef<(View | null)[]>([]);
  useEffect(() => {
    const was = before.current;
    before.current = [view, second];
    const { active, set } = useReport.getState();
    if (!was.includes(view) || (active !== view && active !== second)) set({ active: view });
  }, [view, second]);
  // The panes, page buttons and shortcuts act on a report view that is shown: the second
  // when it is the only report, the first when there is no second.
  useEffect(() => {
    const only = second === "report" && view !== "report" ? 1 : second === "report" ? null : 0;
    if (only !== null && useReport.getState().slot !== only) useReport.getState().set({ slot: only });
  }, [view, second]);
  // A report on screen has the Agent pane among its own.
  const noReport = view !== "report" && second !== "report" ? view : null;
  const views = useRef<HTMLDivElement>(null);
  const closeSecond = async () => {
    if (!(await setLayout((l) => ({ ...l, split: undefined })))) return;
    // The button is gone: the keyboard goes to the view that stays.
    document.querySelector<HTMLElement>(`[data-view-button="${view}-view"] button`)?.focus();
  };
  const dragDivider = (e: React.PointerEvent) => {
    const box = views.current?.getBoundingClientRect();
    if (!box || !split) return;
    e.preventDefault();
    const rtl = document.documentElement.dir === "rtl";
    let ratio = split.ratio;
    const move = (m: PointerEvent) => {
      ratio = Math.max(0.2, Math.min(0.8, ((rtl ? box.right - m.clientX : m.clientX - box.left) / box.width)));
      const slots = views.current?.querySelectorAll<HTMLElement>(":scope > .view-slot");
      if (slots?.[0]) slots[0].style.flex = `${ratio} 1 0`;
      if (slots?.[1]) slots[1].style.flex = `${1 - ratio} 1 0`;
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      void setLayout((l) => ({ ...l, split: l.split ? { ...l.split, ratio } : l.split }));
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  return (
    <div className="shell">
      <TopBar project={project} />
      <FileCommands project={project} />
      {project.recovery && (
        <Banner
          tone="warning"
          actions={
            <>
              <Button size="sm" variant="ghost" onPress={() => rpc({ type: "discardRecovery" })}>
                {t("Discard")}
              </Button>
              <Button size="sm" variant="primary" onPress={() => rpc({ type: "restoreRecovery" })}>
                {t("Restore")}
              </Button>
            </>
          }
        >
          {t("charted found unsaved changes from %1. Restore them?", new Date(project.recovery.savedAt * 1000).toLocaleString())}
        </Banner>
      )}
      {project.warnings.length > 0 && <Banner tone="info">{t("Some parts of the model were imported with warnings: %1", project.warnings.join("; "))}</Banner>}
      <SourceBanner project={project} />
      {project.importReport && <ImportReportDialog report={project.importReport} />}
      <div className="workspace">
        <div className="rail">
          {/* Pressed, a button switches the view; dragged onto the page, it opens that view beside. */}
          <nav aria-label={t("Views")} onPointerDownCapture={(e) => startViewDrag(e, { view, second }, split?.ratio ?? 0.5)}>
            {(["report-view", "data-view", "model-view", "query-view"] as const).map((id) => (
              <div key={id} data-view-button={id}>
                <CommandButton id={id} text />
              </div>
            ))}
          </nav>
          <div role="group" aria-label="charted">
            <CommandButton id="settings" text />
            <CommandButton id="about" text />
          </div>
        </div>
        <AgentBeside model={project.model} view={noReport}>
        {(() => {
          const agent = (slot: 0 | 1) => !!noReport && slot === 0;
          const primary = (slot: 0 | 1) => slot === 0;
          const toolbar = (kind: View, slot: 0 | 1) => (kind === "report" ? <ReportToolbar model={project.model} slot={slot} primary={primary(slot)} /> : kind === "data" ? <DataToolbar primary={primary(slot)} agent={agent(slot)} /> : null);
          const render = (kind: View, slot: 0 | 1) =>
            kind === "report" ? (
              <main className="main">
                <ReportSlot.Provider value={slot}>
                  <ReportView model={project.model} />
                </ReportSlot.Provider>
              </main>
            ) : kind === "model" ? (
              <main className="main">
                <Suspense fallback={<ViewLoading />}>
                  <ModelView model={project.model} primary={primary(slot)} agent={agent(slot)} />
                </Suspense>
              </main>
            ) : kind === "query" ? (
              <main className="main">
                <Suspense fallback={<ViewLoading />}>
                  <QueryEditor project={project} agent={agent(slot)} />
                </Suspense>
              </main>
            ) : (
              <div className="data-view">
                <TablesPanel
                  project={project}
                  selected={selected}
                  onSelect={setSelected}
                  onSelectColumn={(tableId, column) => {
                    setSelected(tableId);
                    useDataView.getState().select(tableId, column);
                  }}
                />
                <main className="main">
                  <Suspense fallback={<ViewLoading />}>
                    {table ? <DataView key={`${project.path}\n${table.id}`} project={project} table={table} /> : <div className="main-empty">{t("This project has no tables yet.")}</div>}
                  </Suspense>
                </main>
              </div>
            );
          // Two views side by side (a layout's split), each under its own toolbar. Two
          // reports share one, which works on the page last used. One view is the same tree
          // without the second, and each has its kind as its key: opening, closing or moving
          // the other never makes a view anew, which would lose what is being written in it.
          const shared = view === "report" && second === "report";
          const close = second && (
            <div className="toolbar-group view-close">
              <IconButton label={t("Close this view")} icon={<X size={15} />} onPress={() => void closeSecond()} />
            </div>
          );
          // Only a change is written: a pane that takes the keyboard back when it is drawn
          // again would otherwise go round and round.
          const use = (kind: View) => useReport.getState().active !== kind && useReport.getState().set({ active: kind });
          const shown = (kind: View, slot: 0 | 1) => (
            <div
              key={slot && kind === view ? `${kind}-2` : kind}
              className={`view-slot is-${kind} ${slot ? "can-close" : ""}`}
              style={second ? { flex: `${slot ? 1 - (split?.ratio ?? 0.5) : (split?.ratio ?? 0.5)} 1 0` } : undefined}
              onPointerDownCapture={() => use(kind)}
              onFocusCapture={() => use(kind)}
            >
              <ViewClose.Provider value={slot ? close : null}>
                {!shared && toolbar(kind, slot)}
                {render(kind, slot)}
              </ViewClose.Provider>
            </div>
          );
          return (
            <div className="view-area">
              {shared && <ViewClose.Provider value={close}>{toolbar("report", slot)}</ViewClose.Provider>}
              <div className={second ? "views" : "view-single"} ref={views}>
                {[
                  shown(view, 0),
                  second && <div key="divider" className="view-divider" role="separator" aria-orientation="vertical" aria-label={t("Resize the views")} onPointerDown={dragDivider} />,
                  second && shown(second, 1),
                ]}
              </div>
            </div>
          );
        })()}
        </AgentBeside>
      </div>
      <StatusBar project={project} table={view === "data" ? table : null} />
      <PageSnapshot model={project.model} />
      <ViewDragLayer />
    </div>
  );
}

function ViewLoading() {
  return (
    <div className="main-empty">
      <Spinner size={18} />
    </div>
  );
}
