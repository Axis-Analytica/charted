// A refresh that brings other rows of the same shape: as many of them, in the same columns.
// Nothing about the table says that they are others, so everything the Data view shows of
// them has to be asked for again, without losing what the user set or is writing there.
import { expect, type Page, test } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { closeExtraPanes, coreRpc } from "./sample";

const tmp = process.env.CHARTED_E2E_TMP!;
const shots = process.env.CHARTED_SHOTS;
const STEM = "refreshed-rows";
const csv = join(tmp, `${STEM}.csv`);
const rows = (...names: string[]) => writeFileSync(csv, `CustomerID,Name,City,Spend\n${names.map((n, i) => `${i + 1},${n},Aarhus,${i + 1}.5\n`).join("")}`);

type State = { project: { queries: { definition: Record<string, unknown> }[] } };

test.setTimeout(120_000);

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await closeExtraPanes(page);
  await coreRpc(page, { type: "discardAndClose" });
  const s = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of s.recent.filter((r) => r.name.startsWith(STEM))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

/** Answers to the Data view's requests, kept back while `on` and let through by `release`. */
const late = { on: false, kept: [] as (() => void)[], asked: new Set<number>(), types: [] as string[] };

/** The Data view on a table of two rows, both named Before, from a file, in a project `name`
 * (two projects can't have one name, and a retry finds the one before it). */
async function open(page: Page, name: string) {
  Object.assign(late, { on: false, kept: [], asked: new Set(), types: [] });
  await page.routeWebSocket(/.*/, (ws) => {
    const server = ws.connectToServer();
    ws.onMessage((m) => {
      if (late.on && typeof m === "string") {
        const r = JSON.parse(m) as { id: number; method: string; params?: { type: string } };
        if (r.method === "data") (late.asked.add(r.id), late.types.push(r.params!.type));
      }
      server.send(m);
    });
    server.onMessage((m) => {
      const id = typeof m === "string" ? null : Number(m.readBigUInt64LE(0));
      if (id !== null && late.asked.has(id)) late.kept.push(() => ws.send(m));
      else ws.send(m);
    });
  });
  // The grid is a canvas: what it shows is what it draws.
  await page.addInitScript(() => {
    const w = window as unknown as { __drawn: string[] };
    w.__drawn = [];
    const draw = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function (...a) {
      w.__drawn.push(a[0]);
      return draw.apply(this, a);
    };
  });
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) {
    await coreRpc(page, { type: "discardAndClose" });
    await page.goto("/");
  }
  await page.getByRole("button", { name: "Start from a schema…" }).click();
  const d = page.getByRole("dialog", { name: "Start from a schema" });
  await d.getByRole("textbox", { name: "Tables and columns" }).fill("Customers: CustomerID int PK, Name text, City text, Spend decimal");
  await d.getByRole("textbox", { name: "Project name" }).fill(name);
  await d.getByRole("button", { name: "Create", exact: true }).click();
  await expect(d).toHaveCount(0, { timeout: 60_000 });
  rows("Before", "Before");
  const s = (await coreRpc(page, { type: "state" })) as State;
  await coreRpc(page, { type: "applyQueries", queries: [{ ...s.project.queries[0]!.definition, source: { kind: "csv", path: csv, header: true } }] });
  await page.reload();
  await page.getByRole("navigation", { name: "Views" }).getByRole("button", { name: "Data view", exact: true }).click();
  await expect(page.locator(".preview-sub")).toContainText("2 rows · 4 columns");
  await expect.poll(() => drawnLast(page, "Before")).toBeGreaterThan(-1);
}

const drawnLast = (page: Page, text: string) => page.evaluate((x) => (window as unknown as { __drawn: string[] }).__drawn.lastIndexOf(x), text);
/** Both new rows are drawn, and nothing of the old ones after them. */
async function expectNewRows(page: Page) {
  for (const name of ["After1", "After2"]) await expect.poll(async () => (await drawnLast(page, name)) > (await drawnLast(page, "Before")), { message: `${name} is drawn over Before`, timeout: 15_000 }).toBe(true);
}
async function selectName(page: Page) {
  const tables = page.getByRole("tree", { name: "Tables" });
  const leaf = tables.locator(".tree-leaf .tree-label", { hasText: /^Name$/ });
  if (!(await leaf.isVisible())) await tables.locator(".tree-chevron").first().click();
  await leaf.click();
  await expect(page.getByRole("complementary", { name: "Column properties" }).locator(".props-title")).toHaveText("Name");
}
const menu = (page: Page) => page.getByRole("dialog", { name: "Sort and filter Name" });
const tile = (page: Page, label: string) => page.locator(".stats .stat-tile, .stats .stat", { hasText: label }).first();
const distinct = (page: Page) => page.getByTestId("status-distinct");
const find = (page: Page) => page.locator(".findbar-input");
async function openFind(page: Page) {
  await expect(async () => {
    await page.keyboard.press("ControlOrMeta+f");
    await expect(find(page)).toBeVisible({ timeout: 1000 });
  }).toPass();
}
const refresh = (page: Page) => page.getByRole("button", { name: "Refresh", exact: true });

test("the grid, the statistics and the counts are of the new rows", async ({ page }) => {
  await open(page, `${STEM}-counts-${test.info().repeatEachIndex}-${test.info().retry}`);
  await selectName(page);
  await page.getByRole("button", { name: "Column statistics" }).click();
  await expect(distinct(page)).toHaveText("Name: 1 distinct value");
  await expect(tile(page, "Distinct")).toContainText(/Distinct\s*1/);
  await expect(page.locator(".stats figure")).toBeVisible();

  rows("After1", "After2");
  await refresh(page).click();
  await expect(distinct(page)).toHaveText("Name: 2 distinct values", { timeout: 15_000 });
  await expect(tile(page, "Distinct")).toContainText(/Distinct\s*2/);
  await expectNewRows(page);
  await expect(page.locator(".preview-sub")).toContainText("2 rows · 4 columns");
  if (shots) await page.screenshot({ path: `${shots}/refreshed.png` });
});

