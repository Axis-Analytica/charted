#!/usr/bin/env node
// Takes the pictures of the sample gallery (ui/src/gallery/pictures): every sample's page
// in light and dark, from the real UI on the real core. Run it after changing a sample:
//
//   . bin/env && bin/heavy cargo build -p charted-cli && bin/heavy node tools/gallery-pictures.mjs
//
// CHROMIUM_PATH as for the end-to-end tests; CARGO_TARGET_DIR if the core is elsewhere.
// CHARTED_FULL=dir also keeps the pages at full size there.
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const ui = join(root, "ui");
const { chromium } = createRequire(join(ui, "package.json"))("@playwright/test");
const [core, web] = [Number(process.env.CHARTED_E2E_PORT ?? 7441), Number(process.env.CHARTED_E2E_WEB_PORT ?? 1441)];
const bin = join(process.env.CARGO_TARGET_DIR ?? join(root, "target"), "debug/charted-headless");
const tmp = mkdtempSync(join(tmpdir(), "charted-gallery-"));
const full = process.env.CHARTED_FULL;
if (full) mkdirSync(full, { recursive: true });
const env = { ...process.env, HOME: tmp, USERPROFILE: tmp, XDG_DOCUMENTS_DIR: join(tmp, "docs"), XDG_RUNTIME_DIR: tmp };
const running = [
  spawn(bin, ["serve", "--port", String(core), "--state-dir", join(tmp, "state")], { env, stdio: "inherit" }),
  spawn("node", ["node_modules/vite/bin/vite.js", "--port", String(web), "--strictPort"], { cwd: ui, stdio: "ignore", env: { ...process.env, VITE_CHARTED_WS: `ws://127.0.0.1:${core}` } }),
];
const answers = (port) => new Promise((done) => {
  const c = connect(port, "localhost", () => (c.end(), done(true)));
  c.on("error", () => done(false));
});
const up = async (port) => {
  for (let i = 0; i < 600; i++) {
    if (await answers(port)) return;
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`nothing answers on port ${port}`);
};
const rpc = (request) => new Promise((ok, no) => {
  const ws = new WebSocket(`ws://127.0.0.1:${core}/?token=`);
  ws.onerror = no;
  ws.onopen = () => ws.send(JSON.stringify({ id: 1, method: "rpc", params: request }));
  ws.onmessage = (e) => {
    if (typeof e.data !== "string") return;
    const m = JSON.parse(e.data);
    if (m.id !== 1) return;
    ws.close();
    m.err ? no(new Error(m.err.message)) : ok(m.ok);
  };
});

let browser;
try {
  await up(core);
  await up(web);
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const ids = [...readFileSync(join(ui, "src/gallery/samples.ts"), "utf8").matchAll(/ id: "([^"]+)"/g)].map((m) => m[1]);
  for (const id of ids) {
    await rpc({ type: "openFromGallery", sample: id });
    for (const mode of ["light", "dark"]) {
      const page = await browser.newPage({ viewport: { width: 1900, height: 1050 }, colorScheme: mode, locale: "en-US" });
      await page.goto(`http://localhost:${web}/`);
      const paper = page.getByTestId("report-page");
      await paper.waitFor({ timeout: 60_000 });
      // Every visual drawn, and nothing moving any more.
      await page.waitForTimeout(3000);
      const png = await paper.screenshot(full ? { path: join(full, `${id}-${mode}.png`) } : {});
      const webp = await page.evaluate(async (src) => {
        const img = new Image();
        img.src = src;
        await img.decode();
        const c = document.createElement("canvas");
        [c.width, c.height] = [640, 360];
        const ctx = c.getContext("2d");
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(img, 0, 0, c.width, c.height);
        return c.toDataURL("image/webp", 0.86);
      }, `data:image/png;base64,${png.toString("base64")}`);
      writeFileSync(join(ui, `src/gallery/pictures/${id}-${mode}.webp`), Buffer.from(webp.split(",")[1], "base64"));
      console.log(id, mode);
      await page.close();
    }
  }
} finally {
  await browser?.close();
  for (const p of running) p.kill();
  rmSync(tmp, { recursive: true, force: true });
}
