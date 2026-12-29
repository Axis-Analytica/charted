// The Agent pane beside the Data, Model and Transform data views. A report has its panes
// in the report view (ReportView.tsx); while none is on screen this shows the one pane that
// is about the whole project, where the layout has it.
import type { ReactNode } from "react";
import type { Model } from "../bridge/generated/Model";
import type { Place } from "../bridge/generated/Place";
import { cmd } from "../app/catalog";
import { movePane, paneOf, showPane, useLayout } from "../app/layout";
import { useShortcut } from "../app/shortcuts";
import { PaneDragLayer } from "../report/paneDrag";
import { PaneBottom, PaneSpot } from "../report/PaneHost";
import type { View } from "../state/report";
import { AgentPane } from "./AgentPane";
import { focusAgent } from "./focus";

const AGENT = ["agent"] as const;

/** `view`: the view to show it beside, or null while a report has the panes. */
export function AgentBeside({ model, view, children }: { model: Model; view: Exclude<View, "report"> | null; children: ReactNode }) {
  const layout = useLayout();
  const place = paneOf(layout, "agent").place;
  const spot = (at: Place) => view && place === at && <PaneSpot panes={[...AGENT]} front="agent" place={at} layout={layout} alone first render={() => <AgentPane model={model} page={null} view={view} />} />;
  const bottom = spot("bottom");
  return (
    <div className={view ? "report-body agent-beside" : "agent-beside is-off"}>
      {view && <Commands open={place !== "hidden"} />}
      {spot("left")}
      <div className={view ? "report-middle" : "agent-off"}>
        {children}
        {bottom && <PaneBottom height={layout.bottomHeight}>{bottom}</PaneBottom>}
      </div>
      {spot("right")}
      {spot("float")}
      {view && <PaneDragLayer />}
    </div>
  );
}

/** The pane's commands, which the report view has while a report is shown. No tab can be in
 * front of the pane here, so open is in view. */
function Commands({ open }: { open: boolean }) {
  const toggle = () => (open ? movePane("agent", "hidden") : showPane("agent"));
  useShortcut(
    cmd("toolbar-pane-agent", { run: () => void toggle(), pressed: () => open }),
    { id: "agent-pane", keys: "Ctrl+I", label: "Agent pane", group: "View", run: () => void toggle().then(() => !open && focusAgent()) },
  );
  return null;
}
