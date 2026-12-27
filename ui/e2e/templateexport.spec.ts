// Export as a Power BI template (.pbit): whose rows the file would hold is said before it
// is written, and rows of the project's own go in only after two choices of the mouse.
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { inflateRawSync } from "node:zlib";
import { expect, type Page, test } from "@playwright/test";
import { coreRpc } from "./sample";

const tmp = process.env.CHARTED_E2E_TMP!;
const shots = process.env.CHARTED_SHOTS;
const STEM = "template-export";
const out = `${tmp}/templates`;

const SCHEMA = {
  tables: [
    { name: "Store", database: "warehouse", schema: "shop", sourceName: "DIM_STORE", key: ["StoreKey"], columns: [column("StoreKey", "Int64"), column("City", "String")] },
    { name: "Sales", database: "warehouse", schema: "shop", sourceName: "FACT_SALES", key: ["SaleKey"], columns: [column("SaleKey", "Int64"), column("StoreKey", "Int64"), column("SaleDate", "Date"), column("Amount", "Decimal")] },
  ],
  relationships: [{ fromTable: "Sales", fromColumn: "StoreKey", toTable: "Store", toColumn: "StoreKey", guessed: false, active: true }],
};
function column(name: string, dataType: string) {
  return { name, dataType, sqlType: "", guessed: false, unique: false, required: false, values: [] };
}

type State = { recent: { name: string; path: string }[]; project: { path: string; queries: { definition: unknown }[]; model: { report: { pages: { id: string }[] }; tables: { id: string; name: string; columns: { id: string; name: string }[] }[] } } | null };
const state = async (page: Page) => (await coreRpc(page, { type: "state" })) as State;

/** The model of a template, as text: a zip whose parts Power BI reads as UTF-16. */
function model(file: string): string {
  const zip = readFileSync(file);
  const at = zip.indexOf("DataModelSchema") - 30;
  const [how, name, extra] = [zip.readUInt16LE(at + 8), zip.readUInt16LE(at + 26), zip.readUInt16LE(at + 28)];
  const from = at + 30 + name + extra;
  const bytes = how === 8 ? inflateRawSync(zip.subarray(from)) : zip.subarray(from);
  return bytes.toString("utf16le");
}

async function openDialog(page: Page, file: string) {
  await page.evaluate((file) => {
    const w = window as unknown as { __chartedPick: (o: unknown) => string; __asked: unknown };
    w.__chartedPick = (o) => {
      w.__asked = o;
      return file;
    };
  }, file);
  await page.getByRole("button", { name: "Export", exact: true }).click();
  await page.getByRole("menuitem", { name: "Export Power BI template (.pbit)…" }).click();
  const d = page.getByRole("dialog", { name: "Export Power BI template" });
  await expect(d.getByRole("heading", { name: "What Power BI asks whoever opens it" })).toBeVisible({ timeout: 30_000 });
  return d;
}

