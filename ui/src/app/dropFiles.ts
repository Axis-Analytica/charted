// A file dragged onto the window from the file manager.
//
// What is possible depends on who handles the drop. On macOS and Windows Tauri's own
// file-drop handler is off (docs/GOTCHAS.md, "Platform": with it on, HTML drag and drop
// never reaches the page and dragging a field onto a visual stops working). The page
// then gets an HTML drop event with File objects: their names and their bytes, but not
// their paths. So:
//
// - A data file (CSV, Excel, JSON, Parquet) is read in the page and sent to the core in
//   parts, which keeps a copy in the project's `data` folder (`sources::put_file`), and
//   Get data opens on that copy. If nothing is loaded from it (Cancel, or another file
//   instead), Get data has the core take the copy away again (`discardCopy`).
// - A Power BI Desktop file (.pbix, .pbit) is sent the same way, to charted's own folder,
//   and imported from there. The import deletes the copy.
// - A Power BI project, a charted project or a bundle is opened from where it is, and a
//   `.pbip` is one small file of a whole folder. Without a path that cannot be done, so
//   the app says so and offers the file dialog.
//
// On Linux the desktop app keeps Tauri's handler, which gives real paths
// (`tauri://drag-drop`): there every kind opens in place and nothing is copied.
//
// Every drag that carries files is still refused its default, or the web view would
// replace the app with the file's contents. Drags that start inside the app (fields,
// visuals, steps, chips) carry their own types and are never touched here.
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { errorMessage, transport } from "../bridge";
import { t } from "../i18n";
import { useGetData } from "../query/getDataState";
import { useApp } from "../state/app";
import { toast } from "../state/toasts";
import { DROP_MAX, dropPlan, extension, REPORT_EXTENSIONS } from "./dropKinds";
import { beforeSwitch, replaceProject } from "./leave";
import { openPath } from "./projects";

export * from "./dropKinds";

/** Bytes sent to the core at a time. */
const PART = 3 * 1024 * 1024;

interface FileDrop {
  /** Files are being dragged over the window. */
  over: boolean;
  /** A project file was dropped without its path (or a report too large to send): the
   * app asks to choose it. */
  locate: string | null;
}

export const useFileDrop = create<FileDrop>(() => ({ over: false, locate: null }));

function base64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** A dropped file's copy in the project. */
export interface Copied {
  /** Project-relative, e.g. "data/orders.csv". */
  path: string;
  /** What the core knows the copy by (`discardCopy`). */
  upload: string;
}

/** Copies a dropped file into the open project's `data` folder and returns the copy's
 * project-relative path; a Power BI Desktop file goes to charted's own folder, and its
 * whole path comes back. Throws what the core answers (a file too large, a full disk). */
export async function copyIntoProject(file: File, onProgress?: (done: number) => void): Promise<Copied> {
  if (file.size > DROP_MAX) throw { code: "invalid", message: t("%1 is larger than %2 MB. Choose it with Browse instead, and charted reads it where it is.", file.name, DROP_MAX / (1024 * 1024)) };
  const upload = crypto.randomUUID();
  let offset = 0;
  for (;;) {
    const part = new Uint8Array(await file.slice(offset, offset + PART).arrayBuffer());
    const last = offset + part.length >= file.size;
    const answer = await transport.data({ type: "putFile", name: file.name, upload, offset, data: base64(part), last });
    offset += part.length;
    onProgress?.(file.size ? offset / file.size : 1);
    if (last) return { path: (JSON.parse(new TextDecoder().decode(answer)) as { path: string }).path, upload };
  }
}

/** Takes a copy away that nothing was loaded from. Only the upload is named: the core
 * removes the file that upload made, and keeps it if a query reads it after all. A
 * copy that can't be removed is left where it is; there is nothing the user could do. */
export const discardCopy = (upload: string) => void transport.data({ type: "discardFile", upload }).catch(() => {});

const others = (left: number) => {
  if (left > 0) toast({ kind: "info", title: t("Drop files one at a time"), detail: t("charted took the first file it can open.") });
};

const refuse = (name: string | undefined) =>
  toast({ kind: "error", title: name ? t("charted can't open %1", name) : t("charted can't open that"), detail: t("Drop a CSV, Excel, JSON or Parquet file, or a Power BI file (.pbix) or project (.pbip).") });

