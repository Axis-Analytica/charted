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
  found ??= (await core(page)).queries.map((q) => q.definition);
}
/** The project's queries as the test found them. */
let found: NonNullable<Core["project"]>["queries"][number]["definition"][] | null = null;
/** The pages these tests add. */
const PAGES = ["Undo here", "Search here", "Swap here", "Narrow here"];
/** A press on the page beside its visuals: the report is in use, and nothing is selected. */
async function besideVisuals(page: Page) {
  await page.locator(".view-slot.is-report .canvas-scroll, .view-slot.is-report .page-area, .view-slot.is-report main").first().click({ position: { x: 5, y: 60 } });
  await page.keyboard.press("Escape");
  await expect(page.locator(".visual.is-selected")).toHaveCount(0);
}
/** What stands on screen, from the left. */
const shown = (page: Page) => page.locator(".views > .view-slot").evaluateAll((els) => els.sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left).map((e) => [...e.classList].find((c) => c.startsWith("is-"))!.slice(3)));
/** Drags a view's button from the left bar onto the left or the right half of the page. */
async function drag(page: Page, name: string, side: "left" | "right", then: string[]) {
  const b = (await page.getByRole("navigation", { name: "Views" }).getByRole("button", { name, exact: true }).boundingBox())!;
  const a = (await page.locator(".view-area").boundingBox())!;
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.down();
  await page.mouse.move(a.x + a.width * (side === "left" ? 0.2 : 0.8), a.y + a.height / 2, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => shown(page)).toEqual(then);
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

test.beforeEach(() => {
  found = null;
});
// Whatever a test got to: the specs that follow share the project.
test.afterEach(async ({ page }) => {
  const s = (await coreRpc(page, { type: "state" })) as Core & { workspace: { active: string; profiles: { id: string; layout: { split?: object } }[] } };
  const { layout } = s.workspace.profiles.find((p) => p.id === s.workspace.active)!;
  if (layout.split) await coreRpc(page, { type: "setLayout", layout: { ...layout, split: undefined } });
  if (!s.project || !found) return;
  const now = s.project.queries.map((q) => q.definition);
  const sorted = (all: typeof now) => JSON.stringify([...all].sort((a, b) => a.id.localeCompare(b.id)));
  if (sorted(now) !== sorted(found)) await coreRpc(page, { type: "applyQueries", base: now, queries: found });
  for (const p of s.project.model.report.pages.filter((p) => PAGES.includes(p.name))) await coreRpc(page, { type: "commit", label: "Delete page", changes: [{ op: "removePage", page: p.id }] });
});
// The specs after this one expect a first start: no project open, none among the recent. What
// the tests saved is saved again without it.
test.afterAll(async ({ browser }, { project }) => {
  const page = await browser.newPage({ baseURL: project.use.baseURL });
  await page.goto("/");
  type State = Core & { recent: { path: string }[] };
  if (((await coreRpc(page, { type: "state" })) as State).project) {
    await coreRpc(page, { type: "save" });
    await coreRpc(page, { type: "closeProject" });
  }
  for (const r of ((await coreRpc(page, { type: "state" })) as State).recent) await coreRpc(page, { type: "forgetRecent", path: r.path });
  await page.close();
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
  await page.getByRole("button", { name: "New column", exact: true }).click();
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
  // Another view on its left, the two changing places and back, another in the other's place.
  await drag(page, "Model view", "left", ["model", "data"]);
  await kept();
  await drag(page, "Data view", "left", ["data", "model"]);
  await kept();
  await drag(page, "Data view", "right", ["model", "data"]);
  await kept();
  await drag(page, "Transform data", "left", ["query", "data"]);
  await kept();
  await drag(page, "Data view", "left", ["data", "query"]);
  await kept();
  await closeSecond(page).click();
  await expect(page.locator(".views")).toHaveCount(0);
  await kept();
  // It is still a column that can be saved.
  await box.focus();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await core(page)).model.tables.find((t) => t.name === "Product")!.columns.map((c) => c.name)).toContain("MyImportantWork");
  await coreRpc(page, { type: "undo" });
});

