// Stands on PATH as `claude` or `codex` during the agent trial (run.mjs), so that charted
// starts it as it starts the agent itself: it runs the real program with the same arguments
// and keeps what a request printed. Checks (--version, auth status) pass straight through and
// are not kept, since they may name the account.
import { spawn } from "node:child_process";
import { appendFileSync, writeFileSync } from "node:fs";
import { createInterface } from "node:readline";

const [id, ...args] = process.argv.slice(2);
const log = process.env.TRIAL_LOG;
const fake = process.env.TRIAL_FAKE;
const request = args[0] === "-p" || args[0] === "exec";
const real = process.env[`TRIAL_REAL_${id.toUpperCase()}`];
if (!request) {
  // A rehearsal finds no real agent.
  if (fake) {
    if (args[0] === "--version") console.log("0.0.0");
    process.exit(0);
  }
  spawn(real, args, { stdio: "inherit" }).on("close", (c) => process.exit(c ?? 1));
} else {
  let prompt = "";
  for await (const chunk of process.stdin) prompt += chunk;
  const keep = (o) => appendFileSync(log, `${JSON.stringify({ at: Date.now(), ...o })}\n`);
  writeFileSync(log, "");
  keep({ type: "trial_request", agent: id, prompt });
  // Claude Code stops itself at the most a run may cost; Codex has no such option.
  const cap = id === "claude" && !fake && process.env.TRIAL_CAP ? ["--max-budget-usd", process.env.TRIAL_CAP] : [];
  const child = fake ? spawn("node", [fake, ...args], { stdio: ["pipe", "pipe", "inherit"] }) : spawn(real, [...args, ...cap], { stdio: ["pipe", "pipe", "inherit"] });
  child.stdin.end(prompt);
  createInterface({ input: child.stdout }).on("line", (line) => {
    process.stdout.write(`${line}\n`);
    try {
      keep(JSON.parse(line));
    } catch {
      // Not one of its messages.
    }
  });
  for (const s of ["SIGINT", "SIGTERM"]) process.on(s, () => child.kill(s));
  child.on("close", (code) => process.exit(code ?? 1));
}