// Making one takes seconds on CI's slower machines.
const slow = { timeout: 45_000 };
const done = (page: Page) => page.locator(".toast", { hasText: "Exported a Power BI template" });
const shot = async (page: Page, name: string) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png`, animations: "disabled" });
};

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

test.beforeEach(async ({ page }) => {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
});

// The specs after this one start from the sample or the Welcome screen.
test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) await coreRpc(page, { type: "discardAndClose" });
  for (const r of (await state(page)).recent.filter((r) => r.name.startsWith(STEM))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

async function fromSchema(page: Page, name: string, typedIn = false) {
  await coreRpc(page, { type: "startFromSchema", name: `${STEM}-${name}`, dir: null, schema: SCHEMA });
  if (typedIn) {
    const { project } = await state(page);
    const typed = { id: "typed", name: "Targets", table: "targets", source: { kind: "table", columns: [["City", "String"], ["Target", "Int64"]], rows: [["Aarhus secret", "120"], ["Bergen", "90"]] }, steps: [] };
    await coreRpc(page, { type: "applyQueries", queries: [...project!.queries.map((q) => q.definition), typed] });
    // A card as Power BI's can't be, filtered to one city.
    const { model } = (await state(page)).project!;
    const targets = model.tables.find((x) => x.name === "Targets")!;
    const field = (name: string) => ({ field: { kind: "column", table: targets.id, column: targets.columns.find((c) => c.name === name)!.id }, aggregation: null, displayName: null });
    const visual = {
      id: "template-spec-card",
      visualType: "card",
      position: { x: 20, y: 20, width: 240, height: 140, z: 1 },
      roles: { values: [{ ...field("Target"), aggregation: "sum" }] },
      filters: [{ id: "f", field: field("City"), filter: { kind: "basic", values: ["Bergen"], exclude: false } }],
      objects: { label: { position: "above" } },
    };
    await coreRpc(page, { type: "commit", label: "A card", changes: [{ op: "addVisual", page: model.report.pages[0]!.id, index: null, visual }] });
  }
  await page.goto("/");
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
}

test("a project on made-up rows exports at once, and the folder is remembered", async ({ page }) => {
  await fromSchema(page, "made-up");
  const file = `${out}/made-up.pbit`;
  const d = await openDialog(page, `${out}/made-up`);
  await expect(d).toContainText("Every row in it is made up.");
  await expect(d.getByRole("radio")).toHaveCount(0);
  const asks = d.locator(".template-asks");
  await expect(asks.locator("dt")).toHaveText(["Data", "Server", "Database"]);
  await expect(asks).toContainText("Filled in: warehouse");
  await expect(d).toContainText("Reading the real source hasn't been tried there yet.");
  await shot(page, "01-made-up");
  await d.getByRole("button", { name: "Export", exact: true }).click();
  await expect(done(page)).toContainText("Its rows are made up.", slow);
  await shot(page, "02-done");
  expect(model(file)).toContain("SAMPLE DATA: these figures are made up");
  // The next one starts in the same folder.
  await openDialog(page, file);
  expect(await page.evaluate(() => (window as unknown as { __asked: { folder?: string; saveAs: string } }).__asked)).toMatchObject({ folder: `${out}/`, saveAs: `${STEM}-made-up.pbit` });
});

test("a typed-in table among made-up ones is named, and its rows stay out", async ({ page }) => {
  await fromSchema(page, "mixed", true);
  const file = `${out}/mixed.pbit`;
  const d = await openDialog(page, file);
  const real = d.getByRole("list", { name: "Tables with real rows" });
  await expect(real.getByRole("listitem")).toHaveText(["Targets2 rows"]);
  await expect(d).toContainText("Made up already: ");
  await expect(d).toContainText("Typed in here, so the real source has nothing to read for them and they are empty there: Targets.");
  await expect(d.getByRole("radio", { name: "Made-up rows instead" })).toBeChecked();
  // What a filter picked is in the report whatever rows it comes with.
  await expect(d).toContainText("Also in the file, whatever you choose");
  await expect(d.locator(".template-values")).toHaveText("Targets[City] Bergen");
  await shot(page, "03-mixed");
  // What looks different is there to open, above all else.
  await d.getByText(/^What looks different in Power BI/).click();
  await expect(d.getByRole("region", { name: "What Power BI does differently" })).toContainText("The label above the value");
  await shot(page, "03-mixed-report");
  await d.getByRole("radio", { name: "No rows for these tables" }).check();
  await d.getByRole("button", { name: "Export", exact: true }).click();
  await expect(done(page)).toBeVisible(slow);
  const m = model(file);
  expect(m).toContain("SAMPLE DATA: made up, and some tables are empty");
  expect(m).not.toContain("Aarhus secret");
});

test("real rows need a choice, a tick and the button, each time", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  const file = `${out}/real.pbit`;
  let d = await openDialog(page, file);
  await expect(d).toContainText("anyone who gets the file can read every row in it");
  const real = d.getByRole("list", { name: "Tables with real rows" });
  await expect(real.getByRole("listitem").filter({ hasText: "Customer" })).toContainText(/of .* rows would fit/);
  await expect(d.locator(".template-asks dt")).toHaveText(["Data", "SourceFolder"]);
  await expect(d.locator(".template-asks")).toContainText("Filled in: C:\\Data\\");
  await shot(page, "04-real-default");

  // Choosing them isn't enough: nothing that Enter or Space reaches writes a file.
  await d.getByRole("radio", { name: "The real rows" }).check();
  const go = d.getByRole("button", { name: "Export with the real rows" });
  await expect(go).toBeDisabled();
  await page.keyboard.press("Enter");
  await expect(d).toBeVisible();
  await shot(page, "05-real-chosen");
  await d.getByRole("checkbox", { name: "Everyone who gets this file may read these rows" }).check();
  await expect(go).toBeEnabled();
  await page.keyboard.press("Enter");
  await expect(d).toBeVisible();
  expect(readdirSync(out)).toEqual([]);
  await shot(page, "06-real-agreed");
  // Another choice takes the tick back.
  await d.getByRole("radio", { name: "Made-up rows instead" }).check();
  await d.getByRole("radio", { name: "The real rows" }).check();
  await expect(d.getByRole("checkbox")).not.toBeChecked();
  await expect(go).toBeDisabled();
  await d.getByRole("checkbox").check();
  await go.click();
  await expect(done(page)).toContainText("can read the real rows of", slow);
  await shot(page, "07-real-done");
  expect(model(file)).toContain("The sample holds rows of real data");

  // The next export asks again, from the start; Enter all the way through is made-up rows.
  rmSync(file);
  d = await openDialog(page, file);
  await expect(d.getByRole("radio", { name: "Made-up rows instead" })).toBeChecked();
  for (let i = 0; i < 12 && (await d.isVisible()); i++) {
    await page.keyboard.press("Enter");
    // An Enter on Change… or a closing Cancel goes no further than that.
    await page.keyboard.press("Tab");
  }
  await expect(page.locator(".toast", { hasText: "Making the template…" })).toBeHidden(slow);
  if (existsSync(file)) expect(model(file)).toContain("SAMPLE DATA: these figures are made up");
});

test("an export can be stopped, and says what to do when it can't write", async ({ page }) => {
  test.skip(process.platform === "win32", "the folder is a Unix one");
  await page.goto("/");
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  let d = await openDialog(page, `${out}/stopped.pbit`);
  await d.getByRole("button", { name: "Export", exact: true }).click();
  const waiting = page.locator(".toast", { hasText: "Making the template…" });
  await shot(page, "08-progress");
  await waiting.getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator(".toast", { hasText: "The export was cancelled. No file was written." })).toBeVisible(slow);
  expect(readdirSync(out)).toEqual([]);

  d = await openDialog(page, "/dev/null/there/T.pbit");
  await d.getByRole("button", { name: "Export", exact: true }).click();
  const failed = page.locator(".toast", { hasText: "The template wasn't made" });
  await expect(failed).toContainText("Choose another folder", slow);
  await shot(page, "09-cant-write");
});

const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36";
test("in Arabic the dialog is mirrored and all of it is translated", async ({ page, browser }) => {
  await fromSchema(page, "arabic", true);
  const other = await (await browser.newContext({ locale: "ar", userAgent: UA, viewport: { width: 1600, height: 1000 } })).newPage();
  await other.goto("/");
  await expect(other.locator("html")).toHaveAttribute("dir", "rtl");
  await other.evaluate((file) => {
    (window as unknown as { __chartedPick: () => string }).__chartedPick = () => file;
  }, `${out}/arabic.pbit`);
  await other.getByRole("button", { name: "تصدير", exact: true }).click();
  const item = other.getByRole("menuitem", { name: /pbit/ });
  await expect(item).toBeVisible();
  await shot(other, "10-arabic-menu");
  await item.click();
  const d = other.getByRole("dialog");
  await expect(d.locator(".template-asks")).toBeVisible({ timeout: 30_000 });
  await d.getByRole("radio").last().check();
  await expect(d.getByRole("checkbox")).toBeVisible();
  await expect(d).not.toContainText(/\b(rows|file|tables|whoever)\b/);
  await shot(other, "11-arabic");
  await other.context().close();
});
