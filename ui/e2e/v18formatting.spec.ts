import { expect, type Locator, type Page, test } from "@playwright/test";
import { workPage } from "./sample";

// Area charts, and the title, background and border settings imported reports bring.

async function openSample(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
}

async function newPage(page: Page, name: string) {
  const tabs = page.locator(".page-tab");
  const before = await tabs.count();
  await page.getByRole("button", { name: "New page" }).click();
  await expect(tabs).toHaveCount(before + 1);
  const tab = tabs.last().getByRole("tab");
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await tab.dblclick();
  await page.getByRole("textbox", { name: "Page name" }).fill(name);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("tab", { name })).toHaveAttribute("aria-selected", "true");
}

async function expandTable(page: Page, table: string) {
  const btn = fieldsPane(page).locator(".field-table-btn", { hasText: new RegExp(`^${table}$`) });
  if ((await btn.locator("xpath=ancestor::li[1]").getAttribute("aria-expanded")) !== "true") await btn.click();
}

const fieldsPane = (page: Page) => page.locator(".fields-pane");
const visuals = (page: Page) => page.getByTestId("visual");

function fieldRow(page: Page, table: string, field: string) {
  const tableItem = fieldsPane(page).locator("li[role=treeitem]", { has: page.locator(".field-table-btn", { hasText: new RegExp(`^${table}$`) }) });
  return tableItem.locator(".field-row", { has: page.locator(".field-name", { hasText: new RegExp(`^${field}$`) }) });
}

async function tick(page: Page, table: string, field: string) {
  await expandTable(page, table);
  await fieldRow(page, table, field).locator("input").click();
}

/** Adds a visual centred on `at` (page coordinates of a page `width` wide). */
async function addVisual(page: Page, label: string, at: { x: number; y: number }, width = 1280): Promise<Locator> {
  const pageBox = (await page.getByTestId("report-page").boundingBox())!;
  const scale = pageBox.width / width;
  await page.mouse.click(pageBox.x + at.x * scale, pageBox.y + at.y * scale);
  const before = await visuals(page).count();
  await page.locator(".viz-gallery").getByRole("button", { name: label, exact: true }).click();
  await expect(visuals(page)).toHaveCount(before + 1);
  return visuals(page).nth(before);
}

async function formatSection(page: Page, name: string) {
  await page.getByRole("tab", { name: "Format" }).click();
  const section = page.locator(".format-section", { has: page.locator(".format-title", { hasText: new RegExp(`^${name}$`) }) });
  const title = section.locator(".format-title");
  if ((await title.getAttribute("aria-expanded")) !== "true") await title.click();
  return section;
}

const css = (l: Locator, name: string) => l.evaluate((el, n) => getComputedStyle(el).getPropertyValue(n), name);
const pick = (box: Locator, name: string, value: string) =>
  box
    .getByRole("radiogroup", { name, exact: true })
    .getByLabel("Custom color")
    .evaluate((el, v) => {
      const input = el as HTMLInputElement;
      input.value = v;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }, value);

type Series = { type: string; stack?: string; areaStyle?: { opacity?: number }; data: ({ value: number | null } | number | null)[] };
const series = (visual: Locator) =>
  visual.locator(".cartesian").first().evaluate((el) => ((el as unknown as { chart?: { getOption(): { series: Series[] } } }).chart?.getOption().series ?? []) as Series[]);

test.setTimeout(180_000);
test.use({ actionTimeout: 15_000 });

