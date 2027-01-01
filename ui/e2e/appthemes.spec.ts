// App themes: one theme restyles charted itself and every report that follows it; a
// report can pin a theme of its own; and "Match system" follows the system's light or
// dark mode. The theme is the user's, kept by the core across projects and restarts, so
// this spec puts the default back, and (running before the specs that expect a first
// start) closes the sample and takes it out of the recent projects.
import { expect, type Page, test } from "@playwright/test";
import { OVERVIEW, coreRpc, openThemes, overviewPage, pickTheme, themeCard } from "./sample";

const shots = process.env.CHARTED_SHOTS;

async function openSample(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  // The sample's designed page, with real numbers on it (it is the first page, where a
  // report opens; the test server starts on the second).
  await expect(page.getByRole("tab", { name: OVERVIEW, exact: true })).toBeVisible();
  expect(await page.locator(".page-tab").first().textContent()).toBe(OVERVIEW);
  await overviewPage(page);
  // The four headlines: a value and its change on last year.
  await expect(page.getByTestId("visual").filter({ hasText: "vs last year" })).toHaveCount(5, { timeout: 30_000 });
}

const theme = (page: Page) => page.locator("html");
const bg = (page: Page, selector: string) => page.locator(selector).first().evaluate((el) => getComputedStyle(el).backgroundColor);
const reportPage = (page: Page) => bg(page, '[data-testid="report-page"]');
/** The colour of the first bar of the page's bar chart. */
const barColor = (page: Page) =>
  page
    .getByTestId("visual")
    .filter({ hasText: "Sales by category" })
    .locator(".cartesian")
    .evaluate((el) => {
      type Chart = { getOption(): { series: { type: string; data: { itemStyle?: { color?: string } }[] }[] } };
      const s = (el as unknown as { chart: Chart }).chart.getOption().series.find((x) => x.type === "bar");
      return s?.data[0]?.itemStyle?.color ?? "";
    });

// Pine: panel #f9faf4, page #fcfdf8. Harbor: panel #12263a, page #10223a. Ember: panel #201915, page #1c1612.
const PINE = { panel: "rgb(249, 250, 244)", page: "rgb(252, 253, 248)", chart: "#0a6337" };
const HARBOR = { panel: "rgb(18, 38, 58)", page: "rgb(16, 34, 58)", chart: "#04a4ac" };
const EMBER = { panel: "rgb(32, 25, 21)", page: "rgb(28, 22, 18)" };

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Explore the sample" }).or(page.locator(".shell"))).toBeVisible();
  await coreRpc(page, { type: "setAppTheme", theme: null });
  await coreRpc(page, { type: "closeProject" });
  const state = (await coreRpc(page, { type: "state" })) as { appTheme: string | null; recent: { path: string }[] };
  expect(state.appTheme).toBeNull();
  for (const r of state.recent) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

