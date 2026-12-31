// Work isn't lost: changes in Transform data meet what the project got since, what is being
// written survives another view opening or closing beside it, and undo stays in its view.
import { expect, type Page, test } from "@playwright/test";
import { chmodSync, statSync } from "node:fs";
import { dirname } from "node:path";
import { coreRpc, newPage, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const shoot = async (page: Page, name: string) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
};
type Core = {
  project: {
    model: { tables: { id: string; name: string; source: string; columns: { name: string }[] }[]; report: { pages: { id: string; name: string; visuals: { visualType: string }[] }[] } };
    queries: { definition: { id: string; name: string; table: string; steps: { op: string }[] } }[];
    tables: { id: string; rows: number }[];
  } | null;
};
const core = async (page: Page) => ((await coreRpc(page, { type: "state" })) as Core).project!;
const explore = (page: Page) => page.getByRole("button", { name: "Explore the sample" });

async function openSample(page: Page) {
  await page.goto("/");
  await expect(explore(page).or(page.locator(".shell"))).toBeVisible();
  if (await explore(page).isVisible()) await explore(page).click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  await view(page, "Report view");
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
}
const view = (page: Page, name: string) => page.getByRole("navigation", { name: "Views" }).getByRole("button", { name, exact: true }).click();
async function beside(page: Page, item: string) {
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: item, exact: true }).click();
  await expect(page.locator(".views")).toHaveCount(item === "One view" ? 0 : 1);
}
const closeSecond = (page: Page) => page.getByRole("button", { name: "Close this view" });
const steps = (page: Page) => page.locator(".qe-step");
async function pick(page: Page, name: string) {
  await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: new RegExp(`^${name}$`) }) }).click();
  await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue(name);
}
async function sort(page: Page) {
  await pick(page, "Product");
  const before = await steps(page).count();
  await page.getByRole("button", { name: "Column options for Category" }).click();
  await page.getByRole("menuitem", { name: "Sort ascending" }).click();
  await expect(steps(page)).toHaveCount(before + 1);
  return before;
}
async function dateTable(page: Page, name: string) {
  await view(page, "Model view");
  await page.getByRole("button", { name: "New date table" }).click();
  const dialog = page.getByRole("dialog", { name: "New date table" });
  await dialog.getByRole("textbox", { name: "Name" }).fill(name);
  for (const box of await dialog.getByRole("checkbox").all()) if (await box.isChecked()) await box.uncheck();
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(dialog).toBeHidden({ timeout: 30_000 });
}
async function save(page: Page) {
  await page.keyboard.press("ControlOrMeta+s");
  await expect(page.locator(".dirty-dot")).toHaveCount(0);
}
/** Product's steps in the project. (The editor lists its source as a step as well.) */
const activeProfile = async (page: Page) => {
  const { workspace: w } = (await coreRpc(page, { type: "state" })) as unknown as { workspace: { active: string; profiles: { id: string; layout: object }[] } };
  return w.profiles.find((p) => p.id === w.active)!;
};
const productSteps = async (page: Page) => (await core(page)).queries.find((q) => q.definition.name === "Product")!.definition.steps;
/** Takes the test's table and step out again, for the specs that share the project. */
async function asItWas(page: Page, before: number) {
  const { queries } = await core(page);
  const now = queries.map((q) => q.definition);
  await coreRpc(page, { type: "applyQueries", base: now, queries: now.filter((q) => q.name !== "Calendar2").map((q) => (q.name === "Product" ? { ...q, steps: q.steps.slice(0, before - 1) } : q)) });
  await coreRpc(page, { type: "save" });
}

test.afterEach(async ({ page }) => {
  if (await page.locator(".views").count()) await beside(page, "One view");
});

