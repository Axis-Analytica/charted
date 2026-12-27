// Makes a trial's reports again from what the agents did (transcripts/<run>.jsonl), with no
// agent and at no cost: the same calls with the same arguments, on charted as it is now. It
// shows what a fix in charted does to them, not what an agent would do with it.
//   node demo/trial/replay.mjs <run> [<run> …]      (from ui/; see run.mjs)
// The projects go to projects/again-<run>, for judge.mjs.
import { spawn } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { createInterface } from "node:readline";
import { dirname, join } from "node:path";
import { bin, serve } from "./serve.mjs";

const dir = process.env.TRIAL_DIR;
const core = Number(process.env.TRIAL_PORT ?? 7481) + 20;
const tmp = join(process.env.TMPDIR ?? "/tmp", `charted-again-${core}`);
rmSync(tmp, { recursive: true, force: true });
for (const d of ["docs", "run"]) mkdirSync(`${tmp}/${d}`, { recursive: true });
const env = { ...process.env, XDG_DOCUMENTS_DIR: `${tmp}/docs`, XDG_RUNTIME_DIR: `${tmp}/run`, CHARTED_PASSWORDS: "memory", CHARTED_AGENT_CMD: "false" };
const { call, stop, ready } = serve({ core, web: core + 1, state: `${tmp}/state`, env });
const UUID = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g;
const text = (c) => [c].flat().map((x) => (typeof x === "string" ? x : (x?.text ?? ""))).join("\n");

/** The calls of a run, with what each answered. */
function calls(run) {
  const lines = readFileSync(`${dir}/transcripts/${run}.jsonl`, "utf8").trim().split("\n").map((l) => JSON.parse(l));
  const answers = new Map();
  for (const l of lines) for (const c of l.type === "user" && Array.isArray(l.message?.content) ? l.message.content : []) if (c.type === "tool_result") answers.set(c.tool_use_id, { was: text(c.content), failed: !!c.is_error });
  return lines.flatMap((l) => {
    if (l.type === "assistant") return l.message.content.filter((c) => c.type === "tool_use").map((c) => ({ name: c.name.replace("mcp__charted__", ""), args: c.input, ...answers.get(c.id) }));
    if (l.type === "item.completed" && l.item?.type === "mcp_tool_call") return [{ name: l.item.tool, args: l.item.arguments, was: text(l.item.result?.content ?? ""), failed: l.item.status === "failed" }];
    return [];
  });
}

try {
  await ready();
  for (const run of process.argv.slice(2)) {
    await call("rpc", { type: "newProject", name: run, dir: null });
    const project = dirname((await call("rpc", { type: "state" })).project.path);
    await call("rpc", { type: "discardAndClose" });
    const mcp = spawn(bin, ["mcp", "--project", project, "--allow-deletes"], { env, stdio: ["pipe", "pipe", "inherit"] });
    const replies = createInterface({ input: mcp.stdout })[Symbol.asyncIterator]();
    const now = new Map();
    let other = 0;
    const all = calls(run);
    for (const [id, c] of all.entries()) {
      const args = JSON.parse(JSON.stringify(c.args).replace(UUID, (x) => now.get(x) ?? x));
      mcp.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method: "tools/call", params: { name: c.name, arguments: args } })}\n`);
      const { result } = JSON.parse((await replies.next()).value);
      const is = text(result.content);
      // Ids are new every time: those in the recorded answers match those here.
      const [a, b] = [(c.was ?? "").match(UUID) ?? [], is.match(UUID) ?? []];
      a.forEach((x, k) => b[k] && !now.has(x) && now.set(x, b[k]));
      if (!!result.isError !== c.failed) {
        other++;
        console.log(`  ${c.name} ended otherwise: ${is.slice(0, 200)}`);
      }
    }
    await new Promise((r) => (mcp.on("close", r), mcp.stdin.end()));
    const at = `${dir}/projects/again-${run}`;
    rmSync(at, { recursive: true, force: true });
    cpSync(project, at, { recursive: true, filter: (f) => !f.includes("/.cache") });
    console.log(`${run}: ${all.length} calls, ${other} ended otherwise`);
  }
} finally {
  stop();
}
