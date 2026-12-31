// Where new projects go: charted in the home folder unless another folder is chosen. New
// project and Start from a schema show it under the name, and "Folder for new projects…"
// is the setting by itself, for the ways in that ask for no folder (a sample, an import).
import { CloudUpload, FolderOpen } from "lucide-react";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { transport } from "../bridge";
import type { AppState } from "../bridge/generated/AppState";
import type { Synced } from "../bridge/generated/Synced";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useApp } from "../state/app";
import { dataJson } from "../state/dataview";

/** The folder a dialog's new project goes in, and whether later ones go there too. */
export interface FolderChoice {
  /** Null: the folder that is set. */
  dir: string | null;
  keep: boolean;
}
export const USUAL_FOLDER: FolderChoice = { dir: null, keep: true };

/** Keeps the choice for later projects, once a project was made there. The project is
 * there whatever comes of this, so a failure is only shown in the folder staying as it was. */
export async function keepFolder({ dir, keep }: FolderChoice, state: AppState): Promise<AppState> {
  if (!dir || !keep || dir === state.projectsFolder.path) return state;
  return transport.rpc({ type: "setProjectsDir", dir }).catch(() => state);
}

/** The service that uploads what is in `folder`, asked of the core for one just picked. */
function useSynced(folder: string): Synced | null {
  const set = useApp((s) => s.state?.projectsFolder);
  const [asked, setAsked] = useState<{ folder: string; synced: Synced | null } | null>(null);
  const known = folder === set?.path;
  useEffect(() => {
    if (known || !folder) return;
    let live = true;
    dataJson<Synced | null>({ type: "folderSync", path: folder }).then(
      (synced) => live && setAsked({ folder, synced }),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [folder, known]);
  if (known) return set?.synced ?? null;
  return asked?.folder === folder ? asked.synced : null;
}

function SyncNote({ folder }: { folder: string }) {
  const { t } = useT();
  const synced = useSynced(folder);
  return (
    <div role="status">
      {synced && (
        <p className="folder-synced">
          <CloudUpload size={14} />
          <span>
            {synced.certain
              ? t("%1 uploads this folder, so projects in it and their data leave this computer.", synced.service)
              : t("If %1 has your Documents and Desktop folders, it uploads projects in here and their data.", synced.service)}
          </span>
        </p>
      )}
    </div>
  );
}

function Pick({ onPick, ...aria }: { onPick(dir: string): void; "aria-label"?: string; "aria-describedby"?: string }) {
  const { t } = useT();
  return (
    <Button
      {...aria}
      size="sm"
      variant={aria["aria-label"] ? "secondary" : "ghost"}
      icon={aria["aria-label"] ? undefined : <FolderOpen size={14} />}
      onPress={async () => {
        const picked = await transport.pick({ title: t("Choose where to create the project"), directory: true, create: true });
        if (picked) onPick(picked);
      }}
    >
      {t("Change…")}
    </Button>
  );
}

export function ProjectFolder({ name, choice, onChoice }: { name: string; choice: FolderChoice; onChoice(choice: FolderChoice): void }) {
  const { t } = useT();
  const set = useApp((s) => s.state?.projectsFolder.path ?? "");
  const folder = choice.dir ?? set;
  return (
    <div className="field">
      <span className="field-label">{t("Folder")}</span>
      <div className="new-project-folder">
        <span className="new-project-path" title={folder} dir="ltr">
          {folder}
          {folder.includes("\\") ? "\\" : "/"}
          {name.trim() || "…"}
        </span>
        <Pick onPick={(dir) => onChoice({ ...choice, dir })} />
      </div>
      {folder !== set && (
        <label className="check-row folder-keep">
          <input type="checkbox" checked={choice.keep} onChange={(e) => onChoice({ ...choice, keep: e.target.checked })} />
          <span>{t("Put new projects here from now on")}</span>
        </label>
      )}
      <SyncNote folder={folder} />
    </div>
  );
}

/** Sets the folder for good, or with null the usual one. */
const setFolder = (dir: string | null) => void useApp.getState().rpc({ type: "setProjectsDir", dir });

/** Settings' button that chooses the folder. */
export function PickProjectsFolder(aria: { "aria-label": string; "aria-describedby": string }) {
  return <Pick {...aria} onPick={setFolder} />;
}

/** What there is to say about the folder that is set: who uploads it, and the way back. */
export function ProjectsFolderNotes() {
  const { t } = useT();
  const folder = useApp((s) => s.state?.projectsFolder);
  if (!folder) return null;
  return (
    <>
      <SyncNote folder={folder.path} />
      {folder.path !== folder.usual && (
        <Button size="sm" className="folder-usual" onPress={() => setFolder(null)}>
          {t("Go back to %1", folder.usual)}
        </Button>
      )}
    </>
  );
}

/** Whether "Folder for new projects…" is open. */
export const useProjectsFolder = create<{ open: boolean; set(open: boolean): void }>((set) => ({ open: false, set: (open) => set({ open }) }));

export function ProjectsFolderDialog() {
  const { t } = useT();
  const { open, set } = useProjectsFolder();
  const folder = useApp((s) => s.state?.projectsFolder);
  if (!open || !folder) return null;
  return (
    <Dialog
      open
      onOpenChange={set}
      title={t("Folder for new projects")}
      width={500}
      footer={
        <Button variant="primary" onPress={() => set(false)}>
          {t("Close")}
        </Button>
      }
    >
      <div className="new-project">
        <div className="new-project-folder">
          <span className="new-project-path" title={folder.path} dir="ltr">
            {folder.path}
          </span>
          <Pick onPick={setFolder} />
        </div>
        <ProjectsFolderNotes />
        <p className="new-project-hint">{t("New projects, samples and imports each get a folder of their own in here. Projects you already have stay where they are.")}</p>
      </div>
    </Dialog>
  );
}
