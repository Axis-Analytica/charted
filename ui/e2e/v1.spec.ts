import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;

async function openSample(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  // Another spec may have left a different project open.
  if (!(await explore.isVisible()) && !(await page.locator(".topbar").textContent())?.includes("Harbor & Pine")) {
    await page.getByRole("button", { name: "File" }).click();
    await page.getByRole("menuitem", { name: "Close project" }).click();
    await expect(explore).toBeVisible();
  }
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

async function shot(page: Page, name: string) {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
}

const fieldsPane = (page: Page) => page.locator(".fields-pane");
const visuals = (page: Page) => page.getByTestId("visual");

async function expandTable(page: Page, table: string) {
  const btn = fieldsPane(page).locator(".field-table-btn", { hasText: new RegExp(`^${table}$`) });
  if ((await btn.locator("xpath=ancestor::li[1]").getAttribute("aria-expanded")) !== "true") await btn.click();
}

function fieldRow(page: Page, table: string, field: string) {
  const tableItem = fieldsPane(page).locator("li[role=treeitem]", { has: page.locator(".field-table-btn", { hasText: new RegExp(`^${table}$`) }) });
  return tableItem.locator(".field-row", { has: page.locator(".field-name", { hasText: new RegExp(`^${field}$`) }) });
}

async function tick(page: Page, table: string, field: string) {
  await expandTable(page, table);
  await fieldRow(page, table, field).locator("input").click();
}

async function addVisual(page: Page, label: string, at: { x: number; y: number }): Promise<Locator> {
  const pageBox = (await page.getByTestId("report-page").boundingBox())!;
  const scale = pageBox.width / 1280;
  await page.mouse.click(pageBox.x + at.x * scale, pageBox.y + at.y * scale);
  const before = await visuals(page).count();
  await page.locator(".viz-gallery").getByRole("button", { name: label, exact: true }).click();
  await expect(visuals(page)).toHaveCount(before + 1);
  return visuals(page).nth(before);
}

async function dropInWell(page: Page, table: string, field: string, role: string) {
  await expandTable(page, table);
  await fieldRow(page, table, field).dragTo(page.locator(`.well[data-role="${role}"] .well-empty`));
  await expect(page.locator(`.well[data-role="${role}"] .chip-name`, { hasText: field }).first()).toBeVisible();
}

test.setTimeout(240_000);
test.use({ actionTimeout: 15_000 });

// How long a slicer of thousands of values may take to settle. Measured on Linux (4
// cores, a debug core, Vite's development build): 5,000 values draw in 0.5 to 0.65 s, a
// search over them in 0.3 s, and choosing or clearing 4,500 of them in 0.2 to 0.5 s.
// CI's macOS and Windows machines are 2 to 4 times slower, and busier. This was 30 s
// when the list drew every row (4 to 13 s here).
const SLICER_WAIT = 10_000;

test("search visuals and slicers, and the Fields pane's menu: quick measures, rename, hide, delete", async ({ page }) => {
  test.setTimeout(120_000);
  await openSample(page);
  await newPage(page, "Search");

  // Visuals: type to find one, Enter adds it.
  await page.getByTestId("report-page").click({ position: { x: 600, y: 400 } });
  const search = page.getByRole("textbox", { name: "Search visuals" });
  await search.fill("doughnut");
  await expect(page.locator(".viz-gallery .viz-type")).toHaveCount(1);
  await expect(page.locator(".viz-gallery").getByRole("button", { name: "Donut chart" })).toBeVisible();
  await search.press("Enter");
  await expect(visuals(page)).toHaveCount(1);
  await expect(search).toHaveValue("");
  await search.fill("zzz");
  await expect(page.locator(".viz-none")).toContainText("No visual matches");
  await search.press("Escape");
  await expect(page.locator(".viz-gallery .viz-type").first()).toBeVisible();

  // A slicer of every order number lists 5,000; its search finds any of them.
  const slicer = await addVisual(page, "Slicer", { x: 200, y: 200 });
  await tick(page, "Sales", "OrderNumber");
  const box = slicer.getByRole("textbox", { name: /^Search/ });
  await expect(box).toBeVisible();
  await box.fill("77");
  const items = slicer.locator(".slicer-item[role=option] span");
  await expect(items.first()).toBeVisible();
  await expect.poll(async () => (await items.allTextContents()).every((x) => x.includes("77"))).toBe(true);
  // Wait for the core's answer (and the visual's reload): until then only matches among
  // the first 5,000 are listed.
  await expect(slicer.locator("[data-search-pending]")).toHaveCount(0);
  await expect(slicer).not.toHaveAttribute("data-loading", /.*/, { timeout: SLICER_WAIT });
  await expect.poll(async () => (await items.allTextContents()).every((x) => x.includes("77"))).toBe(true);
  // Only the rows in view are drawn; the list says how many values it holds.
  const list = slicer.getByRole("listbox");
  const found = Number(await list.getAttribute("data-count"));
  expect(found).toBeGreaterThan(1000);
  await slicer.getByText("Select all results").click();
  await expect(list).toHaveAttribute("data-chosen", String(found), { timeout: SLICER_WAIT });
  await expect(slicer.locator(".slicer-item[role=option]:not(.is-on)")).toHaveCount(0);
  await expect(slicer.getByRole("button", { name: "Clear selections" })).toBeVisible();
  await shot(page, "v1-01-slicer-search");
  await box.fill("");
  await expect(slicer.getByText("Select all", { exact: true })).toBeVisible();
  // Done with it: a slicer holding thousands of values makes every later change re-run
  // the page's queries under that filter, which slows the rest of the test a lot.
  await slicer.getByRole("button", { name: "Clear selections" }).click();
  await slicer.hover();
  await slicer.getByRole("button", { name: "More options" }).click();
  await slicer.getByRole("menuitem", { name: "Remove" }).click();
  await expect(page.getByTestId("visual").filter({ has: page.locator(".slicer") })).toHaveCount(0);

  // Right-click a table: a quick measure.
  await expandTable(page, "Sales");
  await fieldsPane(page).locator(".field-table-btn", { hasText: /^Sales$/ }).click({ button: "right" });
  const menu = page.getByRole("menu", { name: "Sales" });
  await expect(menu.getByRole("menuitem", { name: "New measure" })).toBeVisible();
  await shot(page, "v1-02-fields-menu");
  await menu.getByRole("menuitem", { name: "New quick measure…" }).click();
  const dialog = page.getByRole("dialog", { name: "Quick measure" });
  await dialog.getByRole("combobox", { name: "Calculation" }).selectOption({ label: "Year-over-year change %" });
  await dialog.getByRole("combobox", { name: "Value" }).selectOption({ label: "Total Sales" });
  await expect(dialog.locator(".quick-dax")).toContainText("SAMEPERIODLASTYEAR");
  await shot(page, "v1-03-quick-measure");
  // Pressed once only (a second press would add a second measure), once it's ready.
  const add = dialog.getByRole("button", { name: "Add" });
  await expect(add).toBeEnabled();
  await add.click();
  await expect(dialog).toBeHidden({ timeout: 15_000 });
  await expect(fieldRow(page, "Sales", "Total Sales YoY %")).toBeVisible();
  await expect(page.locator(".formula-bar")).toBeVisible();

  // Rename, hide and unhide, delete and undo, from the field's menu.
  await fieldRow(page, "Sales", "Total Sales YoY %").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await page.getByRole("textbox", { name: "New name" }).fill("Sales growth");
  await page.keyboard.press("Enter");
  await expect(fieldRow(page, "Sales", "Sales growth")).toBeVisible();
  await fieldRow(page, "Sales", "Sales growth").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Hide" }).click();
  await expect(fieldRow(page, "Sales", "Sales growth")).toHaveCount(0);
  await fieldsPane(page).locator(".field-table-btn", { hasText: /^Sales$/ }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "View hidden fields" }).click();
  await expect(fieldRow(page, "Sales", "Sales growth")).toHaveClass(/is-hidden/);
  await fieldRow(page, "Sales", "Sales growth").click({ button: "right" });
  await page.getByRole("menuitem", { name: "Unhide" }).click();
  await expect(fieldRow(page, "Sales", "Sales growth")).not.toHaveClass(/is-hidden/);
  // The keyboard opens the menu too.
  await fieldRow(page, "Sales", "Sales growth").focus();
  await page.keyboard.press("Shift+F10");
  await expect(page.getByRole("menu", { name: "Sales growth" })).toBeVisible();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  await expect(fieldRow(page, "Sales", "Sales growth")).toHaveCount(0);
  // A press can be lost while the closing menu hands back focus (seen on Windows):
  // press again until it takes, which the button's own name shows.
  await expect(async () => {
    const undo = page.getByRole("button", { name: "Undo Delete measure" });
    if (await undo.count()) await undo.click({ timeout: 1000 });
    await expect(fieldRow(page, "Sales", "Sales growth")).toBeVisible({ timeout: 1000 });
  }).toPass();

  // New column goes to the Data view with the formula open.
  await fieldsPane(page).locator(".field-table-btn", { hasText: /^Product$/ }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "New column" }).click();
  await expect(page.getByRole("group", { name: "Column formula bar" })).toBeVisible();
});

