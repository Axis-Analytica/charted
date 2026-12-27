// What can be said of a trial's reports without an opinion, and a picture of every page:
//   node demo/trial/judge.mjs <run> [<run> …]      (from ui/; see run.mjs)
// It opens a copy of each project, so charted's own agent tools can ask what visuals show.
import { spawn, spawnSync } from "node:child_process";
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { join } from "node:path";
import { chromium } from "@playwright/test";
import { bin, serve } from "./serve.mjs";

const dir = process.env.TRIAL_DIR;
const out = process.env.TRIAL_PAGES ?? `${dir}/pages`;
const core = Number(process.env.TRIAL_PORT ?? 7481) + 10;
const web = core + 1;
const tmp = join(process.env.TMPDIR ?? "/tmp", `charted-judge-${core}`);
rmSync(tmp, { recursive: true, force: true });
mkdirSync(`${tmp}/run`, { recursive: true });
mkdirSync(out, { recursive: true });
mkdirSync(`${dir}/checks`, { recursive: true });
const env = { ...process.env, XDG_DOCUMENTS_DIR: `${tmp}/docs`, XDG_RUNTIME_DIR: `${tmp}/run`, CHARTED_PASSWORDS: "memory", CHARTED_AGENT_CMD: "false" };
const { call, stop, ready } = serve({ core, web, state: `${tmp}/state`, env });

/** charted's tools on a project with no window open. */
function tools(project) {
  const p = spawn(bin, ["mcp", "--project", project, "--data"], { env, stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  createInterface({ input: p.stdout }).on("line", (l) => {
    const m = JSON.parse(l);
    waiting.get(m.id)?.(m.result);
  });
  p.on("exit", () => waiting.forEach((r) => r({ isError: true, content: [{ text: "charted mcp ended" }] })));
  let next = 1;
  const tool = (name, args) =>
    new Promise((resolve) => {
      waiting.set(next, (r) => resolve({ error: !!r?.isError, text: r?.content?.[0]?.text ?? "" }));
      p.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: next++, method: "tools/call", params: { name, arguments: args } })}\n`);
    });
  return { tool, end: () => new Promise((r) => (p.on("close", r), p.stdin.end())) };
}

const over = (a, b) => a.x + a.width > b.x + 1 && b.x + b.width > a.x + 1 && a.y + a.height > b.y + 1 && b.y + b.height > a.y + 1;
let browser;
try {
  await ready();
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  for (const run of process.argv.slice(2)) {
    const project = `${tmp}/${run}`;
    cpSync(`${dir}/projects/${run}`, project, { recursive: true });
    const found = { run, faults: [], measures: [], pages: [], relationships: [] };
    const exported = spawnSync(bin, ["export", "pbip", project, `${tmp}/pbip`, "--check"], { env, encoding: "utf8" });
    found.export = `${exported.stdout}${exported.stderr}`.trim();
    const mcp = tools(project);
    found.model = (await mcp.tool("describe_model", {})).text;
    found.report = (await mcp.tool("describe_report", {})).text;
    await mcp.end();
    const state = await call("rpc", { type: "openProject", path: project });
    const model = state.project.model;
    for (const t of model.tables) for (const m of t.measures) found.measures.push({ name: m.name, expression: m.expression, format: m.formatString ?? m.format ?? null });
    found.relationships = model.relationships;
    const page = await browser.newPage({ viewport: { width: 1360, height: 2400 }, deviceScaleFactor: 2, colorScheme: "light", locale: "en-US" });
    await page.goto(`http://localhost:${web}/`);
    await page.locator(".report-view").waitFor({ timeout: 60_000 });
    for (const [pane, name] of [["filters", "Filters pane"], ["visualizations", "Visualizations pane"], ["fields", "Fields pane"], ["agent", "Agent pane"]]) {
      for (let i = 0; i < 2 && (await page.locator(`.pane-host[data-panes~="${pane}"]`).count()); i++) {
        await page.getByRole("button", { name: "Panes", exact: true }).click();
        await page.getByRole("menuitemcheckbox", { name, exact: true }).click();
        await page.waitForTimeout(300);
      }
    }
    for (const [k, p] of model.report.pages.entries()) {
      await page.locator(".page-tab").nth(k).getByRole("tab").click();
      if (p.visuals.length) await page.getByTestId("report-page").getByTestId("visual").first().waitFor({ timeout: 30_000 });
      await page.waitForFunction(() => !document.querySelector(".visual-placeholder, .visual-loading"), undefined, { timeout: 60_000 }).catch(() => found.faults.push(`${p.settings?.name ?? p.name}: still loading after a minute`));
      await page.evaluate(() => document.activeElement?.blur());
      await page.mouse.move(2, 2);
      await page.waitForTimeout(6000);
      const file = `${out}/${run}${k ? `-p${k + 1}` : ""}.png`;
      await page.getByTestId("report-page").screenshot({ path: file });
      const seen = await page.getByTestId("report-page").getByTestId("visual").evaluateAll((els) =>
        els.map((el) => ({
          title: el.getAttribute("aria-label"),
          message: [...el.querySelectorAll(".visual-message, .visual-error-detail, .visual-badge")].map((m) => m.textContent).join(" "),
          text: el.innerText.slice(0, 300),
          cut: [...el.querySelectorAll("*")].filter((x) => x.childElementCount === 0 && x.textContent.trim() && x.clientWidth > 0 && x.scrollWidth > x.clientWidth + 1 && getComputedStyle(x).overflow !== "visible").map((x) => x.textContent.trim()).slice(0, 8),
        })),
      );
      const vs = p.visuals.filter((v) => !v.hidden);
      const w = p.width ?? p.settings?.width, h = p.height ?? p.settings?.height;
      const where = (v) => v.objects?.title?.text ?? v.visualType;
      for (const [i, a] of vs.entries()) {
        const q = a.position;
        if (q.x < 0 || q.y < 0 || q.x + q.width > w + 1 || q.y + q.height > h + 1) found.faults.push(`${where(a)} is off the page`);
        for (const b of vs.slice(i + 1)) if (over(q, b.position)) found.faults.push(`${where(a)} and ${where(b)} overlap`);
      }
      for (const s of seen) if (s.message || s.cut.length) found.faults.push(`${s.title}: ${s.message}${s.cut.length ? ` cut: ${s.cut.join(" | ")}` : ""}`);
      found.pages.push({ name: p.name ?? p.settings?.name, width: w, height: h, file, visuals: vs.map((v) => ({ id: v.id, type: v.visualType, title: where(v), position: v.position })), seen });
    }
    await page.close();
    await call("rpc", { type: "discardAndClose" });
    // What each visual shows.
    const again = tools(project);
    for (const p of found.pages) for (const v of p.visuals) if (!/^(textbox|shape|image|button|slicer)$/.test(v.type)) v.shows = (await again.tool("query_visual", { visual: v.id })).text;
    await again.end();
    writeFileSync(`${dir}/checks/${run}.json`, JSON.stringify(found, null, 1));
    console.log(`${run}: ${found.pages.map((p) => `${p.name} ${p.width}x${p.height} ${p.visuals.length} visuals`).join("; ")}\n  ${found.faults.join("\n  ")}\n  no format: ${found.measures.filter((m) => !m.format).map((m) => m.name).join(", ")}\n${found.export}`);
  }
} finally {
  await browser?.close();
  stop();
}
