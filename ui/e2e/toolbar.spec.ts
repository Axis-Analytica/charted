// The toolbar and the top bar: nothing clipped and nothing lost at any width, one Tab
// stop with the arrow keys inside, and mirrored right to left.
import { type Browser, expect, type Page, test } from "@playwright/test";
import { overviewPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;

async function open(page: Page) {
  await page.goto("/");
  const explore = page.locator(".welcome-sample .btn");
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
}

/** Selects the first `n` cards of the sample's overview. */
async function select(page: Page, n: number) {
  const visuals = page.getByTestId("visual");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  // The corner a visual starts at: the other one holds its "..." button.
  const rtl = await page.evaluate(() => document.documentElement.dir === "rtl");
  for (let i = 0; i < n; i++) {
    const v = visuals.nth(4 + i);
    const x = rtl ? (await v.boundingBox())!.width - 5 : 5;
    await v.click({ position: { x, y: 5 }, modifiers: i ? ["Shift"] : [] });
  }
  await expect(page.locator('[data-testid="visual"][aria-selected="true"]')).toHaveCount(n);
  await expect(page.locator('.toolbar [data-group="order"]')).toHaveCount(n ? 1 : 0);
}

/** Every button of the bars is whole: inside the row, not over another, its words uncut. */
async function whole(page: Page, where: string) {
  const faults = await page.evaluate(async () => {
    // A resize reaches the page's observers when the next frame is drawn.
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    const out: string[] = [];
    for (const row of document.querySelectorAll<HTMLElement>(".toolbar, .topbar-in")) {
      const box = row.getBoundingClientRect();
      const all = [...row.querySelectorAll<HTMLElement>("button, .toolbar-lead, .toolbar-caption, .model-zoom")].map((el) => ({ el, r: el.getBoundingClientRect() })).filter(({ r }) => r.width > 0);
      all.sort((a, b) => a.r.left - b.r.left);
      all.forEach(({ el, r }, i) => {
        const name = `${row.className}: ${el.getAttribute("aria-label") ?? el.textContent}`;
        if (r.left < box.left - 0.5 || r.right > box.right + 0.5 || r.top < box.top || r.bottom > box.bottom) out.push(`${name} is outside`);
        if (el.scrollWidth > el.clientWidth + 1) out.push(`${name} is cut`);
        const next = all[i + 1];
        if (next && next.r.left < r.right - 0.5) out.push(`${name} is under ${next.el.getAttribute("aria-label")}`);
      });
    }
    return out;
  });
  expect(faults, where).toEqual([]);
}

/** Every command the toolbar offers: its buttons, and what its menus list. */
async function offered(page: Page): Promise<string[]> {
  const bar = page.locator(".toolbar");
  const names = new Set<string>();
  for (const b of await bar.getByRole("button").all()) {
    const name = (await b.getAttribute("aria-label"))!;
    if (!(await b.getAttribute("aria-haspopup"))) {
      names.add(name);
      continue;
    }
    await b.click();
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    for (const label of await menu.locator(".menu-label").allInnerTexts()) names.add(label.replace(/…$/, ""));
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
  }
  return [...names].sort();
}

const ALWAYS = ["Get data", "Refresh data", "Clustered column chart", "Slicer", "New measure", "New quick measure", "Themes", "Manage roles", "View as roles", "Reading view", ...["Filters", "Visualizations", "Fields", "Bookmarks", "Selection", "Sync slicers", "Agent"].map((p) => `${p} pane`)];
const SELECTED = ["Duplicate", "Bring to front", "Send to back"];
const ALIGN = ["Align left", "Align center", "Align right", "Align top", "Align middle", "Align bottom", "Distribute horizontally", "Distribute vertically"];

test("nothing is clipped and nothing is lost, however narrow the window", async ({ page }) => {
  test.setTimeout(180_000);
  await open(page);
  await overviewPage(page);
  for (const width of [1600, 1280, 1000, 760, 560]) {
    await page.setViewportSize({ width, height: 800 });
    for (const n of [0, 1, 3]) {
      await select(page, n);
      await whole(page, `report at ${width}, ${n} selected`);
      if (shots) await page.screenshot({ path: `${shots}/toolbar-${width}-${n}.png` });
      const has = await offered(page);
      const wants = [...ALWAYS, "Edit interactions", ...(n ? SELECTED : []), ...(n === 1 ? ["Format painter"] : []), ...(n > 1 ? ALIGN : [])];
      // A command with a shorter name on its button is offered under either.
      const missing = wants.filter((w) => !has.includes(w) && !(w === "Duplicate" && has.includes("Duplicate selected visuals")));
      expect(missing, `report at ${width}, ${n} selected`).toEqual([]);
    }
    await select(page, 0);
    for (const view of ["Data view", "Model view", "Transform data"]) {
      await page.getByRole("navigation").getByRole("button", { name: view }).click();
      await expect(page.locator(".toolbar")).toBeVisible();
      await page.waitForTimeout(150);
      await whole(page, `${view} at ${width}`);
    }
    await page.getByRole("navigation").getByRole("button", { name: "Report view" }).click();
  }
});

test("the window made wider brings the buttons back", async ({ page }) => {
  await open(page);
  const themes = page.locator(".toolbar").getByRole("button", { name: "Themes" });
  await expect(themes).toBeVisible();
  await page.setViewportSize({ width: 600, height: 800 });
  await expect(themes).toHaveCount(0);
  await page.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Themes…" }).click();
  await expect(page.getByRole("dialog", { name: "Themes" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 1600, height: 1000 });
  await expect(themes).toBeVisible();
  await expect(themes).toHaveText("Themes");
});

test("the toolbar is one Tab stop, and the arrow keys move along it", async ({ page }) => {
  await open(page);
  const bar = page.getByRole("toolbar", { name: "Report toolbar" });
  const buttons = bar.getByRole("button");
  await expect(bar.locator('button[tabindex="0"]')).toHaveCount(1);
  const focused = () => page.evaluate(() => document.activeElement?.getAttribute("aria-label"));
  await buttons.first().focus();
  expect(await focused()).toBe("Get data");
  await page.keyboard.press("ArrowRight");
  expect(await focused()).toBe("Refresh data");
  await page.keyboard.press("ArrowRight");
  expect(await focused()).toBe("New visual");
  // A menu opens from the keyboard and gives the focus back.
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect.poll(focused).toBe("New visual");
  await page.keyboard.press("End");
  expect(await focused()).toBe("Agent pane");
  // Tab leaves the toolbar, and Shift+Tab comes back to the button it left.
  await page.keyboard.press("Tab");
  expect(await bar.evaluate((el) => el.contains(document.activeElement))).toBe(false);
  await page.keyboard.press("Shift+Tab");
  expect(await focused()).toBe("Agent pane");
  // A toggle says whether it is on, and works from the keyboard.
  const fields = bar.getByRole("button", { name: "Fields pane" });
  await expect(fields).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Space");
  await expect(fields).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator(".fields-pane")).toHaveCount(0);
  await page.keyboard.press("Space");
  await expect(page.locator(".fields-pane")).toHaveCount(1);
  // The top bar is a toolbar of its own; F6 goes from it to the views and the toolbar.
  await expect(page.locator('.topbar button[tabindex="0"]')).toHaveCount(1);
  await page.locator('.topbar button[tabindex="0"]').focus();
  await page.keyboard.press("F6");
  await page.keyboard.press("F6");
  expect(await bar.evaluate((el) => el.contains(document.activeElement))).toBe(true);
});

test("a pane closes from its own header", async ({ page }) => {
  await open(page);
  await page.getByRole("button", { name: "Close Filters" }).click();
  await expect(page.locator(".filters-pane")).toHaveCount(0);
  const toggle = page.getByRole("button", { name: "Filters pane" });
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  await toggle.click();
  await expect(page.locator(".filters-pane")).toHaveCount(1);
});

// A browser that isn't on Linux follows its own language.
const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36";
async function inLanguage(browser: Browser, locale: string, run: (page: Page) => Promise<void>) {
  const context = await browser.newContext({ locale, userAgent: UA, viewport: { width: 1500, height: 900 } });
  try {
    await run(await context.newPage());
  } finally {
    await context.close();
  }
}

test("right to left the toolbar starts at the right, and the arrow keys follow", async ({ browser }) => {
  await inLanguage(browser, "ar", async (page) => {
    await open(page);
    await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
    const buttons = page.locator(".toolbar").getByRole("button");
    const first = (await buttons.nth(0).boundingBox())!;
    const second = (await buttons.nth(1).boundingBox())!;
    expect(first.x).toBeGreaterThan(second.x);
    await buttons.nth(0).focus();
    await page.keyboard.press("ArrowLeft");
    await expect(buttons.nth(1)).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect(buttons.nth(0)).toBeFocused();
    // A menu opens under its button and stays in the window.
    const add = buttons.nth(2);
    await add.click();
    const menu = (await page.getByRole("menu").boundingBox())!;
    const box = (await add.boundingBox())!;
    expect(Math.abs(menu.x + menu.width - (box.x + box.width))).toBeLessThan(12);
    await page.keyboard.press("Escape");
    await overviewPage(page);
    for (const width of [1500, 1280, 900, 560]) {
      await page.setViewportSize({ width, height: 800 });
      for (const n of [0, 1, 3]) {
        await select(page, n);
        await whole(page, `Arabic at ${width}, ${n} selected`);
      }
    }
  });
});

test("Danish, with its longer words, fits too", async ({ browser }) => {
  await inLanguage(browser, "da-DK", async (page) => {
    await open(page);
    await overviewPage(page);
    for (const width of [1500, 1280, 900, 560]) {
      await page.setViewportSize({ width, height: 800 });
      for (const n of [0, 1, 3]) {
        await select(page, n);
        await whole(page, `Danish at ${width}, ${n} selected`);
      }
    }
  });
});