/** Imports a Power BI Desktop file from its bytes. */
const importDropped = (file: File) =>
  beforeSwitch(async () => {
    let path: string;
    useApp.setState({ busy: t("Opening…") });
    try {
      path = (await copyIntoProject(file)).path;
    } catch (e) {
      return void toast({ kind: "error", title: errorMessage(e) });
    } finally {
      useApp.setState({ busy: null });
    }
    await replaceProject({ type: "openProject", path }, t("Importing…"));
  });

/** Files dropped on the page: no paths. */
function dropped(files: File[]) {
  const plan = dropPlan(files.map((f) => f.name));
  if (plan.take === "none") return refuse(files[0]?.name);
  const file = files[plan.index]!;
  // One too large to send is chosen again in the file dialog, which gives its path.
  if (REPORT_EXTENSIONS.includes(extension(file.name)) && file.size <= DROP_MAX) importDropped(file);
  else if (plan.take === "project") useFileDrop.setState({ locate: file.name });
  else useGetData.getState().show({ file });
  others(plan.left);
}

/** Files dropped where the shell gives their paths (the Linux desktop app). */
function droppedPaths(paths: string[]) {
  const names = paths.map((p) => p.split(/[\\/]/).pop() ?? p);
  const plan = dropPlan(names);
  if (plan.take === "none") return refuse(names[0]);
  const path = paths[plan.index]!;
  // A project replaces the open one, so it asks about unsaved changes first.
  if (plan.take === "project") openPath(path);
  else useGetData.getState().show({ path });
  others(plan.left);
}

/** Starts handling file drags. Returns what stops it. */
export function installFileDrop(): () => void {
  // A drag that began in the page is the app's own, whatever it carries (a dragged
  // image also lists "Files").
  let own = false;
  let depth = 0;
  let idle: ReturnType<typeof setTimeout> | null = null;
  const carries = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");
  const show = (over: boolean) => {
    if (useFileDrop.getState().over !== over) useFileDrop.setState({ over });
  };
  const end = () => {
    depth = 0;
    if (idle) clearTimeout(idle);
    idle = null;
    show(false);
  };
  const onStart = () => (own = true);
  const onEnd = () => {
    own = false;
    end();
  };
  const onEnter = (e: DragEvent) => {
    if (!carries(e) || own) return;
    depth += 1;
    show(true);
  };
  const onOver = (e: DragEvent) => {
    if (!carries(e)) return;
    // Refusing the default is what keeps the web view from opening the file.
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = own ? "none" : "copy";
    if (own) return;
    show(true);
    // A drag that leaves the window doesn't always say so: without news of it, it's over.
    if (idle) clearTimeout(idle);
    idle = setTimeout(end, 1500);
  };
  const onLeave = (e: DragEvent) => {
    if (!carries(e) || own) return;
    depth = Math.max(0, depth - 1);
    if (depth === 0) end();
  };
  const onDrop = (e: DragEvent) => {
    if (!carries(e)) return;
    e.preventDefault();
    const mine = own;
    own = false;
    end();
    if (!mine) dropped([...(e.dataTransfer?.files ?? [])]);
  };
  const events: [string, (e: DragEvent) => void][] = [["dragenter", onEnter], ["dragover", onOver], ["dragleave", onLeave], ["drop", onDrop]];
  window.addEventListener("dragstart", onStart, true);
  window.addEventListener("dragend", onEnd, true);
  for (const [type, on] of events) window.addEventListener(type, on as EventListener);
  const offs: (() => void)[] = [
    () => window.removeEventListener("dragstart", onStart, true),
    () => window.removeEventListener("dragend", onEnd, true),
    ...events.map(([type, on]) => () => window.removeEventListener(type, on as EventListener)),
  ];
  // Where Tauri's own handler is on (Linux), the page gets no file drops; the shell
  // sends these instead, with paths.
  if (isTauri()) {
    const on = <T,>(event: string, run: (payload: T) => void) => {
      let off: (() => void) | undefined;
      let stopped = false;
      void listen<T>(event, (e) => run(e.payload)).then((u) => (stopped ? u() : (off = u)));
      offs.push(() => {
        stopped = true;
        off?.();
      });
    };
    on("tauri://drag-enter", () => show(true));
    on("tauri://drag-leave", () => show(false));
    on<{ paths?: string[] }>("tauri://drag-drop", (p) => {
      show(false);
      if (p.paths?.length) droppedPaths(p.paths);
    });
  }
  return () => {
    end();
    for (const off of offs) off();
  };
}
