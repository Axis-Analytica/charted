// The window's top bar: the project and the app. The project's name, the File menu and
// undo, redo and save at the start; finding a command, the layout, help and getting the
// report out at the end. What works on the open view is in the toolbar under it
// (Toolbar.tsx). In a narrow window the words go first, then the name is shortened.
import { ChevronDown, CircleHelp, Command, Share } from "lucide-react";
import { useRef } from "react";
import { Button as AriaButton } from "react-aria-components";
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import { useT } from "../i18n";
import { Kbd } from "../kit/Kbd";
import { Mark } from "../kit/Mark";
import { Menu, type MenuEntry } from "../kit/Menu";
import { useRoving } from "../kit/roving";
import { useFit } from "../kit/useFit";
import { useApp } from "../state/app";
import { useReport } from "../state/report";
import { commandDef } from "./catalog";
import { CommandButton, commandEntry, useCommands } from "./commandViews";
import { LayoutMenu } from "./LayoutMenu";
import { useLayout, useWorkspace } from "./layout";
import { nativeFrame, nativeMenu } from "./platform";

/** The File menu, by command. On macOS the system's menu bar lists these (nativeMenu.ts). */
export const FILE_MENU = ["new-project", "start-from-schema", "samples", "open", "save", "save-bundle", null, "get-data", "refresh", "import-pbip", "import-ossie", null, "export-pbip", "export-pbit", "export-ossie", "export-pdf", null, "projects-folder", null, "close"];
export const EXPORT_MENU = ["export-pbip", "export-pbit", "export-pdf", "save-bundle", "export-ossie"];
export const HELP_MENU = ["help", null, "docs", "report-problem", "discussions", null, "check-updates", "about"];

/** 1: no words on Command palette and the layout's name. 2: none on Export. 3: a short name. */
const LEVELS = 3;

export function TopBar({ project }: { project: ProjectSnapshot }) {
  const { t } = useT();
  const commands = useCommands();
  const hidden = useLayout().hidden;
  const view = useReport((s) => s.view);
  const saving = useApp((s) => s.saving);
  const row = useRef<HTMLDivElement>(null);
  const layoutName = useLayoutName();
  const level = useFit(row, LEVELS, [project.name, project.dirty, saving, layoutName, t("Command palette"), t("Export"), t("File"), t("Layout")].join("\n"));
  const roving = useRoving(row);
  const entries = (ids: (string | null)[]): (MenuEntry | null)[] =>
    ids.flatMap((id) =>
      id === null ? [null] : id === "check-updates" && !commands.has(id) ? [] : hidden.includes(commandDef(id)?.hide ?? "") ? [] : [commandEntry(id, commands, t, { label: id === "close" ? t("Close project") : undefined, disabled: id === "save" && !project.dirty })],
    );
  return (
    <header className="topbar">
      <div ref={row} className="topbar-in" role="toolbar" aria-label={t("Project")} data-level={level} {...roving}>
        {/* On macOS the title bar names the project (and says when it has changes) and the
            system's menu bar has the File menu: neither is drawn a second time here. */}
        {!nativeMenu && (
          <>
            <div className="topbar-title">
              <Mark size={18} className="topbar-mark" />
              <span className="project-name">{project.name}</span>
              {project.dirty && <span className="dirty-dot" title={t("Unsaved changes")} aria-label={t("Unsaved changes")} />}
            </div>
            <Menu
              label={t("File")}
              className="tool has-text"
              items={entries(FILE_MENU)}
              trigger={
                <>
                  <span className="tool-text">{t("File")}</span>
                  <ChevronDown size={12} className="tool-chevron" />
                </>
              }
            />
            <span className="topbar-sep" />
          </>
        )}
        <div className="toolbar-group" role="group" aria-label={t("Edit")}>
          {/* The buttons act on what the keys do: the query editor has its own history. */}
          {view === "query" ? (
            <>
              {!hidden.includes("query-undo") && <CommandButton id="query-undo" />}
              {!hidden.includes("query-redo") && <CommandButton id="query-redo" />}
            </>
          ) : (
            <>
              <CommandButton id="undo" label={project.undoLabel ? t("Undo %1", t(project.undoLabel)) : t("Undo")} disabled={!project.undoLabel} />
              <CommandButton id="redo" label={project.redoLabel ? t("Redo %1", t(project.redoLabel)) : t("Redo")} disabled={!project.redoLabel} />
            </>
          )}
          <CommandButton id="save" text disabled={!project.dirty} busy={saving ? t("Saving…") : undefined} />
        </div>
        <span className="toolbar-space" data-spacer />
        {level === 0 ? (
          <AriaButton className="topbar-find" aria-label={t("Command palette")} onPress={() => commands.get("palette")?.run()}>
            <Command size={14} />
            <span>{t("Command palette")}</span>
            <Kbd keys="Ctrl+K" />
          </AriaButton>
        ) : (
          <CommandButton id="palette" />
        )}
        <LayoutMenu name={level === 0} />
        <Menu label={t("Help")} className="tool" tooltip end items={entries(HELP_MENU)} trigger={<CircleHelp size={15} />} />
        {!hidden.includes("export") && (
          <Menu
            label={t("Export")}
            className="tool has-text is-outlined"
            end
            command="export"
            items={entries(EXPORT_MENU)}
            trigger={
              <>
                <Share size={14} />
                {level < 2 && <span className="tool-text">{t("Export")}</span>}
                <ChevronDown size={12} className="tool-chevron" />
              </>
            }
          />
        )}
        {/* Under a native title bar an X here would sit right below (Windows) the window's
            own close button and read as it; Close project is in the File menu and on its key. */}
        {!nativeFrame && <CommandButton id="close" label={t("Close project")} />}
      </div>
    </header>
  );
}

function useLayoutName(): string {
  const { t } = useT();
  const ws = useWorkspace();
  return t((ws?.profiles.find((p) => p.id === ws.active) ?? ws?.profiles[0])?.name ?? "");
}
