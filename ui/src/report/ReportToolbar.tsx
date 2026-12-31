// The report view's toolbar, or in the reading view the way back. What it holds is in
// app/toolbars.ts; ReportView says what each command does.
import { Pencil } from "lucide-react";
import { useContext } from "react";
import type { Model } from "../bridge/generated/Model";
import { Toolbar } from "../app/Toolbar";
import { DATA_GROUP, reportToolbar } from "../app/toolbars";
import { ViewClose } from "../app/viewClose";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { currentPage, useReport } from "../state/report";

/** `slot`: the report view it works on. `primary`: the first view, with Get data. */
export function ReportToolbar({ model, slot, primary }: { model: Model; slot: 0 | 1; primary: boolean }) {
  const { t, tn } = useT();
  const close = useContext(ViewClose);
  const { page, page2, selected, reading, editInteractions, set } = useReport();
  const visuals = currentPage(model, slot ? page2 : page)?.visuals ?? [];
  const count = visuals.filter((v) => selected.includes(v.id)).length;
  if (reading)
    return (
      <div className="toolbar is-reading" role="toolbar" aria-label={t("Reading view")}>
        <span className="toolbar-lead">{t("Reading view")}</span>
        <span className="toolbar-space" />
        <Button size="sm" icon={<Pencil size={14} />} onPress={() => set({ reading: false })}>
          {t("Edit report")}
        </Button>
        {close}
      </div>
    );
  const { groups, steps, extra } = reportToolbar(count, editInteractions);
  return <Toolbar label={t("Report toolbar")} groups={primary ? groups : groups.filter((g) => g !== DATA_GROUP)} steps={steps} extra={extra} lead={count ? { selected: tn("%n selected", count, "%n selected") } : {}} />;
}
