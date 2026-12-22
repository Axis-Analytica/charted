import { useEffect, useRef, useState } from "react";
import { CrashNotice } from "./CrashNotice";
import { NewProjectDialog, useNewProject } from "./NewProject";
import { transport } from "../bridge";
import { appTokens, resolveAppTheme } from "../design/appThemes";
import { applyTokens, deriveTokens, followsSystem } from "../design/theme";
import { useThemeDraft, useThemeGallery } from "../state/themedraft";
import { ThemeGallery } from "../report/ThemeGallery";
import { useLanguage, useT } from "../i18n";
import { ConfirmDialog } from "../kit/Dialog";
import { Spinner } from "../kit/misc";
import { Toasts } from "../kit/Toasts";
import { AgentSetup } from "../agent/AgentSetup";
import { initAgent, useAgent } from "../state/agent";
import { installUseCounter } from "./layout";
import { applyState, useApp } from "../state/app";
import { FrameHud } from "./FrameMeter";
import { KitGallery } from "./KitGallery";
import { CommandPalette, ShortcutOverlay } from "./Overlays";
import { installShortcutHandler, useShortcut } from "./shortcuts";
import { ProjectView } from "../views/ProjectView";
import { Welcome } from "../views/Welcome";

type Env = Awaited<ReturnType<typeof transport.env>>;

/** Applies the desktop environment (motion, language, font) and the app theme, live:
 * the theme the user chose (or the gallery is previewing), which off Omarchy follows the
 * system's light or dark mode unless a named theme is picked. */
function useEnvironment() {
  const setEnv = useApp((s) => s.setEnv);
  const [raw, setRaw] = useState<Env | null>(null);
  const [light, setLight] = useState(() => matchMedia("(prefers-color-scheme: light)").matches);
  const stored = useApp((s) => s.state?.appTheme ?? null);
  const preview = useThemeDraft((s) => s.app);
  useEffect(() => {
    transport.env().then(setRaw);
    const scheme = matchMedia("(prefers-color-scheme: light)");
    const onScheme = () => setLight(scheme.matches);
    scheme.addEventListener("change", onScheme);
    const off = transport.onEnv(setRaw);
    return () => {
      scheme.removeEventListener("change", onScheme);
      off();
    };
  }, []);
  useEffect(() => {
    if (!raw) return;
    const onOmarchy = raw.theme.fromOmarchy;
    const { choice, theme } = resolveAppTheme(preview ?? stored, onOmarchy, light);
    if (theme) {
      // Everything keyed on the environment's theme (charts, the grid, the editor)
      // follows a named theme the same way it follows the desktop's.
      const env = { ...raw, theme: { name: theme.name, mode: theme.mode, colors: { background: theme.app, foreground: theme.text, accent: theme.accent }, fromOmarchy: false } };
      applyTokens(appTokens(theme), theme.mode, raw.desktop.animations);
      setEnv(env, { theme, choice, onOmarchy, desktop: raw.theme });
    } else {
      applyTokens(deriveTokens(raw.theme, raw.desktop), raw.theme.mode, raw.desktop.animations);
      setEnv(raw, { theme: null, choice, onOmarchy, desktop: raw.theme });
    }
    document.documentElement.dataset.theme = theme?.id ?? "omarchy";
    if (raw.monoFont) document.documentElement.style.setProperty("--omarchy-mono", `"${raw.monoFont}"`);
    if (followsSystem()) {
      const locale = navigator.language || "en-US";
      useLanguage.getState().set(locale.split("-")[0]!, locale, ["ar", "he", "fa", "ur"].includes(locale.split("-")[0]!));
    } else useLanguage.getState().set(raw.language.code, raw.language.formatLocale, raw.language.rtl);
  }, [raw, stored, preview, light, setEnv]);
  useEffect(() => transport.onState(applyState), []);
  useEffect(() => initAgent(), []);
  useEffect(() => installUseCounter(), []);
}

