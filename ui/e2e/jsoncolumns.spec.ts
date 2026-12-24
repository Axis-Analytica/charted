import { expect, type Page, test } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";

const shots = process.env.CHARTED_SHOTS;
const port = Number(process.env.CHARTED_E2E_PORT ?? 7421);
const NAME = "JSON columns";

const pick = (page: Page, path: string) => page.evaluate((p) => ((window as unknown as { __chartedPick: () => string }).__chartedPick = () => p), path);
const steps = (page: Page) => page.locator(".qe-step .qe-step-name");
const header = (page: Page, name: string) => page.locator(".qe-preview th .qe-name", { hasText: new RegExp(`^${name.replace(/\./g, "\\.")}$`) });
const rows = (page: Page) => page.locator(".qe-preview tbody tr");

async function shot(page: Page, name: string) {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
}

async function columnAction(page: Page, column: string, item: string) {
  await page.getByRole("button", { name: `Column options for ${column}` }).click();
  await page.getByRole("menu", { name: `Column options for ${column}` }).getByRole("menuitem", { name: item }).click();
}

/** One CSV line, every value quoted (JSON is full of commas and quotes). */
const line = (...values: string[]) => `${values.map((v) => `"${v.replace(/"/g, '""')}"`).join(",")}\n`;

/** Orders with a column of JSON objects (one row isn't JSON) and a column of JSON lists. */
const CSV =
  line("id", "details", "items") +
  line("1", '{"name":"Ada","vip":true,"joined":"2024-01-31","address":{"city":"Oslo"}}', '[{"sku":"A1","qty":2},{"sku":"B2","qty":1}]') +
  line("2", '{"name":"Bo","vip":false,"joined":"2023-12-01"}', '[{"sku":"C3","qty":5}]') +
  line("3", "{oops", "[]");

/** Sends the core one request, outside the page's own connection. */
const rpc = (page: Page, request: unknown) =>
  page.evaluate(
    ([url, req]) =>
      new Promise<unknown>((resolve, reject) => {
        const ws = new WebSocket(url as string);
        ws.onerror = () => reject(new Error("no connection to the core"));
        ws.onopen = () => ws.send(JSON.stringify({ id: 1, method: "rpc", params: req }));
        ws.onmessage = (ev) => {
          if (typeof ev.data !== "string") return;
          const m = JSON.parse(ev.data);
          if (m.id !== 1) return;
          ws.close();
          if ("err" in m) reject(new Error(JSON.stringify(m.err)));
          else resolve(m.ok);
        };
      }),
    [`ws://127.0.0.1:${port}/?token=`, request] as const,
  );

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

// This spec makes a project of its own and leaves the app as it found it (no project
// open, nothing new among the recent ones), since it runs before the specs that expect
// a first start.
test.afterEach(async ({ page }) => {
  await page.goto("/");
  const create = page.getByRole("button", { name: "New project…" });
  await expect(create.or(page.locator(".shell"))).toBeVisible();
  if (!(await create.isVisible()) && (await page.locator(".topbar").textContent())?.includes(NAME)) await rpc(page, { type: "closeProject" });
  const state = (await rpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of state.recent.filter((r) => r.name.startsWith(NAME))) await rpc(page, { type: "forgetRecent", path: r.path });
});

