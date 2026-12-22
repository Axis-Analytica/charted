// A stand-in for the agents' own programs when charted checks them
// (CHARTED_AGENT_PROBE="node fake-probe.mjs", run as `fake-probe.mjs <agent> <arguments>`):
// it answers `--version`, `auth --help` and `auth status` as Claude Code does, from the
// state a test writes to CHARTED_FAKE_AGENT_STATE (a JSON file):
//   { "claude": "missing" | "signedOut" | "signedIn" | "garbage" | "slow" }
// With no file Claude Code is installed and signed in. Every other agent is missing.
import { readFileSync } from "node:fs";

const [agent, ...args] = process.argv.slice(2);
let state = {};
try {
  state = JSON.parse(readFileSync(process.env.CHARTED_FAKE_AGENT_STATE, "utf8"));
} catch {
  // No state yet.
}
const is = state[agent] ?? (agent === "claude" ? "signedIn" : "missing");
// What a shell answers for a command that isn't there.
if (agent !== "claude" || is === "missing") process.exit(127);

const line = args.join(" ");
if (is === "slow") await new Promise((r) => setTimeout(r, 60_000));
if (line === "--version") {
  console.log("2.1.99 (Claude Code)");
} else if (line === "auth --help") {
  console.log("Usage: claude auth [options] [command]\n\nCommands:\n  login [options]   Sign in to your Anthropic account\n  logout [options]  Log out from your Anthropic account\n  status [options]  Show authentication status");
} else if (line === "auth status") {
  if (is === "garbage") {
    console.log("%% not what was expected %%");
    process.exit(2);
  }
  // As the real one: more than charted reads, including who is signed in.
  const signedIn = is === "signedIn";
  console.log(JSON.stringify({ loggedIn: signedIn, authMethod: signedIn ? "claude.ai" : "none", apiProvider: "firstParty", email: signedIn ? "someone@example.com" : null }, null, 2));
  process.exit(signedIn ? 0 : 1);
} else {
  // Anything else would start a session: a check must never get here.
  console.error(`fake-probe: unexpected arguments: ${line}`);
  process.exit(64);
}
