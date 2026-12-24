// Where a new project goes: Documents/charted unless another folder is chosen. The New
// project dialog and Start from a schema both show it under the name.
import { FolderOpen } from "lucide-react";
import { transport } from "../bridge";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { useApp } from "../state/app";

export function ProjectFolder({ name, dir, onDir }: { name: string; dir: string | null; onDir(dir: string): void }) {
  const { t } = useT();
  const folder = useApp((s) => dir ?? s.state?.projectsDir ?? "");
  return (
    <div className="field">
      <span className="field-label">{t("Folder")}</span>
      <div className="new-project-folder">
        <span className="new-project-path" title={folder}>
          {folder}/{name.trim() || "…"}
        </span>
        <Button
          size="sm"
          variant="ghost"
          icon={<FolderOpen size={14} />}
          onPress={async () => {
            const picked = await transport.pick({ title: t("Choose where to create the project"), directory: true, create: true });
            if (picked) onDir(picked);
          }}
        >
          {t("Change…")}
        </Button>
      </div>
    </div>
  );
}
