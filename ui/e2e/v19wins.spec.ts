// Launch stage 19's small wins: exporting a visual's data, dragging the columns of tables
// and matrices, and Show SQL.
import { existsSync, mkdirSync, readFileSync, readdirSync } from "node:fs";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { coreRpc, reportTool, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const tmp = process.env.CHARTED_E2E_TMP!;
const shot = async (page: Page, name: string) => void (shots && (await page.screenshot({ path: `${shots}/${name}.png` })));

type Table = { id: string; name: string; columns: { id: string; name: string }[]; measures: { id: string; name: string }[] };
type Field = { field: { kind: string; table: string; column?: string; measure?: string } };
type Visual = { id: string; visualType: string; roles: Record<string, Field[]>; objects?: { columnFormats?: Record<string, { width?: number }> } };
type State = { project: { model: { tables: Table[]; report: { pages: { id: string; name: string; visuals: Visual[] }[] } } } };
const state = async (page: Page) => (await coreRpc(page, { type: "state" })) as State;

const NAME = "Small wins";
const MEASURE = "e2e-share";
const FORMULA = `VAR Mine = [Total Sales]
VAR Everything = CALCULATE ( [Total Sales], ALLSELECTED ( Product[Category] ) )
VAR Shown = VALUES ( Product[Category] )
VAR EachOne = SUMX ( Shown, VAR One = [Total Sales] RETURN One )
RETURN DIVIDE ( Mine, Everything )`;

const mine = async (page: Page) => (await state(page)).project.model.report.pages.find((p) => p.name === NAME);
const visual = (page: Page, type: string) => page.getByTestId("report-page").first().locator(`[data-type="${type}"]`);
const widths = async (page: Page, type: string) => {
  const v = (await mine(page))!.visuals.find((x) => x.visualType === type)!;
  // In the order of the visual's fields.
  const key = (f: Field["field"]) => (f.kind === "column" ? `c:${f.table}:${f.column}|` : `m:${f.table}:${f.measure}|`);
  const fields = ["rows", "columns", "values"].flatMap((r) => v.roles[r] ?? []).map((p) => key(p.field));
  return Object.fromEntries(fields.flatMap((k) => (v.objects?.columnFormats?.[k] ? [[k, v.objects.columnFormats[k]!.width]] : [])));
};

async function open(page: Page) {
  await page.goto("/");
  const explore = page.locator(".welcome-sample .btn");
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 60_000 });
  await workPage(page);
}

const column = (t: Table, name: string) => ({ field: { kind: "column", table: t.id, column: t.columns.find((c) => c.name === name)!.id }, aggregation: null, displayName: null });

/** A page of the test's own with a table, a matrix and a measure with variables. */
async function fresh(page: Page) {
  await open(page);
  const { tables } = (await state(page)).project.model;
  const table = (n: string) => tables.find((t) => t.name === n)!;
  const [sales, product, store, date] = ["Sales", "Product", "Store", "Date"].map(table) as [Table, Table, Table, Table];
  const measure = (id: string) => ({ field: { kind: "measure", table: sales.id, measure: id }, aggregation: null, displayName: null });
  const total = measure(sales.measures.find((m) => m.name === "Total Sales")!.id);
  const id = "e2e-wins";
  const base = { filters: [], sort: null, objects: {} };
  await coreRpc(page, {
    type: "commit",
    label: "Set up",
    changes: [
      { op: "addMeasure", table: sales.id, measure: { id: MEASURE, name: "Share of sales", expression: FORMULA, language: "Dax", description: null, formatString: "0.0%", displayFolder: null, hidden: true }, index: null },
      { op: "addPage", page: { id, name: NAME, visuals: [] }, index: null },
      { op: "addVisual", page: id, index: null, visual: { ...base, id: `${id}-t`, visualType: "table", position: { x: 40, y: 40, width: 560, height: 300, z: 1 }, roles: { columns: [column(product, "Category"), column(store, "Region"), total] } } },
      { op: "addVisual", page: id, index: null, visual: { ...base, id: `${id}-m`, visualType: "matrix", position: { x: 40, y: 380, width: 900, height: 300, z: 2 }, roles: { rows: [column(product, "Category"), column(store, "Region")], columns: [column(date, "Year")], values: [measure(MEASURE)] } } },
    ],
  });
  await open(page);
  await page.getByRole("tab", { name: NAME, exact: true }).click();
  await expect(visual(page, "table").locator("tbody tr").first()).toBeVisible();
  await expect(visual(page, "matrix").locator("tbody tr").first()).toBeVisible();
}

