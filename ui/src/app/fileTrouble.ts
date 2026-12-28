// A save or an export that couldn't write its files: what is wrong and what to do about it,
// in the user's language. The core tells which trouble it is (crates/core/src/atomic.rs), and
// sends the file it is about as the error's detail. The same trouble has the same words in a
// save, an export and a template.
import { isApiError } from "../bridge/transport";
import { t } from "../i18n";

/** Why a file couldn't be written to `path`, for something that can go elsewhere; null for
 * any other error. */
export function cantWrite(e: unknown, path: string): string | null {
  switch (isApiError(e) ? e.code : "") {
    case "diskFull":
      return t("The disk is full. Free some space, or save on another disk: %1", path);
    case "fileInUse":
      return t("Another program has the file open. Close it there, or save under another name: %1", path);
    case "notAllowed":
      return t("charted may not write there. Choose another folder: %1", path);
    case "cantWrite":
      return t("charted couldn't write there. Choose another folder: %1", path);
    default:
      return null;
  }
}

function cantSave(e: { code: string }, path: string): string | null {
  switch (e.code) {
    case "saveDiskFull":
      return t("The disk is full. Free some space, then save again: %1", path);
    case "saveFileInUse":
      return t("Another program has the file open, such as OneDrive, Dropbox or a virus scanner. Close it there or wait a moment, then save again: %1", path);
    case "saveNotAllowed":
      return t("The file is read-only, or charted may not write there. Change that, then save again: %1", path);
    default:
      return null;
  }
}

/** The message for a save or an export that couldn't write, or null for any other error. */
export function fileTrouble(e: unknown): { title: string; detail: string } | null {
  if (!isApiError(e)) return null;
  const path = e.detail ?? "";
  const save = cantSave(e, path);
  if (save) return { title: t("The project wasn't saved"), detail: `${save}\n${t("Its files are as they were, and your changes are still here.")}` };
  const other = cantWrite(e, path);
  return other ? { title: t("The export wasn't finished"), detail: other } : null;
}
