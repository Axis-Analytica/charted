// One building run of the agent trial (docs/agent-trial.md): a new project, one request in the
// Agent pane (a brief and the pasted schema), and what the agent leaves: the project, what it
// said and did, and a picture of each page. It costs a request of your own agent.
//   node demo/trial/run.mjs <claude|codex> <n> <name> [--fake]     (from ui/)
// TRIAL_DIR holds schemas/<name>.txt and briefs/<name>.txt and gets the results;
// CHARTED_BIN is the charted-headless to use; CHROMIUM_PATH as for the end-to-end tests.
// With --fake the agent is e2e/fake-agent.mjs and nothing real starts.
import { execFileSync } from "node:child_process";
import { appendFileSync, chmodSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { dirname, join } from "node:path";
import { chromium } from "@playwright/test";
import { serve } from "./serve.mjs";

const [agent, n, name] = process.argv.slice(2);
const fake = process.argv.includes("--fake");
const dir = process.env.TRIAL_DIR;
const core = Number(process.env.TRIAL_PORT ?? 7481);
const web = core + 1;
// TRIAL_ROUND: 2 for a second trial of the same schemas, beside the first.
const run = `${fake ? "fake" : agent}${process.env.TRIAL_ROUND ?? ""}-${n}-${name}`;
if (existsSync(`${dir}/transcripts/${run}.jsonl`) && !fake) throw new Error(`${run} is there already`);
const tmp = join(process.env.TMPDIR ?? "/tmp", `charted-trial-${core}`);
// One at a time: a second run would wipe the folder a paid one is working in.
await new Promise((resolve, reject) => {
  const free = createServer().once("error", () => reject(new Error(`a run is going on already (port ${core} is taken)`)));
  free.listen(core, "127.0.0.1", () => free.close(resolve));
});
rmSync(tmp, { recursive: true, force: true });
for (const d of ["bin", "docs", "state", "run"]) mkdirSync(`${tmp}/${d}`, { recursive: true });
for (const d of ["projects", "transcripts", "pages"]) mkdirSync(`${dir}/${d}`, { recursive: true });
chmodSync(`${tmp}/run`, 0o700);
const which = (cmd) => execFileSync("which", [cmd], { encoding: "utf8" }).trim();
for (const id of ["claude", "codex"]) {
  writeFileSync(`${tmp}/bin/${id}`, `#!/bin/sh\nexec "${process.execPath}" "${process.cwd()}/demo/trial/shim.mjs" ${id} "$@"\n`);
  chmodSync(`${tmp}/bin/${id}`, 0o755);
}
// macOS can take a minute to look at a script it hasn't seen: not on the agent's time.
execFileSync(`${tmp}/bin/${agent}`, ["warm-up"], { env: { ...process.env, TRIAL_FAKE: "1" }, stdio: "ignore" });
// Nothing of an agent this was started from; its own sign-in is in the real home folder.
const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(CLAUDE|ANTHROPIC|CODEX|OPENAI)/.test(k)));
Object.assign(env, {
  PATH: `${tmp}/bin:${process.env.PATH}`, XDG_DOCUMENTS_DIR: `${tmp}/docs`, XDG_RUNTIME_DIR: `${tmp}/run`, CHARTED_PASSWORDS: "memory",
  TRIAL_LOG: `${tmp}/log.jsonl`, TRIAL_CAP: process.env.TRIAL_CAP ?? "2",
  ...(fake ? { TRIAL_FAKE: `${process.cwd()}/e2e/fake-agent.mjs` } : { TRIAL_REAL_CLAUDE: which("claude"), TRIAL_REAL_CODEX: which("codex") }),
});
const { call, sleep, stop, ready } = serve({ core, web, state: `${tmp}/state`, env });
let browser;
try {
  await ready();
  await call("rpc", { type: "newProject", name, dir: null });
  await call("agent", { type: "setAgent", agent, model: "" });
  await call("agent", { type: "consent" });
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const page = await browser.newPage({ viewport: { width: 1500, height: 1000 }, deviceScaleFactor: 2, colorScheme: "light", locale: "en-US" });
  await page.goto(`http://localhost:${web}/`);
  await page.locator(".report-view").waitFor({ timeout: 60_000 });
  const pane = page.locator(".agent-pane");
  if (!(await pane.count())) {
    await page.getByRole("button", { name: "Panes", exact: true }).click();
    await page.getByRole("menuitemcheckbox", { name: "Agent pane", exact: true }).click();
  }
  const text = `${readFileSync(`${dir}/briefs/${name}.txt`, "utf8").trim()}\n\n${readFileSync(`${dir}/schemas/${name}.txt`, "utf8").trim()}`;
  await pane.getByRole("textbox", { name: "Ask the agent" }).fill(text);
  const from = Date.now();
  await pane.getByRole("button", { name: "Send", exact: true }).click();
  let status;
  do {
    await sleep(500);
    status = await call("agent", { type: "status" });
  } while (!status.turns.length && Date.now() - from < 30_000);
  if (!status.turns.length) throw new Error("the request was not sent");
  const asked = [];
  for (;;) {
    status = await call("agent", { type: "status" });
    // A person who asked for a report agrees to what it asks on the way.
    for (const i of status.turns.at(-1)?.items ?? []) {
      if (i.kind === "confirm" && i.answer == null && !asked.includes(i.id)) {
        asked.push(i.id);
        await call("agent", { type: "answer", id: i.id, allow: true });
      }
    }
    // The request itself says when it is over: "running" is set a moment after it starts.
    if (status.turns.at(-1).status !== "running" && !status.running) break;
    if (Date.now() - from > 25 * 60_000) await call("agent", { type: "stop" });
    await sleep(1000);
  }
  const seconds = Math.round((Date.now() - from) / 1000);
  const turn = status.turns.at(-1);
  await page.waitForTimeout(1500);
  await page.screenshot({ path: `${dir}/transcripts/${run}-window.png` });
  await call("rpc", { type: "save" });
  const state = await call("rpc", { type: "state" });
  const model = state.project.model;

  // Its messages, without the parts that are about this computer or the account.
  const lines = readFileSync(`${tmp}/log.jsonl`, "utf8").trim().split("\n").map((l) => JSON.parse(l));
  const clean = lines
    .filter((l) => l.type !== "rate_limit_event" && !(l.type === "system" && l.subtype !== "init"))
    .map((l) => (l.type === "system" ? { at: l.at, type: "system", subtype: "init", tools: l.tools } : l.message?.model ? { ...l, message: { ...l.message, model: "default" } } : l));
  // The pictures it saw are files of their own.
  let saw = 0;
  const shown = (v) => {
    if (Array.isArray(v)) return v.map(shown);
    if (!v || typeof v !== "object") return v;
    const png = v.type === "image" ? (v.source?.data ?? v.data) : null;
    if (png) {
      const file = `${run}-saw-${++saw}.png`;
      writeFileSync(`${dir}/transcripts/${file}`, Buffer.from(png, "base64"));
      return { type: "image", file };
    }
    return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, shown(x)]));
  };
  // Claude Code gives each answer twice; the second is for its own use.
  for (const l of clean) delete l.tool_use_result;
  const said = JSON.stringify(shown(clean)).replaceAll(process.env.HOME, "~");
  if (/[\w.+-]+@[\w-]+\.[a-z]{2,}/i.test(said)) throw new Error("an email address in the transcript");
  writeFileSync(`${dir}/transcripts/${run}.jsonl`, `${JSON.parse(said).map((l) => JSON.stringify(l)).join("\n")}\n`);

  const usage = lines.filter((l) => l.type === "turn.completed").map((l) => l.usage).at(-1) ?? lines.find((l) => l.type === "result")?.usage;
  const [input, cached, output] = (process.env.TRIAL_CODEX_PRICE ?? "0,0,0").split(",").map(Number);
  const cost = agent === "codex" && !fake ? ((usage?.input_tokens - usage?.cached_input_tokens) * input + usage?.cached_input_tokens * cached + usage?.output_tokens * output) / 1e6 : (turn.costUsd ?? null);
  const steps = turn.items.filter((i) => i.kind === "step");
  const row = { run, agent, name, status: turn.status, seconds, cost, usage, steps: steps.length, saw, failed: steps.filter((s) => !s.step.ok).map((s) => s.step), asked: asked.length, said: turn.items.filter((i) => i.kind === "text").map((i) => i.text), errors: turn.items.filter((i) => i.kind === "error").map((i) => i.message), pages: model.report.pages.map((p) => ({ name: p.name, visuals: p.visuals.length })) };
  appendFileSync(`${dir}/runs.jsonl`, `${JSON.stringify(row)}\n`);
  console.log(JSON.stringify(row, null, 1));
  const at = `${dir}/projects/${run}`;
  rmSync(at, { recursive: true, force: true });
  cpSync(dirname(state.project.path), at, { recursive: true, filter: (f) => !f.includes("/.cache") });
} finally {
  await browser?.close();
  stop();
}
