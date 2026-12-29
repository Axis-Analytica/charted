// The design tools: zooming and panning the canvas, the right-click menus, moving page
// tabs, and the colour picker.
import { type Browser, expect, type Locator, type Page, test } from "@playwright/test";
import { coreRpc, overviewPage, pickColor, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";

type Position = { x: number; y: number; width: number; height: number };
type Visual = { id: string; visualType: string; position: Position; objects?: Record<string, Record<string, unknown>> };
type State = { project: { dirty: boolean; canUndo?: boolean; model: { report: { pages: { id: string; name: string; hidden?: boolean; visuals: Visual[] }[] } } } };
const state = async (page: Page) => (await coreRpc(page, { type: "state" })) as State;

const NAME = "Design tools";
const pages = async (page: Page) => (await state(page)).project.model.report.pages;
const mine = async (page: Page) => (await pages(page)).find((p) => p.name === NAME)!;
const at = async (page: Page, i: number) => (await mine(page)).visuals[i]!.position;

const scroller = (page: Page) => page.locator(".canvas-scroller").first();
const paper = (page: Page) => page.getByTestId("report-page").first();
const visual = (page: Page, i: number) => paper(page).getByTestId("visual").nth(i);
const percent = (page: Page) => page.locator(".zoom-percent").first();
/** How large the page is drawn: the transform's part of it, and the layout's (scale.ts). */
const scaleOf = (page: Page) => paper(page).evaluate((el) => (el.getBoundingClientRect().width / (el as HTMLElement).offsetWidth) * Number((el as HTMLElement).style.getPropertyValue("--laid") || 1));
/** Both ways a page is zoomed: enlarged with a transform, and laid out at its size, as in
 * the Mac app. The second is asked for in the address. */
const LAYOUTS = [
  ["", "/?layout=transform"],
  [", laid out", "/?layout=zoom"],
] as const;
let address = "/";
/** Where a point of the page is in the window. */
async function onScreen(page: Page, x: number, y: number) {
  const b = (await paper(page).boundingBox())!;
  const s = await scaleOf(page);
  return { x: b.x + x * s, y: b.y + y * s };
}
/** The same, on a whole pixel: the pointer's events have no parts of one. */
async function pixel(page: Page, x: number, y: number) {
  const p = await onScreen(page, x, y);
  return { x: Math.round(p.x), y: Math.round(p.y) };
}
/** The point of the page at a point of the window. */
async function onPage(page: Page, x: number, y: number) {
  const b = (await paper(page).boundingBox())!;
  const s = await scaleOf(page);
  return { x: (x - b.x) / s, y: (y - b.y) / s };
}

async function open(page: Page) {
  await page.goto(address);
  const explore = page.locator(".welcome-explore");
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  await workPage(page);
}

/** A page of the test's own with two shapes and a chart, at known places. */
async function fresh(page: Page) {
  await open(page);
  const count = await page.locator(".page-tab").count();
  await page.locator(".page-tabs .page-tab-new, .page-tabs > .icon-btn").first().click();
  await expect(page.locator(".page-tab")).toHaveCount(count + 1);
  const tab = page.locator(".page-tab").last().getByRole("tab");
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await tab.focus();
  await page.keyboard.press("F2");
  await page.locator(".page-tab-input").fill(NAME);
  await page.keyboard.press("Enter");
  await expect.poll(async () => !!(await mine(page))).toBe(true);
  const { id } = await mine(page);
  const model = (await state(page)).project.model as unknown as { tables: { id: string; name: string; columns: { id: string; name: string }[]; measures: { id: string; name: string }[] }[] };
  const table = (n: string) => model.tables.find((t) => t.name === n)!;
  const base = { roles: {}, filters: [], sort: null };
  const shape = (n: number, x: number, y: number) => ({ ...base, id: `${id}-s${n}`, visualType: "shape", position: { x, y, width: 160, height: 120, z: n }, objects: { shape: { kind: "rectangle", fill: "#336699" } } });
  const chart = {
    ...base,
    id: `${id}-c`,
    visualType: "columnChart",
    position: { x: 640, y: 320, width: 480, height: 320, z: 3 },
    objects: {},
    roles: {
      category: [{ field: { kind: "column", table: table("Product").id, column: table("Product").columns.find((c) => c.name === "Category")!.id }, aggregation: null, displayName: null }],
      values: [{ field: { kind: "measure", table: table("Sales").id, measure: table("Sales").measures.find((m) => m.name === "Total Sales")!.id }, aggregation: null, displayName: null }],
    },
  };
  await coreRpc(page, { type: "commit", label: "Add visuals", changes: [shape(1, 160, 160), shape(2, 480, 163), chart].map((v) => ({ op: "addVisual", page: id, visual: v, index: null })) });
  // The page hears of changes made over its own connection only.
  await open(page);
  await page.getByRole("tab", { name: NAME, exact: true }).click();
  await expect(paper(page).getByTestId("visual")).toHaveCount(3);
  await expect(visual(page, 2).locator(".cartesian")).toBeVisible();
}

/** Takes the test's page away again. */
async function away(page: Page) {
  const p = await mine(page);
  if (p) await coreRpc(page, { type: "commit", label: "Delete page", changes: [{ op: "removePage", page: p.id }] });
}

async function zoom(page: Page, item: string) {
  await percent(page).click();
  await page.getByRole("menuitemcheckbox", { name: item, exact: true }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
}

async function drag(page: Page, from: { x: number; y: number }, by: { x: number; y: number }) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + by.x / 2, from.y + by.y / 2, { steps: 4 });
  await page.mouse.move(from.x + by.x, from.y + by.y, { steps: 4 });
  await page.mouse.up();
}

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000, viewport: { width: 1700, height: 960 } });
test.afterEach(async ({ page }) => {
  address = "/";
  if (page.url().startsWith("http")) await away(page).catch(() => {});
});