test("a slicer with thousands of values draws only the rows in view, and still selects, searches and follows the keyboard", async ({ page }) => {
  test.setTimeout(120_000);
  await openSample(page);
  const tabs = page.locator(".page-tab");
  const pages = await tabs.count();
  await newPage(page, "Large slicer");
  const slicer = await addVisual(page, "Slicer", { x: 200, y: 200 });
  await tick(page, "Sales", "OrderNumber");
  const list = slicer.getByRole("listbox");
  const options = slicer.getByRole("option");
  const settled = () => expect(slicer).not.toHaveAttribute("data-loading", /.*/, { timeout: SLICER_WAIT });

  // 5,000 values listed, a screenful drawn.
  await expect(list).toHaveAttribute("data-count", "5000", { timeout: SLICER_WAIT });
  await expect(options.first()).toHaveAttribute("aria-posinset", "1");
  await expect(options.first()).toHaveAttribute("aria-setsize", "5000");
  const rows = await options.count();
  expect(rows).toBeGreaterThan(3);
  expect(rows).toBeLessThan(80);
  // The scrollbar is that of the whole list.
  const rowHeight = await options.first().evaluate((el) => (el as HTMLElement).offsetHeight);
  expect(await list.evaluate((el) => el.scrollHeight)).toBeGreaterThanOrEqual(5000 * rowHeight);

  // Scrolled to the middle: other rows, as few. One picked there stays in view.
  await list.evaluate((el, h) => (el.scrollTop = 2500 * h), rowHeight);
  await expect(slicer.locator('[role=option][aria-posinset="2501"]')).toBeVisible();
  await expect(slicer.locator('[role=option][aria-posinset="1"]')).toHaveCount(0);
  expect(await options.count()).toBeLessThan(80);
  const middle = slicer.locator('[role=option][aria-posinset="2502"]');
  const name = await middle.textContent();
  await middle.click();
  await expect(list).toHaveAttribute("data-chosen", "1", { timeout: SLICER_WAIT });
  await settled();
  await expect(middle).toHaveClass(/is-on/);
  await expect(middle).toHaveText(name!);
  expect(await list.evaluate((el) => el.scrollTop)).toBe(2500 * rowHeight);

  // Shift+click adds the rows from the last one picked.
  await slicer.locator('[role=option][aria-posinset="2505"]').click({ modifiers: ["Shift"] });
  await expect(list).toHaveAttribute("data-chosen", "4", { timeout: SLICER_WAIT });
  await expect(slicer.locator(".slicer-item.is-on")).toHaveCount(4);

  // The keyboard: End goes to the last value and draws it, Space picks it alone.
  await list.focus();
  await page.keyboard.press("End");
  const last = slicer.locator('[role=option][aria-posinset="5000"]');
  await expect(last).toBeVisible();
  await expect(last).toHaveClass(/is-active/);
  await expect(list).toHaveAttribute("aria-activedescendant", (await last.getAttribute("id"))!);
  await page.keyboard.press("Space");
  await expect(list).toHaveAttribute("data-chosen", "1", { timeout: SLICER_WAIT });
  await expect(last).toHaveClass(/is-on/);
  // Home and two rows down; Ctrl+Space adds that row to the choice.
  await page.keyboard.press("Home");
  await expect(slicer.locator('[role=option][aria-posinset="1"]')).toHaveClass(/is-active/);
  expect(await list.evaluate((el) => el.scrollTop)).toBe(0);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  const third = slicer.locator('[role=option][aria-posinset="3"]');
  await expect(third).toHaveClass(/is-active/);
  await page.keyboard.press("ControlOrMeta+Space");
  await expect(list).toHaveAttribute("data-chosen", "2", { timeout: SLICER_WAIT });
  await expect(third).toHaveClass(/is-on/);
  // A page down moves by about a screenful, and the row it lands on is drawn.
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  const active = slicer.locator("[role=option].is-active");
  await expect(active).toBeVisible();
  expect(Number(await active.getAttribute("aria-posinset"))).toBeGreaterThan(8);

  // Search: fewer values, still a screenful drawn, every one a match.
  const box = slicer.getByRole("textbox", { name: /^Search/ });
  await box.fill("77");
  await expect(slicer.locator("[data-search-pending]")).toHaveCount(0);
  await settled();
  await expect.poll(async () => (await options.allTextContents()).every((x) => x.includes("77"))).toBe(true);
  const found = Number(await list.getAttribute("data-count"));
  expect(found).toBeGreaterThan(1000);
  expect(found).toBeLessThan(5000);
  expect(await options.count()).toBeLessThan(80);
  await expect(options.first()).toHaveAttribute("aria-setsize", String(found));

  // Undo all of it: the choice, the slicer, the page.
  await box.fill("");
  await slicer.getByRole("button", { name: "Clear selections" }).click();
  await expect(list).toHaveAttribute("data-chosen", "0", { timeout: SLICER_WAIT });
  await slicer.hover();
  await slicer.getByRole("button", { name: "More options" }).click();
  await slicer.getByRole("menuitem", { name: "Remove" }).click();
  await expect(page.getByTestId("visual")).toHaveCount(0);
  await page.getByRole("tab", { name: "Large slicer" }).focus();
  await page.keyboard.press("Delete");
  await expect(tabs).toHaveCount(pages);
});

