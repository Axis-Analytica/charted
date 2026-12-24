import { useState } from "react";
import { errorMessage, transport } from "../bridge";
import type { ExportNote } from "../bridge/generated/ExportNote";
import type { ModelDiff } from "../bridge/generated/ModelDiff";
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useApp } from "../state/app";
import { dataJson } from "../state/dataview";
import { toast } from "../state/toasts";
import { cmd } from "./catalog";
import { useShortcut } from "./shortcuts";
import { exportPdf } from "../report/PrintLayout";
import { effectiveTheme } from "../report/themes";
import { ExportReport } from "./ExportReport";

const OSSIE = [{ name: "Apache Ossie", extensions: ["yaml", "yml"] }];
/** charted on GitHub: problems go to its issues, ideas and questions to Discussions. */
const REPO = "https://github.com/Axis-Analytica/charted";
const BUNDLE = [{ name: "charted bundle", extensions: ["chartedz"] }];
/** Opens the choice of GitHub issues in the browser. */
export const reportProblem = () => void transport.openIssue(`${REPO}/issues/new/choose`);
export const openDiscussions = () => void transport.openIssue(`${REPO}/discussions`);
/** The guide: charted's README on GitHub, the one page of documentation the shell opens. */
export const openDocs = () => void transport.openIssue(`${REPO}#readme`);

/** What the File menu and Export do that asks for more first (where to export to, what an
 * import changes): the commands and their dialogs. The menus are drawn by TopBar.tsx, and
 * on macOS by the system (nativeMenu.ts). */
export function FileCommands({ project }: { project: ProjectSnapshot }) {
  const { t } = useT();
  const rpc = useApp((s) => s.rpc);
  const [pending, setPending] = useState<{ path: string; diff: ModelDiff } | null>(null);
  const [exporting, setExporting] = useState<{ dir: string; withData: boolean; folder: string } | null>(null);
  /** What Power BI does differently; null until the core has said. */
  const [notes, setNotes] = useState<ExportNote[] | null>(null);

  const exportPbip = async () => {
    const dir = await transport.pick({ title: t("Export to a folder for Power BI"), directory: true, create: true });
    if (!dir) return;
    setNotes(null);
    setExporting({ dir, withData: true, folder: "" });
    try {
      setNotes(await dataJson<ExportNote[]>({ type: "exportCheck", themed: appTheme() !== null }));
    } catch (e) {
      // An export can go ahead without its report, but not without a word.
      setNotes([]);
      toast({ kind: "error", title: errorMessage(e) });
    }
  };
  /** The app's theme, for a report that has none of its own. */
  const appTheme = () => {
    const own = project.model.report.theme;
    const shown = effectiveTheme(own, useApp.getState().look.theme);
    return shown === own ? null : shown;
  };
  const runExport = async () => {
    if (!exporting) return;
    const { dir, withData, folder } = exporting;
    setExporting(null);
    if (await rpc({ type: "exportPbip", dir, options: { withData, sourceFolder: folder.trim() || null, theme: appTheme() ?? undefined } }, t("Exporting…"))) {
      toast({ kind: "success", title: t("Exported a Power BI project"), detail: `${dir}/${project.name}.pbip` });
    }
  };
  const exportOssie = async () => {
    const path = await transport.pick({ title: t("Export the model as Apache Ossie"), saveAs: `${project.name}.ossie.yaml`, filters: OSSIE });
    if (!path) return;
    if (await rpc({ type: "exportOssie", path })) toast({ kind: "success", title: t("Exported the model"), detail: path });
  };
  const importOssie = async () => {
    const path = await transport.pick({ title: t("Import an Apache Ossie model"), filters: OSSIE });
    if (!path) return;
    try {
      setPending({ path, diff: await dataJson<ModelDiff>({ type: "ossieDiff", path }) });
    } catch (e) {
      toast({ kind: "error", title: errorMessage(e) });
    }
  };
  const saveBundle = async () => {
    const path = await transport.pick({ title: t("Save as a bundle to share"), saveAs: `${project.name}.chartedz`, filters: BUNDLE });
    if (!path) return;
    if (await rpc({ type: "saveBundle", path }, t("Saving…"))) toast({ kind: "success", title: t("Saved a bundle"), detail: path });
  };
  const apply = async () => {
    if (!pending) return;
    const { path } = pending;
    setPending(null);
    if (await rpc({ type: "importOssie", path })) toast({ kind: "success", title: t("Imported the model") });
  };

  useShortcut(
    cmd("export-pbip", { run: exportPbip }),
    cmd("export-ossie", { run: exportOssie }),
    cmd("import-ossie", { run: importOssie }),
    cmd("save-bundle", { run: saveBundle }),
    cmd("export-pdf", { run: () => void exportPdf(t) }),
  );

  const diff = pending?.diff;
  return (
    <>
      <Dialog
        open={!!exporting}
        onOpenChange={(o) => !o && setExporting(null)}
        title={t("Export Power BI project")}
        width={notes?.length ? 640 : 520}
        footer={
          <>
            <Button variant="ghost" onPress={() => setExporting(null)}>
              {t("Cancel")}
            </Button>
            <Button variant="primary" onPress={runExport} isDisabled={!notes}>
              {t("Export")}
            </Button>
          </>
        }
      >
        {exporting && (
          <div className="export-pbip">
            <p className="dialog-message mono">{exporting.dir}</p>
            {project.madeUp.length > 0 && <p className="import-diff-warning">{t("This project has made-up data, which Power BI shows like any other. Say so to whoever gets the export.")}</p>}
            <label className="check-row">
              <input type="checkbox" checked={exporting.withData} onChange={(e) => setExporting({ ...exporting, withData: e.target.checked })} />
              <span>{t("Copy the data files into the export")}</span>
            </label>
            <label className="field">
              <span className="field-label">{t("Folder Power BI reads the data from")}</span>
              <input
                className="input"
                value={exporting.folder}
                placeholder={exporting.withData ? exporting.dir : project.path.slice(0, Math.max(project.path.lastIndexOf("/"), project.path.lastIndexOf("\\")))}
                aria-label={t("Folder Power BI reads the data from")}
                onChange={(e) => setExporting({ ...exporting, folder: e.target.value })}
              />
              <span className="field-hint">{t("Opening it on Windows? Type where the folder will be there, such as C:\\Users\\you\\Documents\\Sales\\. Power BI calls it the SourceFolder parameter, and you can change it later in Transform data.")}</span>
            </label>
            {notes && <ExportReport notes={notes} />}
          </div>
        )}
      </Dialog>
      <Dialog
        open={!!pending}
        onOpenChange={(o) => !o && setPending(null)}
        title={t("Import Apache Ossie model")}
        width={560}
        footer={
          <>
            <Button variant="ghost" onPress={() => setPending(null)}>
              {t("Cancel")}
            </Button>
            <Button variant="primary" isDisabled={!diff?.differences.length} onPress={apply}>
              {t("Import")}
            </Button>
          </>
        }
      >
        {diff && (
          <div className="import-diff">
            <p className="dialog-message">
              {diff.differences.length === 0 ? t("0 differences: this document matches the model.") : t("%1 differences. Importing replaces the model; the report is kept, and Undo reverts it.", diff.differences.length)}
            </p>
            {diff.differences.length > 0 && (
              <ul className="import-diff-list">
                {diff.differences.map((d) => (
                  <li key={d}>{d}</li>
                ))}
              </ul>
            )}
            {diff.warnings.map((w) => (
              <p key={w} className="import-diff-warning">
                {w}
              </p>
            ))}
          </div>
        )}
      </Dialog>
    </>
  );
}