test("area charts, and the title, background and border of a visual", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Areas");

  // Area: filled to the axis, series over each other. Stacked: on top of each other.
  for (const [label, x, y, stacked] of [
    ["Area chart", 320, 200, false],
    ["Stacked area chart", 960, 200, true],
    ["100% stacked area chart", 320, 560, true],
  ] as const) {
    const visual = await addVisual(page, label, { x, y });
    await tick(page, "Date", "Year");
    await tick(page, "Sales", "Total Sales");
    await expect.poll(async () => (await series(visual)).length).toBe(1);
    const s = (await series(visual))[0]!;
    expect(s.type).toBe("line");
    expect(s.areaStyle?.opacity).toBeCloseTo(0.4);
    expect(!!s.stack).toBe(stacked);
  }

  // The last one's settings; it stays selected.
  const visual = visuals(page).nth(2);
  const title = visual.locator(".visual-title");
  const titles = await formatSection(page, "Title");
  const plain = await css(title, "color");
  await pick(titles, "Text color", "#aa3366");
  await expect.poll(() => css(title, "color")).toBe("rgb(170, 51, 102)");
  await pick(titles, "Background color", "#eeeecc");
  await expect.poll(() => css(title, "background-color")).toBe("rgb(238, 238, 204)");
  await titles.getByLabel("Bold").click();
  await expect.poll(() => css(title, "font-weight")).toBe("400");
  await titles.getByLabel("Italic").click();
  await expect.poll(() => css(title, "font-style")).toBe("italic");

  const box = await formatSection(page, "Background");
  await pick(box, "Color", "#102030");
  await expect.poll(() => css(visual, "background-color")).toBe("rgb(16, 32, 48)");
  await box.getByLabel("Transparency (%)").fill("50");
  await page.keyboard.press("Enter");
  await expect.poll(() => css(visual, "background-color")).toMatch(/0\.5\)$/);
  await box.getByLabel("Rounded corners (px)").fill("18");
  await page.keyboard.press("Enter");
  await expect.poll(() => css(visual, "border-top-left-radius")).toBe("18px");
  await pick(box, "Border color", "#ff0000");
  await expect.poll(() => css(visual, "--visual-border")).toBe("#FF0000");

  // Each was one change: undo takes them back one at a time.
  const undo = page.getByRole("button", { name: /^Undo/ });
  await undo.click();
  await expect.poll(() => css(visual, "--visual-border")).toBe("");
  await expect.poll(() => css(visual, "border-top-left-radius")).toBe("18px");
  for (let i = 0; i < 7; i++) await undo.click();
  await expect.poll(() => css(title, "color")).toBe(plain);
  await expect.poll(() => css(title, "font-style")).toBe("normal");
  await expect.poll(() => css(visual, "background-color")).not.toMatch(/16, 32, 48/);

  // The area's own setting.
  const area = await formatSection(page, "Area");
  await area.getByLabel("Transparency (%)").fill("20");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await series(visual))[0]?.areaStyle?.opacity).toBeCloseTo(0.8);

  // Leave the sample as it was.
  await page.getByRole("tab", { name: "Areas" }).focus();
  await page.keyboard.press("Delete");
  await expect(page.getByRole("tab", { name: "Areas" })).toHaveCount(0);
});

