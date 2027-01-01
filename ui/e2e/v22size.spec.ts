// How large charted draws itself: ⌘+ and ⌘− go by where the keyboard is. A browser doesn't
// draw at the size (the desktop shell does, with the web view's own zoom), so these look at
// what is set and said, and give the window the room and the pixels each size leaves.
import { type Browser, expect, type Page, test } from "@playwright/test";
import { closeAgent, coreRpc, overviewPage, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const size = async (page: Page) => ((await coreRpc(page, { type: "state" })) as { interfaceSize: number }).interfaceSize;
const toasts = (page: Page) => page.locator(".toast", { hasText: /^Interface/ });
const percent = (page: Page) => page.locator(".zoom-percent").first();
const settings = (page: Page) => page.getByRole("dialog", { name: "Settings", exact: true });

async function open(page: Page) {
  await page.goto("/");
  const explore = page.locator(".welcome-explore");
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 60_000 });
  await page.keyboard.press("Control+1");
  await expect(page.locator(".report-view")).toBeVisible();
  await workPage(page);
}
/** A press of `key` makes the interface `to` percent, and says it once. */
async function sizes(page: Page, key: string, to: number) {
  await page.keyboard.press(key);
  await expect(toasts(page)).toHaveText([`Interface ${to}%`]);
  expect(await size(page)).toBe(to);
}

test.use({ viewport: { width: 1500, height: 900 } });
test.afterEach(async ({ page }) => {
  await coreRpc(page, { type: "setInterfaceSize", percent: 100 });
});

test("the zoom keys size what the keyboard is on", async ({ page }) => {
  await open(page);
  // On the page: the page, and not the interface.
  await page.locator(".page-tab").nth(1).getByRole("tab").focus();
  await page.keyboard.press("Control+0");
  await page.keyboard.press("Control+=");
  await expect(percent(page)).toHaveText("110%");
  expect(await size(page)).toBe(100);

  // In a pane, also in its text field: the interface, and not the page.
  await page.getByRole("textbox", { name: "Search visuals" }).focus();
  await sizes(page, "Control+=", 110);
  await sizes(page, "Control+Shift++", 125);
  await sizes(page, "Control+-", 110);
  await sizes(page, "Control+0", 100);
  await expect(percent(page)).toHaveText("110%");

  // The page as large as it goes: its key doesn't turn to the interface.
  await page.locator(".page-tab").nth(1).getByRole("tab").focus();
  for (let i = 0; i < 12; i++) await page.keyboard.press("Control+=");
  await expect(percent(page)).toHaveText("400%");
  expect(await size(page)).toBe(100);
  await page.keyboard.press("Control+9");

  // The data grid has no zoom of its own.
  await page.keyboard.press("Control+2");
  await expect(page.locator(".data-view")).toBeVisible();
  await sizes(page, "Control+=", 110);

  // The model diagram has; the list beside it is a list.
  await page.keyboard.press("Control+3");
  await expect(page.locator(".model-card").first()).toBeVisible();
  const zoom = page.locator("span.model-zoom");
  const before = await zoom.textContent();
  await page.locator(".model-canvas").click({ position: { x: 6, y: 6 } });
  await page.keyboard.press("Control+=");
  await expect(zoom).not.toHaveText(before!);
  expect(await size(page)).toBe(110);
  const now = await zoom.textContent();
  await page.locator(".model-side button").first().focus();
  await sizes(page, "Control+-", 100);
  await expect(zoom).toHaveText(now!);
  // A press on the diagram takes the keyboard back from the list.
  await page.locator(".model-canvas").click({ position: { x: 6, y: 6 } });
  await page.keyboard.press("Control+-");
  await expect(zoom).not.toHaveText(now!);
  expect(await size(page)).toBe(100);
  await page.keyboard.press("Control+1");
});

test("quick presses each go a step on, and the ends say where they are", async ({ page }) => {
  await open(page);
  await page.getByRole("textbox", { name: "Search visuals" }).focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press("Control+=");
  await expect(toasts(page)).toHaveText(["Interface 150%"]);
  for (let i = 0; i < 4; i++) await page.keyboard.press("Control+=");
  await expect(toasts(page)).toHaveText(["Interface 200%"]);
  expect(await size(page)).toBe(200);
  for (let i = 0; i < 9; i++) await page.keyboard.press("Control+-");
  await expect(toasts(page)).toHaveText(["Interface 80%"]);
  expect(await size(page)).toBe(80);
});

