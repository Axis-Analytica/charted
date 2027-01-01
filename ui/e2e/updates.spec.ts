// Updates, from the notice to the restart, on the core's own rules (crates/core/src/
// updates.rs) with a scripted source of versions in place of GitHub. What the app does with
// a real server and a signed download is tested in src-tauri/src/updates/tests.rs.
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import { workPage } from "./sample";

const tmp = process.env.CHARTED_E2E_TMP!;
const shots = process.env.CHARTED_SHOTS;
const file = (ext: string) => join(tmp, `updates-script.${ext}`);
const kept = join(tmp, "state/updates.json");
const script = (s: { kind?: string; version?: string; fail?: string; ms?: number }) => writeFileSync(file("json"), JSON.stringify({ kind: "macApp", ...s }));
const asked = () => (existsSync(file("asked")) ? readFileSync(file("asked"), "utf8").length : 0);

const clear = () => {
  for (const f of [file("json"), file("asked"), file("installed"), kept]) rmSync(f, { force: true });
};
/** The welcome screen or the open project. A page without updates also has the core forget
 * what the test before was in the middle of. */
async function start(page: Page) {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible({ timeout: 30_000 });
}
test.beforeEach(async ({ page }) => {
  clear();
  await start(page);
  await expect(page.locator(".update-notice")).toHaveCount(0);
});
test.afterAll(clear);