test("what is set and being written stays, and an open filter menu lists the new values", async ({ page }) => {
  await open(page, `${STEM}-kept-${test.info().repeatEachIndex}-${test.info().retry}`);
  await selectName(page);
  // Sorted and filtered, with a column being written and a search typed.
  await page.keyboard.press("Alt+ArrowDown");
  await menu(page).getByRole("menuitem", { name: "Sort Z to A" }).click();
  await page.keyboard.press("Alt+ArrowDown");
  await menu(page).getByRole("tab", { name: "Condition" }).click();
  await menu(page).getByRole("combobox", { name: "Condition" }).selectOption("isNotBlank");
  await menu(page).getByRole("button", { name: "Apply" }).click();
  await expect(page.locator(".chips .chip")).toHaveCount(2);
  await page.getByRole("button", { name: "New column" }).click();
  const formula = page.getByRole("group", { name: "Column formula bar" }).locator(".view-lines");
  await expect(formula).toContainText("Column");
  await page.getByRole("textbox", { name: "Column formula" }).focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("Half = 12345");
  await expect(formula).toContainText("12345");
  await openFind(page);
  await find(page).fill("After");
  await find(page).press("Enter");
  await expect(page.locator(".findbar-status")).toHaveText("No matches");

  // The menu closes at a click outside it, so the refresh comes as from elsewhere.
  await page.locator(".chips .chip-body").click();
  await expect(menu(page)).toBeVisible();
  await menu(page).getByRole("tab", { name: "Values" }).click();
  await menu(page).getByRole("option", { name: /^Before/ }).click();
  await expect(menu(page).getByRole("option", { name: /^Before/ })).toHaveAttribute("aria-selected", "false");
  // Marks this very view: one that is made anew hasn't got it.
  await page.locator(".dataview").evaluate((el) => el.setAttribute("data-same", "yes"));
  rows("After1", "After2");
  await refresh(page).dispatchEvent("click");
  await expect(menu(page).getByRole("option", { name: /^After1/ })).toBeVisible({ timeout: 15_000 });
  await expect(menu(page).getByRole("option", { name: /^After2/ })).toBeVisible();
  await expect(menu(page).getByRole("option", { name: /^Before/ })).toHaveCount(0);
  await menu(page).getByRole("button", { name: "Cancel" }).click();

  await expectNewRows(page);
  await expect(page.locator(".dataview")).toHaveAttribute("data-same", "yes");
  await expect(page.locator(".chips .chip")).toHaveCount(2);
  await expect(page.locator(".chips")).toContainText("Name ↓");
  await expect(formula).toContainText("12345");
  await expect(distinct(page)).toHaveText("Name: 2 distinct values");
  await expect(find(page)).toHaveValue("After");
  // What was found, or not, was about the old rows.
  await expect(page.locator(".findbar-status")).not.toContainText("No matches");
  await find(page).press("Enter");
  await expect(page.locator(".findbar-status")).toContainText("2 matching rows");
});

test("answers about the old rows that come late change nothing", async ({ page }) => {
  await open(page, `${STEM}-late-${test.info().repeatEachIndex}-${test.info().retry}`);
  await selectName(page);
  await openFind(page);
  await find(page).fill("Before");
  late.on = true;
  await find(page).press("Enter");
  await page.getByRole("button", { name: "Column statistics" }).click();
  await page.keyboard.press("Alt+ArrowDown");
  await menu(page).getByRole("menuitem", { name: "Sort Z to A" }).click();
  await page.keyboard.press("Alt+ArrowDown");
  await menu(page).getByRole("tab", { name: "Condition" }).click();
  await menu(page).getByRole("combobox", { name: "Condition" }).selectOption("isNotBlank");
  await menu(page).getByRole("button", { name: "Apply" }).click();
  await expect(page.locator(".chips .chip")).toHaveCount(2);
  await page.keyboard.press("Alt+ArrowDown");
  await expect(menu(page)).toBeVisible();
  await menu(page).getByRole("tab", { name: "Values" }).click();
  // Every one was asked, and answered about the old rows, before the refresh.
  await expect.poll(() => [...new Set(late.types)].sort()).toEqual(expect.arrayContaining(["count", "distinct", "find", "rows", "stats"]));
  await expect.poll(() => late.asked.size - late.kept.length).toBe(0);
  late.on = false;

  rows("After1", "After2");
  await refresh(page).dispatchEvent("click");
  await expect(menu(page).getByRole("option", { name: /^After1/ })).toBeVisible({ timeout: 15_000 });
  await expect(tile(page, "Distinct")).toContainText(/Distinct\s*2/);
  await expect(distinct(page)).toHaveText("Name: 2 distinct values");
  await expectNewRows(page);

  for (const send of late.kept) send();
  // A round trip on the same connection comes after them.
  await menu(page).getByRole("searchbox", { name: "Search values" }).or(menu(page).getByRole("textbox", { name: "Search values" })).fill("After2");
  await expect(menu(page).getByRole("option", { name: /^After1/ })).toHaveCount(0);
  await expect(menu(page).getByRole("option", { name: /^After2/ })).toBeVisible();
  await menu(page).getByRole("button", { name: "Cancel" }).click();
  await expect(tile(page, "Distinct")).toContainText(/Distinct\s*2/);
  await expect(distinct(page)).toHaveText("Name: 2 distinct values");
  await expect(page.locator(".findbar-status")).not.toContainText("matching");
  await expectNewRows(page);
});
