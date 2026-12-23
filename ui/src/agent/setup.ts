// What AI setup shows for an agent, worked out from what the core's check found
// (crates/agent/src/provider.rs). Pure, so it is tested without a window.
import type { AgentInfo } from "../bridge/generated/AgentInfo";
import type { AgentStatus } from "../bridge/generated/AgentStatus";
import { msg } from "../i18n";

export interface Chip {
  tone: "neutral" | "accent" | "warning";
  /** English, with %1 for `args`; translated where it is shown. */
  text: string;
  args: string[];
}

/** How an agent says the user is signed in, in words. Anything else is shown as it is. */
const METHODS: Record<string, string> = {
  "claude.ai": msg("Claude account"),
  console: msg("Anthropic Console"),
  api_key: msg("API key"),
  oauth_token: msg("sign-in token"),
  chatgpt: msg("ChatGPT account"),
};

export function methodLabel(method: string): string {
  return METHODS[method] ?? method;
}

/** The status chip on an agent's card. */
export function chip(agent: AgentInfo, checking: boolean): Chip {
  if (!agent.installed) return { tone: "neutral", text: msg("Not installed"), args: [] };
  switch (agent.signIn.state) {
    case "signedIn":
      return agent.signIn.method ? { tone: "accent", text: msg("Signed in · %1"), args: [methodLabel(agent.signIn.method)] } : { tone: "accent", text: msg("Signed in"), args: [] };
    case "signedOut":
      return { tone: "warning", text: msg("Installed, not signed in"), args: [] };
    case "unknown":
      if (!agent.checked && checking) return { tone: "neutral", text: msg("Checking…"), args: [] };
      // An agent that opens in a terminal signs in there: there is nothing to check.
      return { tone: "neutral", text: agent.headless ? msg("Installed · sign-in unknown") : msg("Installed"), args: [] };
  }
}

/** Sign in is offered unless the agent says the user is signed in. */
export function canSignIn(agent: AgentInfo): boolean {
  return agent.installed && agent.signIn.state !== "signedIn";
}

/** Test sends a real request: only to an agent that runs in the pane and may be signed in. */
export function canTest(agent: AgentInfo): boolean {
  return agent.headless && agent.installed && agent.signIn.state !== "signedOut" && agent.test?.state !== "running";
}

/** What stands between the user and a first request: nothing (null), no agent installed
 * ("none"), or the installed agent that isn't signed in. Null until the first check has
 * ended, so nothing flashes up while it runs. */
export function blocker(status: AgentStatus | null): AgentInfo | "none" | null {
  if (!status || status.agents.some((a) => a.ready)) return null;
  if (!status.agents.some((a) => a.checked)) return status.checking ? null : (status.agents.find((a) => a.installed) ?? "none");
  return status.agents.find((a) => a.name === status.agent && a.installed) ?? status.agents.find((a) => a.installed) ?? "none";
}

/** The selected agent says it is signed out while another agent is ready. Nothing stands
 * in the way of a request then (`blocker` is null), but it would go to an agent that
 * cannot answer: the pane says so, and offers setup and the agent that is ready. */
export function signedOutAgent(status: AgentStatus | null): { agent: AgentInfo; other: AgentInfo } | null {
  const agent = status?.agents.find((a) => a.name === status.agent);
  if (!status || !agent?.installed || agent.signIn.state !== "signedOut") return null;
  const other = status.agents.find((a) => a.ready && a.name !== agent.name);
  return other ? { agent, other } : null;
}

/** The Welcome screen offers AI setup only once a check has found no agent ready. */
export function setupNeeded(status: AgentStatus | null): boolean {
  return !!status && !status.checking && status.agents.some((a) => a.checked) && !status.agents.some((a) => a.ready);
}

/** A model's name as the pickers show it. */
export function modelLabel(model: string, t: (s: string) => string): string {
  return model ? model[0]!.toUpperCase() + model.slice(1) : t("Default model");
}
