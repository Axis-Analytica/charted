// Screenshots of the sample's "Sales overview" page in each app theme, and of the theme
// gallery, for reviewing the themes (and for the website):
//   CHROMIUM_PATH=$(command -v chromium) pnpm -C ui exec playwright test -c demo/themes.config.ts
// Writes <theme>.png and gallery.png to CHARTED_THEMES_OUT (default /tmp/charted-themes/shots).
import { mkdirSync } from "node:fs";
import { expect, type Page, test } from "@playwright/test";

const out = process.env.CHARTED_THEMES_OUT ?? `${process.env.CHARTED_THEMES_TMP ?? "/tmp/charted-themes"}/shots`;
const THEMES = ["Pine", "Evergreen", "Harbor", "Paper", "Graphite", "Ember", "Orchid", "Clay", "Lagoon", "Blush", "Honey", "Ink", "Midnight", "Plum", "Carbon"];

const gallery = (page: Page) => page.getByRole("dialog", { name: "Themes" });

/** The page has drawn: every chart has its data, the cards their numbers. */
async function settled(page: Page) {
  // The four headlines and the products table each compare with last year.
  await expect(page.getByTestId("visual").filter({ hasText: "vs last year" })).toHaveCount(5, { timeout: 30_000 });
  await expect(page.locator(".visual .cartesian canvas")).toHaveCount(3, { timeout: 30_000 });
  await expect(page.locator(".table-visual tbody tr")).toHaveCount(10, { timeout: 30_000 });
  await page.waitForTimeout(900);
}

test("the sample's overview page in every theme, and the gallery", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  // The report, the Fields pane and nothing else.
  for (const [button, pane] of [["Filters pane", ".filters-pane"], ["Visualizations pane", ".viz-pane"]] as const) {
    if (await page.locator(pane).isVisible()) await page.getByRole("button", { name: button, exact: true }).click();
    await expect(page.locator(pane)).toBeHidden();
  }
  await settled(page);
  for (const name of THEMES) {
    await page.getByTestId("status-theme").click();
    await gallery(page).getByRole("radiogroup", { name: "App theme" }).getByRole("radio", { name, exact: true }).click();
    await page.keyboard.press("Escape");
    await expect(gallery(page)).toBeHidden();
    await expect(page.locator("html")).toHaveAttribute("data-theme", name.toLowerCase());
    // Nothing focused or hovered in the picture.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.mouse.move(800, 2);
    await settled(page);
    await page.screenshot({ path: `${out}/${name.toLowerCase()}.png` });
  }
  await page.getByTestId("status-theme").click();
  await gallery(page).getByRole("radiogroup", { name: "App theme" }).getByRole("radio", { name: "Pine", exact: true }).click();
  await page.mouse.move(800, 2);
  await page.waitForTimeout(600);
  await page.screenshot({ path: `${out}/gallery.png` });
});