test("a table made and saved after a change in Transform data began outlives Apply and save", async ({ page }) => {
  await openSample(page);
  await view(page, "Transform data");
  const before = await sort(page);
  await dateTable(page, "Calendar2");
  await save(page);
  const made = (await core(page)).model.tables.find((t) => t.name === "Calendar2")!;
  expect(made.columns.length).toBeGreaterThan(5);

  await page.keyboard.press("ControlOrMeta+w");
  await page.getByRole("dialog", { name: "Apply your changes in Transform data?" }).getByRole("button", { name: "Apply and save" }).click();
  await expect(explore(page)).toBeVisible({ timeout: 30_000 });
  await explore(page).click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  const p = await core(page);
  // From disk: the same table with its columns and its rows, its query, and the sort too.
  expect(p.model.tables.find((t) => t.name === "Calendar2")).toEqual(made);
  expect(p.tables.find((t) => t.id === made.id)!.rows).toBeGreaterThan(300);
  expect(p.queries.map((q) => q.definition.name)).toContain("Calendar2");
  expect((await productSteps(page)).slice(before - 1).map((s) => s.op)).toEqual(["sortRows"]);
  await asItWas(page, before);
});

/** The question about Transform data, answered. */
const applyAndSave = (page: Page) => page.getByRole("dialog", { name: "Apply your changes in Transform data?" }).getByRole("button", { name: "Apply and save" }).click();
/** Both sides' work is in the open project: the table made meanwhile, and the sort. */
async function bothAreThere(page: Page, before: number) {
  const p = await core(page);
  const made = p.model.tables.find((t) => t.name === "Calendar2")!;
  expect(p.tables.find((t) => t.id === made.id)!.rows).toBeGreaterThan(300);
  expect((await productSteps(page)).slice(before - 1).map((s) => s.op)).toEqual(["sortRows"]);
}

test("quitting and going to another project keep both sides' work, too", async ({ page }) => {
  // Another project to go to.
  await page.goto("/");
  await expect(explore(page).or(page.locator(".shell"))).toBeVisible();
  const open = (await coreRpc(page, { type: "state" })) as Core;
  if (open.project) await coreRpc(page, { type: "discardAndClose" });
  const name = `Elsewhere ${test.info().retry}`;
  const other = ((await coreRpc(page, { type: "newProject", name, dir: null })) as { project: { path: string } }).project.path;
  await coreRpc(page, { type: "save" });
  await coreRpc(page, { type: "closeProject" });

  await openSample(page);
  const home = ((await coreRpc(page, { type: "state" })) as { project: { path: string } }).project.path;
  await view(page, "Transform data");
  const before = await sort(page);
  await dateTable(page, "Calendar2");
  await page.keyboard.press("ControlOrMeta+q");
  await applyAndSave(page);
  // The window stays in a test, with everything saved.
  await expect.poll(async () => ((await coreRpc(page, { type: "state" })) as { project: { dirty: boolean } }).project.dirty, { timeout: 30_000 }).toBe(false);
  await bothAreThere(page, before);
  await asItWas(page, before);
  await page.reload();

  await view(page, "Transform data");
  await sort(page);
  await dateTable(page, "Calendar2");
  await page.evaluate((p) => {
    (window as unknown as { __chartedPick: () => string }).__chartedPick = () => p;
  }, other);
  await page.keyboard.press("ControlOrMeta+o");
  await applyAndSave(page);
  await expect(page.locator(".topbar")).toContainText(name, { timeout: 30_000 });
  // From disk again.
  await coreRpc(page, { type: "openProject", path: home });
  await bothAreThere(page, before);
  await asItWas(page, before);
  const s = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of s.recent.filter((r) => r.name === name)) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

test("a save that fails loses nothing, and the project stays open", async ({ page }) => {
  test.skip(process.platform === "win32", "A folder can't be closed to writing in this way on Windows");
  await openSample(page);
  await view(page, "Transform data");
  const before = await sort(page);
  await dateTable(page, "Calendar2");
  const path = ((await coreRpc(page, { type: "state" })) as { project: { path: string } }).project.path;
  const dir = statSync(path).isDirectory() ? path : dirname(path);
  chmodSync(dir, 0o555);
  try {
    await page.keyboard.press("ControlOrMeta+w");
    await applyAndSave(page);
    // Applied, but not saved: that is asked about, and Cancel keeps the project.
    const unsaved = page.getByRole("dialog", { name: /^Save changes before/ });
    await expect(unsaved).toBeVisible({ timeout: 30_000 });
    await unsaved.getByRole("button", { name: "Save", exact: true }).click();
    await expect(page.locator(".toast").filter({ hasText: /save|permission|denied/i }).first()).toBeVisible();
    await expect(unsaved).toBeVisible();
    await unsaved.getByRole("button", { name: "Cancel" }).click();
    await bothAreThere(page, before);
    await expect(page.locator(".dirty-dot")).toHaveCount(1);
  } finally {
    chmodSync(dir, 0o755);
  }
  await save(page);
  await coreRpc(page, { type: "closeProject" });
  await coreRpc(page, { type: "openProject", path });
  await bothAreThere(page, before);
  await asItWas(page, before);
});

test("Close & Apply keeps what the project got since", async ({ page }) => {
  await openSample(page);
  await view(page, "Transform data");
  const before = await sort(page);
  await dateTable(page, "Calendar2");
  await view(page, "Transform data");
  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  const p = await core(page);
  expect(p.model.tables.map((t) => t.name)).toContain("Calendar2");
  expect(await productSteps(page)).toHaveLength(before);
  // The editor has it too now.
  await view(page, "Transform data");
  await pick(page, "Calendar2");
  await asItWas(page, before);
});

test("a query changed on both sides is refused, and nothing is lost", async ({ page }) => {
  await openSample(page);
  await view(page, "Transform data");
  const before = await sort(page);
  const now = (await core(page)).queries.map((q) => q.definition);
  const theirs = { op: "keepTopRows", count: 5 };
  await coreRpc(page, { type: "applyQueries", base: now, queries: now.map((q) => (q.name === "Product" ? { ...q, steps: [...q.steps, theirs] } : q)) });
  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.getByRole("alert").or(page.locator(".toast")).filter({ hasText: /Product.*changed/ }).first()).toBeVisible();
  // Both are there: theirs in the project, the user's in the editor.
  expect((await productSteps(page)).at(-1)).toMatchObject({ op: "keepTopRows" });
  await expect(steps(page)).toHaveCount(before + 1);
  await expect(page.getByRole("button", { name: "Close & Apply" })).toBeEnabled();
  await shoot(page, "both-changed");
  await asItWas(page, before);
});