test("an app theme restyles the chrome and the report that follows it, with a live preview", async ({ page }) => {
  await openSample(page);
  // Off Omarchy the default follows the system: Pine in light mode.
  await expect(theme(page)).toHaveAttribute("data-theme", "pine");
  await expect(page.getByTestId("status-theme")).toHaveText(/Match system \(Pine\)/);
  expect(await bg(page, ".topbar")).toBe(PINE.panel);
  expect(await reportPage(page)).toBe(PINE.page);
  await expect.poll(() => barColor(page)).toBe(PINE.chart);
  const total = page.getByTestId("visual").filter({ hasText: "Total sales" });
  await expect(total.locator("tbody td")).toHaveText(["$13.7M", "+6.9%"]);
  // Round corners off Omarchy.
  expect(await page.locator(".topbar .tool").first().evaluate((el) => getComputedStyle(el).borderRadius)).toBe("8px");

  // The status bar opens the gallery; pointing at a card previews it everywhere.
  await page.getByTestId("status-theme").click();
  const gallery = page.getByRole("dialog", { name: "Themes" });
  await expect(gallery).toBeVisible();
  await expect(themeCard(page, "App theme", "Match system")).toHaveAttribute("aria-checked", "true");
  await expect(themeCard(page, "This report", "Follow the app")).toHaveAttribute("aria-checked", "true");
  await themeCard(page, "App theme", "Harbor").hover();
  await expect(theme(page)).toHaveAttribute("data-theme", "harbor");
  await expect.poll(() => bg(page, ".topbar")).toBe(HARBOR.panel);
  await expect.poll(() => reportPage(page)).toBe(HARBOR.page);
  if (shots) await page.screenshot({ path: `${shots}/themes-01-gallery.png` });
  await gallery.getByRole("heading", { name: "Themes" }).hover();
  await expect(theme(page)).toHaveAttribute("data-theme", "pine");
  expect(await reportPage(page)).toBe(PINE.page);

  // Choosing it keeps it: the chrome, the page and the chart colours, with no reload.
  await pickTheme(page, "App theme", "Harbor");
  await expect(theme(page)).toHaveAttribute("data-theme", "harbor");
  await expect(page.getByTestId("status-theme")).toHaveText(/^\s*Harbor\s*$/);
  await expect.poll(() => bg(page, ".topbar")).toBe(HARBOR.panel);
  await expect.poll(() => bg(page, ".statusbar")).toBe(HARBOR.panel);
  await expect.poll(() => reportPage(page)).toBe(HARBOR.page);
  await expect.poll(() => barColor(page)).toBe(HARBOR.chart);
  // The project isn't touched: the theme is the user's.
  await expect(page.locator(".dirty-dot")).toHaveCount(0);
  // And it is still there after a restart of the window.
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await expect(theme(page)).toHaveAttribute("data-theme", "harbor");
  await overviewPage(page);

  // From the command palette, by keyboard: arrows move (and preview), Enter chooses.
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("dialog", { name: "Commands" }).getByRole("textbox").fill("Themes");
  await page.keyboard.press("Enter");
  await expect(gallery).toBeVisible();
  await expect(themeCard(page, "App theme", "Harbor")).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(themeCard(page, "App theme", "Paper")).toBeFocused();
  await expect(theme(page)).toHaveAttribute("data-theme", "paper");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  await expect(themeCard(page, "App theme", "Evergreen")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(themeCard(page, "App theme", "Evergreen")).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  await expect(gallery).toBeHidden();
  await expect(theme(page)).toHaveAttribute("data-theme", "evergreen");
});

test("a report that pins a theme keeps it when the app theme changes", async ({ page }) => {
  await openSample(page);
  await pickTheme(page, "This report", "Pine");
  await expect(page.locator(".dirty-dot")).toHaveCount(1);
  await pickTheme(page, "App theme", "Ember");
  await expect.poll(() => bg(page, ".topbar")).toBe(EMBER.panel);
  // The chrome is Ember; the report is still Pine.
  await expect.poll(() => reportPage(page)).toBe(PINE.page);
  await expect.poll(() => barColor(page)).toBe(PINE.chart);
  if (shots) await page.screenshot({ path: `${shots}/themes-02-pinned.png` });
  // Following the app again, it takes Ember's page.
  await pickTheme(page, "This report", "Follow the app");
  await expect.poll(() => reportPage(page)).toBe(EMBER.page);
  // Both report changes undo (the app theme is not the project's, and stays).
  await openThemes(page);
  await expect(themeCard(page, "This report", "Follow the app")).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect.poll(() => reportPage(page)).toBe(PINE.page);
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect.poll(() => reportPage(page)).toBe(EMBER.page);
  await expect(page.locator(".dirty-dot")).toHaveCount(0);
  await expect.poll(() => bg(page, ".topbar")).toBe(EMBER.panel);
});

test("Match system follows the system's light or dark mode, live", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await openSample(page);
  await expect(theme(page)).toHaveAttribute("data-theme", "evergreen");
  await expect(page.getByTestId("status-theme")).toHaveText(/Match system \(Evergreen\)/);
  await expect.poll(() => reportPage(page)).toBe("rgb(18, 32, 26)");
  await page.emulateMedia({ colorScheme: "light" });
  await expect(theme(page)).toHaveAttribute("data-theme", "pine");
  await expect.poll(() => reportPage(page)).toBe(PINE.page);
  // A named theme doesn't follow it.
  await pickTheme(page, "App theme", "Graphite");
  await page.emulateMedia({ colorScheme: "dark" });
  await expect(theme(page)).toHaveAttribute("data-theme", "graphite");
  // Back to the system.
  await pickTheme(page, "App theme", "Match system");
  await expect(theme(page)).toHaveAttribute("data-theme", "evergreen");
});

/** Every theme the window has shown since, in order. */
async function watchThemes(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { seen: string[] };
    w.seen = [];
    new MutationObserver(() => w.seen.push(document.documentElement.dataset.theme!)).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  });
  return () => page.evaluate(() => (window as unknown as { seen: string[] }).seen);
}