// The core answers late when it is busy. A view let go on the page meanwhile lands beside
// what is there by then: it doesn't take the place of the view the user kept.
for (const when of ["before the drag", "during the drag"]) {
  test(`a view dragged in while another is closing goes beside the one that stays (closed ${when})`, async ({ page }) => {
    const late = { on: false, kept: [] as (() => void)[] };
    await page.routeWebSocket(/.*/, (ws) => {
      const server = ws.connectToServer();
      ws.onMessage((m) => {
        if (late.on && typeof m === "string" && m.includes('"setLayout"')) late.kept.push(() => server.send(m));
        else server.send(m);
      });
      server.onMessage((m) => ws.send(m));
    });
    await openSample(page);
    await view(page, "Data view");
    await page.getByRole("tree", { name: "Tables" }).locator(".tree-label", { hasText: /^Product$/ }).click();
    await page.getByRole("button", { name: "New column", exact: true }).click();
    const bar = "Column formula bar";
    await expect(page.getByRole("group", { name: bar }).locator(".view-lines")).toBeVisible({ timeout: 20_000 });
    await page.getByRole("group", { name: bar }).getByRole("textbox").focus();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("MyImportantWork = 42");
    await beside(page, "A second report beside it");
    await expect.poll(() => shown(page)).toEqual(["data", "report"]);

    const b = (await page.getByRole("navigation", { name: "Views" }).getByRole("button", { name: "Model view", exact: true }).boundingBox())!;
    const a = (await page.locator(".view-area").boundingBox())!;
    const answer = async () => {
      late.on = false;
      for (const send of late.kept.splice(0)) send();
    };
    late.on = true;
    if (when === "before the drag") await closeSecond(page).click();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    await page.mouse.down();
    if (when === "during the drag") await closeSecond(page).dispatchEvent("click");
    await expect.poll(() => late.kept.length).toBe(1);
    await page.mouse.move(a.x + a.width * 0.2, a.y + a.height / 2, { steps: 6 });
    if (when === "during the drag") {
      await answer();
      await expect(page.locator(".views")).toHaveCount(0);
    }
    await page.mouse.up();
    await answer();
    await expect.poll(() => shown(page)).toEqual(["model", "data"]);
    await expect.poll(() => written(page, bar)).toBe("MyImportantWork = 42");
  });
}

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
  await sort(page);
  // A step's name is kept as soon as the keyboard leaves it, and leaves with nothing.
  await steps(page).last().dblclick();
  const name = page.locator(".qe-step input");
  await expect(name).toBeVisible();
  await name.fill("Half a na");
  // Marks this very editor: one that is made anew hasn't got it.
  await page.locator(".view-slot.is-query main").first().evaluate((el) => el.setAttribute("data-same", "yes"));
  const editor = async () => {
    await expect(page.locator(".view-slot.is-query main").first()).toHaveAttribute("data-same", "yes");
    await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue("Product");
  };
  await beside(page, "The model beside it");
  await editor();
  await expect(steps(page).last()).toContainText("Half a na");
  await closeSecond(page).click();
  await expect(steps(page).last()).toContainText("Half a na");
  await drag(page, "Model view", "left", ["model", "query"]);
  await editor();
  await drag(page, "Model view", "right", ["query", "model"]);
  await editor();
  await closeSecond(page).click();
  await editor();
  await expect(steps(page).last()).toContainText("Half a na");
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
  await drag(page, "Data view", "left", ["data", "model"]);
  await expect(zoom).toHaveText(was!);
  await drag(page, "Data view", "right", ["model", "data"]);
  await closeSecond(page).click();
  await expect(page.locator(".views")).toHaveCount(0);
  await expect(zoom).toHaveText(was!);
});

test("a long table stays where it was scrolled to as views open, close and change places", async ({ page }) => {
  await openSample(page);
  await view(page, "Data view");
  await page.getByRole("tree", { name: "Tables" }).locator(".tree-label", { hasText: /^Customer$/ }).click();
  const grid = page.locator(".dataview .dvn-scroller");
  await expect(grid).toBeVisible();
  const box = (await grid.boundingBox())!;
  await page.mouse.move(box.x + 200, box.y + 200);
  await page.mouse.wheel(0, 3000);
  const top = () => grid.evaluate((e) => Math.round(e.scrollTop));
  await expect.poll(top).toBe(3000);
  await page.locator(".dataview").evaluate((el) => el.setAttribute("data-same", "yes"));
  const same = async () => {
    await expect(page.locator(".dataview")).toHaveAttribute("data-same", "yes");
    await expect.poll(top).toBe(3000);
  };
  await beside(page, "The model beside it");
  await same();
  await drag(page, "Data view", "right", ["model", "data"]);
  await same();
  await drag(page, "Data view", "left", ["data", "model"]);
  await same();
  await closeSecond(page).click();
  await expect(page.locator(".views")).toHaveCount(0);
  await same();
  await drag(page, "Model view", "left", ["model", "data"]);
  await same();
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
/** The controls of the views' toolbars that don't get a click at their own middle, or that
 * are cut off. */
const missed = (page: Page) =>
  page.locator(".view-area .toolbar").evaluateAll((bars) => {
    if (!bars.some((b) => b.querySelector(".view-close"))) return ["no × in a toolbar"];
    return bars.flatMap((bar) => {
      const box = bar.getBoundingClientRect();
      const all = [...bar.querySelectorAll<HTMLElement>("button")].filter((b) => b.getBoundingClientRect().width > 0);
      return all
        .filter((b) => {
          const r = b.getBoundingClientRect();
          const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
          return r.left < box.left - 0.5 || r.right > box.right + 0.5 || !at || !b.contains(at);
        })
        .map((b) => `${bar.getAttribute("aria-label")}: ${b.getAttribute("aria-label") || b.textContent}`);
    });
  });

const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36";
for (const locale of ["en", "da", "ar"])
  test(`every control of a view beside another can be pressed, however narrow it is (${locale})`, async ({ page: first, browser }) => {
    test.setTimeout(240_000);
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
        // Beside each of the others, by the order of the left bar.
        for (const [i, one] of ["report", "data", "model", "query"].entries()) {
          if (one === kind && one !== "report") continue;
          await page.locator(".rail nav button").nth(i).click();
          await expect(page.locator(`.view-slot.is-${one}`).first()).toBeVisible();
          await expect(page.locator(".view-slot")).toHaveCount(2);
          for (const to of [1, 0] as const) {
            await divide(page, to);
            await expect.poll(() => missed(page), { message: `${width} ${one} and ${kind}, ${to}` }).toEqual([]);
          }
        }
      }
    }
    await page.context().close();
    await coreRpc(first, { type: "setLayout", layout });
  });

