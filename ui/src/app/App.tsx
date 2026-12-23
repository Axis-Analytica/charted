import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { CrashNotice } from "./CrashNotice";
import { FileDrop } from "./FileDrop";
import { openDiscussions, openDocs, reportProblem } from "./FileMenu";
import { answer, cancelLeave, closeProject, closeRequested, quit, useLeave } from "./leave";
import { installNativeMenu } from "./menuSync";
import { NewProjectDialog } from "./NewProject";
import { nativeMenu } from "./platform";
import { importPowerBi, newProject, openFile, openPath, openProject, openSample } from "./projects";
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
import { useGetData } from "../query/getDataState";
import { initAgent, useAgent } from "../state/agent";
import { installUseCounter } from "./layout";
import { applyState, useApp } from "../state/app";
import { FrameHud } from "./FrameMeter";
import { KitGallery } from "./KitGallery";
import { CommandPalette, ShortcutOverlay } from "./Overlays";
import { installShortcutHandler, useShortcut } from "./shortcuts";
import { ProjectView } from "../views/ProjectView";
import { Welcome } from "../views/Welcome";

// Get data previews rows, so it brings the query editor's table and Arrow with it: it
// loads when it is first opened.
const GetDataDialog = lazy(() => import("../query/GetData").then((m) => ({ default: m.GetDataDialog })));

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
  // What to do with unsaved changes is asked before closing the project, replacing it
  // with another, or quitting (leave.ts).
  const asking = useLeave((s) => s.asking?.intent ?? null);
  const onOmarchy = useApp((s) => s.look.onOmarchy);
  const getData = useGetData((s) => s.open);
  const [kit, setKit] = useState(false);
  const [hud, setHud] = useState(false);
  const kitOpen = useRef(false);
  kitOpen.current = kit;
  const dirty = !!state?.project?.dirty;
  const name = state?.project?.name ?? "charted";
  // With a native title bar and no name in the window's own bar (macOS), the title also
  // says that there are changes, as document windows do there.
  const title = nativeMenu && dirty ? t("%1 — Edited", name) : name;
  useEffect(() => transport.setTitle(title), [title]);
  useEffect(() => (nativeMenu ? installNativeMenu() : undefined), []);

  useEffect(() => installShortcutHandler(), []);
  useEffect(() => {
    (async () => {
      await rpc({ type: "state" });
      const path = await transport.initialPath();
      if (path) await rpc({ type: "openProject", path }, t("Opening project…"));
    })();
    // A file opened from the Finder while a project is open asks about its changes first.
    return transport.onOpenFile?.(async () => {
      const path = await transport.initialPath();
      if (path) openPath(path);
    });
  }, [rpc, t]);

  useEffect(() => {
    // The shell stopped the window from closing (its close button, Alt+F4, Super+W) or
    // the app from quitting, because work is unsaved.
    const onClose = () => void closeRequested();
    const onPalette = () => setPalette(true);
    const onHelp = () => setHelp(true);
    window.addEventListener("charted:close-requested", onClose);
    window.addEventListener("charted:palette", onPalette);
    window.addEventListener("charted:help", onHelp);
    return () => {
      window.removeEventListener("charted:close-requested", onClose);
      window.removeEventListener("charted:palette", onPalette);
      window.removeEventListener("charted:help", onHelp);
    };
  });

  useShortcut(
    { id: "help", keys: "?", label: "Show keyboard shortcuts", group: "General", run: () => setHelp(true) },
    { id: "palette", keys: "Ctrl+K", label: "Command palette", group: "General", run: () => setPalette(true), global: true },
    { id: "quit", keys: "Ctrl+Q", label: "Quit", group: "General", run: quit, global: true },
    // One key for "close what is open": the project, or with none open the window
    // (which, with a single window, quits). Under Omarchy the window manager closes
    // windows, so there the key only closes projects.
    { id: "close", keys: "Ctrl+W", label: state?.project ? "Close project" : "Close window", group: "File", run: () => (useApp.getState().state?.project ? closeProject() : quit()), enabled: () => !!useApp.getState().state?.project || !onOmarchy, global: true },
    { id: "open", keys: "Ctrl+O", label: "Open project", group: "File", run: openProject, global: true },
    { id: "open-file", keys: "", label: "Open a bundle or Power BI project…", group: "File", run: openFile },
    { id: "sample", keys: "", label: "Open the sample project", group: "File", run: openSample },
    { id: "import-pbip", keys: "", label: "Import Power BI project…", group: "File", run: importPowerBi },
    // With no project open, the first file names a new one.
    { id: "get-data", keys: "", label: "Get data…", group: "File", run: () => useGetData.getState().show() },
    { id: "docs", keys: "", label: "Documentation", group: "General", run: openDocs },
    { id: "report-problem", keys: "", label: "Report a problem…", group: "General", run: reportProblem },
    { id: "discussions", keys: "", label: "Ideas and questions…", group: "General", run: openDiscussions },
    { id: "ai-setup", keys: "", label: "AI setup…", group: "General", run: () => useAgent.getState().set({ setup: true }) },
    { id: "new-project", keys: "Ctrl+N", label: "New project…", group: "File", run: newProject, global: true },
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
      {getData && (
        <Suspense fallback={null}>
          <GetDataDialog />
        </Suspense>
      )}
      <FileDrop />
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
        // Two wordings: quitting charted, and closing the project (which opening
        // another one does too).
        title={asking === "quit" ? t("Save changes before quitting?") : t("Save changes before closing?")}
        message={t("Your changes to %1 will be lost if you don't save them.", state?.project?.name ?? "")}
        confirm={asking === "quit" ? t("Save and quit") : t("Save")}
        alternative={asking === "quit" ? t("Quit without saving") : t("Don't save")}
        cancel={t("Cancel")}
        onCancel={cancelLeave}
        onAlternative={() => void answer("discard")}
        onConfirm={() => void answer("save")}
      />
      <Toasts />
      {dirty && <span className="visually-hidden">{t("Unsaved changes")}</span>}
    </>
  );
}
