// A new, empty project: a name and a folder (ProjectFolder.tsx). It opens on a blank page, ready to get data.
import { useState } from "react";
import { errorMessage, transport } from "../bridge";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useApp } from "../state/app";
import { useReport } from "../state/report";
import { dropUnsaved } from "./leave";
import { keepFolder, ProjectFolder, USUAL_FOLDER } from "./ProjectFolder";
import { create } from "zustand";

/** Whether the New project dialog is open (Ctrl+N, the welcome screen, File). */
export const useNewProject = create<{ open: boolean; set(open: boolean): void }>((set) => ({ open: false, set: (open) => set({ open }) }));

export function NewProjectDialog() {
  const { t } = useT();
  const open = useNewProject((s) => s.open);
  const [name, setName] = useState("");
  const [folder, setFolder] = useState(USUAL_FOLDER);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  if (!open) return null;
  const close = () => {
    useNewProject.getState().set(false);
    setName("");
    setFolder(USUAL_FOLDER);
    setError(null);
  };
  const create = async () => {
    if (!name.trim()) return setError(t("Name the project."));
    setBusy(true);
    setError(null);
    try {
      // "Don't save" for the project this one replaces takes effect now.
      if (!(await dropUnsaved())) return;
      const made = await transport.rpc({ type: "newProject", name: name.trim(), dir: folder.dir });
      const state = await keepFolder(folder, made);
      useApp.setState({ state });
      useReport.getState().set({ view: "report", page: null, selected: [] });
      close();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("New project")}
      width={500}
      footer={
        <>
          <Button variant="ghost" onPress={close}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" onPress={create} isDisabled={busy || !name.trim()}>
            {t("Create")}
          </Button>
        </>
      }
    >
      <form
        className="new-project"
        onSubmit={(e) => {
          e.preventDefault();
          void create();
        }}
      >
        <label className="field">
          <span className="field-label">{t("Name")}</span>
          {/* biome-ignore lint/a11y/noAutofocus: the dialog opens to type a name */}
          <input className="input" value={name} autoFocus placeholder={t("e.g. Sales 2026")} onChange={(e) => setName(e.target.value)} aria-label={t("Project name")} />
        </label>
        <ProjectFolder name={name} choice={folder} onChoice={setFolder} />
        <p className="new-project-hint">{t("The project is a folder you can keep in git. Next, get data: a CSV, Excel or Parquet file, a folder of files, or a database.")}</p>
        {error && <p className="new-project-error">{error}</p>}
      </form>
    </Dialog>
  );
}
