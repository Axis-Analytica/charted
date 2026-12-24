// The data view's toolbar: a new column, finding a value, and the panes about the
// selected column. DataView.tsx says what each command does.
import { Toolbar } from "../../app/Toolbar";
import { DATA_GROUPS, DATA_STEPS } from "../../app/toolbars";
import { useT } from "../../i18n";

/** `primary`: the first view, whose toolbar has Get data and Refresh. */
export function DataToolbar({ primary }: { primary: boolean }) {
  const { t } = useT();
  return <Toolbar label={t("Data view toolbar")} groups={primary ? DATA_GROUPS : DATA_GROUPS.slice(1)} steps={DATA_STEPS} />;
}
