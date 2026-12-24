// Start from a schema: paste tables, check and correct what was read, create the project
// on made-up rows, and see a chart draw.
import { expect, type Page, test } from "@playwright/test";
import { coreRpc, showPane } from "./sample";

const shots = process.env.CHARTED_SHOTS;
// The projects this spec makes are named with this.
const STEM = "schema-start";

const STAR = `CREATE TABLE dbo.dim_date (
  date_key INT PRIMARY KEY, full_date DATE, year INT, month_name VARCHAR(12), month_number INT
);
CREATE TABLE dbo.product (
  product_id INT PRIMARY KEY, name VARCHAR(80), category VARCHAR(40), shape GEOGRAPHY
);
CREATE TABLE dbo.sales (
  sale_id BIGINT PRIMARY KEY,
  date_key INT REFERENCES dbo.dim_date (date_key),
  product_id INT REFERENCES dbo.product (product_id),
  store_id INT REFERENCES dbo.store (store_id),
  quantity VARCHAR(10),
  amount DECIMAL(12,2)
);
`;

const dialog = (page: Page) => page.getByRole("dialog", { name: "Start from a schema" });
const text = (page: Page) => dialog(page).getByRole("textbox", { name: "Tables and columns" });
const fieldRow = (page: Page, field: string) => page.locator(".fields-pane .field-row", { has: page.locator(".field-name", { hasText: new RegExp(`^${field}$`) }) });

/** Playwright's fill stands for a paste. */
async function open(page: Page, schema: string) {
  await page.goto("/");
  await page.getByRole("button", { name: "Start from a schema…" }).click();
  await expect(dialog(page)).toBeVisible();
  await expect(text(page)).toBeFocused();
  await text(page).fill(schema);
}

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

// The specs after this one expect a first start: no project open, none among the recent.
test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) await coreRpc(page, { type: "discardAndClose" });
  const state = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of state.recent.filter((r) => r.name.startsWith(STEM))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

