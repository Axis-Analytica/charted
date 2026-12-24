// Export data: every row of a visual, as it is filtered now, as a CSV, Excel or Parquet
// file. The core writes the file (crates/engine/src/export.rs); nothing of it passes
// through here, and a message with a Cancel button stands while it runs.
import { useEffect, useState } from "react";
import { create } from "zustand";
import { errorMessage, isApiError, transport } from "../bridge";
import type { ExportedFile } from "../bridge/generated/ExportedFile";
import type { ExportFormat } from "../bridge/generated/ExportFormat";
import type { Page } from "../bridge/generated/Page";
import type { Visual } from "../bridge/generated/Visual";
import { msg, t as translate, tn, useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useApp } from "../state/app";
import { newId, visualTitle } from "../state/report";
import { toast, useToasts } from "../state/toasts";
import { visualContext } from "./data";
import { visualDef } from "./registry";

interface ExportStore {
  asked: { page: Page; visual: Visual } | null;
  /** The last choices, until charted is closed. */
  format: ExportFormat;
  guard: boolean;
}

const useExport = create<ExportStore>()(() => ({ asked: null, format: "csv", guard: true }));

export const askExport = (page: Page, visual: Visual) => useExport.setState({ asked: { page, visual } });

const FORMATS: { id: ExportFormat; label: string; name: string; extension: string; about: string }[] = [
  { id: "csv", label: "CSV", name: "CSV", extension: "csv", about: msg("Text that any program reads. Numbers and dates are written in full, not as the visual shows them.") },
  { id: "excel", label: msg("Excel workbook"), name: "Excel", extension: "xlsx", about: msg("Real numbers and dates, with their number formats. Rows past the 1,048,576 of a sheet go on further sheets.") },
  { id: "parquet", label: "Parquet", name: "Parquet", extension: "parquet", about: msg("Small and exact, with types: for DuckDB, Python, R and other data tools.") },
];

export function ExportDialog() {
  const { t } = useT();
  const { asked, format, guard } = useExport();
  const project = useApp((s) => s.state?.project?.path);
  const [picking, setPicking] = useState(false);
  const close = () => useExport.setState({ asked: null });
  // Its visual goes with the project.
  useEffect(() => close, [project]);
  if (!asked) return null;

  const start = async () => {
    const { page, visual } = asked;
    const f = FORMATS.find((x) => x.id === format)!;
    // What the visual shows now, not after the file has been named.
    const context = visualContext(visual, page);
    setPicking(true);
    const path = await transport.pick({ title: t("Export data"), saveAs: `${nameOf(visual).replace(/[/\\?%*:|"<>]/g, "-")}.${f.extension}`, filters: [{ name: f.name, extensions: [f.extension] }] }).finally(() => setPicking(false));
    if (!path) return;
    close();
    await run(visual.id, path, format, guard, context);
  };

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("Export data")}
      width={460}
      footer={
        <>
          <Button variant="ghost" onPress={close}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" onPress={() => void start()} isDisabled={picking} autoFocus>
            {t("Choose where to save…")}
          </Button>
        </>
      }
    >
      <p className="dialog-message">{t("Every row behind \"%1\", under the filters, slicers and selections that apply to it now. Totals are left out.", nameOf(asked.visual))}</p>
      <div className="export-formats" role="radiogroup" aria-label={t("File format")}>
        {FORMATS.map((f) => (
          <label key={f.id} className={`export-format ${f.id === format ? "is-on" : ""}`}>
            <input type="radio" name="export-format" checked={f.id === format} onChange={() => useExport.setState({ format: f.id })} />
            <span>
              <span className="export-format-name">{t(f.label)}</span>
              <span className="export-format-about">{t(f.about)}</span>
            </span>
          </label>
        ))}
      </div>
      {format === "csv" && (
        <label className="check export-guard">
          <input type="checkbox" checked={guard} onChange={(e) => useExport.setState({ guard: e.target.checked })} />
          <span>
            {t("Protect against formulas")}
            <span className="export-format-about">{t("Puts an apostrophe before text that starts with =, +, - or @, which a spreadsheet would run. Numbers stay as they are. Turn it off for a program that needs the exact text.")}</span>
          </span>
        </label>
      )}
    </Dialog>
  );
}

function nameOf(visual: Visual): string {
  const model = useApp.getState().state?.project?.model;
  return (model && visualTitle(model, visual, translate)) || translate(visualDef(visual.visualType)?.label ?? "Visual");
}

async function run(visual: string, path: string, format: ExportFormat, guard: boolean, context: ReturnType<typeof visualContext>) {
  const t = translate;
  const tag = `export:${newId()}`;
  let stopped = false;
  const cancel = () => {
    stopped = true;
    void transport.data({ type: "cancel", tags: [tag] }).catch(() => {});
  };
  const waiting = toast({ kind: "info", title: t("Exporting the data…"), detail: path, cancel });
  try {
    const out = JSON.parse(new TextDecoder().decode(await transport.data({ type: "exportVisual", visual, path, format, guard, tag, ...context }))) as ExportedFile;
    const notes = [
      path,
      out.sheets > 1 ? tn("Split over %n sheets, since a sheet holds 1,048,576 rows.", out.sheets) : "",
      out.guarded ? tn("%n texts that look like formulas have an apostrophe in front.", out.guarded, "%n text that looks like a formula has an apostrophe in front.") : "",
      out.asText ? tn("%n values that an Excel cell can't hold are written as text.", out.asText, "%n value that an Excel cell can't hold is written as text.") : "",
    ].filter(Boolean);
    toast({ kind: "success", stay: notes.length > 1, title: tn("Exported %n rows", out.rows, "Exported %n row"), detail: notes.join("\n") });
  } catch (e) {
    if (isApiError(e) && e.code === "cancelled") {
      // Closing the project stops it too, and says enough by itself.
      if (stopped) toast({ kind: "info", title: t("The export was cancelled. No file was written.") });
    } else toast({ kind: "error", title: errorMessage(e) });
  } finally {
    useToasts.getState().dismiss(waiting);
  }
}
