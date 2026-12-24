// The sample gallery: what it says of each report, opening one, and starting a report of
// one's own from its design.
import { expect, type Page, test } from "@playwright/test";
import { coreRpc } from "./sample";

const shots = process.env.CHARTED_SHOTS;
// The projects this spec makes are named with this.
const STEM = "gallery-spec";
const COMPANIES = ["Alder Lane Cycles", "Kestrel Row Supplies", "Quillmere Foods", "Wrenfield Software"];

const gallery = (page: Page) => page.getByRole("dialog", { name: "Sample reports" });
const visuals = (page: Page) => page.getByTestId("report-page").getByTestId("visual");

/** Opens the gallery from the Welcome screen. */
async function open(page: Page) {
  await page.goto("/");
  await page.getByRole("button", { name: "See the samples…" }).click();
  await expect(gallery(page)).toBeVisible();
}

/** Waits for every visual to be drawn, and none with an error or without data. */
async function drawn(page: Page, count: number) {
  await expect(visuals(page)).toHaveCount(count, { timeout: 60_000 });
  await expect(page.locator(".visual-placeholder, .visual-loading")).toHaveCount(0, { timeout: 60_000 });
  await expect(page.locator(".visual-message")).toHaveCount(0);
}

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

// The specs after this one expect a first start: no project open, none among the recent.
test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) await coreRpc(page, { type: "discardAndClose" });
  const state = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of state.recent.filter((r) => r.name.startsWith(STEM) || COMPANIES.includes(r.name))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

test("the gallery shows every report with its question, its idea and its source", async ({ page }) => {
  await open(page);
  const g = gallery(page);
  const items = g.getByRole("listitem");
  await expect(items).toHaveCount(5);
  for (const item of await items.all()) {
    await item.scrollIntoViewIfNeeded();
    // One picture for the mode the app is in, and it is there.
    const picture = item.locator("img:visible");
    await expect(picture).toHaveCount(1);
    await expect.poll(() => picture.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(300);
    await expect(item.locator(".sg-question")).toHaveText(/\?$/);
    await expect(item.locator(".sg-source")).toHaveAttribute("title", /^https?:\/\//);
    await expect(item.getByRole("button", { name: /^Open / })).toBeVisible();
    await expect(item.getByRole("button", { name: /^Use .* as a template$/ })).toBeVisible();
  }
  if (shots) {
    await items.first().scrollIntoViewIfNeeded();
    await page.screenshot({ path: `${shots}/gallery-light.png` });
    await page.emulateMedia({ colorScheme: "dark" });
    await expect(items.first().locator("img:visible")).toHaveClass("is-dark");
    await expect.poll(() => items.first().locator("img:visible").evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(300);
    await page.waitForTimeout(300);
    await page.screenshot({ path: `${shots}/gallery-dark.png` });
  }
  await page.keyboard.press("Escape");
  await expect(g).toHaveCount(0);
  await expect(page.getByRole("button", { name: "See the samples…" })).toBeFocused();
});

test("a sample opens on its page, from the command palette and by keyboard", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("textbox", { name: "Type a command" }).fill("Sample reports");
  await page.keyboard.press("Enter");
  const button = gallery(page).getByRole("button", { name: "Open Support desk" });
  await button.focus();
  await page.keyboard.press("Enter");
  await expect(gallery(page)).toHaveCount(0);
  await drawn(page, 6);
  await expect(page.locator(".topbar")).toContainText("Wrenfield Software");
  await expect(page.getByTestId("report-page")).toContainText("Are customers answered in time?");
  // The headline: under its goal, and the table under it has the team it is about first.
  await expect(visuals(page).nth(2)).toContainText("81%");
  await expect(visuals(page).nth(5).locator("tbody tr").first()).toContainText("Billing");
  // It is data like any other: no mark of made-up rows, and nothing unsaved.
  await expect(page.getByTestId("status-madeup")).toHaveCount(0);
  const state = (await coreRpc(page, { type: "state" })) as { project: { dirty: boolean } };
  expect(state.project.dirty).toBe(false);
});

test("a sample's design goes on other tables, and says what it lacks there", async ({ page }) => {
  await open(page);
  await gallery(page).getByRole("button", { name: "Use Budget variance as a template" }).click();
  const d = page.getByRole("dialog", { name: "Use Budget variance as a template" });
  const text = d.getByRole("textbox", { name: "Tables and columns" });
  await expect(text).toHaveValue(/CREATE TABLE "Costs"/);
  const fit = d.locator(".ss-fit");
  await expect(fit).toHaveText("Every visual of the sample finds its fields in these tables.");
  if (shots) await page.screenshot({ path: `${shots}/template.png` });

  // A cost type that is called something else: only the matrix has it.
  const sql = await text.inputValue();
  await text.fill(sql.replaceAll('"Cost type"', '"Kind"'));
  await expect(fit).toContainText("4 of the sample's 5 visuals find all their fields.");
  await expect(fit).toContainText("Cost type[Cost type]");
  if (shots) await page.screenshot({ path: `${shots}/template-missing.png` });

  await d.getByRole("textbox", { name: "Project name" }).fill(STEM);
  await d.getByRole("button", { name: "Create", exact: true }).click();
  await expect(d).toHaveCount(0, { timeout: 60_000 });
  await drawn(page, 6);
  await expect(page.locator(".topbar")).toContainText(STEM);
  await expect(page.getByTestId("status-madeup")).toHaveText("Made-up data");
  await expect(page.getByTestId("report-page")).not.toContainText("Quillmere");
  await expect(visuals(page).nth(5).locator("tbody tr").first()).toBeVisible();
  if (shots) {
    await page.waitForTimeout(1500);
    await page.screenshot({ path: `${shots}/template-made.png` });
  }
});

test("the gallery reads from right to left, and fits a narrow window", async ({ browser }) => {
  const context = await browser.newContext({ locale: "ar", userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36", viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  await page.locator(".welcome-gallery").click();
  const items = page.locator(".sg-item");
  await expect(items).toHaveCount(5);
  // The picture is on the right, its words on the left, and none of them in English.
  const shot = (await items.first().locator(".sg-shot").boundingBox())!;
  const words = (await items.first().locator(".sg-text").boundingBox())!;
  expect(shot.x).toBeGreaterThan(words.x);
  await expect(items.first().locator(".sg-question")).toHaveText(/[؀-ۿ]/);
  if (shots) await page.screenshot({ path: `${shots}/gallery-rtl.png` });
  await page.setViewportSize({ width: 640, height: 800 });
  const wide = await page.locator(".sg-list").evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(wide).toBeLessThanOrEqual(0);
  await context.close();
});