test("zoom by key, menu and button: it is not part of the report", async ({ page }) => {
  await fresh(page);
  const before = JSON.stringify((await state(page)).project.model);
  const undo = page.locator(".topbar").getByRole("button", { name: /^Undo/ });
  const last = await undo.getAttribute("aria-label");
  await page.keyboard.press("Control+0");
  await expect(percent(page)).toHaveText("100%");
  expect(await scaleOf(page)).toBeCloseTo(1);
  await page.keyboard.press("Control+=");
  await expect(percent(page)).toHaveText("110%");
  // "+" with Shift, and on a number pad.
  await page.keyboard.press("Control+Shift++");
  await expect(percent(page)).toHaveText("125%");
  await page.keyboard.press("Control+-");
  await expect(percent(page)).toHaveText("110%");
  // From a text field too: they are not text, and the web view would zoom the window.
  await page.getByRole("textbox", { name: "Search visuals" }).focus();
  await page.keyboard.press("Control+-");
  await expect(percent(page)).toHaveText("100%");
  await zoom(page, "200%");
  expect(await scaleOf(page)).toBeCloseTo(2);
  await page.getByRole("button", { name: "Zoom out" }).click();
  await expect(percent(page)).toHaveText("175%");
  // Another page keeps the size, and so does coming back from another view.
  await page.keyboard.press("Control+2");
  await expect(page.locator(".data-view")).toBeVisible();
  await page.keyboard.press("Control+1");
  await expect(percent(page)).toHaveText("175%");
  await page.keyboard.press("Control+9");
  await expect(percent(page)).not.toHaveText("175%");
  await percent(page).click();
  await expect(page.getByRole("menuitemcheckbox", { name: "Fit to window" })).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  // The whole page is in view, with nothing to scroll.
  const over = await scroller(page).evaluate((el) => [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight]);
  expect(Math.max(...over)).toBeLessThanOrEqual(1);
  expect(JSON.stringify((await state(page)).project.model)).toBe(before);
  expect(await undo.getAttribute("aria-label")).toBe(last);
});

