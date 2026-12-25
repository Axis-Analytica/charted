// The website's pictures, light and dark, from the real app in a hidden browser. The reports
// in them are those of charted's sample gallery and one made from a schema (site.clinic.ts);
// the data in all of them is made up.
//   CHROMIUM_PATH=$(command -v chromium) pnpm -C ui exec playwright test -c demo/themes.config.ts site.shots
// Writes <name>-light.webp and <name>-dark.webp to CHARTED_SITE_SHOTS (default
// /tmp/charted-themes/site). Look at them, then copy them to site/public/img/.
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { showPane } from "../e2e/sample";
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

/** The window, and for a phone a part of the page (in its own 1280 by 720), so that it can
 * be read there. */
async function report(page: Page, name: string, mode: string, part = { x: 0, y: 0, width: 640, height: 462 }) {
  await save(page, `${name}-${mode}`);
  const b = (await page.getByTestId("report-page").boundingBox())!;
  const s = b.width / 1280;
  await save(page, `${name}-small-${mode}`, { x: b.x + part.x * s, y: b.y + part.y * s, width: part.width * s, height: part.height * s });
}

/** Opens a report of the gallery by its id, drawn. */
async function sample(page: Page, id: string) {
  await rpc(page, { type: "openFromGallery", sample: id });
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId("report-page").getByTestId("visual").first()).toBeVisible();
  await expect(page.locator(".visual-placeholder, .visual-loading")).toHaveCount(0, { timeout: 60_000 });
}

/** A part of the window from a corner of something in it. */
async function from(page: Page, at: Locator, width: number, height: number) {
  const b = (await at.boundingBox())!;
  return { x: b.x, y: b.y, width, height };
}

const layout = async (page: Page, item: string) => {
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: item, exact: true }).click();
};
const theme = async (page: Page, name: string) => {
  await page.getByTestId("status-theme").click();
  const themes = page.getByRole("dialog", { name: "Themes" });
  await themes.getByRole("radiogroup", { name: "App theme" }).getByRole("radio", { name, exact: true }).click();
  await page.keyboard.press("Escape");
  await expect(themes).toBeHidden();
};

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
  await both(page, async (mode) => {
    await save(page, `schema-${mode}`, (await start.boundingBox())!);
    // The tables it read, for the three ways in.
    await save(page, `way-schema-${mode}`, await from(page, start.locator(".ss-main"), 480, 320));
  });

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

