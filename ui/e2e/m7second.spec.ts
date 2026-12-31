// Faults the second review found that only show in the window: the command palette while its
// list changes, and the query editor's draft when the project does.
import { expect, type Page, test } from "@playwright/test";

async function openSample(page: Page) {
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
}

/** Takes a command away, as a view that closes does. */
const takeAway = (page: Page, label: string) =>
  page.evaluate(async (l) => {
    const { useShortcuts } = await import(/* @vite-ignore */ `${"/src/app/shortcuts.ts"}`);
    const map = new Map(useShortcuts.getState().shortcuts as Map<string, { label: string }>);
    for (const [id, s] of map) if (s.label === l) map.delete(id);
    useShortcuts.setState({ shortcuts: map });
  }, label);

test("the palette runs the command that is highlighted, or none, when its list changes", async ({ page }) => {
  await page.goto("/");
  await openSample(page);
  await page.keyboard.press("ControlOrMeta+k");
  const palette = page.locator(".palette");
  const at = palette.locator('.palette-item[aria-selected="true"]');
  await expect(at).toHaveCount(1);
  // What can run depends on where the keyboard is, so the list settles once it is here.
  await takeAway(page, "");
  for (let i = 0; i < 4; i++) await page.keyboard.press("ArrowDown");
  const names = await palette.locator(".palette-item > span").allTextContents();
  const item = (name: string) => palette.locator(".palette-item > span").getByText(name, { exact: true });
  await expect(at).toContainText(names[4]!);
  // One above it goes: the highlight stays on the command, not on the place.
  await takeAway(page, names[2]!);
  await expect(item(names[2]!)).toHaveCount(0);
  await expect(at).toContainText(names[4]!);
  // It goes itself: Enter runs nothing, and the arrows go on from the top.
  await takeAway(page, names[4]!);
  await expect(at).toHaveCount(0);
  await page.keyboard.press("Enter");
  await expect(palette).toBeVisible();
  await page.keyboard.press("ArrowDown");
  await expect(at).toHaveCount(1);
  await page.keyboard.press("Escape");
});

test("changes in Transform data that weren't applied stay out of the next project", async ({ page }) => {
  await page.goto("/");
  await openSample(page);
  await page.keyboard.press("ControlOrMeta+4");
  const steps = page.locator(".qe-step");
  await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: /^Product$/ }) }).click();
  await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue("Product");
  const before = await steps.count();
  await page.getByRole("button", { name: "Column options for Category" }).click();
  await page.getByRole("menuitem", { name: "Sort ascending" }).click();
  await expect(steps).toHaveCount(before + 1);
  await page.getByRole("button", { name: "File" }).click();
  await page.getByRole("menuitem", { name: "Close project" }).click();
  await page.getByRole("button", { name: "Leave without them" }).click();
  const discard = page.getByRole("button", { name: "Don't save" });
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(discard.or(explore)).toBeVisible();
  if (await discard.isVisible()) await discard.click();
  await explore.click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  await page.keyboard.press("ControlOrMeta+4");
  await expect(page.locator(".qe-query").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Close & Apply" })).toBeDisabled();
});