async function away(page: Page) {
  const { tables } = (await state(page)).project.model;
  const p = await mine(page);
  const home = tables.find((t) => t.measures.some((m) => m.id === MEASURE));
  await coreRpc(page, { type: "commit", label: "Clear up", changes: [...(p ? [{ op: "removePage", page: p.id }] : []), ...(home ? [{ op: "removeMeasure", table: home.id, measure: MEASURE }] : [])] });
}

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000, viewport: { width: 1700, height: 960 } });
test.afterEach(async ({ page }) => {
  if (page.url().startsWith("http")) await away(page).catch(() => {});
});

const size = (l: Locator) => l.evaluate((el) => (el as HTMLElement).offsetWidth);

async function dragEdge(page: Page, edge: Locator, dx: number) {
  await edge.scrollIntoViewIfNeeded();
  const b = (await edge.boundingBox())!;
  const [x, y] = [Math.round(b.x + b.width / 2), Math.round(b.y + b.height / 2)];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx / 2, y, { steps: 3 });
  await page.mouse.move(x + dx, y, { steps: 3 });
}

const zoomTo = async (page: Page, item: string) => {
  if (item === "Actual size") {
    await page.keyboard.press("Control+0");
    return expect(page.locator(".zoom-percent").first()).toHaveText("100%");
  }
  await page.locator(".zoom-percent").first().click();
  await page.getByRole("menuitemcheckbox", { name: item, exact: true }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
};

test("a table's columns are dragged, fitted and undone, at any zoom and right to left", async ({ page }) => {
  await fresh(page);
  const table = visual(page, "table");
  const heads = table.locator("thead th");
  const edge = (i: number) => heads.nth(i).getByRole("separator");
  const undo = () => page.keyboard.press("Control+z");
  const paper = page.getByTestId("report-page").first();
  for (const [zoom, dir] of [
    ["Actual size", "ltr"],
    ["50%", "ltr"],
    ["200%", "ltr"],
    ["Actual size", "rtl"],
  ] as const) {
    await zoomTo(page, zoom);
    await page.evaluate((d) => void (document.documentElement.dir = d), dir);
    await heads.nth(0).scrollIntoViewIfNeeded();
    const scale = await paper.evaluate((el) => el.getBoundingClientRect().width / (el as HTMLElement).offsetWidth);
    const before = await Promise.all([0, 1, 2].map((i) => size(heads.nth(i))));
    await dragEdge(page, edge(0), Math.round(40 * scale) * (dir === "rtl" ? -1 : 1));
    // It follows the pointer, and the columns beside it keep their widths.
    await expect.poll(() => size(heads.nth(0)), `${zoom} ${dir}`).toBe(before[0]! + 40);
    expect(await size(heads.nth(1))).toBe(before[1]);
    expect(Object.keys(await widths(page, "table"))).toHaveLength(0);
    if (zoom === "Actual size" && dir === "ltr") await shot(page, "widths-dragging");
    await page.mouse.up();
    await expect.poll(async () => Object.values(await widths(page, "table"))).toEqual([before[0]! + 40, before[1], before[2]]);
    expect(await Promise.all([0, 1, 2].map((i) => size(heads.nth(i))))).toEqual([before[0]! + 40, before[1], before[2]]);
    // The visual stayed where it was, and one Undo takes it back.
    await undo();
    await expect.poll(async () => Object.keys(await widths(page, "table"))).toHaveLength(0);
    await expect.poll(() => size(heads.nth(0))).toBe(before[0]);
  }
  await page.evaluate(() => void (document.documentElement.dir = "ltr"));

  // Escape in the middle changes nothing.
  const before = await size(heads.nth(0));
  await dragEdge(page, edge(0), 60);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  expect(await size(heads.nth(0))).toBe(before);
  expect(Object.keys(await widths(page, "table"))).toHaveLength(0);

  // A number is never cut: its column stops at the widest one.
  await dragEdge(page, edge(2), -400);
  await page.mouse.up();
  await expect.poll(async () => Object.keys(await widths(page, "table"))).toHaveLength(3);
  const cut = await table.locator("tbody td:nth-child(3)").evaluateAll((all) => all.filter((c) => c.scrollWidth > c.clientWidth).length);
  expect(cut).toBe(0);
  const saved = Object.values(await widths(page, "table"))[2];
  expect(saved).toBe(await size(heads.nth(2)));

  // Text can be cut, and a double-click fits it again.
  await dragEdge(page, edge(0), -400);
  await page.mouse.up();
  await expect.poll(() => size(heads.nth(0))).toBe(24);
  await edge(0).dblclick();
  await expect.poll(() => size(heads.nth(0))).toBeGreaterThan(40);
  const over = await table.locator("tbody td:nth-child(1), thead th:nth-child(1)").evaluateAll((all) => all.filter((c) => c.scrollWidth > c.clientWidth).length);
  expect(over).toBe(0);

  // By keyboard: a run of keys is one step, and the visual stays put.
  const place = await table.boundingBox();
  const fitted = await size(heads.nth(0));
  await table.locator("tbody td").first().click();
  await edge(0).focus();
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("ArrowLeft");
  await expect.poll(async () => Object.values(await widths(page, "table"))[0]).toBe(fitted + 15);
  expect(await table.boundingBox()).toEqual(place);
  await undo();
  await expect.poll(async () => Object.values(await widths(page, "table"))[0]).toBe(fitted);
});

test("a second change to a width counts from the first, even before the core has answered", async ({ page }) => {
  // The core's answers come half a second late.
  let slow = 0;
  await page.routeWebSocket(/./, (ws) => {
    const server = ws.connectToServer();
    ws.onMessage((m) => server.send(m));
    server.onMessage((m) => void (slow ? setTimeout(() => ws.send(m), slow) : ws.send(m)));
  });
  await fresh(page);
  await zoomTo(page, "Actual size");
  const heads = visual(page, "table").locator("thead th");
  const edge = (i: number) => heads.nth(i).getByRole("separator");
  await edge(0).dblclick();
  await expect.poll(async () => Object.keys(await widths(page, "table"))).toHaveLength(3);
  await expect(edge(0)).toHaveAttribute("aria-valuenow", /./);
  const fitted = await size(heads.nth(0));
  slow = 500;
  await dragEdge(page, edge(0), 60);
  await page.mouse.up();
  await edge(0).dblclick();
  // Never the old width in between, and the fit is what stays.
  await page.waitForTimeout(2000);
  expect(await size(heads.nth(0))).toBe(fitted);
  slow = 0;
  expect(Object.values(await widths(page, "table"))[0]).toBe(fitted);
  // Two columns, one straight after the other.
  const other = await size(heads.nth(1));
  slow = 500;
  await dragEdge(page, edge(0), 30);
  await page.mouse.up();
  await dragEdge(page, edge(1), 20);
  expect(await size(heads.nth(0))).toBe(fitted + 30);
  await page.mouse.up();
  await page.waitForTimeout(2000);
  slow = 0;
  expect(Object.values(await widths(page, "table")).slice(0, 2)).toEqual([fitted + 30, other + 20]);
});

test("a matrix keeps one width per value, and one for its row headers", async ({ page }) => {
  await fresh(page);
  const matrix = visual(page, "matrix");
  const years = matrix.locator('thead [data-col="0"]');
  await zoomTo(page, "Actual size");
  const n = await years.count();
  expect(n).toBeGreaterThan(3);
  await dragEdge(page, years.nth(1).getByRole("separator"), 30);
  await page.mouse.up();
  await expect.poll(async () => Object.keys(await widths(page, "matrix"))).toHaveLength(2);
  const all = await Promise.all([...Array(n).keys()].map((i) => size(years.nth(i))));
  expect(new Set(all).size, String(all)).toBe(1);
  const corner = matrix.locator(".matrix-corner");
  const was = await size(corner);
  await dragEdge(page, corner.getByRole("separator"), 50);
  await page.mouse.up();
  await expect.poll(() => size(corner)).toBe(was + 50);
  // Kept with the report.
  await open(page);
  await page.getByRole("tab", { name: NAME, exact: true }).click();
  await expect.poll(() => size(corner)).toBe(was + 50);
  expect(await size(years.first())).toBe(all[0]);
  await shot(page, "widths-matrix");
  // Nothing to drag in the reading view.
  await reportTool(page, "Reading view", "Reading view");
  await expect(matrix.getByRole("separator")).toHaveCount(0);
});

test("a visual's data is exported as CSV, Excel and Parquet", async ({ page }) => {
  await fresh(page);
  const dir = `${tmp}/wins`;
  mkdirSync(dir, { recursive: true });
  const table = visual(page, "table");
  const rows = await table.locator("tbody tr").count();
  for (const [name, file] of [
    ["CSV", "t.csv"],
    ["Excel workbook", "t.xlsx"],
    ["Parquet", "t.parquet"],
  ] as const) {
    await page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), `${dir}/${file}`);
    await table.locator("tbody td").first().click({ button: "right" });
    await page.getByRole("menuitem", { name: "Export data…" }).click();
    const dialog = page.getByRole("dialog", { name: "Export data" });
    await dialog.getByRole("radio", { name: new RegExp(`^${name}`) }).check();
    await expect(dialog.getByRole("checkbox")).toHaveCount(name === "CSV" ? 1 : 0);
    if (name === "CSV") await shot(page, "export-dialog");
    await dialog.getByRole("button", { name: "Choose where to save…" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("status").filter({ hasText: `Exported ${rows} rows` }).filter({ hasText: file })).toBeVisible();
    expect(existsSync(`${dir}/${file}`)).toBe(true);
  }
  const lines = readFileSync(`${dir}/t.csv`, "utf8").trim().split("\n");
  expect(lines[0]).toBe("Category,Region,Total Sales");
  expect(lines).toHaveLength(rows + 1);
  expect(readdirSync(dir).sort()).toEqual(["t.csv", "t.parquet", "t.xlsx"]);

  // Somewhere that can't be written to says so, in an error that stays.
  await page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), `${dir}/gone/x.csv`);
  await table.locator("tbody td").first().click({ button: "right" });
  await page.getByRole("menuitem", { name: "Export data…" }).click();
  await page.getByRole("button", { name: "Choose where to save…" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "couldn't write" })).toBeVisible();
  await page.evaluate(() => delete (window as unknown as { __chartedPick?: unknown }).__chartedPick);
});

