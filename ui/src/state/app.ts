// Application state mirrored from the Rust core. Rust is the source of truth: every
// mutation goes through `rpc`, which returns the complete new state.
import { create } from "zustand";
import { fileTrouble } from "../app/fileTrouble";
import { pbixGuide } from "../app/pbixGuide";
import { errorMessage, transport } from "../bridge";
import type { AppState } from "../bridge/generated/AppState";
import type { Change } from "../bridge/generated/Change";
import type { EnvSnapshot } from "../bridge/generated/EnvSnapshot";
import type { Model } from "../bridge/generated/Model";
import type { Request } from "../bridge/generated/Request";
import type { AppTheme } from "../design/appThemes";
import { postgresGuide } from "../query/postgresGuide";
import { newer } from "./revision";
import { decides, track } from "./settle";
import { askFor, needOf } from "./sourceNeeds";
import { toast } from "./toasts";
import { whileSlow } from "./whileSlow";

export interface Look {
  theme: AppTheme | null;
  choice: string;
  onOmarchy: boolean;
  desktop: EnvSnapshot["theme"] | null;
}

interface Store {
  state: AppState | null;
  env: EnvSnapshot | null;
  /** The app theme drawn now (a previewed one while the gallery shows it), or null
   * while charted follows the Omarchy desktop. `choice` is what is in effect: "system",
   * "omarchy" or a theme's id. */
  look: Look;
  /** Label of a long-running action, shown as a progress overlay. */
  busy: string | null;
  /** A save has been under way for a moment: a slow disk. Editing goes on meanwhile. */
  saving: boolean;
  setEnv(env: EnvSnapshot, look: Store["look"]): void;
  rpc(request: Request, busy?: string): Promise<boolean>;
  commit(label: string, changes: Change[]): Promise<boolean>;
  /** Builds changes from the latest model once earlier edits have landed, then commits
   * them. Use it when a change depends on current state, so quick successive edits
   * (ticking several fields) never overwrite each other. */
  edit(label: string, build: (model: Model) => Change[] | null | undefined): Promise<boolean>;
}

let queue: Promise<unknown> = Promise.resolve();

/** A save that takes longer than this says so on its button. */
const showSaving = whileSlow((saving) => useApp.setState({ saving }), 400);

/** Takes a state from the core unless a newer one has arrived already. */
export function applyState(state: AppState) {
  if (newer(useApp.getState().state, state)) useApp.setState({ state });
}

export const useApp = create<Store>()((set, get) => ({
  state: null,
  env: null,
  look: { theme: null, choice: "omarchy", onOmarchy: false, desktop: null },
  busy: null,
  saving: false,
  setEnv: (env, look) => set({ env, look }),
  rpc(request, busy) {
    const send = async () => {
      // Again for as long as the user gives what a source needs (a connector, a password).
      for (;;) {
        if (busy) set({ busy });
        try {
          const answer = transport.rpc(request);
          applyState(await (request.type === "save" ? showSaving(answer) : answer));
          return true;
        } catch (e) {
          const need = needOf(e);
          if (!need) {
            toast({ kind: "error", ...(pbixGuide(e) ?? postgresGuide(e) ?? fileTrouble(e) ?? { title: errorMessage(e) }) });
            return false;
          }
          if (busy) set({ busy: null });
          if (!(await askFor(need))) return false;
        } finally {
          if (busy) set({ busy: null });
        }
      }
    };
    // The promise itself, not one that follows it: what callers do with the new state (go
    // to the page they made) has to come before React draws it.
    return decides(request) ? track(send()) : send();
  },
  commit(label, changes) {
    return get().rpc({ type: "commit", label, changes });
  },
  edit(label, build) {
    const run = queue.then(async () => {
      const model = get().state?.project?.model;
      const changes = model ? build(model) : null;
      if (!changes?.length) return false;
      return get().commit(label, changes);
    });
    queue = run.catch(() => {});
    return track(run);
  },
}));

export const useProject = () => useApp((s) => s.state?.project ?? null);
