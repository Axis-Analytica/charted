// The data view's toolbar: a new column, finding a value, and the panes about the
// selected column. DataView.tsx says what each command does.
import { Toolbar } from "../../app/Toolbar";
import { DATA_GROUPS, DATA_STEPS, withAgent } from "../../app/toolbars";
import { useT } from "../../i18n";

/** `primary`: the first view, whose toolbar has Get data and Refresh. `agent`: it opens the
 * Agent pane too. */
export function DataToolbar({ primary, agent }: { primary: boolean; agent: boolean }) {
  const { t } = useT();
  const groups = primary ? DATA_GROUPS : DATA_GROUPS.slice(1);
  return <Toolbar label={t("Data view toolbar")} groups={agent ? withAgent(groups) : groups} steps={DATA_STEPS} />;
}