test("a pasted star schema becomes a project whose chart draws on made-up rows", async ({ page }) => {
  await open(page, STAR);
  const d = dialog(page);
  await expect(d.locator(".ss-found")).toContainText("3 tables");
  await expect(d.locator(".ss-found")).toContainText("2 relationships");
  await expect(d.locator(".ss-table-head")).toHaveCount(3);
  await expect(d.locator(".ss-table").nth(2)).toContainText("dbo");
  // What couldn't be read names its line, and the line can be gone to.
  const problem = d.getByRole("list", { name: "Problems" });
  await expect(problem).toContainText('Line 11 "sales.store_id" refers to the table "dbo.store", which isn\'t here');
  await expect(d.getByRole("list", { name: "Notes" })).toContainText('Line 5 charted doesn\'t know the type "GEOGRAPHY"');
  await problem.getByRole("button", { name: "Line 11" }).click();
  await expect(text(page)).toBeFocused();
  expect(await text(page).evaluate((el: HTMLTextAreaElement) => el.value.slice(el.selectionStart, el.selectionEnd))).toContain("store_id INT REFERENCES");

  if (shots) await page.screenshot({ path: `${shots}/ss-04-problems.png` });

  // Correct a type; a type that breaks a relationship says so and stops Create.
  await d.getByRole("textbox", { name: "Project name" }).fill(STEM);
  const create = d.getByRole("button", { name: "Create", exact: true });
  await expect(create).toBeEnabled();
  await d.getByRole("combobox", { name: "Type of sales[quantity]" }).selectOption({ label: "Whole number" });
  const key = d.getByRole("combobox", { name: "Type of product[product_id]" });
  await key.selectOption({ label: "Text" });
  await expect(problem).toContainText("sales[product_id] is Whole number and product[product_id] is Text");
  await expect(create).toBeDisabled();
  await key.selectOption({ label: "Whole number" });
  await expect(create).toBeEnabled();

  // Take a relationship away and add it again.
  await d.getByRole("button", { name: "Remove the relationship sales[product_id] to product[product_id]" }).click();
  await expect(d.locator(".ss-rels li")).toHaveCount(1);
  await d.getByRole("button", { name: "Add relationship" }).click();
  await d.getByRole("combobox", { name: "From (many side): column" }).selectOption("product_id");
  await d.getByRole("combobox", { name: "To (one side): table" }).selectOption("product");
  await expect(d.getByRole("combobox", { name: "To (one side): column" })).toHaveValue("product_id");
  await d.getByRole("button", { name: "Add", exact: true }).click();
  await expect(d.locator(".ss-rels li")).toHaveCount(2);
  // Corrections outlast more typing.
  await text(page).fill(`${STAR}CREATE TABLE note (id INT);`);
  await expect(d.locator(".ss-table-head")).toHaveCount(4);
  await expect(d.getByRole("combobox", { name: "Type of sales[quantity]" })).toHaveValue("Int64");
  if (shots) await page.screenshot({ path: `${shots}/ss-02-read.png` });

  await create.click();
  await expect(d).toHaveCount(0, { timeout: 60_000 });
  await expect(page.locator(".topbar")).toContainText(STEM);
  await expect(page.getByTestId("status-madeup")).toHaveText("Made-up data");

  // A chart of sales by category, from ticked fields.
  for (const table of ["sales", "product"]) await page.locator(".fields-pane").getByText(table, { exact: true }).click();
  await showPane(page, "Visualizations pane");
  await page.locator(".viz-gallery").getByRole("button", { name: "Clustered column chart", exact: true }).click();
  const visual = page.getByTestId("visual");
  await expect(visual).toHaveCount(1);
  await expect(visual).toHaveClass(/is-selected/);
  await fieldRow(page, "amount").locator("input").click();
  await expect(visual).toHaveAttribute("aria-label", "Sum of amount");
  await fieldRow(page, "category").locator("input").click();
  await expect
    .poll(
      () =>
        visual.evaluate((el) => {
          type Holder = Element & { chart?: { getOption(): { series?: { data?: unknown[] }[] } } };
          const chart = [...el.querySelectorAll<Holder>("*")].find((x) => x.chart)?.chart;
          return chart?.getOption().series?.[0]?.data?.length ?? 0;
        }),
      { timeout: 30_000 },
    )
    .toBeGreaterThan(3);
  if (shots) {
    // The bars grow into place.
    await page.waitForTimeout(1500);
    await page.screenshot({ path: `${shots}/ss-03-chart.png` });
  }

  // An export says which tables hold made-up rows, once.
  await page.evaluate(() => {
    (window as unknown as { __chartedPick: () => string }).__chartedPick = () => "/nowhere/shop";
  });
  await page.getByRole("button", { name: "File", exact: true }).click();
  await page.getByRole("menuitem", { name: "Export Power BI project…" }).click();
  const exporting = page.getByRole("dialog", { name: "Export Power BI project" });
  const report = exporting.getByRole("region", { name: "What Power BI does differently" });
  await expect(report).toContainText("Before you hand it over");
  await expect(report.getByRole("listitem").filter({ hasText: "Tables with made-up rows" })).toContainText(/product.*sales|sales.*product/);
  await expect(exporting.getByText(/made-up/)).toHaveCount(2);
  if (shots) await page.screenshot({ path: `${shots}/ss-08-export.png`, animations: "disabled" });
  await exporting.getByRole("button", { name: "Cancel" }).click();
  await expect(exporting).toHaveCount(0);

  // The mark is there in every view, and after saving and opening again.
  await page.keyboard.press("ControlOrMeta+3");
  await expect(page.locator(".model-card-badge.is-madeup")).toHaveCount(4);
  if (shots) await page.screenshot({ path: `${shots}/ss-06-model.png` });
  await page.keyboard.press("ControlOrMeta+2");
  await expect(page.locator(".tree-madeup")).toHaveCount(4);
  await expect(page.getByTestId("status-madeup")).toBeVisible();
  await expect(page.locator(".glide-grid, canvas").first()).toBeVisible();
  if (shots) await page.screenshot({ path: `${shots}/ss-07-data.png` });
  const saved = (await coreRpc(page, { type: "save" })) as { project: { path: string } };
  await coreRpc(page, { type: "closeProject" });
  const again = (await coreRpc(page, { type: "openProject", path: saved.project.path })) as { project: { madeUp: unknown[] } };
  expect(again.project.madeUp).toHaveLength(4);
});

