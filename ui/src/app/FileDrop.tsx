// What a file dragged onto the window shows: a frame while it is over the window, and,
// for a project dropped where the page gets no path (dropFiles.ts), the question that
// leads to the file dialog.
import { Upload } from "lucide-react";
import { useT } from "../i18n";
import { ConfirmDialog } from "../kit/Dialog";
import { useFileDrop } from "./dropFiles";
import { openFile } from "./projects";

export function FileDrop() {
  const { t } = useT();
  const over = useFileDrop((s) => s.over);
  const locate = useFileDrop((s) => s.locate);
  return (
    <>
      {over && (
        <div className="file-drop" aria-hidden>
          <div className="file-drop-card">
            <Upload size={26} />
            <strong>{t("Drop to open")}</strong>
            <span>{t("A CSV, Excel, JSON or Parquet file, or a Power BI project")}</span>
          </div>
        </div>
      )}
      <ConfirmDialog
        open={!!locate}
        title={t("Choose %1 to open it", locate ?? "")}
        message={t("A file dropped on the window arrives without its location, and charted opens a project from the folder it is in. Choose the same file in the next step.")}
        confirm={t("Choose the file…")}
        cancel={t("Cancel")}
        onCancel={() => useFileDrop.setState({ locate: null })}
        onConfirm={() => {
          useFileDrop.setState({ locate: null });
          // Asks about unsaved changes first, like every other way of opening a project.
          openFile();
        }}
      />
    </>
  );
}