const pick = (page: Page, path: string) => page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), path);

test("a Western European, semicolon-separated CSV reads right, and its settings can be changed", async ({ page }) => {
  // Written by an older Windows program: Latin-1 text, semicolons, decimal commas.
  const file = `${tmpdir()}/charted-e2e-prices.csv`;
  writeFileSync(file, Buffer.from("Produit;Prix\nCafé crème;2,50\nThé glacé;1.234,75\n", "latin1"));
  await openSample(page);
  await page.keyboard.press("ControlOrMeta+4");
  await expect(page.locator(".qe")).toBeVisible();
  await pick(page, file);
  await page.getByRole("toolbar", { name: "Transform data" }).getByRole("button", { name: "New source" }).click();
  await page.getByRole("menuitem", { name: "Text/CSV" }).click();
  const body = page.locator(".qe-preview tbody");
  await expect(body.locator("tr").first()).toContainText("Café crème");
  await expect(body.locator("tr").nth(1).locator("td.is-num").last()).toHaveText(/1,234\.75|1234\.75/);
  await shot(page, "v1-04-latin1-csv");
  // The source's settings: a decimal point instead leaves the prices as text.
  await page.locator(".qe-steps li").first().getByRole("button", { name: "Change the source" }).click();
  const dialog = page.getByRole("dialog", { name: "Text/CSV settings" });
  await expect(dialog.getByRole("combobox", { name: "File encoding" })).toHaveValue("latin-1");
  await expect(dialog.getByRole("combobox", { name: "Decimal separator" })).toHaveValue(",");
  await dialog.getByRole("combobox", { name: "Decimal separator" }).selectOption({ label: "Point (1,234.5)" });
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  await page.locator(".qe-steps li").first().getByRole("button", { name: "Change the source" }).click();
  await expect(dialog.getByRole("combobox", { name: "Decimal separator" })).toHaveValue(".");
  await dialog.getByRole("button", { name: "Cancel" }).click();
});
