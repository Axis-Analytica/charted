// A stand-in for a terminal window (CHARTED_AGENT_TERMINAL="node fake-terminal.mjs", run
// as `fake-terminal.mjs <command…>`): it notes the command in terminal.log beside
// CHARTED_FAKE_AGENT_STATE, and "signs in" when the command is Claude Code's own sign-in,
// as the user would in the real window.
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const file = process.env.CHARTED_FAKE_AGENT_STATE;
const line = process.argv.slice(2).join(" ");
appendFileSync(join(dirname(file), "terminal.log"), line + "\n");
if (line === "claude auth login") {
  let state = {};
  try {
    state = JSON.parse(readFileSync(file, "utf8"));
  } catch {
    // No state yet.
  }
  writeFileSync(file, JSON.stringify({ ...state, claude: "signedIn" }));
}