test("parse a JSON column, expand it, and move a column of lists into its own table", async ({ page }) => {
  const stem = `charted-e2e-json-${Date.now()}`;
  const file = `${tmpdir()}/${stem}.csv`;
  writeFileSync(file, CSV);

  // A new project (another spec may have left one open).
  await page.goto("/");
  const create = page.getByRole("button", { name: "New project…" });
  await expect(create.or(page.locator(".shell"))).toBeVisible();
  if (!(await create.isVisible())) {
    await page.getByRole("button", { name: "File", exact: true }).click();
    await page.getByRole("menuitem", { name: "Close project" }).click();
  }
  await create.click();
  const project = page.getByRole("dialog", { name: "New project" });
  await project.getByRole("textbox", { name: "Project name" }).fill(NAME);
  await project.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".topbar")).toContainText(NAME);
  // The page's Get data opens the Get data dialog (firstfive.spec.ts); this spec builds
  // its query in the editor.
  await expect(page.getByTestId("report-page").getByRole("button", { name: "Get data" })).toBeVisible();
  await page.getByRole("button", { name: "Transform data" }).click();
  await expect(page.locator(".qe")).toBeVisible();
  await pick(page, file);
  await page.getByRole("toolbar", { name: "Transform data" }).getByRole("button", { name: "New source" }).click();
  await page.getByRole("menuitem", { name: "Text/CSV" }).click();
  await expect(page.locator(".qe-query.is-on")).toContainText(stem);
  await expect(header(page, "details")).toBeVisible();
  await expect(rows(page)).toHaveCount(3);

  // Parse JSON is for text columns.
  await page.getByRole("button", { name: "Column options for id" }).click();
  await expect(page.getByRole("menuitem", { name: "Parse JSON…" })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);

  // Objects: the dialog lists the keys it found; one is renamed, one left out.
  await columnAction(page, "details", "Parse JSON…");
  const dialog = page.getByRole("dialog", { name: "Parse JSON" });
  await expect(dialog.getByRole("status")).toContainText("Read all 3 rows:");
  await expect(dialog.getByRole("status")).toContainText("2 objects, 0 lists, 0 other values, 1 not JSON, 0 blank.");
  const fields = dialog.getByRole("group", { name: "Fields" });
  for (const key of ["name", "vip", "joined", "address"]) await expect(fields.getByRole("checkbox", { name: key, exact: true })).toBeChecked();
  await expect(fields.getByRole("combobox", { name: "Type of vip" })).toHaveValue("Boolean");
  await expect(fields.getByRole("combobox", { name: "Type of joined" })).toHaveValue("Date");
  await expect(fields.locator(".qe-field-row", { hasText: "address" }).locator(".qe-field-sample")).toContainText('Object {"city":"Oslo"}');
  await expect(fields.getByRole("textbox", { name: "Column name for name" })).toHaveValue("details.name");
  await fields.getByRole("textbox", { name: "Column name for name" }).fill("Customer");
  await fields.getByRole("checkbox", { name: "joined", exact: true }).uncheck();
  await shot(page, "json-01-parse");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  await expect(steps(page).last()).toHaveText("Expanded JSON");
  for (const h of ["Customer", "details.vip", "details.address"]) await expect(header(page, h)).toBeVisible();
  await expect(header(page, "details")).toHaveCount(0);
  await expect(header(page, "details.joined")).toHaveCount(0);
  await expect(rows(page).nth(0)).toContainText("Ada");
  await expect(rows(page).nth(0)).toContainText('{"city":"Oslo"}');
  // The row that isn't JSON stays, blank.
  await expect(rows(page)).toHaveCount(3);
  await expect(rows(page).nth(2).locator("td.is-null")).toHaveCount(3);
  await page.locator(".qe-code-tabs").getByRole("tab", { name: "M" }).click();
  await expect(page.locator(".qe-code-text")).toContainText('Table.ExpandRecordColumn(Parsed, "details", {"name", "vip", "address"}, {"Customer", "details.vip", "details.address"})');

  // The gear reopens the dialog with the step's settings.
  await page.getByRole("button", { name: "Edit Expanded JSON" }).click();
  await expect(fields.getByRole("textbox", { name: "Column name for name" })).toHaveValue("Customer");
  await expect(fields.getByRole("checkbox", { name: "joined", exact: true })).not.toBeChecked();
  await dialog.getByRole("checkbox", { name: "Keep the original column" }).check();
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(header(page, "details")).toBeVisible();
  await expect(header(page, "Customer")).toBeVisible();

  // Lists: OK gives each item its own row (undone again here).
  await columnAction(page, "items", "Parse JSON…");
  await expect(dialog.getByRole("status")).toContainText("0 objects, 3 lists");
  await expect(dialog).toContainText("The values are lists. OK gives each item a row of its own");
  await expect(fields).toHaveCount(0);
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(steps(page).last()).toHaveText("Expanded JSON to Rows");
  await expect(rows(page)).toHaveCount(4);
  await page.getByRole("button", { name: "Undo in the query editor" }).click();
  await expect(rows(page)).toHaveCount(3);

  // Extract to a new table: the lists' items as rows of their own query, keyed by id,
  // and the column gone from this one.
  await columnAction(page, "items", "Parse JSON…");
  await dialog.getByRole("checkbox", { name: "Extract to a new table" }).check();
  await expect(fields.getByRole("checkbox", { name: "sku", exact: true })).toBeChecked();
  await expect(fields.getByRole("combobox", { name: "Type of qty" })).toHaveValue("Int64");
  await expect(dialog.getByRole("checkbox", { name: "Remove the column from this query" })).toBeChecked();
  // Without a key the tables couldn't be related.
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog.getByRole("alert")).toHaveText("Choose at least one column to keep with it.");
  await dialog.getByRole("group", { name: /^Columns to keep with it/ }).getByRole("checkbox", { name: "id", exact: true }).check();
  await shot(page, "json-02-extract");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.locator(".qe-query")).toHaveCount(2);
  await expect(page.locator(".qe-query.is-on")).toContainText(`${stem} items`);
  await expect(steps(page).last()).toHaveText("Expanded JSON 2");
  await expect(steps(page).filter({ hasText: "Expanded JSON to Rows" })).toHaveCount(1);
  await expect(page.locator(".qe-preview th .qe-name")).toHaveText(["id", "items.sku", "items.qty"]);
  // Three items, and the order with an empty list kept once.
  await expect(rows(page)).toHaveCount(4);
  await expect(rows(page).nth(1)).toContainText("B2");
  await shot(page, "json-03-new-table");
  // The first query no longer has the column.
  await page.locator(".qe-query").first().click();
  await expect(steps(page).last()).toHaveText("Removed Columns");
  await expect(header(page, "items")).toHaveCount(0);
  await expect(header(page, "Customer")).toBeVisible();

  // Both load.
  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".fields-pane .field-table-btn", { hasText: new RegExp(`^${stem} items$`) })).toBeVisible();
  await expect(page.locator(".fields-pane .field-table-btn", { hasText: new RegExp(`^${stem}$`) })).toBeVisible();
});
