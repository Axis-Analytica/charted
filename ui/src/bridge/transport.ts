// The UI talks to the Rust core through a Transport, so the same code runs inside the
// Tauri window, in a plain browser against the development server, and in tests.
import type { AgentEvent } from "./generated/AgentEvent";
import type { AgentRequest } from "./generated/AgentRequest";
import type { AgentStatus } from "./generated/AgentStatus";
import type { AppState } from "./generated/AppState";
import type { DataRequest } from "./generated/DataRequest";
import type { EnvSnapshot } from "./generated/EnvSnapshot";
import type { MenuBar } from "./generated/MenuBar";
import type { Request } from "./generated/Request";
import type { UpdateRequest } from "./generated/UpdateRequest";
import type { UpdateStatus } from "./generated/UpdateStatus";

export interface PickOptions {
  title: string;
  /** Pick a folder instead of a file. */
  directory?: boolean;
  /** Offer to create a new folder (used by "New project here"). */
  create?: boolean;
  filters?: { name: string; extensions: string[] }[];
  /** Choose where to save a new file, suggesting this name. */
  saveAs?: string;
  /** The folder the dialog opens in, when it is still there. */
  folder?: string;
}

export interface Transport {
  rpc(request: Request): Promise<AppState>;
  data(request: DataRequest): Promise<ArrayBuffer>;
  env(): Promise<EnvSnapshot>;
  onEnv(callback: (env: EnvSnapshot) => void): () => void;
  /** States the core pushes after changes the UI didn't ask for (the agent's). */
  onState(callback: (state: AppState) => void): () => void;
  /** The in-app agent: requests, and what it pushes while it works. */
  agent(request: AgentRequest): Promise<AgentStatus>;
  onAgent(callback: (event: AgentEvent) => void): () => void;
  pick(options: PickOptions): Promise<string | null>;
  /** Paths passed on the command line (`charted open <path>`), consumed once. */
  initialPath(): Promise<string | null>;
  /** A file to open arrived while running (macOS's Finder); read it with initialPath. */
  onOpenFile?(callback: () => void): () => void;
  /** Asks the shell to quit. It does so only when nothing is unsaved; otherwise it sends
   * the close request back (main.tsx) and the app asks what to do with the changes.
   * `force` quits regardless: for the error screen, which cannot ask (the changes stay
   * in the project's recovery file). */
  quit(force?: boolean): Promise<void>;
  /** Draws the whole interface at `percent` of its usual size. Absent in a browser, which
   * has a zoom of its own. */
  drawInterface?(percent: number): Promise<void>;
  /** The native menu bar (macOS): draws `bar`, and calls back with the id of the item
   * that was chosen. Absent where the menus are in the window. */
  setMenu?(bar: MenuBar): Promise<void>;
  onMenu?(callback: (id: string) => void): () => void;
  /** Calls back with whether the window is in full screen: once at the start, then at
   * every change (the menu's Enter full screen / Exit full screen). */
  onFullscreen?(callback: (fullscreen: boolean) => void): () => void;
  /** macOS asked the app to quit (the Dock menu, logging out) and the shell refused, to
   * ask about unsaved changes: `heard` tells the shell the request arrived, which it
   * waits a few seconds for before it quits anyway; not `heard`, that the answer was
   * Cancel, so that the next such request asks again. */
  quitQuestion?(heard: boolean): Promise<void>;
  /** Tells the shell whether there are changes in Transform data that were not applied:
   * the core doesn't have them, and the shell must not close or quit past them. */
  unapplied?(on: boolean): Promise<void>;
  /** New versions of charted: what to do about them, and what is going on. */
  updates(request: UpdateRequest): Promise<UpdateStatus>;
  onUpdates(callback: (status: UpdateStatus) => void): () => void;
  /** The window's title (the browser tab's, outside the app). */
  setTitle(title: string): void;
  /** Opens one of the few pages the app may open in the browser: charted's own GitHub
   * issues and discussions, its guide (the README), a version's page, and the agents' install pages (AI
   * setup). The shell refuses any other address. */
  openIssue(url: string): Promise<void>;
}

export interface ApiError {
  code: string;
  message: string;
  /** What the error is about, when the UI can offer a fix (an extension, a connection). */
  detail?: string | null;
}

export function isApiError(e: unknown): e is ApiError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export function errorMessage(e: unknown): string {
  if (isApiError(e)) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}
