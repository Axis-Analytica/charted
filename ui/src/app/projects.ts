// The commands that put another project in the window: new, open, open a file, the
// sample, a recent one, a Power BI import. Each asks about unsaved changes first
// (leave.ts). The Welcome screen, the File menus and the shortcuts all call these.
import { transport } from "../bridge";
import { t } from "../i18n";
import { beforeSwitch, replaceProject } from "./leave";
import { useSchemaStart } from "../schema/state";
import { useNewProject } from "./NewProject";

// A project (.pbip, or its model alone), or Power BI Desktop's own files.
export const POWER_BI = [{ name: "Power BI", extensions: ["pbip", "bim", "pbix", "pbit"] }];

export const newProject = () => beforeSwitch(() => useNewProject.getState().set(true));

/** A new project whose tables come from a pasted schema, with made-up rows. */
export const startFromSchema = () => beforeSwitch(() => useSchemaStart.getState().show());

export const openPath = (path: string) => beforeSwitch(() => replaceProject({ type: "openProject", path }, t("Opening project…")));

export const openProject = () =>
  beforeSwitch(async () => {
    const path = await transport.pick({ title: t("Open project"), directory: true });
    if (path) await replaceProject({ type: "openProject", path }, t("Opening project…"));
  });

export const openFile = () =>
  beforeSwitch(async () => {
    const path = await transport.pick({ title: t("Open a file"), filters: [{ name: t("charted bundle or Power BI project"), extensions: ["chartedz", "pbip", "bim", "pbix", "pbit"] }] });
    if (path) await replaceProject({ type: "openProject", path }, t("Opening…"));
  });

export const openSample = () => beforeSwitch(() => replaceProject({ type: "openSample", dir: null }, t("Preparing the Harbor & Pine sample…")));

/** Imports a Power BI project or file as a new charted project (shown with its import report). */
export const importPowerBi = () =>
  beforeSwitch(async () => {
    const path = await transport.pick({ title: t("Import a Power BI project"), filters: POWER_BI });
    if (path) await replaceProject({ type: "importPowerBi", path, dir: null }, t("Importing…"));
  });