for (const [how, to] of LAYOUTS)
test(`the wheel and a pinch zoom about the pointer${how}`, async ({ page }) => {
  address = to;
  await fresh(page);
  const spot = await pixel(page, 200, 200);
  const held = await onPage(page, spot.x, spot.y);
  const there = async () => {
    const p = await onPage(page, spot.x, spot.y);
    return Math.hypot(p.x - held.x, p.y - held.y) * (await scaleOf(page));
  };
  await page.mouse.move(spot.x, spot.y);
  await page.keyboard.down("Control");
  for (let i = 0; i < 4; i++) await page.mouse.wheel(0, -120);
  const large = await scaleOf(page);
  expect(large).toBeGreaterThan(1.5);
  // Within the pixel that scrolling lands on.
  expect(await there()).toBeLessThan(1.5);
  // A pinch: many small steps, there and back.
  for (let i = 0; i < 40; i++) await page.mouse.wheel(0, 2);
  expect(await scaleOf(page)).toBeLessThan(large);
  expect(await there()).toBeLessThan(1.5);
  await page.keyboard.up("Control");

  // WebKit on a Mac tells of a pinch with events of its own.
  const now = await scaleOf(page);
  await scroller(page).evaluate((el, p) => {
    for (const [type, scale] of [["gesturestart", 1], ["gesturechange", 1.2], ["gesturechange", 1.5], ["gestureend", 1.5]] as const) {
      const e = new Event(type, { bubbles: true, cancelable: true });
      Object.assign(e, { scale, clientX: p.x, clientY: p.y });
      el.dispatchEvent(e);
      if (!e.defaultPrevented) throw new Error(`${type} was left to the web view`);
    }
  }, spot);
  await expect.poll(() => scaleOf(page)).toBeCloseTo(now * 1.5, 1);
  expect(await there()).toBeLessThan(1.5);

  // Once it stops, a page that is laid out is laid out anew at that size.
  const laid = () => paper(page).evaluate((el) => Number((el as HTMLElement).style.getPropertyValue("--laid")));
  await expect.poll(laid).toBeCloseTo(to === LAYOUTS[0][1] ? 1 : now * 1.5, 1);
  expect(await there()).toBeLessThan(1.5);

  // Without Ctrl the wheel scrolls.
  const top = await scroller(page).evaluate((el) => el.scrollTop);
  await page.mouse.wheel(0, 60);
  await expect.poll(() => scroller(page).evaluate((el) => el.scrollTop)).toBeGreaterThan(top);
  expect(await scaleOf(page)).toBeCloseTo(now * 1.5, 1);
});

for (const [size, how, where] of [["50%", "", "/"], ...LAYOUTS.map((l) => ["200%", ...l] as const)] as const) {
  test(`moving, resizing, choosing and dropping at ${size}${how}`, async ({ page }) => {
    address = where;
    await fresh(page);
    await zoom(page, size);
    const s = size === "50%" ? 0.5 : 2;
    expect(await scaleOf(page)).toBeCloseTo(s);
    await scroller(page).evaluate((el, k) => {
      // The two shapes in view, wherever the page was put.
      const p = el.querySelector(".page")!.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      el.scrollLeft += p.left + 80 * k - r.left;
      el.scrollTop += p.top + 100 * k - r.top;
    }, s);

    // A drag moves a visual by as much of the page as the pointer went over, on the grid.
    const first = (await visual(page, 0).boundingBox())!;
    await drag(page, { x: first.x + first.width / 2, y: first.y + first.height / 2 }, { x: 64 * s, y: 80 * s });
    await expect.poll(async () => (await at(page, 0)).x).toBe(224);
    expect((await at(page, 0)).y).toBe(240);
    // The frame is on the visual.
    const box = (await visual(page, 0).boundingBox())!;
    const handle = page.locator(".moveable-control.moveable-se").first();
    const h = (await handle.boundingBox())!;
    expect(Math.abs(h.x + h.width / 2 - (box.x + box.width))).toBeLessThan(2);
    // As large as ever, whatever the zoom.
    expect(h.width).toBeGreaterThan(8);
    expect(h.width).toBeLessThan(20);
    await drag(page, { x: h.x + h.width / 2, y: h.y + h.height / 2 }, { x: 40 * s, y: 24 * s });
    await expect.poll(async () => (await at(page, 0)).width).toBe(200);
    expect(await at(page, 0)).toMatchObject({ x: 224, y: 240, width: 200, height: 144 });

    // Snapping to the other shape's edge, off the 8 px it would step by.
    const again = (await visual(page, 0).boundingBox())!;
    await drag(page, { x: again.x + again.width / 2, y: again.y + again.height / 2 }, { x: 0, y: -76 * s });
    await expect.poll(async () => (await at(page, 0)).y).toBe(163);

    // A marquee round both.
    await page.keyboard.press("Escape");
    const from = await onScreen(page, 120, 130);
    const to = await onScreen(page, 630, 312);
    const edge = (await scroller(page).boundingBox())!;
    await drag(page, from, { x: Math.min(to.x, edge.x + edge.width - 20) - from.x, y: Math.min(to.y, edge.y + edge.height - 20) - from.y });
    await expect(page.locator('[data-testid="visual"][aria-selected="true"]')).toHaveCount(2);

    // Something dropped lands under the pointer.
    const spot = await onScreen(page, 300, 420);
    const b = (await paper(page).boundingBox())!;
    await page.locator('.viz-gallery [aria-label="Card"]').dragTo(paper(page), { targetPosition: { x: spot.x - b.x, y: spot.y - b.y }, force: true });
    await expect.poll(async () => (await mine(page)).visuals.length).toBe(4);
    const p = (await mine(page)).visuals[3]!.position;
    expect(Math.abs(p.x + p.width / 2 - 300)).toBeLessThan(12);
    expect(Math.abs(p.y + p.height / 2 - 420)).toBeLessThan(12);
  });
}

