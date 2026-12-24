// About charted: the version and the notice about Power BI, from the Help menu, from the
// command palette on the Welcome screen, and in the app's other languages.
import { expect, type Page, test } from "@playwright/test";

const shots = process.env.CHARTED_SHOTS;
const NOTICE = {
  en: "charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft. Power BI is a trademark of Microsoft.",
  da: "Power BI er et varemærke tilhørende Microsoft.",
  ar: "Power BI علامة تجارية لشركة Microsoft.",
};

async function start(page: Page) {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible({ timeout: 30_000 });
}
test("About says what charted is to Power BI, from Help and from the palette", async ({ page }) => {
  await start(page);
  const dialog = page.getByRole("dialog", { name: "About charted" });
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("About charted");
  await page.keyboard.press("Enter");
  await expect(dialog).toContainText(NOTICE.en);
  await expect(dialog).toContainText(/Version \d+\.\d+\.\d+/);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();

  const explore = page.getByRole("button", { name: "Explore the sample" });
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".topbar")).toBeVisible({ timeout: 30_000 });
  await page.getByRole("button", { name: "Help", exact: true }).click();
  await page.getByRole("menuitem", { name: "About charted" }).click();
  await expect(dialog).toContainText(NOTICE.en);
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toBeHidden();
});

// A browser that isn't on Linux follows its own language.
const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36";
for (const [locale, title, notice] of [
  ["en-US", "About charted", NOTICE.en],
  ["da-DK", "Om charted", NOTICE.da],
  ["ar", "حول charted", NOTICE.ar],
] as const) {
  test(`the notice is in the user's language: ${locale}`, async ({ browser }) => {
    const context = await browser.newContext({ locale, userAgent: UA, viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
    try {
      const page = await context.newPage();
      await start(page);
      await page.keyboard.press("ControlOrMeta+k");
      await page.keyboard.type(title);
      await page.keyboard.press("Enter");
      const dialog = page.getByRole("dialog", { name: title });
      await expect(dialog).toContainText(notice);
      if (shots) {
        await page.waitForTimeout(500);
        await page.screenshot({ path: `${shots}/about-${locale}.png` });
      }
    } finally {
      await context.close();
    }
  });
}
