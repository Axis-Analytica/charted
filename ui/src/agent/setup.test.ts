import { describe, expect, it } from "vitest";
import type { AgentInfo } from "../bridge/generated/AgentInfo";
import type { AgentStatus } from "../bridge/generated/AgentStatus";
import { blocker, canSignIn, canTest, chip, methodLabel, modelLabel, setupNeeded, signedOutAgent } from "./setup";

// Named apart from the objects, so the string extractor doesn't take them for labels to translate.
const CLAUDE = "Claude Code";
const GEMINI = "Gemini CLI";
const CODEX = "Codex";
const agent = (patch: Partial<AgentInfo> = {}): AgentInfo => ({
  name: "claude",
  label: CLAUDE,
  headless: true,
  models: ["", "opus"],
  installed: true,
  signIn: { state: "unknown" },
  checked: true,
  ready: true,
  installUrl: "https://code.claude.com/docs/en/setup",
  signInCommand: "claude auth login",
  ...patch,
});
const status = (agents: AgentInfo[], patch: Partial<AgentStatus> = {}): AgentStatus => ({ agents, checking: false, agent: agents.find((a) => a.installed)?.name, model: "", consented: false, data: false, madeUp: true, running: false, turns: [], draft: [], instructions: "", ...patch });

const missing = agent({ installed: false, ready: false });
const signedOut = agent({ signIn: { state: "signedOut" }, ready: false });
const signedIn = agent({ signIn: { state: "signedIn", method: "claude.ai" } });
const terminal = agent({ name: "gemini", label: GEMINI, headless: false, models: [""] });

describe("an agent's chip", () => {
  it("says what the check found", () => {
    expect(chip(missing, false)).toEqual({ tone: "neutral", text: "Not installed", args: [] });
    expect(chip(signedOut, false)).toEqual({ tone: "warning", text: "Installed, not signed in", args: [] });
    expect(chip(signedIn, false)).toEqual({ tone: "accent", text: "Signed in · %1", args: ["Claude account"] });
    expect(chip(agent({ signIn: { state: "signedIn" } }), false).text).toBe("Signed in");
    expect(chip(agent(), false).text).toBe("Installed · sign-in unknown");
    expect(chip(terminal, false).text).toBe("Installed");
  });
  it("waits for the first check", () => {
    expect(chip(agent({ checked: false }), true).text).toBe("Checking…");
    expect(chip(agent({ checked: false }), false).text).toBe("Installed · sign-in unknown");
    // What an earlier check found stays up while the next one runs.
    expect(chip(signedIn, true).text).toBe("Signed in · %1");
    expect(chip(missing, true).text).toBe("Not installed");
  });
  it("names the methods it knows and shows the rest as they are", () => {
    expect(methodLabel("api_key")).toBe("API key");
    expect(methodLabel("chatgpt")).toBe("ChatGPT account");
    expect(methodLabel("bedrock")).toBe("bedrock");
  });
});

describe("what an agent's card offers", () => {
  it("offers sign-in unless signed in", () => {
    expect([missing, signedOut, agent(), signedIn, terminal].map(canSignIn)).toEqual([false, true, true, false, true]);
  });
  it("tests only an agent that runs in the pane and may be signed in", () => {
    expect([missing, signedOut, agent(), signedIn, terminal].map(canTest)).toEqual([false, false, true, true, false]);
    expect(canTest(agent({ test: { state: "running" } }))).toBe(false);
    expect(canTest(agent({ test: { state: "failed", message: "no" } }))).toBe(true);
  });
  it("labels models", () => {
    const t = (s: string) => s;
    expect([modelLabel("", t), modelLabel("opus", t)]).toEqual(["Default model", "Opus"]);
  });
});

describe("whether setup is needed", () => {
  it("is not once an agent is ready", () => {
    expect(blocker(status([signedIn, missing]))).toBeNull();
    expect(setupNeeded(status([signedIn, missing]))).toBe(false);
    // Sign-in unknown counts as ready: charted doesn't stand in the way on a guess.
    expect(blocker(status([agent()]))).toBeNull();
  });
  it("says what is in the way", () => {
    expect(blocker(status([missing, { ...missing, name: "codex" }]))).toBe("none");
    expect(blocker(status([missing, signedOut]))).toBe(signedOut);
    const codex = { ...signedOut, name: "codex", label: CODEX };
    expect(blocker(status([signedOut, codex], { agent: "codex" }))).toBe(codex);
    expect(setupNeeded(status([missing]))).toBe(true);
    expect(setupNeeded(status([signedOut]))).toBe(true);
  });
  it("says when the selected agent is signed out though another is ready", () => {
    const codex = agent({ name: "codex", label: CODEX, signIn: { state: "signedIn", method: "chatgpt" } });
    // Nothing blocks the pane, but the request would go to the signed-out agent.
    const both = status([signedOut, codex], { agent: "claude" });
    expect(blocker(both)).toBeNull();
    expect(signedOutAgent(both)).toEqual({ agent: signedOut, other: codex });
    // The other one selected, or the selected one signed in: nothing to say.
    expect(signedOutAgent(status([signedOut, codex], { agent: "codex" }))).toBeNull();
    expect(signedOutAgent(status([signedIn, codex]))).toBeNull();
    // No other agent ready: that is the blocker's screen, not a notice.
    expect(signedOutAgent(status([signedOut, missing]))).toBeNull();
    expect(blocker(status([signedOut, missing]))).toBe(signedOut);
    expect(signedOutAgent(null)).toBeNull();
  });
  it("waits for the first check before saying anything", () => {
    const unchecked = { ...missing, checked: false };
    expect(blocker(null)).toBeNull();
    expect(blocker(status([unchecked], { checking: true }))).toBeNull();
    expect(setupNeeded(null)).toBe(false);
    expect(setupNeeded(status([unchecked]))).toBe(false);
    expect(setupNeeded(status([missing], { checking: true }))).toBe(false);
    // No check came (the core couldn't run one): the pane still says nothing is installed.
    expect(blocker(status([unchecked]))).toBe("none");
  });
});
