// The website's pictures, light and dark, from the real app in a hidden browser. The two
// reports in them are charted's own sample and one made from a schema (site.clinic.ts); the
// data in both is made up.
//   CHROMIUM_PATH=$(command -v chromium) pnpm -C ui exec playwright test -c demo/themes.config.ts site.shots
// Writes <name>-light.webp and <name>-dark.webp to CHARTED_SITE_SHOTS (default
// /tmp/charted-themes/site). Look at them, then copy them to site/public/img/.
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import { buildClinic, SCHEMA } from "./site.clinic";

const tmp = process.env.CHARTED_THEMES_TMP ?? "/tmp/charted-themes";
const out = process.env.CHARTED_SITE_SHOTS ?? `${tmp}/site`;
const bin = `${process.env.CARGO_TARGET_DIR ?? `${process.cwd()}/../target`}/debug/charted-headless`;
const core = Number(process.env.CHARTED_THEMES_PORT ?? 7441);
test.use({ viewport: { width: 1360, height: 850 }, actionTimeout: 15_000 });

const rpc = (page: Page, params: unknown) =>
  page.evaluate(
    ([port, params]) =>
      new Promise<void>((resolve, reject) => {
        const ws = new WebSocket(`ws://127.0.0.1:${port}`);
        ws.onerror = () => reject(new Error("no connection to the core"));
        ws.onopen = () => ws.send(JSON.stringify({ id: 1, method: "rpc", params }));
        ws.onmessage = (ev) => {
          const m = typeof ev.data === "string" ? JSON.parse(ev.data) : {};
          if (m.id !== 1) return;
          ws.close();
          if ("err" in m) reject(new Error(JSON.stringify(m.err)));
          else resolve();
        };
      }),
    [core, params] as const,
  );

const pick = (page: Page, path: string) => page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), path);

/** A picture of the window or a part of it as WebP, made by the browser itself. */
async function save(page: Page, name: string, clip?: { x: number; y: number; width: number; height: number }) {
  const png = (await page.screenshot({ clip })).toString("base64");
  const webp = await page.evaluate(async (png) => {
    const img = new Image();
    img.src = `data:image/png;base64,${png}`;
    await img.decode();
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [img.naturalWidth, img.naturalHeight];
    canvas.getContext("2d")!.drawImage(img, 0, 0);
    return canvas.toDataURL("image/webp", 0.82).split(",")[1];
  }, png);
  writeFileSync(`${out}/${name}.webp`, Buffer.from(webp, "base64"));
}

/** Pine in light, then Evergreen in dark: charted follows the system. */
async function both(page: Page, take: (mode: "light" | "dark") => Promise<void>) {
  for (const mode of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: mode });
    // Nothing focused or hovered in the picture, the charts redrawn, and the messages gone.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.mouse.move(680, 2);
    await page.waitForTimeout(6000);
    await take(mode);
  }
  await page.emulateMedia({ colorScheme: "light" });
}

/** The page with the Fields pane beside it, and no other. */
async function onlyFields(page: Page) {
  const others = page.locator('.pane-host[data-panes~="filters"], .pane-host[data-panes~="visualizations"]');
  await expect(page.locator(".pane-host").first()).toBeVisible();
  // They share their place as tabs, and Close closes the one in front.
  for (let i = 0; i < 4 && (await others.count()); i++) {
    await others.first().getByRole("button", { name: /^Close/ }).click();
    await page.waitForTimeout(700);
  }
  await expect(others).toHaveCount(0);
}

/** The window, and for a phone the corner of the page with the title, two cards and the line. */
async function report(page: Page, name: string, mode: string) {
  await save(page, `${name}-${mode}`);
  const b = (await page.getByTestId("report-page").boundingBox())!;
  const s = b.width / 1280;
  await save(page, `${name}-small-${mode}`, { x: b.x, y: b.y, width: 640 * s, height: 462 * s });
}

const drawn = async (page: Page, charts: number) => {
  // The clinic's cards show their change; the sample's headlines are tables that do.
  await expect(page.getByTestId("card-delta").or(page.locator(".table-visual").filter({ hasText: "vs last year" })).first()).toBeVisible({ timeout: 60_000 });
  await expect(page.locator(".visual .cartesian canvas")).toHaveCount(charts, { timeout: 30_000 });
};

test("from a schema to an export", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  await page.goto("/");
  await page.getByRole("button", { name: "Start from a schema…" }).click();
  const start = page.getByRole("dialog", { name: "Start from a schema" });
  await start.getByRole("textbox", { name: "Tables and columns" }).fill(SCHEMA);
  await start.getByRole("textbox", { name: "Project name" }).fill("Clinic visits");
  await expect(start.locator(".ss-table-head")).toHaveCount(4);
  await start.getByRole("textbox", { name: "Tables and columns" }).evaluate((el) => (el.scrollTop = 0));
  await both(page, async (mode) => save(page, `schema-${mode}`, (await start.boundingBox())!));

  // The same schema, with the page built by the agent tools.
  const into = `${tmp}/clinic`;
  rmSync(into, { recursive: true, force: true });
  const project = await buildClinic(bin, into);
  await page.goto("/");
  await rpc(page, { type: "openProject", path: project });
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  await onlyFields(page);
  await drawn(page, 3);
  await expect(page.getByTestId("status-madeup")).toBeVisible();
  await both(page, (mode) => report(page, "clinic", mode));

  const handover = `${tmp}/handover`;
  mkdirSync(handover, { recursive: true });
  await pick(page, handover);
  await page.getByRole("button", { name: "Export", exact: true }).click();
  await page.getByRole("menuitem", { name: /Power BI project/ }).click();
  const dialog = page.getByRole("dialog", { name: "Export Power BI project" });
  await expect(dialog).toBeVisible();
  await both(page, async (mode) => save(page, `export-${mode}`, (await dialog.boundingBox())!));
  await rpc(page, { type: "discardAndClose" });
});

test("the sample, and an import", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  await onlyFields(page);
  await drawn(page, 3);
  await both(page, (mode) => report(page, "report", mode));

  // The sample as a Power BI project, with one visual made into a kind charted doesn't have.
  const dir = `${tmp}/export-${Date.now()}`;
  mkdirSync(dir);
  await rpc(page, { type: "exportPbip", dir, options: { withData: true, sourceFolder: null } });
  const pbip = readdirSync(dir).find((f) => f.endsWith(".pbip"))!;
  const table = readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((f) => f.endsWith("visual.json"))
    .map((f) => join(dir, f))
    .find((f) => JSON.parse(readFileSync(f, "utf8")).visual?.visualType === "tableEx")!;
  const v = JSON.parse(readFileSync(table, "utf8"));
  v.visual.visualType = "decompositionTreeVisual";
  delete v.annotations;
  writeFileSync(table, JSON.stringify(v, null, 2));
  await rpc(page, { type: "discardAndClose" });
  await page.goto("/");
  await pick(page, join(dir, pbip));
  await page.getByRole("button", { name: "Open a Power BI project…" }).click();
  const listed = page.getByRole("dialog", { name: /^Imported/ });
  await expect(listed).toBeVisible({ timeout: 60_000 });
  await both(page, async (mode) => save(page, `import-${mode}`, (await listed.boundingBox())!));
  await rpc(page, { type: "discardAndClose" });
});
