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
