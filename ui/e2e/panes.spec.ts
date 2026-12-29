// Panes go anywhere around the page: dragged by their header to an edge, beside another
// pane or into its tabs, or floating; and the same from the menu on their grip. The layout
// is kept, and one saved before tabs and the bottom edge stays as it was.
import { writeFileSync } from "node:fs";
import { type Browser, expect, type Page, test } from "@playwright/test";
import { closeAgent, coreRpc, showPane } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const tmp = process.env.CHARTED_E2E_TMP ?? "/tmp/charted-e2e";
async function shot(page: Page, name: string) {
  if (!shots) return;
  // The preview glides to where it goes.
  await page.waitForTimeout(150);
  await page.screenshot({ path: `${shots}/${name}.png` });
}

async function open(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
}

/** The spot a pane is in, whichever of its tabs is in front. */
const spot = (page: Page, id: string) => page.locator(`.pane-host[data-panes~="${id}"]`);
const box = async (page: Page, sel: string) => (await page.locator(sel).first().boundingBox())!;

/** Picks a pane up by its header (or tab) and holds it over a point. */
async function hold(page: Page, id: string, x: number, y: number) {
  const tab = page.locator(`[data-tab="${id}"]`);
  const at = (await ((await tab.count()) ? tab : spot(page, id).locator(".pane-head")).boundingBox())!;
  await page.mouse.move(at.x + Math.min(60, at.width / 2), at.y + at.height / 2);
  await page.mouse.down();
  await page.mouse.move(x, y, { steps: 6 });
}

const drop = async (page: Page, id: string, x: number, y: number) => {
  await hold(page, id, x, y);
  await expect(page.locator(".pane-drag-chip")).toBeVisible();
  await page.mouse.up();
  await expect(page.locator(".pane-drag-chip")).toHaveCount(0);
};

/** What is open, by place, in the order it stands on screen; tabs joined by "+". */
const places = (page: Page) =>
  page.evaluate(() => {
    const out: Record<string, string[]> = {};
    for (const el of [...document.querySelectorAll<HTMLElement>(".pane-host")].sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left)) (out[el.dataset.place!] ??= []).push(el.dataset.panes!.split(" ").sort().join("+"));
    return out;
  });

/** Everything on the right and the agent closed: two places at one side, for the specs that
 * are about moving panes and not about where they are to begin with. */
async function onTheRight(page: Page) {
  const right = (slot: number) => ({ place: "right", slot });
  const panes = { filters: right(0), visualizations: { ...right(0), front: true }, fields: right(1), agent: { place: "hidden", home: "bottom", slot: 0 } };
  await coreRpc(page, { type: "setLayout", layout: { panes, hidden: [] } });
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await expect.poll(() => places(page)).toEqual({ right: ["filters+visualizations", "fields"] });
}

test.beforeEach(async ({ page }) => open(page));
test.afterEach(async ({ page }) => {
  if (page.isClosed()) return;
  await coreRpc(page, { type: "switchProfile", profile: "standard" });
  await coreRpc(page, { type: "resetProfile", profile: "standard" });
  await closeAgent(page);
});

test("to begin with the page has well over half of a 1440 window", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await coreRpc(page, { type: "resetProfile", profile: "standard" });
  await page.reload();
  await expect.poll(() => places(page), { timeout: 30_000 }).toEqual({ left: ["filters+visualizations"], right: ["fields"], bottom: ["agent"] });
  expect((await box(page, ".report-center")).width / 1440).toBeGreaterThan(0.58);
  // The agent is under the page, where a 16:9 page leaves room: it is as wide without it.
  const withAgent = (await page.getByTestId("report-page").boundingBox())!.width;
  await shot(page, "default-1440");
  await showPane(page, "Agent pane", false);
  await expect(spot(page, "agent")).toHaveCount(0);
  expect((await page.getByTestId("report-page").boundingBox())!.width).toBeCloseTo(withAgent, 0);
  await showPane(page, "Agent pane");
  // Bookmarks and Selection open as tabs with Fields.
  await showPane(page, "Bookmarks pane");
  await showPane(page, "Selection pane");
  await expect.poll(async () => (await places(page)).right).toEqual(["bookmarks+fields+selection"]);
  await shot(page, "default-1440-everything");
});