export function App() {
  useEnvironment();
  const { t } = useT();
  const state = useApp((s) => s.state);
  const busy = useApp((s) => s.busy);
  const rpc = useApp((s) => s.rpc);
  const [help, setHelp] = useState(false);
  const [palette, setPalette] = useState(false);
  // What to do with unsaved changes is asked before closing the project or quitting.
  const [asking, setAsking] = useState<"close" | "quit" | null>(null);
  const [kit, setKit] = useState(false);
  const [hud, setHud] = useState(false);
  const kitOpen = useRef(false);
  kitOpen.current = kit;
  const dirty = !!state?.project?.dirty;
  const title = state?.project?.name ?? "charted";
  useEffect(() => transport.setTitle(title), [title]);

  useEffect(() => installShortcutHandler(), []);
  useEffect(() => {
    (async () => {
      await rpc({ type: "state" });
      const path = await transport.initialPath();
      if (path) await rpc({ type: "openProject", path }, t("Opening project…"));
    })();
    return transport.onOpenFile?.(async () => {
      const path = await transport.initialPath();
      if (path) await rpc({ type: "openProject", path }, t("Opening project…"));
    });
  }, [rpc, t]);

  const quit = () => (useApp.getState().state?.project?.dirty ? setAsking("quit") : transport.quit());
  /** Carries out the close or quit once the changes are saved or given up. */
  const leave = async (request: "save" | "discardAndClose") => {
    const quitting = asking === "quit";
    if (!(await rpc({ type: request }))) return;
    setAsking(null);
    if (quitting) return transport.quit();
    if (request === "save") await rpc({ type: "closeProject" });
  };
  useEffect(() => {
    // The shell asks before closing the window (e.g. Super+W) when work is unsaved.
    const onClose = () => quit();
    const onCloseProject = () => setAsking("close");
    const onPalette = () => setPalette(true);
    const onHelp = () => setHelp(true);
    window.addEventListener("charted:close-requested", onClose);
    window.addEventListener("charted:close-project", onCloseProject);
    window.addEventListener("charted:palette", onPalette);
    window.addEventListener("charted:help", onHelp);
    return () => {
      window.removeEventListener("charted:close-requested", onClose);
      window.removeEventListener("charted:close-project", onCloseProject);
      window.removeEventListener("charted:palette", onPalette);
      window.removeEventListener("charted:help", onHelp);
    };
  });

  useShortcut(
    { id: "help", keys: "?", label: "Show keyboard shortcuts", group: "General", run: () => setHelp(true) },
    { id: "palette", keys: "Ctrl+K", label: "Command palette", group: "General", run: () => setPalette(true), global: true },
    { id: "quit", keys: "Ctrl+Q", label: "Quit", group: "General", run: quit, global: true },
    { id: "ai-setup", keys: "", label: "AI setup…", group: "General", run: () => useAgent.getState().set({ setup: true }) },
    { id: "new-project", keys: "Ctrl+N", label: "New project…", group: "File", run: () => useNewProject.getState().set(true), global: true },
    { id: "themes", keys: "", label: "Themes…", group: "View", run: () => useThemeGallery.getState().set(true), global: true },
    { id: "hud", keys: "Ctrl+Alt+P", label: "Frame-time readout", group: "View", run: () => setHud((h) => !h), global: true },
    { id: "kit", keys: "Ctrl+Alt+K", label: "Component kit", group: "View", run: () => setKit((k) => !k), global: true },
    { id: "kit-close", keys: "Escape", label: "", group: "View", run: () => setKit(false), enabled: () => kitOpen.current },
  );

  return (
    <>
      {state === null ? (
        <div className="splash">
          <Spinner size={20} label={t("Starting")} />
        </div>
      ) : state.project ? (
        <ProjectView project={state.project} />
      ) : (
        <Welcome state={state} />
      )}
      {state?.crash && <CrashNotice crash={state.crash} />}
      <NewProjectDialog />
      <AgentSetup />
      {busy && (
        <div className="busy" role="status">
          <Spinner size={18} />
          <span>{busy}</span>
        </div>
      )}
      {hud && <FrameHud />}
      {kit && <KitGallery onClose={() => setKit(false)} />}
      <ShortcutOverlay open={help} onClose={() => setHelp(false)} />
      <CommandPalette open={palette} onClose={() => setPalette(false)} />
      <ThemeGallery />
      <ConfirmDialog
        open={!!asking}
        title={asking === "quit" ? t("Save changes before quitting?") : t("Save changes before closing?")}
        message={t("Your changes to %1 will be lost if you don't save them.", state?.project?.name ?? "")}
        confirm={asking === "quit" ? t("Save and quit") : t("Save")}
        alternative={asking === "quit" ? t("Quit without saving") : t("Don't save")}
        cancel={t("Cancel")}
        onCancel={() => setAsking(null)}
        onAlternative={() => void leave("discardAndClose")}
        onConfirm={() => void leave("save")}
      />
      <Toasts />
      {dirty && <span className="visually-hidden">{t("Unsaved changes")}</span>}
    </>
  );
}