const card = (page: Page) => page.locator(".update-notice");
const dialog = (page: Page) => page.getByRole("dialog", { name: "Updates" });
async function command(page: Page, name: string) {
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("textbox", { name: "Type a command" }).fill(name);
}
async function open(page: Page) {
  await command(page, "Check for updates");
  // The command is there once the app knows that this copy has updates, which can be after
  // the window is. Enter before that runs nothing, and the palette stays open.
  await expect(page.getByRole("option", { name: "Check for updates" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(dialog(page)).toBeVisible();
}
async function shot(page: Page, name: string) {
  if (!shots) return;
  await page.waitForTimeout(350);
  await page.screenshot({ path: `${shots}/${name}.png` });
}

test("a build without a signing key shows nothing about updates", async ({ page }) => {
  await command(page, "updates");
  await expect(page.getByText("No matching commands")).toBeVisible();
  expect(asked()).toBe(0);
});

test("a new version is announced once a day at most, and Not now holds", async ({ page }) => {
  script({ version: "9.9.9" });
  await start(page);
  await expect(card(page)).toContainText("charted 9.9.9 is available");
  await shot(page, "notice");
  await start(page);
  await expect(card(page)).toBeVisible();
  expect(asked()).toBe(1);
  await card(page).getByRole("button", { name: "Not now" }).click();
  await expect(card(page)).toHaveCount(0);
  await start(page);
  // The dialog has it still.
  await open(page);
  await expect(dialog(page)).toContainText("Version 9.9.9 is available");
  await page.keyboard.press("Escape");
  await expect(card(page)).toHaveCount(0);
  await expect(dialog(page)).toHaveCount(0);
});

test("offline is silent by itself and says so when asked", async ({ page }) => {
  script({ fail: "offline" });
  await start(page);
  await expect.poll(asked).toBe(1);
  await expect(card(page)).toHaveCount(0);
  await expect(page.locator(".toast")).toHaveCount(0);
  await open(page);
  await expect(dialog(page).getByRole("alert")).toContainText("There was no answer from GitHub.");
  await shot(page, "offline");
  script({ version: undefined });
  await dialog(page).getByRole("button", { name: "Check now" }).click();
  await expect(dialog(page)).toContainText("charted is up to date");
  await expect(dialog(page).getByRole("alert")).toHaveCount(0);
  await shot(page, "up-to-date");
});

test("turned off, charted asks only when told to", async ({ page }) => {
  script({});
  await start(page);
  await expect.poll(asked).toBe(1);
  await open(page);
  await expect(dialog(page)).toContainText("charted is up to date");
  const auto = dialog(page).getByRole("checkbox", { name: "Check for updates automatically" });
  await expect(auto).toBeChecked();
  await auto.uncheck();
  await expect.poll(() => JSON.parse(readFileSync(kept, "utf8")).automatic).toBe(false);
  // Days later.
  writeFileSync(kept, JSON.stringify({ ...JSON.parse(readFileSync(kept, "utf8")), tried: 1 }));
  script({ version: "9.9.9" });
  const before = asked();
  await start(page);
  await page.waitForTimeout(500);
  expect(asked()).toBe(before);
  await expect(card(page)).toHaveCount(0);
  await open(page);
  await expect(dialog(page)).toContainText("Version 9.9.9 is available");
  await expect(auto).not.toBeChecked();
  await dialog(page).getByRole("button", { name: "Close" }).click();
  // Settings has the same switch.
  await page.keyboard.press("ControlOrMeta+,");
  const settings = page.getByRole("dialog", { name: "Settings", exact: true });
  const same = settings.getByRole("checkbox", { name: "Check for updates automatically" });
  await expect(same).not.toBeChecked();
  // Details shows what is known already: it asks nobody, however often it is opened.
  const known = asked();
  for (let i = 0; i < 2; i++) {
    await settings.getByRole("button", { name: "Details…" }).click();
    await expect(dialog(page)).toContainText("Version 9.9.9 is available");
    expect(asked()).toBe(known);
    await dialog(page).getByRole("button", { name: "Close" }).click();
    await page.keyboard.press("ControlOrMeta+,");
    await expect(same).not.toBeChecked();
  }
  // Asked for in words, it does look: once more than before, so nothing was on its way either.
  await page.keyboard.press("Escape");
  await open(page);
  await expect.poll(asked).toBe(known + 1);
  await expect(dialog(page)).toContainText("Version 9.9.9 is available");
  await dialog(page).getByRole("button", { name: "Close" }).click();
  await page.keyboard.press("ControlOrMeta+,");
  await same.check();
  await expect.poll(() => JSON.parse(readFileSync(kept, "utf8")).automatic).toBe(true);
  await expect(settings).toBeVisible();
  await shot(page, "settings-updates");
});

for (const [kind, says] of [
  ["homebrew", "brew upgrade --cask charted"],
  ["winget", "winget upgrade AxisAnalytica.charted"],
  ["pacman", "updated with the rest of your system"],
  ["msi", "If your IT department looks after it"],
  ["deb", "installed as a package"],
  ["diskImage", "Move it to Applications"],
] as const) {
  test(`a copy from ${kind} is told where its update comes from`, async ({ page }) => {
    script({ kind, version: "9.9.9" });
    await start(page);
    await card(page).getByRole("button", { name: "Details…" }).click();
    await expect(dialog(page)).toContainText(says);
    await expect(dialog(page).getByRole("button", { name: /^Download/ })).toHaveCount(0);
    await expect(dialog(page).getByRole("button", { name: "Restart and update" })).toHaveCount(0);
    await expect(dialog(page).getByRole("button", { name: "Open the download page" })).toHaveCount(["msi", "deb"].includes(kind) ? 1 : 0);
    await shot(page, `from-${kind}`);
  });
}

test("a download can be stopped, and one that isn't signed is thrown away", async ({ page }) => {
  script({ version: "9.9.9", ms: 100 });
  await start(page);
  await card(page).getByRole("button", { name: "Details…" }).click();
  await dialog(page).getByRole("button", { name: "Download 9.9.9" }).click();
  await expect(dialog(page)).toContainText(/\d+ of 100 MB/);
  await shot(page, "downloading");
  await dialog(page).getByRole("button", { name: "Cancel the download" }).click();
  await expect(dialog(page)).toContainText("Version 9.9.9 is available");

  script({ version: "9.9.9", fail: "signature" });
  await dialog(page).getByRole("button", { name: "Download 9.9.9" }).click();
  await expect(dialog(page).getByRole("alert")).toContainText("isn't signed by charted's makers");
  await expect(dialog(page).getByRole("button", { name: "Restart and update" })).toHaveCount(0);
  await shot(page, "not-signed");
});

test("the restart asks about unsaved changes first", async ({ page }) => {
  const explore = page.getByRole("button", { name: "Explore the sample" });
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
  const tabs = page.getByRole("navigation", { name: "Pages" }).getByRole("tab");
  const pages = await tabs.count();

  script({ version: "9.9.9" });
  await start(page);
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await page.getByRole("button", { name: "New page" }).click();
  await expect(page.locator(".dirty-dot")).toBeVisible();
  await page.getByRole("button", { name: "Help", exact: true }).click();
  await page.getByRole("menuitem", { name: "Check for updates…" }).click();
  await shot(page, "available");
  await dialog(page).getByRole("button", { name: "Download 9.9.9" }).click();
  await expect(dialog(page)).toContainText("Version 9.9.9 is ready");
  await shot(page, "ready");

  const ask = page.getByRole("dialog", { name: "Save changes before updating?" });
  await dialog(page).getByRole("button", { name: "Restart and update" }).click();
  await expect(ask).toBeVisible();
  await shot(page, "unsaved");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toBeHidden();
  await expect(tabs).toHaveCount(pages + 1);
  expect(existsSync(file("installed"))).toBe(false);

  // Closed for now, it waits in the corner.
  await dialog(page).getByRole("button", { name: "Later" }).click();
  await expect(card(page)).toContainText("charted 9.9.9 is ready");
  // Undone and saved: nothing to ask.
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect(tabs).toHaveCount(pages);
  await page.keyboard.press("ControlOrMeta+s");
  await expect(page.locator(".dirty-dot")).toHaveCount(0, { timeout: 30_000 });
  await card(page).getByRole("button", { name: "Restart and update" }).click();
  await expect.poll(() => existsSync(file("installed"))).toBe(true);
  await expect(ask).toHaveCount(0);
});

for (const [locale, title, is] of [
  ["da-DK", "Søg efter opdateringer", "Version 9.9.9 er udkommet"],
  ["ar", "البحث عن تحديثات", "الإصدار 9.9.9 متاح"],
] as const) {
  test(`in the user's language: ${locale}`, async ({ browser }) => {
    script({ version: "9.9.9" });
    const context = await browser.newContext({ locale, userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36", viewport: { width: 1280, height: 800 } });
    try {
      const page = await context.newPage();
      await start(page);
      await expect(card(page)).toBeVisible();
      await page.keyboard.press("ControlOrMeta+k");
      await page.keyboard.type(title);
      await page.keyboard.press("Enter");
      await expect(page.locator(".updates")).toContainText(is);
      await shot(page, `available-${locale}`);
    } finally {
      await context.close();
    }
  });
}
