// Settings: what is set for charted on this computer, one row each, with the way to change
// it. The folder for new projects and the daily look for updates are changed right here; the
// themes and the AI setup open their own dialogs. All are also reached from where they are used.
import { ALargeSmall, CircleArrowUp, FolderCog, type LucideIcon, Minus, Palette, Plus, Sparkles } from "lucide-react";
import { type ReactNode, useEffect } from "react";
import { create } from "zustand";
import { chip } from "../agent/setup";
import type { UpdateStatus } from "../bridge/generated/UpdateStatus";
import { msg, useT } from "../i18n";
import { Button, IconButton } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useAgent } from "../state/agent";
import { type Look, useApp } from "../state/app";
import { openUpdates, useUpdates } from "../state/updates";
import { type CommandId, COMMANDS } from "./catalog";
import { useCommands } from "./commandViews";
import { SIZES, sizeWords, USUAL } from "./interfaceSize";
import { PickProjectsFolder, ProjectsFolderNotes } from "./ProjectFolder";
import { runCommand } from "./shortcuts";
import { AutomaticUpdates } from "./Updates";

export const useSettings = create<{ open: boolean; set(open: boolean): void }>((set) => ({ open: false, set: (open) => set({ open }) }));

type T = ReturnType<typeof useT>["t"];

/** The app theme in use, in words (the status bar says it too). */
export function themeWords(look: Look, desktop: string | null | undefined, t: T): string {
  if (look.choice === "omarchy") return desktop ?? t("Omarchy theme");
  return look.choice === "system" ? t("Match system (%1)", look.theme?.name ?? "") : (look.theme?.name ?? "");
}

/** Smaller and larger, each a press; the way back while it is another size. */
function InterfaceSize({ size }: { size: number }) {
  const { t } = useT();
  return (
    <span className="settings-size" role="group" aria-label={t("Interface size")}>
      {size !== USUAL && (
        <Button size="sm" variant="ghost" onPress={() => runCommand("interface-usual")}>
          {t("Usual size")}
        </Button>
      )}
      <IconButton label={t("Smaller interface")} shortcut={COMMANDS["interface-smaller"].keys} icon={<Minus size={15} />} isDisabled={size <= SIZES[0]!} onPress={() => runCommand("interface-smaller")} />
      <IconButton label={t("Larger interface")} shortcut={COMMANDS["interface-larger"].keys} icon={<Plus size={15} />} isDisabled={size >= SIZES[SIZES.length - 1]!} onPress={() => runCommand("interface-larger")} />
    </span>
  );
}

function updateWords(s: UpdateStatus | null, t: T): string {
  if (!s) return "";
  return s.found ? t("Version %1 is out. You have %2.", s.found, s.current) : t("Version %1", s.current);
}

export function SettingsDialog() {
  const { open } = useSettings();
  // What is shown is read only while it is open.
  return open ? <Rows /> : null;
}

function Rows() {
  const { t } = useT();
  const close = () => useSettings.getState().set(false);
  const commands = useCommands();
  const look = useApp((s) => s.look);
  const desktop = useApp((s) => s.env?.theme.name);
  const folder = useApp((s) => s.state?.projectsFolder.path ?? "");
  const size = useApp((s) => s.state?.interfaceSize ?? USUAL);
  const updates = useUpdates((s) => s.status);
  const agents = useAgent((s) => s.status);
  const check = useAgent((s) => s.check);
  // As AI setup does: who is installed and signed in, never a request.
  useEffect(() => void check(false), [check]);

  const agent = agents?.agents.find((a) => a.name === agents.agent);
  const state = agent && chip(agent, agents!.checking);
  const ai = agent ? `${agent.label} · ${t(state!.text, ...state!.args)}` : agents && !agents.checking ? t("No agent is set up") : t("Checking…");
  const rows: { id: CommandId; icon: LucideIcon; label: string; now: string; path?: boolean; more?: ReactNode }[] = [
    { id: "themes", icon: Palette, label: msg("Themes"), now: themeWords(look, desktop, t) },
    { id: "interface-usual", icon: ALargeSmall, label: msg("Interface size"), now: sizeWords(size) },
    { id: "ai-setup", icon: Sparkles, label: msg("AI setup"), now: ai },
    { id: "projects-folder", icon: FolderCog, label: msg("Folder for new projects"), now: folder, path: true, more: <ProjectsFolderNotes /> },
    { id: "check-updates", icon: CircleArrowUp, label: msg("Updates"), now: updateWords(updates, t), more: updates && <AutomaticUpdates automatic={updates.automatic} /> },
  ];
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("Settings")}
      width={500}
      footer={
        <Button variant="primary" onPress={close}>
          {t("Close")}
        </Button>
      }
    >
      <ul className="settings">
        {/* A build without updates has no command for them, and no row. */}
        {rows
          .filter((r) => commands.has(r.id))
          .map((r) => (
            <li key={r.id} className="settings-row">
              <r.icon size={18} aria-hidden />
              <span className="settings-words">
                <span id={`settings-${r.id}`} className="settings-name">
                  {t(r.label)}
                </span>
                <span id={`settings-${r.id}-now`} className="settings-now" title={r.path ? r.now : undefined} dir={r.path ? "ltr" : undefined}>
                  {r.now}
                </span>
                {r.more}
              </span>
              {r.id === "interface-usual" ? (
                <InterfaceSize size={size} />
              ) : r.id === "projects-folder" ? (
                <PickProjectsFolder aria-label={t("Change: %1", t(r.label))} aria-describedby={`settings-${r.id}-now`} />
              ) : (
                <Button
                  size="sm"
                  aria-label={r.id === "check-updates" ? undefined : t("Change: %1", t(r.label))}
                  aria-describedby={`settings-${r.id}-now`}
                  onPress={() => {
                    close();
                    // Once this dialog has given the keyboard back.
                    // Details are of what a check has found already: opening them asks nobody.
                    setTimeout(() => (r.id === "check-updates" && updates?.found ? openUpdates() : runCommand(r.id)), 0);
                  }}
                >
                  {r.id !== "check-updates" ? t("Change…") : updates?.found ? t("Details…") : t("Check now")}
                </Button>
              )}
            </li>
          ))}
      </ul>
    </Dialog>
  );
}