test("the whole tool: a finished report, the data, the model, a page and a window of one's own", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  await page.goto("/");
  await sample(page, "executive-summary");
  await onlyFields(page);
  await both(page, (mode) => report(page, "summary", mode, { x: 0, y: 0, width: 780, height: 450 }));
  await rpc(page, { type: "discardAndClose" });

  // Shape: the sample's messy store list, cleaned in steps, with the M they stand for.
  await sample(page, "retail-sales");
  const project = readdirSync(`${tmp}/docs/charted`).find((d) => d.startsWith("Harbor"))!;
  await page.keyboard.press("ControlOrMeta+4");
  await expect(page.locator(".qe-query")).toHaveCount(6);
  await pick(page, `${tmp}/docs/charted/${project}/data/stores_raw.csv`);
  const bar = page.getByRole("toolbar", { name: "Transform data" });
  await bar.getByRole("button", { name: "New source" }).click();
  await page.getByRole("menuitem", { name: "Text/CSV" }).click();
  await expect(page.locator(".qe-query.is-on")).toContainText("stores_raw");
  await page.getByRole("button", { name: "Delete Promoted Headers" }).click();
  const transform = async (group: string, item: string) => {
    await bar.getByRole("button", { name: group, exact: true }).click();
    await page.getByRole("menuitem", { name: item }).click();
  };
  const ok = async () => {
    await page.getByRole("dialog").getByRole("button", { name: "OK" }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
  };
  const column = async (name: string, item: string) => {
    await page.getByRole("button", { name: `Column options for ${name}` }).click();
    await page.getByRole("menuitem", { name: item }).click();
  };
  await transform("Reduce rows", "Remove top rows…");
  await page.getByRole("dialog").getByRole("spinbutton", { name: "Number of rows" }).fill("2");
  await ok();
  await transform("Transform", "Use first row as headers");
  await transform("Reduce rows", "Remove blank rows");
  await transform("Reduce rows", "Remove duplicates…");
  await ok();
  await column("store name", "Format text…");
  await page.getByRole("dialog").getByRole("combobox", { name: "Format" }).selectOption("trim");
  await ok();
  await column("location", "Split column by delimiter…");
  await page.getByRole("dialog").getByRole("textbox", { name: "Delimiter" }).fill(", ");
  await ok();
  await page.getByRole("button", { name: "Change the type of square feet" }).click();
  await page.getByRole("menuitem", { name: "Whole number" }).click();
  await page.locator(".qe").getByRole("radio", { name: "M", exact: true }).or(page.locator(".qe").getByRole("tab", { name: "M", exact: true })).or(page.getByRole("button", { name: "M", exact: true })).first().click();
  await expect(page.locator(".qe-code-text")).toContainText("Table.PromoteHeaders");
  await page.locator(".qe-preview").evaluate((el) => [el, el.parentElement!, ...el.querySelectorAll("*")].forEach((x) => (x.scrollLeft = 0)));
  await both(page, async (mode) => {
    await save(page, `transform-${mode}`);
    await save(page, `transform-small-${mode}`, { x: 850, y: 240, width: 510, height: 320 });
  });

  // Model: the star.
  await page.getByRole("button", { name: "Discard changes" }).click();
  const sure = page.getByRole("alertdialog").or(page.getByRole("dialog"));
  if (await sure.isVisible()) await sure.getByRole("button", { name: /Discard/ }).click();
  await page.keyboard.press("ControlOrMeta+3");
  await expect(page.locator(".model-card")).toHaveCount(6);
  await both(page, async (mode) => {
    await save(page, `model-${mode}`);
    await save(page, `model-small-${mode}`, { x: 66, y: 120, width: 640, height: 480 });
  });
  await page.keyboard.press("ControlOrMeta+1");

  // Design: one bar chosen, and the rest of the page follows it.
  await page.reload();
  await drawn(page, 3);
  const bars = page.getByTestId("visual").filter({ hasText: "Sales by category" }).or(page.locator('[data-testid="visual"][aria-label*="Sales by category"]')).first();
  await showPane(page, "Visualizations pane");
  const b = (await bars.boundingBox())!;
  await page.mouse.click(b.x + b.width * 0.3, b.y + b.height * 0.36);
  await page.waitForTimeout(1200);
  await page.locator(".viz-pane").getByRole("tab", { name: "Format" }).click();
  await both(page, (mode) => report(page, "design", mode, { x: 700, y: 60, width: 580, height: 420 }));
  await page.keyboard.press("Escape");

  // One's own window: the model beside the page, another theme, the fields on the left.
  await page.setViewportSize({ width: 1720, height: 900 });
  await onlyFields(page);
  await layout(page, "The model beside it");
  await expect(page.locator(".view-slot.is-model .model-card").first()).toBeVisible({ timeout: 30_000 });
  await page.locator('.pane-host[data-pane="fields"] .pane-head').click({ button: "right" });
  await page.getByRole("menuitem", { name: "Dock on the left" }).click();
  await expect(page.locator('.pane-host[data-pane="fields"]')).toHaveClass(/is-left/);
  for (const [name, mode] of [["Paper", "light"], ["Harbor", "dark"]] as const) {
    await theme(page, name);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.mouse.move(680, 2);
    await page.waitForTimeout(6000);
    await save(page, `own-${mode}`);
    await save(page, `own-small-${mode}`, { x: 0, y: 40, width: 890, height: 620 });
  }
  await rpc(page, { type: "setAppTheme", theme: "system" });
  await rpc(page, { type: "discardAndClose" });
});

test("ways in: a file, and a Power BI project", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  await drawn(page, 3);

  const data = `${tmp}/docs/charted`;
  const project = readdirSync(data).filter((d) => d.startsWith("Harbor")).sort()[0]!;
  await pick(page, `${data}/${project}/data/customer.csv`);
  await page.getByRole("button", { name: "Get data", exact: true }).first().click();
  const get = page.getByRole("dialog", { name: "Get data" });
  await get.getByRole("button", { name: /CSV/ }).first().click();
  await expect(get.locator(".qe-preview tbody tr").first()).toBeVisible({ timeout: 30_000 });
  await both(page, async (mode) => save(page, `way-data-${mode}`, await from(page, get, 600, 400)));
  await page.keyboard.press("Escape");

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
  await both(page, async (mode) => {
    const at = (await listed.boundingBox())!;
    await save(page, `import-${mode}`, at);
    await save(page, `way-powerbi-${mode}`, { ...at, width: 480, height: 270 });
  });
  await rpc(page, { type: "discardAndClose" });
});