test("the look of tables, axes, legends, slicers, buttons and pages", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Looks");
  const field = async (section: Locator, label: string, value: string) => {
    const input = section.getByLabel(label, { exact: true });
    await input.fill(value);
    await input.press("Enter");
  };

  // The page itself, with nothing selected.
  await page.getByRole("tab", { name: "Format" }).click();
  const back = page.locator(".format-section", { has: page.locator(".format-title", { hasText: /^Page background$/ }) });
  await back.locator(".format-title").click();
  await pick(back, "Color", "#203040");
  await expect.poll(() => css(page.locator(".page-backdrop").first(), "background-color")).toBe("rgb(32, 48, 64)");

  // A column chart: its axis' range and title, the legend's side, a series' colour.
  const chart = await addVisual(page, "Clustered column chart", { x: 320, y: 180 });
  await tick(page, "Date", "Year");
  await tick(page, "Sales", "Total Sales");
  await expect.poll(async () => (await series(chart)).length).toBe(1);
  type Axis = { min?: number; max?: number; name?: string; axisLabel: { fontSize: number; color: string } };
  const axis = () =>
    chart.locator(".cartesian").evaluate((el) => (el as unknown as { chart: { getOption(): { yAxis: Axis[] } } }).chart.getOption().yAxis[0]!);
  const y = await formatSection(page, "Y-axis");
  await field(y, "Start", "-100");
  await field(y, "End", "123456789");
  await y.getByLabel("Show title").click();
  await field(y, "Title text", "Money");
  await field(y, "Text size", "17");
  await expect.poll(async () => { const a = await axis(); return [a.min, a.max, a.name, a.axisLabel.fontSize]; }).toEqual([-100, 123456789, "Money", 17]);
  // A range that ends before it starts is no range.
  await field(y, "End", "-200");
  await expect.poll(async () => (await axis()).min ?? null).toBeNull();
  const points = page.getByTestId("point-colors");
  await formatSection(page, "Series and point colors");
  await pick(points, "Total Sales", "#aa3366");
  await expect.poll(() => chart.locator(".cartesian").evaluate((el) => JSON.stringify((el as unknown as { chart: { getOption(): unknown } }).chart.getOption() && (el as unknown as { chart: { getOption(): { series: unknown } } }).chart.getOption().series))).toMatch(/#aa3366/i);

  // A table: headers, values and one column's width and units.
  const table = await addVisual(page, "Table", { x: 960, y: 180 });
  await tick(page, "Date", "Year");
  await tick(page, "Sales", "Total Sales");
  await expect(table.locator("tbody tr").first()).toBeVisible();
  const heads = await formatSection(page, "Column headers");
  await pick(heads, "Background color", "#102030");
  await expect.poll(() => css(table.locator("th").first(), "background-color")).toBe("rgb(16, 32, 48)");
  const cells = await formatSection(page, "Values");
  await pick(cells, "Background color, every second row", "#eeeecc");
  await expect.poll(() => css(table.locator("tbody tr").nth(1).locator("td").first(), "background-color")).toBe("rgb(238, 238, 204)");
  await expect.poll(() => css(table.locator("tbody tr").nth(0).locator("td").first(), "background-color")).toBe("rgba(0, 0, 0, 0)");
  await formatSection(page, "Column widths and formats");
  const columns = page.getByTestId("table-columns");
  await columns.locator("select").first().selectOption({ label: "Total Sales" });
  await field(columns, "Width (px)", "180");
  await expect.poll(() => css(table.locator("th").nth(1), "width")).toBe("180px");
  await columns.getByLabel("Display units").selectOption("K");
  await expect(table.locator("tbody tr").first().locator("td").nth(1)).toHaveText(/K$/);
  await page.getByRole("button", { name: /^Undo/ }).click();
  await expect(table.locator("tbody tr").first().locator("td").nth(1)).not.toHaveText(/K$/);

  // A width too small for a number: the column is as wide as its widest number, the
  // larger total too, and the setting stays. Text is cut at its column's width.
  const isWhole = (cell: Locator) => cell.evaluate((el) => el.scrollWidth <= el.clientWidth);
  const totals = await formatSection(page, "Totals");
  await field(totals, "Text size (0: as the values)", "30");
  await formatSection(page, "Column widths and formats");
  await field(columns, "Width (px)", "40");
  const total = table.locator("tfoot td").nth(1);
  await expect(total).toHaveText(/\d{3}$/);
  await expect.poll(() => isWhole(total)).toBe(true);
  expect(parseFloat(await css(total, "width"))).toBeGreaterThan(100);
  expect(await isWhole(table.locator("tbody tr").first().locator("td").nth(1))).toBe(true);
  await expect(columns.getByLabel("Width (px)")).toHaveValue("40");
  await columns.locator("select").first().selectOption({ label: "Year" });
  await field(columns, "Width (px)", "0");
  await expect.poll(() => css(table.locator("tbody tr").first().locator("td").first(), "width")).toBe("0px");

  // The same in a matrix.
  const matrix = await addVisual(page, "Matrix", { x: 960, y: 520 });
  await tick(page, "Date", "Year");
  await tick(page, "Sales", "Total Sales");
  await expect(matrix.locator("tfoot td").first()).toHaveText(/\d/);
  const grid = await formatSection(page, "Grid");
  await grid.getByLabel("Column widths").selectOption("fixed");
  await field(grid, "Column width (px)", "30");
  await expect.poll(() => css(matrix.locator("thead th").nth(1), "max-width")).toBe("30px");
  for (const cell of await matrix.locator("tbody td, tfoot td").all()) expect(await isWhole(cell)).toBe(true);

  // A slicer's values, and a button.
  const slicer = await addVisual(page, "Slicer", { x: 200, y: 540 });
  await tick(page, "Date", "Year");
  await expect(slicer.locator(".slicer-item").first()).toBeVisible();
  const items = await formatSection(page, "Values");
  await pick(items, "Text color", "#aa3366");
  await expect.poll(() => css(slicer.locator(".slicer-item").first(), "color")).toBe("rgb(170, 51, 102)");
  const button = await addVisual(page, "Button", { x: 700, y: 540 });
  const looks = await formatSection(page, "Button");
  await pick(looks, "Fill", "#aa3366");
  await expect.poll(() => css(button.locator(".action-button"), "background-color")).toBe("rgb(170, 51, 102)");

  await page.getByRole("tab", { name: "Looks" }).focus();
  await page.keyboard.press("Delete");
  await expect(page.getByRole("tab", { name: "Looks" })).toHaveCount(0);
});

