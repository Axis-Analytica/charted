// Start from an idea: whether it is open, and the words, which stay until they became a
// project. The dialog is IdeaStart.tsx.
import { create } from "zustand";
import { showPane } from "../app/layout";
import { dropUnsaved } from "../app/leave";
import { transport } from "../bridge";
import type { AgentInfo } from "../bridge/generated/AgentInfo";
import { useAgent } from "../state/agent";
import { useApp } from "../state/app";
import { useReport } from "../state/report";

interface IdeaStartState {
  open: boolean;
  text: string;
  show(): void;
  say(text: string): void;
  close(): void;
}

export const useIdeaStart = create<IdeaStartState>((set) => ({
  open: false,
  text: "",
  show: () => set({ open: true }),
  say: (text) => set({ text }),
  close: () => set({ open: false }),
}));

/** Makes an empty project called `name` and gives the agent `request` in it. The request is in
 * the pane's box until it is sent, so declining or a failure loses nothing. False when the
 * core refused to let go of the project before; throws when there can't be a new one. */
export async function askAgent(agent: AgentInfo, name: string, request: string): Promise<boolean> {
  if (!(await dropUnsaved())) return false;
  const state = await transport.rpc({ type: "startProject", name });
  useApp.setState({ state });
  useReport.getState().set({ view: "report", page: null, selected: [] });
  useAgent.getState().set({ draft: request });
  useIdeaStart.setState({ open: false, text: "" });
  await showPane("agent");
  const a = useAgent.getState();
  const sent = agent.headless ? await a.send(request, null, [], null) : await a.request({ type: "openTerminal", text: request });
  if (sent) a.set({ draft: "" });
  return true;
}