test("the × of a narrow report can be pressed with visuals selected, and the tools are under More", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 900 });
  await openSample(page);
  await newPage(page, "Narrow here");
  const types = page.getByRole("toolbar", { name: "Visual types" });
  for (const n of [1, 2]) {
    // With one selected, a type is given to that one.
    await besideVisuals(page);
    await types.getByRole("button", { name: "Card", exact: true }).click();
    await expect(page.locator(".visual")).toHaveCount(n);
  }
  await drag(page, "Model view", "left", ["model", "report"]);
  await divide(page, 1);
  const more = page.locator(".view-slot.is-report .toolbar").getByRole("button", { name: "More" });
  for (const selected of [1, 2]) {
    // The one just added is selected; then both.
    if (selected === 2) {
      await divide(page, 0);
      await besideVisuals(page);
      await page.keyboard.press("ControlOrMeta+a");
      await divide(page, 1);
    }
    await expect(page.locator(".visual.is-selected")).toHaveCount(selected);
    await expect.poll(() => missed(page), { message: `${selected} selected` }).toEqual([]);
    await more.click();
    for (const tool of ["Bring to front", "Send to back", ...(selected === 2 ? ["Align left"] : [])]) await expect(page.getByRole("menuitem", { name: tool })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
  }
  await shoot(page, "narrow-selected");
  await closeSecond(page).click();
  await expect(page.locator(".views")).toHaveCount(0);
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
  await besideVisuals(page);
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
  await besideVisuals(page);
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
});

test("undo stays with the view that was last used when the two change places", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Swap here");
  await beside(page, "Transform data beside it");
  const before = await sort(page);
  const visuals = async () => (await core(page)).model.report.pages.find((p) => p.name === "Swap here")?.visuals.length ?? -1;
  await page.getByRole("toolbar", { name: "Visual types" }).getByRole("button", { name: "Card", exact: true }).click();
  await expect.poll(visuals).toBe(1);
  // The report was used last, and is the second now.
  await drag(page, "Report view", "right", ["query", "report"]);
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(visuals).toBe(0);
  await expect(steps(page)).toHaveCount(before + 1);
  // And the other way round.
  await steps(page).first().click();
  await drag(page, "Report view", "left", ["report", "query"]);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(steps(page)).toHaveCount(before);
  expect(await visuals()).toBe(0);
});

test("Enter in the visuals' search adds the one that was named", async ({ page }) => {
  await openSample(page);
  await newPage(page, "Search here");
  for (const [n, typed] of ["KPI", "stacked column"].entries()) {
    await besideVisuals(page);
    await page.getByRole("textbox", { name: "Search visuals" }).fill(typed);
    await page.keyboard.press("Enter");
    // A new visual is selected once it is there, and a pick then changes its type. So it has
    // to be there before the next round lets go of it.
    await expect(page.locator(".visual")).toHaveCount(n + 1);
    await expect(page.locator(".visual.is-selected")).toHaveCount(1);
  }
  const types = async () => (await core(page)).model.report.pages.find((p) => p.name === "Search here")!.visuals.map((v) => v.visualType);
  await expect.poll(types).toEqual(["kpi", "stackedColumnChart"]);
});
