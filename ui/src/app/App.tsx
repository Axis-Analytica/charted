import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { I18nProvider } from "react-aria-components";
import { AboutDialog } from "./About";
import { cmd } from "./catalog";
import { CrashNotice } from "./CrashNotice";
import { FileDrop } from "./FileDrop";
import { openDiscussions, openDocs, reportProblem } from "./FileMenu";
import { answer, answerUnapplied, cancelLeave, closeProject, closeRequested, followDraft, quit, useLeave } from "./leave";
import { nextSize, sizeInterface, USUAL, useInterfaceSize, zoomTarget } from "./interfaceSize";
import { installNativeMenu } from "./menuSync";
import { NewProjectDialog } from "./NewProject";
import { ProjectsFolderDialog, useProjectsFolder } from "./ProjectFolder";
import { nativeMenu } from "./platform";
import { importPowerBi, newProject, openFile, openPath, openProject, openSample, showSamples, startFromIdea, startFromSchema } from "./projects";
import { transport } from "../bridge";
import { appTokens, resolveAppTheme } from "../design/appThemes";
import { applyTokens, deriveTokens, followsSystem } from "../design/theme";
import { useGallery } from "../gallery/state";
import { useThemeDraft, useThemeGallery } from "../state/themedraft";
import { ThemeGallery } from "../report/ThemeGallery";
import { useLanguage, useT } from "../i18n";
import { ConfirmDialog } from "../kit/Dialog";
import { Spinner } from "../kit/misc";
import { Toasts } from "../kit/Toasts";
import { ExportDialog } from "../report/ExportDialog";
import { SqlDialog } from "../report/SqlDialog";
import { AgentSetup } from "../agent/AgentSetup";
import { followProject } from "../query/follow";
import { useGetData } from "../query/getDataState";
import { useIdeaStart } from "../ideas/state";
import { useSchemaStart } from "../schema/state";
import { initAgent, useAgent } from "../state/agent";
import { installUseCounter } from "./layout";
import { applyState, useApp } from "../state/app";
import { useSourceNeeds } from "../state/sourceNeeds";
import { checkForUpdates, initUpdates, useUpdates } from "../state/updates";
import { FrameHud } from "./FrameMeter";
import { KitGallery } from "./KitGallery";
import { CommandPalette, ShortcutOverlay } from "./Overlays";
import { SettingsDialog, useSettings } from "./Settings";
import { installShortcutHandler, useShortcut } from "./shortcuts";
import { UpdateNotice, UpdatesDialog } from "./Updates";
import { ProjectView } from "../views/ProjectView";
import { Welcome } from "../views/Welcome";

// Get data previews rows, so it brings the query editor's table and Arrow with it: it
// loads when it is first opened.
const SourceNeedsDialog = lazy(() => import("../query/SourceNeeds").then((m) => ({ default: m.SourceNeedsDialog })));
const GetDataDialog = lazy(() => import("../query/GetData").then((m) => ({ default: m.GetDataDialog })));

// Kept out of the start as Get data is.
const SampleGalleryDialog = lazy(() => import("../gallery/SampleGallery").then((m) => ({ default: m.SampleGalleryDialog })));
const IdeaStartDialog = lazy(() => import("../ideas/IdeaStart").then((m) => ({ default: m.IdeaStartDialog })));
const SchemaStartDialog = lazy(() => import("../schema/SchemaStart").then((m) => ({ default: m.SchemaStartDialog })));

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
  useEffect(() => followProject(), []);
  useEffect(() => followDraft(), []);
  useEffect(() => transport.onState(applyState), []);
  useEffect(() => initAgent(), []);
  useEffect(() => initUpdates(), []);
  useEffect(() => installUseCounter(), []);
}