test("a pane is dragged to each edge, with a preview of where it lands", async ({ page }) => {
  await onTheRight(page);
  const middle = await box(page, ".report-middle");
  const preview = page.locator(".pane-drop");
  await hold(page, "fields", middle.x + 10, middle.y + 300);
  await expect(preview).toHaveClass(/is-left/);
  await expect(page.locator(".pane-drag-chip")).toContainText("Dock on the left");
  const round = (b: { x: number; y: number; width: number; height: number } | null) => [b!.x, b!.y, b!.width, b!.height].map((n) => Math.round(n / 4));
  await page.waitForTimeout(150);
  const shown = round(await preview.boundingBox());
  await shot(page, "drag-left");
  await page.mouse.up();
  await expect(spot(page, "fields")).toHaveClass(/is-left/);
  expect(round(await spot(page, "fields").boundingBox())).toEqual(shown);
  await expect(page.locator(".report-body > [role=status]")).toHaveText("Fields is now on the left");

  const now = await box(page, ".report-middle");
  await hold(page, "fields", now.x + now.width / 2, now.y + now.height - 20);
  await expect(preview).toHaveClass(/is-bottom/);
  await page.waitForTimeout(150);
  const under = round(await preview.boundingBox());
  await shot(page, "drag-bottom");
  await page.mouse.up();
  await expect(spot(page, "fields")).toHaveClass(/is-bottom/);
  expect(Math.abs(round(await page.locator(".pane-bottom").boundingBox())[1]! - under[1]!)).toBeLessThanOrEqual(1);
  // Its height is dragged, and stays.
  const was = await box(page, ".pane-bottom");
  await page.mouse.move(was.x + 200, was.y);
  await page.mouse.down();
  await page.mouse.move(was.x + 200, was.y - 80, { steps: 4 });
  await page.mouse.up();
  await expect.poll(async () => Math.round((await box(page, ".pane-bottom")).height)).toBe(Math.round(was.height + 80));

  const end = await box(page, ".report-middle");
  await drop(page, "fields", end.x + end.width - 10, end.y + 200);
  await expect(spot(page, "fields")).toHaveClass(/is-right/);
  // Next to the page.
  await expect.poll(() => places(page)).toEqual({ right: ["fields", "filters+visualizations"] });
});

test("panes go before and after each other, and share a place as tabs", async ({ page }) => {
  await onTheRight(page);
  let b = (await spot(page, "visualizations").boundingBox())!;
  await drop(page, "fields", b.x + 15, b.y + 300);
  await expect.poll(() => places(page)).toEqual({ right: ["fields", "filters+visualizations"] });
  // A tab is dragged out of the place it shared.
  b = (await spot(page, "fields").boundingBox())!;
  await drop(page, "filters", b.x + 15, b.y + 300);
  await expect.poll(() => places(page)).toEqual({ right: ["filters", "fields", "visualizations"] });
  // Onto the middle of another pane: tabs, with the dragged one in front.
  b = (await spot(page, "fields").boundingBox())!;
  await hold(page, "visualizations", b.x + b.width / 2, b.y + 300);
  await expect(page.locator(".pane-drag-chip")).toContainText("As a tab with Fields");
  await shot(page, "drag-tabs");
  await page.mouse.up();
  await expect.poll(() => places(page)).toEqual({ right: ["filters", "fields+visualizations"] });
  const tab = (name: string) => page.locator(".pane-switch").getByRole("tab", { name, exact: true });
  await expect(tab("Visualizations")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".fields-pane")).toBeHidden();
  // What a pane was doing is still there when its tab comes back.
  await tab("Fields").click();
  await page.getByRole("textbox", { name: "Search fields" }).fill("Reg");
  await tab("Visualizations").click();
  await expect(page.locator(".viz-pane")).toBeVisible();
  await tab("Fields").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Search fields" })).toHaveValue("Reg");
});

