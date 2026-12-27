// New versions of charted, as the core tells of them (crates/core/src/updates.rs decides;
// app/Updates.tsx draws). Null until it has said, and nothing is shown then, nor in a
// build without updates.
import { create } from "zustand";
import { beforeUpdate } from "../app/leave";
import { errorMessage, isApiError, transport } from "../bridge";
import type { UpdateRequest } from "../bridge/generated/UpdateRequest";
import type { UpdateStatus } from "../bridge/generated/UpdateStatus";
import { useApp } from "./app";
import { newer } from "./revision";
import { toast } from "./toasts";

interface UpdatesState {
  status: UpdateStatus | null;
  /** The dialog is open. */
  open: boolean;
  /** The card in the corner was closed; it comes back when there is something new to say. */
  closed: boolean;
}

export const useUpdates = create<UpdatesState>(() => ({ status: null, open: false, closed: false }));

const show = (status: UpdateStatus) => useUpdates.setState((s) => (!newer(s.status, status) ? {} : { status, closed: s.closed && s.status?.phase.type === status.phase.type }));

export function initUpdates(): () => void {
  const off = transport.onUpdates(show);
  const ask = () => transport.updates({ type: "status" }).then(show);
  // The window can be there a moment before the rest of the app.
  void ask().catch(() => setTimeout(() => void ask().catch(() => {}), 3000));
  return off;
}

/** Sends a request; what it starts is told through `onUpdates`. False when the project has
 * unsaved changes. */
async function send(request: UpdateRequest): Promise<boolean> {
  try {
    show(await transport.updates(request));
  } catch (e) {
    if (isApiError(e) && e.code === "unsaved") return false;
    toast({ kind: "error", title: errorMessage(e) });
  }
  return true;
}

export const openUpdates = () => useUpdates.setState({ open: true });
export const closeUpdates = () => useUpdates.setState({ open: false });

/** Shows a step the moment it is asked for; what the core says follows. */
const begin = (phase: UpdateStatus["phase"]) => useUpdates.setState((s) => ({ status: s.status && { ...s.status, phase } }));

/** The command: opens the dialog and asks right away (not when a download is under way or
 * waits for its restart: the dialog then shows that). */
export function checkForUpdates() {
  openUpdates();
  const phase = useUpdates.getState().status?.phase.type;
  if (phase !== "idle" && phase !== "failed") return;
  begin({ type: "checking" });
  void send({ type: "check" });
}

export function setAutomatic(on: boolean) {
  // The box follows the click; the core's answer follows it.
  useUpdates.setState((s) => ({ status: s.status && { ...s.status, automatic: on } }));
  void send({ type: "setAutomatic", on });
}
export function download() {
  begin({ type: "downloading", done: 0, total: null });
  void send({ type: "download" });
}
export const cancelDownload = () => void send({ type: "cancel" });

/** "Not now": this version isn't offered unasked again. One that is ready waits. */
export function notNow() {
  useUpdates.setState({ closed: true });
  if (useUpdates.getState().status?.notice) void send({ type: "dismiss" });
}

/** Restarts charted in the new version. Unsaved changes are asked about first; the shell
 * refuses while there are any, also those this window hasn't heard of yet. */
export function restartToUpdate() {
  beforeUpdate(async () => {
    if (await send({ type: "install" })) return;
    await useApp.getState().rpc({ type: "state" });
    beforeUpdate(() => send({ type: "install" }));
  });
}