test("text shrinks to fit its box, and subtitles and slicer tiles", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Fits");
  const field = async (section: Locator, label: string, value: string) => {
    const input = section.getByLabel(label, { exact: true });
    await input.fill(value);
    await input.press("Enter");
  };

  // A text box: a charted one keeps its size, until told to fit.
  const box = await addVisual(page, "Text box", { x: 300, y: 120 });
  const text = box.locator(".textbox");
  const section = await formatSection(page, "Text");
  await section.getByLabel("Text", { exact: true }).fill("Active employees and separations");
  await page.keyboard.press("Tab");
  await field(section, "Text size", "28");
  await expect.poll(() => css(text, "font-size")).toBe("28px");
  await section.getByLabel("Shrink text that doesn't fit").click();
  await expect(text).toHaveAttribute("data-fit", "smaller");
  const smaller = parseFloat(await css(text, "font-size"));
  expect(smaller).toBeLessThan(28);
  expect(smaller).toBeGreaterThanOrEqual(28 * 0.6);
  expect(await text.evaluate((el) => el.scrollWidth <= el.clientWidth + 1 && el.scrollHeight <= el.clientHeight + 9)).toBe(true);
  // The setting is what it was. Text with no hope of fitting scrolls.
  await expect(section.getByLabel("Text size", { exact: true })).toHaveValue("28");
  await field(section, "Text size", "90");
  await expect(text).toHaveAttribute("data-fit", "cut");
  await expect.poll(() => css(text, "overflow-y")).toBe("auto");
  await section.getByLabel("Shrink text that doesn't fit").click();
  await expect.poll(() => css(text, "font-size")).toBe("90px");
  await expect.poll(() => css(text, "overflow-y")).toBe("hidden");

  // A card's number is never cut in the middle.
  const card = await addVisual(page, "Card", { x: 700, y: 140 });
  await tick(page, "Sales", "Total Sales");
  const value = card.locator(".card-value");
  await expect(value).toBeVisible();
  const callout = await formatSection(page, "Callout value");
  await callout.getByLabel("Display units").selectOption("none");
  await field(callout, "Text size", "96");
  await expect(value).toHaveAttribute("data-fit", "smaller");
  expect(await value.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true);
  const titles = await formatSection(page, "Title");
  await field(titles, "Subtitle", "All years");
  await expect(card.locator(".visual-subtitle")).toHaveCount(0);
  await titles.getByLabel("Show subtitle").click();
  await expect(card.locator(".visual-subtitle")).toHaveText("All years");

  // A button's word is drawn smaller rather than broken over two lines.
  const button = await addVisual(page, "Button", { x: 1000, y: 500 });
  const label = button.locator(".action-button span");
  const looks = await formatSection(page, "Button");
  await field(looks, "Text", "Internationalisation");
  const width = await button.locator(".action-button").evaluate((el) => el.clientWidth);
  await field(looks, "Text size", String(Math.round(width / 9)));
  await expect(label).toHaveAttribute("data-fit", "smaller");
  await expect.poll(() => label.evaluate((el) => Math.round(el.clientHeight / (parseFloat(getComputedStyle(el).fontSize) * 1.2)))).toBe(1);

  // A slicer as tiles: a click chooses one, and again takes it back.
  const slicer = await addVisual(page, "Slicer", { x: 300, y: 500 });
  await tick(page, "Date", "Year");
  const how = await formatSection(page, "Slicer settings");
  await how.getByLabel("Style").selectOption("tiles");
  const tiles = slicer.locator(".slicer-item");
  await expect(tiles.first()).toBeVisible();
  await expect(slicer.locator(".slicer-search")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await tiles.first().click();
  await expect(tiles.first()).toHaveAttribute("aria-selected", "true");
  await tiles.first().click();
  await expect(tiles.first()).toHaveAttribute("aria-selected", "false");

  await page.getByRole("tab", { name: "Fits" }).focus();
  await page.keyboard.press("Delete");
  await expect(page.getByRole("tab", { name: "Fits" })).toHaveCount(0);
});