test("a side is made wider, and a field dragged over a tab brings its pane forward", async ({ page }) => {
  await onTheRight(page);
  const b = (await spot(page, "visualizations").boundingBox())!;
  await page.mouse.move(b.x, b.y + 400);
  await page.mouse.down();
  await page.mouse.move(b.x - 60, b.y + 400, { steps: 4 });
  await page.mouse.up();
  const wider = (id: string) => expect.poll(async () => Math.round((await spot(page, id).boundingBox())!.width)).toBe(Math.round(b.width + 60));
  await wider("visualizations");
  const field = (await page.locator(".fields-pane .field-row[draggable=true]").first().boundingBox())!;
  const tab = (await page.locator('[data-tab="filters"]').boundingBox())!;
  await page.mouse.move(field.x + 60, field.y + 8);
  await page.mouse.down();
  await page.mouse.move(tab.x + 12, tab.y + 12, { steps: 6 });
  await page.mouse.move(tab.x + 16, tab.y + 14, { steps: 3 });
  await expect(page.locator(".filters-pane")).toBeVisible();
  // As wide as the tab it shares the place with. Let go over nothing.
  await wider("filters");
  await page.mouse.move(400, 60, { steps: 3 });
  await page.mouse.up();
});

test("a pane floats where it is dropped, and Escape leaves it where it was", async ({ page }) => {
  await onTheRight(page);
  const m = await box(page, ".report-middle");
  await hold(page, "fields", m.x + 300, m.y + 200);
  await expect(page.locator(".pane-drop")).toHaveClass(/is-float/);
  await page.keyboard.press("Escape");
  await expect(page.locator(".pane-drag-chip")).toHaveCount(0);
  await page.mouse.up();
  await expect.poll(() => places(page)).toEqual({ right: ["filters+visualizations", "fields"] });

  await drop(page, "fields", m.x + 300, m.y + 200);
  await expect(spot(page, "fields")).toHaveClass(/is-float/);
  const at = (await spot(page, "fields").boundingBox())!;
  expect(at.x).toBeLessThan(m.x + 300);
  expect(at.x + at.width).toBeGreaterThan(m.x + 300);
  // Another pane joins it there.
  await drop(page, "filters", at.x + at.width / 2, at.y + 200);
  await expect.poll(() => places(page)).toEqual({ float: ["fields+filters"], right: ["visualizations"] });
  await shot(page, "float-tabs");
});

test("the layout is kept, and is easy to put back", async ({ page }) => {
  await onTheRight(page);
  const m = await box(page, ".report-middle");
  await drop(page, "filters", m.x + 10, m.y + 200);
  await showPane(page, "Agent pane");
  const b = await box(page, ".pane-bottom");
  await drop(page, "fields", b.x + b.width - 20, b.y + 150);
  const want = { left: ["filters"], bottom: ["agent", "fields"], right: ["visualizations"] };
  await expect.poll(() => places(page)).toEqual(want);
  await page.reload();
  await expect(spot(page, "fields")).toBeVisible({ timeout: 30_000 });
  await expect.poll(() => places(page)).toEqual(want);
  await shot(page, "around-the-page");
  await page.getByRole("button", { name: "Panes", exact: true }).click();
  await page.getByRole("menuitem", { name: "Reset pane layout" }).click();
  await expect.poll(() => places(page)).toEqual({ left: ["filters+visualizations"], right: ["fields"], bottom: ["agent"] });
});

