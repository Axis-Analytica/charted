// What came before the beta: the three looks of the visual gallery, Settings and About in the
// left bar, unapplied changes in Transform data asked about, and views dragged onto the page.
import { expect, type Page, test } from "@playwright/test";
import { workPage } from "./sample";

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