for (const [how, to] of LAYOUTS)
test(`charts are sharp and hit where they are drawn, zoomed in and out${how}`, async ({ page }) => {
  address = to;
  await fresh(page);
  const chart = visual(page, 2).locator(".cartesian");
  const probe = () =>
    chart.evaluate((el) => {
      const c = (el as unknown as { chart?: { getOption(): { series: { data: { value: number }[] }[] }; convertToPixel(f: object, v: number[]): number[]; getZr(): { handler: { findHover(x: number, y: number): { target?: unknown } } } } }).chart;
      const d = c?.getOption().series[0]?.data[1];
      if (!c || !d) return null;
      const px = c.convertToPixel({ seriesIndex: 0 }, [1, d.value / 2]);
      const r = el.getBoundingClientRect();
      const k = r.width / (el as HTMLElement).offsetWidth;
      const canvas = el.querySelector("canvas")!;
      return { x: r.left + px[0]! * k, y: r.top + px[1]! * k, drawn: !!c.getZr().handler.findHover(px[0]!, px[1]!).target, density: canvas.width / canvas.getBoundingClientRect().width };
    });
  for (const size of ["50%", "200%", "400%"]) {
    await zoom(page, size);
    await expect.poll(async () => (await probe())?.drawn).toBe(true);
    // At least a canvas pixel for each of the screen's.
    await expect.poll(async () => (await probe())!.density).toBeGreaterThanOrEqual(0.99);
    // The bar in the middle of the window, then a click on it chooses it.
    const p = (await probe())!;
    const r = (await scroller(page).boundingBox())!;
    await scroller(page).evaluate((el, d) => el.scrollBy(d.x, d.y), { x: p.x - (r.x + r.width / 2), y: p.y - (r.y + r.height / 2) });
    const q = (await probe())!;
    await page.mouse.click(q.x, q.y);
    await expect.poll(() => chart.evaluate((el) => (el as unknown as { chart: { getOption(): { series: { data: { itemStyle?: { opacity?: number } }[] }[] } } }).chart.getOption().series[0]!.data.map((d) => d.itemStyle?.opacity ?? 1).filter((o) => o === 1).length)).toBe(1);
    await page.keyboard.press("Escape");
    await expect.poll(() => chart.evaluate((el) => (el as unknown as { chart: { getOption(): { series: { data: { itemStyle?: { opacity?: number } }[] }[] } } }).chart.getOption().series[0]!.data.filter((d) => (d.itemStyle?.opacity ?? 1) < 1).length)).toBe(0);
  }
});

/** A page's visuals, titles, charts, tables and cells at 200%, enlarged and laid out, are in
 * the same places. All but the edges between a table's columns are held to it anywhere.
 * Those come from the widths of the texts, and Chromium on Linux rounds every letter to a
 * whole pixel at the size it lays out: 13 px letters enlarged and 26 px ones differ by up
 * to a pixel and a half each. (Macs, where this layout is used, don't round.) So the
 * columns get room for what the texts are found to differ by, and none where they don't. */