test("Show SQL gives a measure's variables at the cell clicked", async ({ page }) => {
  await fresh(page);
  const matrix = visual(page, "matrix");
  const cell = matrix.locator("tbody tr").nth(1).locator("td").nth(2);
  const shown = await cell.innerText();
  const category = (await matrix.locator("tbody tr").nth(1).locator("th").innerText()).trim();
  const year = (await matrix.locator('thead [data-col="0"]').nth(2).innerText()).trim();
  await cell.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Show SQL…" }).click();
  const dialog = page.getByRole("dialog", { name: /^SQL behind/ });
  const at = dialog.getByRole("combobox", { name: "At" });
  await expect(at.locator("option:checked")).toHaveText(`${category} / ${year}`);
  const row = (name: string) => dialog.getByRole("row").filter({ has: page.getByRole("rowheader", { name, exact: true }) }).getByRole("cell").first();
  const number = async (name: string) => Number(await row(name).innerText());
  await expect(row("Mine")).toHaveText(/^\d/);
  const share = await number("Share of sales");
  expect(`${(share * 100).toFixed(1)}%`).toBe(shown);
  expect((await number("Mine")) / (await number("Everything"))).toBeCloseTo(share, 6);
  await expect(row("Shown")).toHaveText("Table of 1 row");
  await expect(row("One")).toContainText("SUMX");
  await expect(dialog.getByRole("combobox", { name: "Value" }).locator("option")).toHaveText([/Share of sales \(hidden\)/, /Total Sales/]);
  await expect(dialog.getByLabel("SQL", { exact: true })).toContainText("SELECT");
  await shot(page, "sql-cell");

  // The whole visual, and a measure it uses.
  await at.selectOption({ index: 0 });
  await expect(row("Share of sales")).toHaveText("1");
  await expect(row("Shown")).not.toHaveText("Table of 1 row");
  await dialog.getByRole("combobox", { name: "Value" }).selectOption({ index: 1 });
  await expect(dialog.getByText("The formula has no variables (VAR).")).toBeVisible();
  await dialog.getByRole("radio", { name: "This value alone" }).click();
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toBeHidden();

  // From the formula bar, for the text as typed, in a visual or on the page.
  await expect(matrix).toHaveAttribute("aria-selected", "true");
  await page.getByRole("button", { name: "New measure", exact: true }).first().click();
  const editor = page.getByRole("group", { name: "Formula bar" });
  await editor.getByRole("textbox", { name: "Measure formula" }).focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.insertText("Draft = VAR Half = [Total Sales] / 2 RETURN Half * 2");
  await editor.getByRole("button", { name: "Show SQL and variables" }).click();
  const draft = page.getByRole("dialog", { name: "SQL and variables of the measure" });
  const cellOf = (name: string) => draft.getByRole("row").filter({ has: page.getByRole("rowheader", { name, exact: true }) }).getByRole("cell").first();
  await expect(cellOf("Half")).toHaveText(/^\d/);
  expect(Number(await cellOf("Half").innerText()) * 2).toBeCloseTo(Number(await cellOf("Result").innerText()), 2);
  await expect(draft.getByRole("combobox", { name: "In the context of" }).locator("option")).toHaveCount(3);
  await expect(draft.getByRole("combobox", { name: "At" })).toBeVisible();
  // Long lines scroll in their box; they don't push the buttons out of the window.
  const right = (l: Locator) => l.evaluate((el) => el.getBoundingClientRect().right);
  expect(await right(draft.getByRole("button", { name: "Close" }))).toBeLessThan(await right(page.locator(".modal")));
  await shot(page, "sql-measure");
  await draft.getByRole("combobox", { name: "In the context of" }).selectOption({ index: 0 });
  await expect(draft.getByRole("combobox", { name: "At" })).toHaveCount(0);
  await expect(cellOf("Half")).toHaveText(/^\d/);
  await draft.getByRole("button", { name: "Close" }).click();
  await editor.getByRole("button", { name: "Close formula bar" }).click();
});
