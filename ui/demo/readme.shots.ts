// The README's row of themes: the Harbor & Pine page in the app themes the other pictures
// don't show, from the real app in a hidden browser.
//   CHROMIUM_PATH=$(command -v chromium) pnpm -C ui exec playwright test -c demo/themes.config.ts readme.shots
// Writes theme-<name>.webp to CHARTED_README_SHOTS (default /tmp/charted-themes/readme). Look at
// them, then copy them to docs/screenshots/. The README's other pictures are the website's
// (site.shots.ts).
import { mkdirSync, writeFileSync } from "node:fs";
import { expect, test } from "@playwright/test";

const out = process.env.CHARTED_README_SHOTS ?? `${process.env.CHARTED_THEMES_TMP ?? "/tmp/charted-themes"}/readme`;
test.use({ viewport: { width: 1200, height: 750 } });

test("the README's themes", async ({ page }) => {
  mkdirSync(out, { recursive: true });
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  // The page with the Fields pane alone beside it.
  const others = page.locator('.pane-host[data-panes~="filters"], .pane-host[data-panes~="visualizations"]');
  for (let i = 0; i < 4 && (await others.count()); i++) {
    await others.first().getByRole("button", { name: /^Close/ }).click();
    await page.waitForTimeout(700);
  }
  await expect(page.locator(".visual .cartesian canvas")).toHaveCount(3, { timeout: 60_000 });
  for (const name of ["Evergreen", "Graphite", "Ember", "Orchid", "Paper", "Harbor"]) {
    await page.getByTestId("status-theme").click();
    const themes = page.getByRole("dialog", { name: "Themes" });
    await themes.getByRole("radiogroup", { name: "App theme" }).getByRole("radio", { name, exact: true }).click();
    await page.keyboard.press("Escape");
    await expect(themes).toBeHidden();
    // Nothing focused or hovered, the charts redrawn, and the messages gone.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.mouse.move(600, 2);
    await page.waitForTimeout(6000);
    const png = (await page.screenshot()).toString("base64");
    const webp = await page.evaluate(async (png) => {
      const img = new Image();
      img.src = `data:image/png;base64,${png}`;
      await img.decode();
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [1600, 1000];
      canvas.getContext("2d")!.drawImage(img, 0, 0, 1600, 1000);
      return canvas.toDataURL("image/webp", 0.82).split(",")[1];
    }, png);
    writeFileSync(`${out}/theme-${name.toLowerCase()}.webp`, Buffer.from(webp, "base64"));
  }
});