/** The text of the editor on screen (Monaco draws spaces as no-break spaces). */
const written = async (page: Page, bar: string) => ((await page.getByRole("group", { name: bar }).locator(".view-lines").textContent()) ?? "").replace(/\u00a0/g, " ");

test("a column being written survives views opening and closing beside it", async ({ page }) => {
  await openSample(page);
  await view(page, "Data view");
  await page.getByRole("tree", { name: "Tables" }).locator(".tree-label", { hasText: /^Product$/ }).click();
  await page.getByRole("button", { name: "New column" }).click();
  const bar = "Column formula bar";
  const box = page.getByRole("group", { name: bar }).getByRole("textbox");
  await expect(page.getByRole("group", { name: bar }).locator(".view-lines")).toBeVisible({ timeout: 20_000 });
  await box.focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("MyImportantWork = 42");
  const kept = async () => expect.poll(() => written(page, bar), { timeout: 4000 }).toBe("MyImportantWork = 42");
  await kept();
  for (const item of ["The model beside it", "Transform data beside it", "A second report beside it"]) {
    await beside(page, item);
    await kept();
    await closeSecond(page).click();
    await expect(page.locator(".views")).toHaveCount(0);
    await kept();
  }
  // Undoing and redoing the layout, too.
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: "Undo layout change" }).click();
  await expect(page.locator(".views")).toHaveCount(1);
  await kept();
  await closeSecond(page).click();
  await kept();
  // It is still a column that can be saved.
  await box.focus();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await core(page)).model.tables.find((t) => t.name === "Product")!.columns.map((c) => c.name)).toContain("MyImportantWork");
  await coreRpc(page, { type: "undo" });
});

