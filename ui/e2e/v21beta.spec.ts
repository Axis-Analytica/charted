// What came before the beta: the three looks of the visual gallery, Settings and About in the
// left bar, unapplied changes in Transform data asked about, and views dragged onto the page.
import { expect, type Page, test } from "@playwright/test";
import { coreRpc, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const shoot = async (page: Page, name: string) => {
  if (!shots) return;
  // Motion ends first.
  await page.waitForTimeout(400);
  await page.screenshot({ path: `${shots}/${name}.png` });
};

async function openSample(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (!(await explore.isVisible()) && !(await page.locator(".topbar").textContent())?.includes("Harbor & Pine")) {
    await page.getByRole("button", { name: "File" }).click();
    await page.getByRole("menuitem", { name: "Close project" }).click();
    await expect(explore).toBeVisible();
  }
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
}

test("the visual gallery as icons, as names, and with what each is good for", async ({ page }) => {
  await openSample(page);
  const gallery = page.locator(".viz-gallery");
  const looks = page.getByRole("group", { name: "Show visual types as" });
  const bar = gallery.getByRole("button", { name: "Clustered bar chart", exact: true });
  await expect(looks.getByRole("button", { name: "Icons", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(bar).toHaveText("");
  await shoot(page, "gallery-icons");

  await looks.getByRole("button", { name: "Names", exact: true }).click();
  await expect(bar).toHaveText("Clustered bar chart");
  await shoot(page, "gallery-names");

  await looks.getByRole("button", { name: "Names, and what each is good for" }).click();
  await expect(bar).toContainText("Ranking, or groups with long names");
  // The name stays the name: what it is good for is its description.
  await expect(bar).toHaveAccessibleName("Clustered bar chart");
  await expect(bar).toHaveAccessibleDescription("Ranking, or groups with long names");
  // Every row has room for its words (they once lay over each other).
  const rows = await gallery.locator(".viz-type").evaluateAll((els) => els.map((e) => ({ top: e.getBoundingClientRect().top, bottom: e.getBoundingClientRect().bottom, over: e.scrollHeight - e.clientHeight })));
  rows.forEach((r, i) => {
    expect(r.over).toBeLessThanOrEqual(0);
    if (i) expect(r.top).toBeGreaterThanOrEqual(rows[i - 1]!.bottom);
  });
  // The list scrolls inside itself, so the fields and formatting below keep their room.
  const pane = (await page.locator(".viz-pane").boundingBox())!;
  const tabs = (await page.locator(".viz-pane .pane-tabs").boundingBox())!;
  expect(tabs.y).toBeLessThan(pane.y + pane.height * 0.7);
  await shoot(page, "gallery-notes");

  // Typing in the list searches it.
  await bar.focus();
  await page.keyboard.type("donut");
  await expect(gallery.locator(".viz-type")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(gallery.locator(".viz-type").nth(5)).toBeVisible();

  // Remembered on this computer.
  await page.reload();
  await expect(bar).toContainText("Ranking, or groups with long names");
  await looks.getByRole("button", { name: "Icons", exact: true }).click();
  await expect(bar).toHaveText("");
});

test("Settings and About are at the bottom of the left bar, also in a low window", async ({ page }) => {
  await openSample(page);
  const app = page.getByRole("group", { name: "charted", exact: true });
  const settings = page.getByRole("dialog", { name: "Settings", exact: true });
  const row = (name: string) => settings.getByRole("listitem").filter({ hasText: name });
  await app.getByRole("button", { name: "Settings", exact: true }).click();
  // Each row says what is set now.
  await expect(row("Themes")).toContainText(/Match system \(.+\)|Pine/);
  await expect(row("AI setup")).toContainText("Claude Code");
  await expect(row("Folder for new projects")).toContainText("charted");
  await shoot(page, "settings");
  // Changing one opens the dialog that has it, and the row follows.
  await settings.getByRole("button", { name: "Change: Themes" }).click();
  await expect(settings).toBeHidden();
  const themes = page.getByRole("dialog", { name: "Themes" });
  await themes.getByRole("radiogroup", { name: "App theme" }).getByRole("radio", { name: "Pine", exact: true }).click();
  await page.keyboard.press("Escape");
  await expect(themes).toBeHidden();
  await page.keyboard.press("ControlOrMeta+,");
  await expect(row("Themes")).toContainText("Pine");
  await settings.getByRole("button", { name: "Change: Folder for new projects" }).click();
  await expect(page.getByRole("dialog", { name: "Folder for new projects" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("ControlOrMeta+,");
  await settings.getByRole("button", { name: "Change: AI setup" }).click();
  await expect(page.getByRole("dialog", { name: "AI setup" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.setViewportSize({ width: 900, height: 600 });
  const about = app.getByRole("button", { name: "About charted" });
  const bar = (await page.locator(".rail").boundingBox())!;
  const last = (await about.boundingBox())!;
  expect(last.y + last.height).toBeLessThanOrEqual(bar.y + bar.height);
  expect(await page.locator(".rail").evaluate((e) => e.scrollHeight - e.clientHeight)).toBeLessThanOrEqual(0);
  await shoot(page, "settings-low");
  await about.click();
  await expect(page.getByRole("dialog", { name: "About charted" })).toContainText("Version");
  await page.keyboard.press("Escape");
});

test.afterAll(async ({ browser }) => {
  // The app theme is the server's, not the project's: it would outlive this file.
  const page = await browser.newPage();
  await page.goto("/");
  await coreRpc(page, { type: "setAppTheme", theme: null });
  await page.close();
});

test("changes in Transform data that weren't applied are asked about before the project is left", async ({ page }) => {
  await openSample(page);
  const ask = page.getByRole("dialog", { name: "Apply your changes in Transform data?" });
  const save = page.getByRole("dialog", { name: /^Save changes before/ });
  const explore = page.getByRole("button", { name: "Explore the sample" });
  const applyButton = page.getByRole("button", { name: "Close & Apply" });
  const steps = page.locator(".qe-step");
  const sort = async () => {
    await page.keyboard.press("ControlOrMeta+4");
    await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: /^Product$/ }) }).click();
    await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue("Product");
    const before = await steps.count();
    await page.getByRole("button", { name: "Column options for Category" }).click();
    await page.getByRole("menuitem", { name: "Sort ascending" }).click();
    await expect(steps).toHaveCount(before + 1);
    return before;
  };
  const before = await sort();

  // Quitting and closing ask, from another view too, and Cancel keeps everything.
  await page.keyboard.press("ControlOrMeta+q");
  await expect(ask).toContainText("Saving doesn't include them");
  await shoot(page, "unapplied");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await page.keyboard.press("ControlOrMeta+1");
  await expect(page.locator(".report-view")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toBeHidden();
  await page.keyboard.press("ControlOrMeta+4");
  await expect(applyButton).toBeEnabled();
  await expect(steps).toHaveCount(before + 1);

  // Applied, they are the project's, which is then asked about as ever.
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Apply them" }).click();
  await expect(save).toBeVisible({ timeout: 30_000 });
  await expect(ask).toBeHidden();
  await save.getByRole("button", { name: "Don't save" }).click();
  await expect(explore).toBeVisible();

  // Left behind: neither the project nor the next look at it has them.
  await explore.click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  expect(await sort()).toBe(before);
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Leave without them" }).click();
  await expect(explore.or(save)).toBeVisible();
  if (await save.isVisible()) await save.getByRole("button", { name: "Don't save" }).click();
  await explore.click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  await page.keyboard.press("ControlOrMeta+4");
  await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: /^Product$/ }) }).click();
  await expect(steps).toHaveCount(before);
  await expect(applyButton).toBeDisabled();
  await page.keyboard.press("ControlOrMeta+1");
});