test("going from one theme to the next, and choosing one, doesn't flash the theme before", async ({ page }) => {
  await openSample(page);
  const gallery = await openThemes(page);
  const middle = async (name: string) => {
    const b = (await themeCard(page, "App theme", name).boundingBox())!;
    return [b.x + b.width / 2, b.y + b.height / 2] as const;
  };
  await themeCard(page, "App theme", "Paper").hover();
  await expect(theme(page)).toHaveAttribute("data-theme", "paper");
  const seen = await watchThemes(page);
  // Across the space between the cards, slowly enough to be in it.
  await page.mouse.move(...(await middle("Harbor")), { steps: 40 });
  await expect(theme(page)).toHaveAttribute("data-theme", "harbor");
  expect(await seen()).not.toContain("pine");
  // Chosen, it stays: Pine doesn't come back while the core stores it.
  await page.mouse.down();
  await page.mouse.up();
  await expect(themeCard(page, "App theme", "Harbor")).toHaveAttribute("aria-checked", "true");
  await gallery.getByRole("heading", { name: "Themes" }).hover();
  await expect(page.getByTestId("status-theme")).toHaveText(/^\s*Harbor\s*$/);
  expect(await seen()).not.toContain("pine");

  // The same for the report's own theme, watched at every frame.
  await themeCard(page, "This report", "Ember").hover();
  await expect.poll(() => reportPage(page)).toBe(EMBER.page);
  await page.evaluate(() => {
    const w = window as unknown as { pages: Set<string> };
    w.pages = new Set();
    const look = () => {
      w.pages.add(getComputedStyle(document.querySelector('[data-testid="report-page"]')!).backgroundColor);
      requestAnimationFrame(look);
    };
    look();
  });
  await page.mouse.down();
  await page.mouse.up();
  await expect(themeCard(page, "This report", "Ember")).toHaveAttribute("aria-checked", "true");
  await gallery.getByRole("heading", { name: "Themes" }).hover();
  await page.waitForTimeout(200);
  expect(await page.evaluate(() => [...(window as unknown as { pages: Set<string> }).pages])).toEqual([EMBER.page]);
  await page.keyboard.press("Escape");
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect.poll(() => reportPage(page)).toBe(HARBOR.page);
});

test("the DAX editor's suggestions read in every theme, and the list fits its frame", async ({ page }) => {
  await openSample(page);
  await page.locator(".toolbar").getByRole("button", { name: "New measure", exact: true }).click();
  const formula = page.getByRole("textbox", { name: "Measure formula" });
  await expect(formula).toBeVisible();
  const list = page.locator(".suggest-widget.visible");
  for (const name of ["Pine", "Evergreen", "Harbor", "Paper", "Graphite", "Ember", "Orchid", "Clay", "Lagoon", "Blush", "Honey", "Ink", "Midnight", "Plum", "Carbon"]) {
    await pickTheme(page, "App theme", name);
    await expect(theme(page)).toHaveAttribute("data-theme", name.toLowerCase());
    await formula.focus();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.press("Delete");
    await page.keyboard.type("M = DIVIDE ( [Tot", { delay: 20 });
    await expect(list.locator(".monaco-list-row.focused")).toContainText("[Tot");
    if (shots) await list.screenshot({ path: `${shots}/suggest-${name}.png` });
    const worst = await list.evaluate((el) => {
      const rgb = (c: string) => c.match(/[\d.]+/g)!.map(Number);
      const light = (c: number[]) => c.slice(0, 3).map((x) => ((x /= 255) <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)).reduce((s, x, i) => s + x * [0.2126, 0.7152, 0.0722][i]!, 0);
      /** What is behind an element: the nearest background that is there. */
      const behind = (e: Element | null): number[] => {
        const c = rgb(getComputedStyle(e!).backgroundColor);
        return c.length === 3 || c[3] ? c : behind(e!.parentElement);
      };
      const out = [...el.querySelectorAll(".monaco-list-row .label-name, .monaco-list-row .highlight, .monaco-list-row .details-label")]
        .filter((e) => e.textContent)
        .map((e) => {
          const [a, b] = [light(rgb(getComputedStyle(e).color)), light(behind(e))];
          return { text: e.textContent, ratio: (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) };
        });
      return out.sort((a, b) => a.ratio - b.ratio)[0]!;
    });
    expect(worst.ratio, `${name}: ${worst.text}`).toBeGreaterThanOrEqual(4.5);
    // The chosen row is seen to be chosen: what lies behind its text isn't what lies behind
    // the others'.
    const [chosen, other] = await list.evaluate((el) =>
      [".monaco-list-row.focused", ".monaco-list-row:not(.focused)"].map((row) => {
        for (let e = el.querySelector(`${row} .label-name`); e; e = e.parentElement) {
          const c = getComputedStyle(e).backgroundColor;
          if (c !== "rgba(0, 0, 0, 0)") return c;
        }
        return "";
      }),
    );
    expect(chosen, name).not.toBe(other);
    // The rows fill the frame: none is cut through.
    const cut = await list.evaluate((el) => {
      const box = el.querySelector(".monaco-list")!.getBoundingClientRect();
      return Math.abs(el.clientHeight - box.height);
    });
    expect(cut).toBeLessThanOrEqual(1);
    // The list closes, and the next theme's is a new one.
    await page.keyboard.press("Escape");
    await expect(list).toHaveCount(0);
  }
});