async function looksTheSame(page: Page) {
  interface Seen {
    name: string;
    x: number;
    y: number;
    width: number;
    height: number;
    /** A cell's text: its table, its width, its letters, and how far it is from the edge. */
    text?: { table: number; width: number; height: number; letters: number; inset: number };
  }
  const seen: Seen[][] = [];
  for (const [, to] of LAYOUTS) {
    address = to;
    await open(page);
    await overviewPage(page);
    await expect(paper(page).locator("tbody tr").nth(5)).toBeVisible();
    await expect(page.locator(".visual-placeholder, .visual-loading")).toHaveCount(0);
    await scroller(page).focus();
    await page.keyboard.press("ControlOrMeta+0");
    for (let n = 0; n < 5; n++) await page.keyboard.press("ControlOrMeta+=");
    await expect.poll(() => scaleOf(page)).toBeCloseTo(2);
    await expect(paper(page)).toHaveAttribute("style", to === LAYOUTS[0][1] ? /scale\(2\)/ : /--laid: 2/);
    // A layer of its own is drawn before any transform: no transform between the page's
    // text and the window, then.
    if (to !== LAYOUTS[0][1]) expect(await paper(page).evaluate((el) => [el, ...el.querySelectorAll("td, .visual-title, .slicer-dropdown-btn")].flatMap((e) => { const up: string[] = []; for (let n: Element | null = e; n; n = n.parentElement) up.push(getComputedStyle(n).transform); return up; }).filter((t) => t !== "none"))).toEqual([]);
    seen.push(
      await paper(page).evaluate((el) => {
        const o = el.getBoundingClientRect();
        const all = [...el.querySelectorAll("table")];
        return [...el.querySelectorAll(".visual, .visual-title, table, tr, td, th, canvas, .slicer-dropdown-btn")].map((e) => {
          const b = e.getBoundingClientRect();
          const at = { name: `${e.tagName} "${e.textContent!.slice(0, 20)}"`, x: b.x - o.x, y: b.y - o.y, width: b.width, height: b.height };
          if (!e.matches("td, th") || !e.textContent) return at;
          const range = document.createRange();
          range.selectNodeContents(e);
          const t = range.getBoundingClientRect();
          return { ...at, text: { table: all.indexOf(e.closest("table")!), width: t.width, height: t.height, letters: e.textContent.length, inset: Math.min(t.left - b.left, b.right - t.right) } };
        });
      }),
    );
  }
  const [enlarged, laid] = seen as [Seen[], Seen[]];
  expect(laid.map((e) => e.name)).toEqual(enlarged.map((e) => e.name));
  expect(laid.length).toBeGreaterThan(40);
  // By table, the most a text in it differs by.
  const off = new Map<number, number>();
  for (const [i, { name, text }] of enlarged.entries()) {
    if (!text) continue;
    const other = laid[i]!.text!;
    const by = Math.abs(other.width - text.width);
    // Half a pixel a letter each way, and the first is seen at twice its size.
    expect(by, `${name}: its text`).toBeLessThan(1 + 1.5 * text.letters);
    expect(Math.abs(other.height - text.height), `${name}: its height`).toBeLessThan(3);
    expect(Math.abs(other.inset - text.inset), `${name}: its margin`).toBeLessThan(3);
    off.set(text.table, Math.max(off.get(text.table) ?? 0, by));
  }
  for (const [i, a] of enlarged.entries()) {
    const b = laid[i]!;
    // A table wider than its texts shares the rest out by them, which adds to it.
    const texts = a.text ? off.get(a.text.table)! : 0;
    const columns = 3 + (texts > 0.5 ? 4 * texts : 0);
    for (const k of ["x", "width"] as const) expect(Math.abs(b[k] - a[k]), `${a.name}: ${k}`).toBeLessThan(columns);
    for (const k of ["y", "height"] as const) expect(Math.abs(b[k] - a[k]), `${a.name}: ${k}`).toBeLessThan(3);
  }
}

test("a page laid out at its zoom looks as it does enlarged, and nothing on it is stretched", async ({ page }) => looksTheSame(page));
test("the same from right to left", async ({ browser }) => inLanguage(browser, "ar", looksTheSame));

