// The website's and the README's pictures, from charted's own sample project:
//   CHROMIUM_PATH=$(command -v chromium) pnpm -C ui exec playwright test -c demo/themes.config.ts site.shots
// Writes report-light, report-dark and import-light as PNG to CHARTED_SITE_SHOTS (default
// /tmp/charted-themes/site); site/README.md says how they become site/public/img/*.webp.
// They are placeholders until the Mac pictures in docs/demos/launch-video.md are taken.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type Page, test } from "@playwright/test";

const out = process.env.CHARTED_SITE_SHOTS ?? `${process.env.CHARTED_THEMES_TMP ?? "/tmp/charted-themes"}/site`;
const core = Number(process.env.CHARTED_THEMES_PORT ?? 7441);
test.use({ viewport: { width: 1440, height: 900 } });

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

async function drawn(page: Page) {
  await expect(page.getByTestId("card-delta")).toHaveCount(4, { timeout: 60_000 });
  await expect(page.locator(".visual .cartesian canvas")).toHaveCount(3, { timeout: 30_000 });
  await expect(page.locator(".table-visual tbody tr")).toHaveCount(6, { timeout: 30_000 });
  // Nothing focused or hovered in the picture, and the messages gone.
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.mouse.move(720, 2);
  await page.waitForTimeout(6000);
}

test("the site's pictures", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  // Match system: Pine in light, Evergreen in dark.
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  for (const name of ["Filters pane", "Visualizations pane"]) {
    await page.getByRole("button", { name: "Panes", exact: true }).click();
    const item = page.getByRole("menuitemcheckbox", { name, exact: true });
    if ((await item.getAttribute("aria-checked")) === "true") await item.click();
    else await page.keyboard.press("Escape");
    await expect(item).toBeHidden();
  }
  await drawn(page);
  await page.screenshot({ path: `${out}/report-light.png` });
  await page.emulateMedia({ colorScheme: "dark" });
  await drawn(page);
  await page.screenshot({ path: `${out}/report-dark.png` });
  await page.emulateMedia({ colorScheme: "light" });

  // The sample as a Power BI project, with one visual made into a kind charted doesn't have.
  const dir = `${out}/export-${Date.now()}`;
  mkdirSync(dir);
  await rpc(page, { type: "exportPbip", dir, options: { withData: true, sourceFolder: null } });
  const pbip = readdirSync(dir).find((f) => f.endsWith(".pbip"))!;
  const files = readdirSync(dir, { recursive: true, encoding: "utf8" }).filter((f) => f.endsWith("visual.json")).map((f) => join(dir, f));
  const table = files.find((f) => JSON.parse(readFileSync(f, "utf8")).visual?.visualType === "tableEx");
  expect(table && existsSync(table)).toBeTruthy();
  const v = JSON.parse(readFileSync(table!, "utf8"));
  v.visual.visualType = "decompositionTreeVisual";
  delete v.annotations;
  writeFileSync(table!, JSON.stringify(v, null, 2));
  await rpc(page, { type: "discardAndClose" });
  await page.goto("/");
  await page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), join(dir, pbip));
  await page.getByRole("button", { name: "Open a Power BI project…" }).click();
  await expect(page.getByRole("dialog", { name: /^Imported/ })).toBeVisible({ timeout: 60_000 });
  await page.waitForTimeout(3000);
  await page.screenshot({ path: `${out}/import-light.png` });
});