test("the same moves from the keyboard, said aloud", async ({ page }) => {
  await onTheRight(page);
  const said = page.locator(".report-body > [role=status]");
  const choose = async (pane: string, item: string) => {
    await page.getByRole("button", { name: `Move ${pane}`, exact: true }).focus();
    await page.keyboard.press("Enter");
    const menu = page.getByRole("menu", { name: `Move ${pane}` });
    const items = menu.getByRole("menuitem");
    await expect(items.first()).toBeFocused();
    for (let i = 0; i < 20 && !(await menu.getByRole("menuitem", { name: item, exact: true }).evaluate((el) => el === document.activeElement)); i++) await page.keyboard.press("ArrowDown");
    if (item === "Dock along the bottom") await shot(page, "menu");
    await page.keyboard.press("Enter");
    // The keyboard stays on the pane it moved, once the move is done: a key pressed before
    // that goes to a pane on its way.
    await expect(menu).toBeHidden();
    await expect(page.getByRole("button", { name: `Move ${pane}`, exact: true })).toBeFocused();
  };
  await choose("Fields", "Dock along the bottom");
  await expect(spot(page, "fields")).toHaveClass(/is-bottom/);
  await expect(said).toHaveText("Fields is now along the bottom");
  await choose("Fields", "Dock on the right");
  await expect.poll(() => places(page)).toEqual({ right: ["fields", "filters+visualizations"] });
  await choose("Fields", "Move right");
  await expect.poll(() => places(page)).toEqual({ right: ["filters+visualizations", "fields"] });
  await expect(said).toHaveText("Fields moved right");
  await choose("Fields", "With Visualizations");
  await expect.poll(() => places(page)).toEqual({ right: ["fields+filters+visualizations"] });
  await expect(said).toHaveText("Fields is now a tab with Visualizations");
  await choose("Fields", "Move left");
  await expect.poll(() => places(page)).toEqual({ right: ["fields", "filters+visualizations"] });
});

test("a small window has one column of tabs, and the panes stay usable", async ({ page }) => {
  await showPane(page, "Agent pane");
  await page.setViewportSize({ width: 900, height: 600 });
  await expect(page.locator(".pane-host.is-column")).toBeVisible();
  await expect.poll(() => places(page)).toEqual({ right: ["fields+filters+visualizations"], bottom: ["agent"] });
  const center = await box(page, ".report-center");
  expect(center.width).toBeGreaterThan(500);
  expect(center.height).toBeGreaterThan(150);
  await shot(page, "small-900x600");
  // Out of the column to float, and back into it.
  const m = await box(page, ".report-middle");
  await drop(page, "fields", m.x + 200, m.y + 100);
  await expect(spot(page, "fields")).toHaveClass(/is-float/);
  // Two panes in one place leave the page enough room to stand on their own.
  await expect(page.locator(".pane-host.is-column")).toHaveCount(0);
  const tabs = (await spot(page, "filters").boundingBox())!;
  await drop(page, "fields", tabs.x + tabs.width / 2, tabs.y + 200);
  await expect(page.locator('[data-tab="fields"]')).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".fields-pane")).toBeVisible();
});

test("a layout saved before tabs stays as it was", async ({ page }) => {
  const file = `${tmp}/before-tabs.charted-workspace`;
  writeFileSync(file, JSON.stringify({ format: "charted-workspace", version: 1, name: "Before tabs", layout: { panes: { agent: { place: "right", width: 300 }, bookmarks: { place: "left" } }, hidden: [] } }));
  await page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), file);
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: "Import a profile…" }).click();
  await expect.poll(() => places(page)).toEqual({ left: ["bookmarks"], right: ["filters", "visualizations", "fields", "agent"] });
  expect((await spot(page, "agent").boundingBox())!.width).toBeCloseTo(300, -1);
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: "Delete Before tabs" }).click();
  await expect.poll(() => places(page)).toEqual({ left: ["filters+visualizations"], right: ["fields"], bottom: ["agent"] });
});

test("right to left the places are mirrored, and the words say where they are", async ({ browser }: { browser: Browser }) => {
  const context = await browser.newContext({ locale: "ar", userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36", viewport: { width: 1440, height: 900 } });
  const page = await context.newPage();
  try {
    await page.goto("/");
    await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
    await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
    // The reading end is on the left.
    const m = await box(page, ".report-middle");
    expect((await spot(page, "fields").boundingBox())!.x).toBeLessThan(m.x);
    await hold(page, "fields", m.x + m.width - 10, m.y + 200);
    await expect(page.locator(".pane-drag-chip")).toContainText("إرساء على اليمين");
    await shot(page, "rtl-drag");
    await page.mouse.up();
    await expect(spot(page, "fields")).toHaveClass(/is-left/);
    expect((await spot(page, "fields").boundingBox())!.x).toBeGreaterThan(m.x + 100);
  } finally {
    await context.close();
  }
});
