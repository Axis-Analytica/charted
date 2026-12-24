// A .pbix or .pbit that can't be opened: the core refuses it (code "powerBiDesktopFile",
// with the reason's name as the detail), and this is what the user is told, with what to
// do instead. Power BI Desktop saves any report it can open as a project, which charted
// reads too.
import { isApiError } from "../bridge/transport";
import { t } from "../i18n";

const SAVE_AS = () => t("Open it in Power BI Desktop, choose File > Save as, and pick “Power BI project files (*.pbip)” as the type. Then open the .pbip in charted.");

/** The message for a refused Power BI Desktop file, or null for any other error. */
export function pbixGuide(e: unknown): { title: string; detail: string } | null {
  if (!isApiError(e) || e.code !== "powerBiDesktopFile") return null;
  switch (e.detail) {
    case "protected":
      return {
        title: t("This Power BI file is protected by a sensitivity label"),
        detail: t("It is encrypted, so only Power BI can open it, for the people it was shared with. charted reads Power BI projects (.pbip): ask the file's owner whether it can be saved as one."),
      };
    case "connected":
      return {
        title: t("This report's model isn't in the file"),
        detail: t("The report uses a model kept somewhere else, such as one published to Power BI. Open the file that has the model instead."),
      };
    case "unsupported":
      return { title: t("charted can't read this kind of Power BI file"), detail: SAVE_AS() };
    default:
      return { title: t("charted couldn't read this Power BI file"), detail: `${t("It may be damaged, or larger than charted reads.")} ${SAVE_AS()}` };
  }
}