test("a measure being written in the report survives a view opening and closing beside it", async ({ page }) => {
  await openSample(page);
  await page.getByRole("button", { name: "New measure", exact: true }).first().click();
  const box = page.getByRole("textbox", { name: "Measure formula" });
  await expect(box).toBeVisible({ timeout: 20_000 });
  await expect(page.locator(".formula-bar .view-lines")).toBeVisible({ timeout: 20_000 });
  await box.focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("Unfinished = SUM(");
  const text = async () => ((await page.locator(".formula-bar .view-lines").textContent()) ?? "").replace(/\u00a0/g, " ");
  await expect.poll(text).toContain("Unfinished = SUM(");
  const was = await text();
  for (const item of ["The model beside it", "The data beside it", "Transform data beside it"]) {
    await beside(page, item);
    await expect.poll(text, { timeout: 4000 }).toBe(was);
    await closeSecond(page).click();
    await expect(page.locator(".views")).toHaveCount(0);
    await expect.poll(text, { timeout: 4000 }).toBe(was);
  }
  await page.getByRole("button", { name: "Close formula bar" }).click();
});

test("the place in Transform data and in the model survives a view closing beside them", async ({ page }) => {
  await openSample(page);
  await view(page, "Transform data");
  await pick(page, "Store");
  // A step half named is unfinished text of its own.
  await steps(page).last().dblclick();
  const name = page.locator(".qe-step input");
  const renames = (await name.count()) > 0;
  if (renames) await name.fill("Half a na");
  await beside(page, "The model beside it");
  if (renames) await expect(name).toHaveValue("Half a na");
  await closeSecond(page).click();
  await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue("Store");
  if (renames) {
    await expect(name).toHaveValue("Half a na");
    await name.press("Escape");
  }
  await view(page, "Model view");
  const zoom = page.locator(".model-zoom");
  // Laid out and fitted to the view first.
  await expect(page.locator(".model-card").first()).toBeVisible();
  const usual = await zoom.textContent();
  await page.getByRole("button", { name: "Zoom in" }).click();
  await expect(zoom).not.toHaveText(usual!);
  const was = await zoom.textContent();
  await beside(page, "The data beside it");
  await expect(zoom).toHaveText(was!);
  await closeSecond(page).click();
  await expect(page.locator(".views")).toHaveCount(0);
  await expect(zoom).toHaveText(was!);
});

/** Drags the divider as far as it goes: 1 to the end of the window, 0 to its start. */
async function divide(page: Page, to: 0 | 1) {
  const d = (await page.locator(".view-divider").boundingBox())!;
  const a = (await page.locator(".views").boundingBox())!;
  const rtl = await page.evaluate(() => document.documentElement.dir === "rtl");
  await page.mouse.move(d.x + d.width / 2, d.y + 300);
  await page.mouse.down();
  await page.mouse.move(a.x + a.width * (rtl ? 1 - to : to), d.y + 300, { steps: 4 });
  await page.mouse.up();
  // As far as it goes, and kept: what is asked next is about this layout.
  await expect.poll(async () => ((await activeProfile(page)).layout as { split?: { ratio: number } }).split?.ratio).toBeCloseTo(to ? 0.8 : 0.2, 2);
}
/** The controls of the second view's toolbar that don't get a click at their own middle, or
 * that are cut off. */
const missed = (page: Page) =>
  page.locator(".toolbar", { has: page.locator(".view-close") }).evaluateAll((bars) => {
    const bar = bars[0];
    if (!bar) return ["no × in a toolbar"];
    const box = bar.getBoundingClientRect();
    const all = [...bar.querySelectorAll<HTMLElement>("button")].filter((b) => b.getBoundingClientRect().width > 0);
    return all
      .filter((b) => {
        const r = b.getBoundingClientRect();
        const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return r.left < box.left || r.right > box.right || !at || !b.contains(at);
      })
      .map((b) => b.getAttribute("aria-label") || b.textContent);
  });

const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36";
for (const locale of ["en", "da", "ar"])
  test(`every control of a view beside another can be pressed, however narrow it is (${locale})`, async ({ page: first, browser }) => {
    test.setTimeout(120_000);
    await openSample(first);
    const { layout } = await activeProfile(first);
    const page = await (await browser.newContext({ locale, userAgent: UA })).newPage();
    for (const width of [1600, 1000]) {
      await page.setViewportSize({ width, height: 900 });
      for (const kind of ["query", "model", "data", "report"]) {
        await coreRpc(first, { type: "setLayout", layout: { ...layout, split: { view: kind, ratio: 0.5 } } });
        await page.goto("/");
        const bar = kind === "report" ? page.locator(".view-area > .toolbar") : page.locator(`.view-slot.is-${kind} .toolbar`);
        await expect(bar).toBeVisible({ timeout: 30_000 });
        for (const to of [1, 0] as const) {
          await divide(page, to);
          await expect.poll(() => missed(page), { message: `${width} ${kind} ${to}` }).toEqual([]);
        }
      }
    }
    await page.context().close();
    await coreRpc(first, { type: "setLayout", layout });
  });