test("the screen works from the keyboard, and with a plain list", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome")).toBeVisible();
  if (shots) await page.screenshot({ path: `${shots}/ss-00-welcome.png` });
  // From the command palette.
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("textbox", { name: "Type a command" }).fill("schema");
  await page.keyboard.press("Enter");
  await expect(text(page)).toBeFocused();
  if (shots) await page.screenshot({ path: `${shots}/ss-01-empty.png` });
  await page.keyboard.type("Sales: SaleID, StoreID, SoldOn date, Amount\nStore: StoreID, City");
  const d = dialog(page);
  await expect(d.locator(".ss-rels li")).toHaveCount(1);
  await expect(d.locator(".ss-rels li")).toContainText("suggested");
  await expect(d.locator(".ss-table").first()).toContainText("from its name");
  // Tab leaves the text for the rest of the form; Enter in the name creates.
  await page.keyboard.press("Tab");
  await expect(d.getByRole("textbox", { name: "Project name" })).toBeFocused();
  await page.keyboard.type(`${STEM} list`);
  await expect(d.getByRole("button", { name: "Create", exact: true })).toBeEnabled();
  await page.keyboard.press("Enter");
  await expect(d).toHaveCount(0, { timeout: 60_000 });
  await expect(page.getByTestId("status-madeup")).toHaveText("Made-up data");
});

test("nothing is made by looking, and an empty text says what to do", async ({ page }) => {
  await open(page, "hello, world");
  const d = dialog(page);
  await expect(d.getByRole("list", { name: "Problems" })).toBeVisible();
  await d.getByRole("textbox", { name: "Project name" }).fill(STEM);
  await expect(d.getByRole("button", { name: "Create", exact: true })).toBeDisabled();
  await text(page).fill("");
  await expect(d).toContainText("Design the report before you have the data");
  await d.getByRole("button", { name: "Try an example" }).click();
  await expect(d.locator(".ss-table-head")).toHaveCount(4);
  await page.keyboard.press("Escape");
  await expect(d).toHaveCount(0);
  await expect(page.locator(".welcome")).toBeVisible();
});

// A browser that isn't on Linux follows its own language.
const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36";
test("in Arabic the screen is mirrored and the SQL isn't", async ({ browser }) => {
  const page = await (await browser.newContext({ locale: "ar", userAgent: UA, viewport: { width: 1600, height: 1000 } })).newPage();
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  await page.locator(".welcome-schema .btn").click();
  const area = page.locator(".ss-paste textarea");
  await area.fill(STAR);
  await expect(page.locator(".ss-table-head")).toHaveCount(3);
  // The text is at the reading start, right here, and reads from left to right.
  const at = async (selector: string) => (await page.locator(selector).boundingBox())!.x;
  expect(await at(".ss-side")).toBeGreaterThan(await at(".ss-main"));
  expect(await area.evaluate((el) => getComputedStyle(el).direction)).toBe("ltr");
  // Every message is translated: no English sentence is left.
  await expect(page.locator(".ss-messages").first()).toContainText("السطر");
  await expect(page.locator(".ss")).not.toContainText("doesn't know");
  if (shots) await page.screenshot({ path: `${shots}/ss-05-rtl.png` });
  await page.context().close();
});

test("in a small window a column's name and its key both show", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 600 });
  await open(page, "CREATE TABLE customer (customer_id INT PRIMARY KEY, month_number INT);");
  const rows = dialog(page).locator(".ss-columns li");
  await expect(rows).toHaveCount(2);
  const marks = rows.first().locator(".ss-marks");
  expect((await marks.boundingBox())!.width).toBeGreaterThan(11);
  for (const name of await rows.locator(".ss-column").all()) expect(await name.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
});