test("dragging with Space or the middle button moves the page, not its visuals", async ({ page }) => {
  await fresh(page);
  await zoom(page, "150%");
  const before = JSON.stringify((await mine(page)).visuals);
  const box = async () => (await paper(page).boundingBox())!;
  const spot = await pixel(page, 700, 480);
  const start = await box();
  await page.mouse.move(spot.x, spot.y);
  await page.keyboard.down("Space");
  await expect(scroller(page)).toHaveAttribute("data-pan", "ready");
  await drag(page, spot, { x: -120, y: -70 });
  await page.keyboard.up("Space");
  await expect(scroller(page)).not.toHaveAttribute("data-pan", /.*/);
  const moved = await box();
  expect(moved.x - start.x).toBeCloseTo(-120, 0);
  expect(moved.y - start.y).toBeCloseTo(-70, 0);
  await page.mouse.move(spot.x, spot.y);
  await page.mouse.down({ button: "middle" });
  await page.mouse.move(spot.x + 90, spot.y + 40, { steps: 5 });
  await page.mouse.up({ button: "middle" });
  const back = await box();
  expect(back.x - moved.x).toBeCloseTo(90, 0);
  expect(back.y - moved.y).toBeCloseTo(40, 0);
  await expect(page.locator('[data-testid="visual"][aria-selected="true"]')).toHaveCount(0);

  // A page that fits can be taken hold of as well: its size stays.
  await page.keyboard.press("Control+9");
  const s = await scaleOf(page);
  const fit = await box();
  const c = { x: fit.x + fit.width / 2, y: fit.y + fit.height / 2 };
  await page.mouse.move(c.x, c.y);
  await page.keyboard.down("Space");
  await drag(page, c, { x: 100, y: 60 });
  await page.keyboard.up("Space");
  expect(await scaleOf(page)).toBeCloseTo(s);
  expect((await box()).x - fit.x).toBeCloseTo(100, -0.5);
  expect(JSON.stringify((await mine(page)).visuals)).toBe(before);
  // Typed in a text field, a space is a space.
  await page.getByRole("textbox", { name: "Search visuals" }).fill("a");
  await page.keyboard.press("Space");
  await expect(page.getByRole("textbox", { name: "Search visuals" })).toHaveValue("a ");
});

test("right-click menus on a visual and the canvas, by mouse and by keyboard", async ({ page }) => {
  await fresh(page);
  await visual(page, 0).click({ button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu).toBeVisible();
  await expect(visual(page, 0)).toHaveAttribute("aria-selected", "true");
  for (const name of ["Cut", "Copy", "Paste", "Duplicate", "Delete", "Copy formatting", "Bring to front", "Send to back"]) await expect(menu.getByRole("menuitem", { name, exact: false }).first()).toBeEnabled();
  await expect(menu.getByRole("menuitem", { name: "Paste formatting" })).toBeDisabled();
  // A shape has no data.
  await expect(menu.getByRole("menuitem", { name: "Export data" })).toHaveCount(0);
  await menu.getByRole("menuitem", { name: "Duplicate" }).click();
  await expect.poll(async () => (await mine(page)).visuals.length).toBe(4);
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await mine(page)).visuals.length).toBe(3);

  // The keyboard follows a click: the menu and Delete are the visual's, not the page's.
  await page.getByRole("tab", { name: NAME, exact: true }).focus();
  await visual(page, 0).click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Shift+F10");
  await expect(menu.getByRole("menuitem", { name: "Bring to front" })).toBeVisible();
  await page.keyboard.press("Escape");

  // By keyboard, zoomed: the menu is on the visual and as large as ever.
  await visual(page, 2).click({ position: { x: 5, y: 5 } });
  await zoom(page, "50%");
  await visual(page, 2).focus();
  await page.keyboard.press("Shift+F10");
  await expect(menu).toBeVisible();
  const m = (await menu.boundingBox())!;
  const v = (await visual(page, 2).boundingBox())!;
  expect(m.x).toBeGreaterThanOrEqual(v.x);
  expect(m.x).toBeLessThan(v.x + v.width);
  expect(m.width).toBeLessThan(420);
  expect((await menu.getByRole("menuitem").first().boundingBox())!.height).toBeGreaterThan(24);
  await expect(menu.getByRole("menuitem").first()).toBeFocused();
  // Up from the first is the last.
  await page.keyboard.press("ArrowUp");
  await expect(menu.getByRole("menuitem", { name: "Export data" })).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(menu.getByRole("menuitem", { name: "Show SQL" })).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Show as a table" })).toBeVisible();
  await page.getByRole("button", { name: "Back to report" }).click();

  // On nothing: the canvas's own, with the Menu key.
  await page.keyboard.press("Escape");
  await scroller(page).focus();
  await page.keyboard.press("ContextMenu");
  await expect(page.getByRole("menu", { name: "Canvas" })).toBeVisible();
  await menu.getByRole("menuitem", { name: "Actual size" }).click();
  await expect(percent(page)).toHaveText("100%");
  await scroller(page).focus();
  await page.keyboard.press("Shift+F10");
  await menu.getByRole("menuitem", { name: "Select all visuals" }).click();
  await expect(page.locator('[data-testid="visual"][aria-selected="true"]')).toHaveCount(3);
  // The frame round several is over them: its menu is theirs.
  await page.keyboard.press("Shift+F10");
  await menu.getByRole("menuitem", { name: /^Delete/ }).click();
  await expect.poll(async () => (await mine(page)).visuals.length).toBe(0);
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await mine(page)).visuals.length).toBe(3);
});