test("Close & Apply applies when it is pressed in the narrowest view", async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await openSample(page);
  await beside(page, "Transform data beside it");
  const before = await sort(page);
  await divide(page, 1);
  await expect.poll(() => missed(page)).toEqual([]);
  await shoot(page, "narrow-second");
  const b = (await page.getByRole("button", { name: "Close & Apply" }).boundingBox())!;
  await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
  await expect.poll(async () => (await productSteps(page)).length, { timeout: 30_000 }).toBe(before);
  await asItWas(page, before);
});

test("undo and redo stay in the view that was last used", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Undo here");
  await page.getByRole("toolbar", { name: "Visual types" }).getByRole("button", { name: "Card", exact: true }).click();
  const visuals = async () => (await core(page)).model.report.pages.find((p) => p.name === "Undo here")?.visuals.length ?? -1;
  await expect.poll(visuals).toBe(1);
  await beside(page, "Transform data beside it");
  const before = await sort(page);
  // Transform data was used last: its sort goes, the card stays.
  await page.keyboard.press("ControlOrMeta+z");
  await expect(steps(page)).toHaveCount(before);
  expect(await visuals()).toBe(1);
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect(steps(page)).toHaveCount(before + 1);
  // The buttons at the top do what the keys do.
  await page.getByRole("button", { name: "Undo in the query editor" }).click();
  await expect(steps(page)).toHaveCount(before);
  await page.getByRole("button", { name: "Redo in the query editor" }).click();
  await expect(steps(page)).toHaveCount(before + 1);
  // Then the report: the card goes and comes back, the sort stays.
  await page.locator(".view-slot.is-report .canvas-scroll, .view-slot.is-report .page-area, .view-slot.is-report main").first().click({ position: { x: 5, y: 60 } });
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(visuals).toBe(0);
  await expect(steps(page)).toHaveCount(before + 1);
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect.poll(visuals).toBe(1);
  await expect(steps(page)).toHaveCount(before + 1);
  // The layout has an undo of its own, and neither takes the other's.
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: "Undo layout change" }).click();
  await expect(page.locator(".views")).toHaveCount(0);
  expect(await visuals()).toBe(1);
  await page.locator(".view-slot.is-report .canvas-scroll, .view-slot.is-report .page-area, .view-slot.is-report main").first().click({ position: { x: 5, y: 60 } });
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(visuals).toBe(0);
  await expect(page.locator(".views")).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect.poll(visuals).toBe(1);
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: "Redo layout change" }).click();
  await expect(page.locator(".views")).toHaveCount(1);
  await expect(steps(page)).toHaveCount(before + 1);
  // As it was.
  await steps(page).first().click();
  await page.keyboard.press("ControlOrMeta+z");
  await expect(steps(page)).toHaveCount(before);
  const p = (await core(page)).model.report.pages.find((x) => x.name === "Undo here")!;
  await coreRpc(page, { type: "commit", label: "Delete page", changes: [{ op: "removePage", page: p.id }] });
});

test("Enter in the visuals' search adds the one that was named", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Search here");
  await page.getByRole("textbox", { name: "Search visuals" }).fill("KPI");
  await page.keyboard.press("Enter");
  const types = async () => (await core(page)).model.report.pages.find((p) => p.name === "Search here")!.visuals.map((v) => v.visualType);
  await expect.poll(types).toEqual(["kpi"]);
  const p = (await core(page)).model.report.pages.find((x) => x.name === "Search here")!;
  await coreRpc(page, { type: "commit", label: "Delete page", changes: [{ op: "removePage", page: p.id }] });
});