export function App() {
  useEnvironment();
  useInterfaceSize();
  const { t } = useT();
  const language = useLanguage((s) => s.code);
  const state = useApp((s) => s.state);
  const busy = useApp((s) => s.busy);
  const rpc = useApp((s) => s.rpc);
  const [help, setHelp] = useState(false);
  const [about, setAbout] = useState(false);
  const [palette, setPalette] = useState(false);
  // What to do with unsaved changes is asked before closing the project, replacing it
  // with another, or quitting (leave.ts).
  const question = useLeave((s) => s.asking?.question ?? null);
  const applying = useLeave((s) => s.applying);
  const asking = useLeave((s) => s.asking?.intent ?? null);
  const onOmarchy = useApp((s) => s.look.onOmarchy);
  const getData = useGetData((s) => s.open);
  const sourceNeed = useSourceNeeds((s) => s.need !== null);
  const gallery = useGallery((s) => s.open);
  const schemaStart = useSchemaStart((s) => s.open);
  const ideaStart = useIdeaStart((x) => x.open);
  const hasUpdates = useUpdates((s) => !!s.status?.configured);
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
    cmd("help", { run: () => setHelp(true) }),
    cmd("palette", { run: () => setPalette(true) }),
    cmd("quit", { run: quit }),
    // One key for "close what is open": the project, or with none open the window
    // (which, with a single window, quits). Under Omarchy the window manager closes
    // windows, so there the key only closes projects.
    cmd("close", { label: state?.project ? "Close project" : "Close window", run: () => (useApp.getState().state?.project ? closeProject() : quit()), enabled: () => !!useApp.getState().state?.project || !onOmarchy }),
    cmd("open", { run: openProject }),
    cmd("open-file", { run: openFile }),
    cmd("samples", { run: showSamples }),
    cmd("sample", { run: openSample }),
    cmd("import-pbip", { run: importPowerBi }),
    // With no project open, the first file names a new one.
    cmd("get-data", { run: () => useGetData.getState().show() }),
    cmd("docs", { run: openDocs }),
    cmd("report-problem", { run: reportProblem }),
    cmd("discussions", { run: openDiscussions }),
    cmd("about", { run: () => setAbout(true) }),
    cmd("settings", { run: () => useSettings.getState().set(true) }),
    // A build without a signing key has no updates, and no command for them.
    ...(hasUpdates ? [cmd("check-updates", { run: checkForUpdates })] : []),
    cmd("interface-larger", { run: () => void sizeInterface((now) => nextSize(now, 1)), key: () => zoomTarget() === "interface" }),
    cmd("interface-smaller", { run: () => void sizeInterface((now) => nextSize(now, -1)), key: () => zoomTarget() === "interface" }),
    cmd("interface-usual", { run: () => void sizeInterface(() => USUAL), key: () => zoomTarget() === "interface" }),
    cmd("ai-setup", { run: () => useAgent.getState().set({ setup: true }) }),
    cmd("new-project", { run: newProject }),
    cmd("projects-folder", { run: () => useProjectsFolder.getState().set(true) }),
    cmd("start-from-idea", { run: startFromIdea }),
    cmd("start-from-schema", { run: startFromSchema }),
    cmd("themes", { run: () => useThemeGallery.getState().set(true) }),
    { id: "hud", keys: "Ctrl+Alt+P", label: "Frame-time readout", group: "View", run: () => setHud((h) => !h), global: true },
    { id: "kit", keys: "Ctrl+Alt+K", label: "Component kit", group: "View", run: () => setKit((k) => !k), global: true },
    { id: "kit-close", keys: "Escape", label: "", group: "View", run: () => setKit(false), enabled: () => kitOpen.current },
  );

  return (
    // Menus open towards the reading direction of the app's language, not the system's.
    <I18nProvider locale={language}>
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
      <ProjectsFolderDialog />
      <AgentSetup />
      {getData && (
        <Suspense fallback={null}>
          <GetDataDialog />
        </Suspense>
      )}
      {sourceNeed && (
        <Suspense fallback={null}>
          <SourceNeedsDialog />
        </Suspense>
      )}
      {ideaStart && (
        <Suspense fallback={null}>
          <IdeaStartDialog />
        </Suspense>
      )}
      {schemaStart && (
        <Suspense fallback={null}>
          <SchemaStartDialog />
        </Suspense>
      )}
      {gallery && (
        <Suspense fallback={null}>
          <SampleGalleryDialog />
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
      <AboutDialog open={about} onClose={() => setAbout(false)} version={state?.version ?? ""} />
      <SettingsDialog />
      <CommandPalette open={palette} onClose={() => setPalette(false)} />
      <ThemeGallery />
      <ConfirmDialog
        // Saving doesn't apply what was changed in Transform data, so that is asked first.
        open={question === "apply" && !applying}
        title={t("Apply your changes in Transform data?")}
        message={t("The queries of %1 have changes that aren't applied. Saving doesn't include them, and they are lost if you leave without them.", state?.project?.name ?? "")}
        confirm={t("Apply and save")}
        alternative={t("Leave without them")}
        cancel={t("Cancel")}
        onCancel={cancelLeave}
        onAlternative={() => void answerUnapplied(false)}
        onConfirm={() => void answerUnapplied(true)}
      />
      <ConfirmDialog
        open={question === "save"}
        // Three wordings: quitting charted, restarting it in its new version, and closing
        // the project (which opening another one does too).
        title={asking === "quit" ? t("Save changes before quitting?") : asking === "update" ? t("Save changes before updating?") : t("Save changes before closing?")}
        message={t("Your changes to %1 will be lost if you don't save them.", state?.project?.name ?? "")}
        confirm={asking === "quit" ? t("Save and quit") : asking === "update" ? t("Save and update") : t("Save")}
        alternative={asking === "quit" ? t("Quit without saving") : asking === "update" ? t("Update without saving") : t("Don't save")}
        cancel={t("Cancel")}
        onCancel={cancelLeave}
        onAlternative={() => void answer("discard")}
        onConfirm={() => void answer("save")}
      />
      <ExportDialog />
      <SqlDialog />
      <UpdatesDialog />
      <Toasts>
        <UpdateNotice />
      </Toasts>
      {dirty && <span className="visually-hidden">{t("Unsaved changes")}</span>}
    </I18nProvider>
  );
}