test("page tabs: a menu, moved by drag and by keyboard, and undone", async ({ page }) => {
  await fresh(page);
  const names = async () => (await pages(page)).map((p) => p.name);
  const before = await names();
  const n = before.length;
  const tab = page.getByRole("tab", { name: NAME, exact: true });

  // Dragged to the front, with a line where it would land.
  const box = (await tab.boundingBox())!;
  const first = (await page.locator(".page-tab").first().boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(first.x + 6, box.y + box.height / 2, { steps: 8 });
  await expect(page.locator(".page-tab").first()).toHaveClass(/is-drop-before/);
  await page.mouse.up();
  await expect.poll(names).toEqual([NAME, ...before.slice(0, n - 1)]);
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Control+z");
  await expect.poll(names).toEqual(before);
  // Escape lets go of it.
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(first.x + 6, box.y + box.height / 2, { steps: 4 });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  expect(await names()).toEqual(before);

  // By keyboard, keeping the keyboard on the tab.
  await tab.focus();
  await page.keyboard.press("Alt+ArrowLeft");
  await expect.poll(async () => (await names()).indexOf(NAME)).toBe(n - 2);
  await expect(tab).toBeFocused();
  await expect(page.locator(".page-tabs [role=status]")).toHaveText(`${NAME} is now page ${n - 1} of ${n}`);
  await page.keyboard.press("Alt+ArrowRight");
  await expect.poll(names).toEqual(before);

  // Its menu, by keyboard.
  await expect(tab).toBeFocused();
  await page.keyboard.press("Shift+F10");
  const menu = page.getByRole("menu", { name: NAME });
  await expect(menu).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Move later" })).toBeDisabled();
  await menu.getByRole("menuitemcheckbox", { name: "Hide page" }).click();
  await expect.poll(async () => (await mine(page)).hidden).toBe(true);
  await tab.click({ button: "right" });
  await expect(menu.getByRole("menuitemcheckbox", { name: "Hide page" })).toHaveAttribute("aria-checked", "true");
  await menu.getByRole("menuitem", { name: "Move earlier" }).click();
  await expect.poll(async () => (await names()).indexOf(NAME)).toBe(n - 2);
  await tab.click({ button: "right" });
  await menu.getByRole("menuitem", { name: "Rename" }).click();
  await expect(page.locator(".page-tab-input")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(tab).toBeVisible();
  // The menu of another tab shows its page first: it is about that one.
  await page.locator(".page-tab").nth(1).getByRole("tab").click({ button: "right" });
  await expect(page.locator(".page-tab").nth(1).getByRole("tab")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Escape");
});

async function inLanguage(browser: Browser, locale: string, run: (page: Page) => Promise<void>) {
  const context = await browser.newContext({ locale, userAgent: UA, viewport: { width: 1500, height: 900 } });
  const page = await context.newPage();
  try {
    await run(page);
  } finally {
    await away(page).catch(() => {});
    await context.close();
  }
}

test("right to left: zoom, pan, page tabs and the picker's arrows", async ({ browser }) => {
  await inLanguage(browser, "ar", async (page) => {
    await fresh(page);
    await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
    const spot = await pixel(page, 1000, 300);
    const held = await onPage(page, spot.x, spot.y);
    await page.mouse.move(spot.x, spot.y);
    await page.keyboard.down("Control");
    for (let i = 0; i < 5; i++) await page.mouse.wheel(0, -100);
    await page.keyboard.up("Control");
    const p = await onPage(page, spot.x, spot.y);
    const s = await scaleOf(page);
    expect(s).toBeGreaterThan(1.5);
    expect(Math.hypot(p.x - held.x, p.y - held.y) * s).toBeLessThan(1.5);
    const was = (await paper(page).boundingBox())!;
    await page.mouse.down({ button: "middle" });
    await page.mouse.move(spot.x + 80, spot.y + 30, { steps: 4 });
    await page.mouse.up({ button: "middle" });
    expect((await paper(page).boundingBox())!.x - was.x).toBeCloseTo(80, 0);
    // The control is at the end of the row: the left.
    const row = (await page.locator(".page-tabs").boundingBox())!;
    expect((await page.locator(".zoom-control").boundingBox())!.x - row.x).toBeLessThan(20);

    // The last tab is the leftmost; the arrow to the right moves it earlier.
    const names = async () => (await pages(page)).map((x) => x.name);
    const before = await names();
    const tab = page.getByRole("tab", { name: NAME, exact: true });
    await tab.focus();
    await page.keyboard.press("Alt+ArrowRight");
    await expect.poll(async () => (await names()).indexOf(NAME)).toBe(before.length - 2);
    await expect(tab).toBeFocused();
    const box = (await tab.boundingBox())!;
    const first = (await page.locator(".page-tab").first().boundingBox())!;
    await drag(page, { x: box.x + box.width / 2, y: box.y + box.height / 2 }, { x: first.x + first.width - 6 - (box.x + box.width / 2), y: 0 });
    await expect.poll(async () => (await names()).indexOf(NAME)).toBe(0);
  });
});

test("the colour picker: theme shades, hex, recent ones, the default, and a contrast warning", async ({ page }) => {
  await fresh(page);
  await visual(page, 2).click({ position: { x: 5, y: 5 } });
  await page.getByRole("tab", { name: "Format" }).click();
  const section = page.locator(".format-section", { has: page.locator(".format-title", { hasText: /^Title$/ }) });
  if ((await section.locator(".format-title").getAttribute("aria-expanded")) !== "true") await section.locator(".format-title").click();
  const color = async () => ((await mine(page)).visuals[2]!.objects?.title?.color as string | undefined) ?? "";
  const field = section.getByRole("button", { name: /^Text color: / });
  await expect(field).toHaveAccessibleName("Text color: Theme default");

  // By keyboard: down into the shades of the first data colour, and one is chosen.
  await field.focus();
  await page.keyboard.press("Enter");
  const picker = page.getByRole("dialog", { name: "Text color" });
  await expect(picker.getByRole("button", { name: "Theme default" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await expect(picker.getByRole("radio", { name: "Color 1", exact: true })).toBeFocused();
  for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowDown");
  const dark = picker.getByRole("radio", { name: "Color 1, 50% darker" });
  await expect(dark).toBeFocused();
  const hex = /\((#[0-9A-F]{6})\)/.exec((await dark.getAttribute("title"))!)![1]!;
  await page.keyboard.press("Enter");
  await expect(picker).toBeHidden();
  await expect.poll(color).toBe(hex);
  await expect(field).toBeFocused();

  // By hex; what isn't one is said so.
  await field.click();
  const entry = picker.getByRole("textbox", { name: "Hex color" });
  await entry.fill("#12345");
  await page.keyboard.press("Enter");
  await expect(entry).toHaveAttribute("aria-invalid", "true");
  await entry.fill("7a1fa2");
  await page.keyboard.press("Enter");
  await expect.poll(color).toBe("#7A1FA2");

  // By eye, with the arrow keys: one change for a run of presses.
  await field.click();
  const undo = page.locator(".topbar").getByRole("button", { name: /^Undo/ });
  await picker.getByRole("slider", { name: "Hue" }).focus();
  for (let i = 0; i < 30; i++) await page.keyboard.press("ArrowRight");
  await expect.poll(color).not.toBe("#7A1FA2");
  await page.keyboard.press("Escape");
  await expect(picker).toBeHidden();
  await undo.click();
  await expect.poll(color).toBe("#7A1FA2");

  // The colours used are offered again.
  await field.click();
  await picker.getByRole("radiogroup", { name: "Recent colors" }).getByRole("radio", { name: "#7A1FA2" }).click();
  await expect(picker).toBeHidden();

  // Hard to read on the visual's background; not on a dark one.
  await expect(section.locator(".color-warning")).toHaveCount(0);
  const surface = await visual(page, 2).evaluate((el) => getComputedStyle(el).backgroundColor);
  const light = surface.match(/\d+/g)!.slice(0, 3).map((v) => Math.min(255, Math.max(0, Number(v) + (Number(v) > 128 ? -20 : 20))));
  await pickColor(page, section, "Text color", `#${light.map((v) => v.toString(16).padStart(2, "0")).join("")}`);
  await expect(section.locator(".color-warning")).toContainText("Hard to read on its background: contrast 1.");
  if (shots) await page.screenshot({ path: `${shots}/design-contrast.png` });

  // Back to the theme's.
  await field.click();
  await picker.getByRole("button", { name: "Theme default" }).click();
  await expect.poll(color).toBe("");
  await expect(section.locator(".color-warning")).toHaveCount(0);
});
