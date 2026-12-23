// Opening a .pbix or .pbit: the core refuses it (code "powerBiDesktopFile", with the
// kind as the detail), and this is what the user is told instead: charted reads Power
// BI projects, and Power BI Desktop saves any report as one.
import { isApiError } from "../bridge/transport";
import { t } from "../i18n";

const SAVE_AS = () => t("Open it in Power BI Desktop, choose File > Save as, and pick “Power BI project files (*.pbip)” as the type. Then open the .pbip in charted.");

/** The message for a refused Power BI Desktop file, or null for any other error. */
export function pbixGuide(e: unknown): { title: string; detail: string } | null {
  if (!isApiError(e) || e.code !== "powerBiDesktopFile") return null;
  if (e.detail === "protected")
    return {
      title: t("This Power BI file is protected by a sensitivity label"),
      detail: t("It is encrypted, so only Power BI can open it, for the people it was shared with. charted reads Power BI projects (.pbip): ask the file's owner whether it can be saved as one."),
    };
  return { title: e.detail === "pbit" ? t("charted can't open .pbit templates yet") : t("charted can't open .pbix files yet"), detail: SAVE_AS() };
}

/** The same message for a file known only by its name (one dropped on the window), or
 * null when it is not a Power BI Desktop file. */
export function pbixGuideFor(name: string | undefined): { title: string; detail: string } | null {
  const ext = /\.([^./\\]+)$/.exec(name ?? "")?.[1]?.toLowerCase();
  if (ext !== "pbix" && ext !== "pbit") return null;
  return { title: ext === "pbit" ? t("charted can't open .pbit templates yet") : t("charted can't open .pbix files yet"), detail: SAVE_AS() };
}