test("Settings shows the size and changes it, and it is kept", async ({ page }) => {
  await open(page);
  await page.keyboard.press("Control+,");
  const row = settings(page).locator(".settings-row", { hasText: "Interface size" });
  await expect(row.locator(".settings-now")).toHaveText("100%");
  await expect(row.getByRole("button", { name: "Usual size" })).toHaveCount(0);
  await row.getByRole("button", { name: "Larger interface" }).click();
  await row.getByRole("button", { name: "Larger interface" }).click();
  await expect(row.locator(".settings-now")).toHaveText("125%");
  // The keys do the same in a dialog.
  await page.keyboard.press("Control+-");
  await expect(row.locator(".settings-now")).toHaveText("110%");
  if (shots) await page.screenshot({ path: `${shots}/settings-size.png` });
  await page.reload();
  await expect(page.locator(".shell")).toBeVisible();
  await page.keyboard.press("Control+,");
  await expect(row.locator(".settings-now")).toHaveText("110%");
  await row.getByRole("button", { name: "Usual size" }).click();
  await expect(row.locator(".settings-now")).toHaveText("100%");
  expect(await size(page)).toBe(100);
});

/** A window of the desktop app at a size of the interface: less room, more pixels. */
async function at(browser: Browser, width: number, height: number, scale: number) {
  const context = await browser.newContext({ viewport: { width: Math.floor(width / scale), height: Math.floor(height / scale) }, deviceScaleFactor: scale });
  return context.newPage();
}

test("there is a way back at every size, in the smallest window", async ({ browser, page }) => {
  await open(page);
  // Another spec may have closed the agent: it is opened for this one.
  const closed = (await page.locator('.pane-host[data-panes~="agent"]').count()) === 0;
  if (closed) await coreRpc(page, { type: "movePane", pane: "agent", place: "bottom" });
  for (const [width, height, scale] of [[900, 600, 2], [900, 600, 1.5], [1440, 900, 2], [1440, 900, 0.8]] as const) {
    const small = await at(browser, width, height, scale);
    await small.goto("/");
    await expect(small.locator(".shell")).toBeVisible();
    // Nothing of the panes lies over the status bar, and Send is there to press.
    const bar = (await small.locator(".statusbar").boundingBox())!.y;
    const send = (await small.locator(".agent-pane").getByRole("button", { name: "Send" }).boundingBox())!;
    expect(send.y + send.height).toBeLessThanOrEqual(bar);
    expect(await small.evaluate((y) => document.elementsFromPoint(innerWidth - 120, y + 8).some((e) => e.closest(".pane")), bar)).toBe(false);
    if (shots) await small.screenshot({ path: `${shots}/size-${width}-${scale}.png` });
    await small.keyboard.press("Control+,");
    const less = settings(small).getByRole("button", { name: "Smaller interface" });
    await less.scrollIntoViewIfNeeded();
    await expect(less).toBeInViewport({ ratio: 1 });
    await expect(settings(small).getByRole("button", { name: "Close", exact: true })).toBeInViewport({ ratio: 1 });
    if (shots) await small.screenshot({ path: `${shots}/size-${width}-${scale}-settings.png` });
    await small.context().close();
  }
  if (closed) await closeAgent(page);
});

test("charts are redrawn for the pixels a size gives them", async ({ page }) => {
  await open(page);
  await overviewPage(page);
  const canvas = page.locator(".report-center .cartesian canvas").first();
  await expect(canvas).toBeVisible();
  const sharp = () => canvas.evaluate((c: HTMLCanvasElement) => Math.round((c.width / c.clientWidth) * 10) / 10);
  const zoom = await page.context().newCDPSession(page);
  const before = await sharp();
  // As the desktop app's web view at 200%: half the room, twice the pixels.
  await zoom.send("Emulation.setDeviceMetricsOverride", { width: 750, height: 450, deviceScaleFactor: 2, mobile: false });
  await expect.poll(sharp).toBeCloseTo(before * 2, 0);
  await zoom.send("Emulation.clearDeviceMetricsOverride");
  await workPage(page);
});
