// What the agent sees of a project whose rows charted made up, with data access off: its
// pages, but not the user's own pictures or a choice left from other data; until other data
// comes in, or the user says no. The rule itself is tested in crates/agent/tests/made_up.rs.
import { expect, type Page, test } from "@playwright/test";
import { existsSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { closeExtraPanes, coreRpc } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const tmp = process.env.CHARTED_E2E_TMP!;
const SAW = join(tmp, "agent-saw.png");
const SECRET = "Agnete Real-Person";
const STEM = "madeup-agent";

const pane = (page: Page) => page.locator(".agent-pane");
const note = (page: Page) => pane(page).getByRole("note");

type State = { project: { path: string; allMadeUp: boolean; queries: { definition: Record<string, unknown> }[]; model: { tables: { id: string; name: string; columns: { id: string; name: string }[] }[]; report: { pages: { id: string }[] } } } };
const state = (page: Page) => coreRpc(page, { type: "state" }) as Promise<State>;

test.setTimeout(120_000);

test.afterEach(async ({ page }) => {
  await closeExtraPanes(page);
  await coreRpc(page, { type: "discardAndClose" });
  const s = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of s.recent.filter((r) => r.name.startsWith(STEM))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

async function start(page: Page, name: string) {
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
}

/** A visual as the core takes it. */
const visual = (id: string, visualType: string, y: number, height: number, roles: object, objects: object, selection: object | null = null) => ({ id, visualType, position: { x: 16, y, width: 420, height, z: 1 }, roles, objects, filters: [], selection });

async function ask(page: Page, text: string) {
  const turns = pane(page).locator(".agent-turn");
  const before = await turns.count();
  await pane(page).getByRole("textbox", { name: "Ask the agent" }).fill(text);
  await pane(page).getByRole("button", { name: "Send", exact: true }).click();
  const agree = page.getByRole("dialog").getByRole("button", { name: "Agree and send" });
  await expect(agree.or(turns.nth(before))).toBeVisible();
  if (await agree.isVisible()) {
    await expect(page.getByRole("dialog")).toContainText("charted made up all of this project's data");
    if (shots) {
      // The dialog fades in.
      await page.waitForTimeout(500);
      await page.screenshot({ path: `${shots}/consent.png` });
    }
    await agree.click();
  }
  const turn = turns.nth(before);
  await expect(turn).toBeVisible();
  await expect(turn.locator(".agent-working")).toHaveCount(0, { timeout: 40_000 });
  return turn;
}

test("the agent sees made-up pages, without pictures and old choices, until other data comes in", async ({ page }) => {
  await start(page, STEM);
  const s = await state(page);
  const t = s.project.model.tables[0]!;
  const column = (name: string) => ({ kind: "column", table: t.id, column: t.columns.find((c) => c.name === name)!.id });
  const field = (name: string, aggregation: string | null = null) => ({ field: column(name), aggregation });
  const home = s.project.model.report.pages[0]!.id;
  const add = (v: object) => ({ op: "addVisual", page: home, visual: v, index: null });
  await coreRpc(page, {
    type: "commit",
    label: "Set up",
    changes: [
      // Chosen when the project had other data.
      add(visual("s", "slicer", 16, 80, { field: [field("Name")] }, {}, { kind: "basic", values: [SECRET], exclude: false })),
      add(visual("p", "image", 112, 100, {}, { image: { src: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==" } })),
      add(visual("c", "barChart", 230, 300, { category: [field("City")], values: [field("Spend", "sum")] }, {})),
    ],
  });
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  // On the canvas the user sees their own choice and picture.
  await expect(page.locator(".slicer-dropdown-btn")).toContainText(SECRET);
  await expect(page.locator("img.image-visual")).toHaveCount(1);

  if (!(await pane(page).isVisible())) await page.keyboard.press("ControlOrMeta+i");
  await expect(note(page)).toContainText("The agent can see this project's pages and values, because charted made up all of its data.");
  if (shots) await page.screenshot({ path: `${shots}/pane-on.png` });

  // Everything that is ever in the page drawn for the agent.
  await page.evaluate(() => {
    const w = window as unknown as { __drawn: string[]; __pictures: number };
    w.__drawn = [];
    w.__pictures = 0;
    new MutationObserver(() => {
      const el = document.querySelector<HTMLElement>(".agent-snapshot");
      if (!el) return;
      w.__drawn.push(el.innerHTML);
      w.__pictures = Math.max(w.__pictures, el.querySelectorAll("img").length);
    }).observe(document.body, { childList: true, subtree: true, characterData: true });
  });
  rmSync(SAW, { force: true });
  let turn = await ask(page, "look at this page");
  await expect(turn.locator(".agent-text")).toContainText("I saw the page: a PNG");
  expect(existsSync(SAW)).toBe(true);
  const drawn = await page.evaluate(() => (window as unknown as { __drawn: string[] }).__drawn);
  expect(drawn.length).toBeGreaterThan(0);
  expect(drawn.at(-1)).toContain("A picture");
  expect(drawn.at(-1)).toContain("Another value");
  expect(drawn.join("")).not.toContain(SECRET);
  expect(await page.evaluate(() => (window as unknown as { __pictures: number }).__pictures)).toBe(0);

  // The user can say no, and yes again.
  await note(page).getByRole("button", { name: "Don't show it" }).click();
  await expect(note(page)).toContainText("The agent can't see this project's pages and values");
  if (shots) await page.screenshot({ path: `${shots}/pane-off.png` });
  turn = await ask(page, "look at this page");
  await expect(turn.locator(".agent-step.is-failed")).toContainText("Needs data access");
  await note(page).getByRole("button", { name: "Show it" }).click();
  await expect(note(page)).toContainText("The agent can see");

  // Other data comes in: the agent is refused at once, whatever the pane still says.
  const csv = join(tmp, `${STEM}.csv`);
  writeFileSync(csv, `CustomerID,Name,City,Spend\n1,${SECRET},Aarhus,2.5\n`);
  const query = (await state(page)).project.queries[0]!.definition;
  await coreRpc(page, { type: "applyQueries", queries: [{ ...query, source: { kind: "csv", path: csv, header: true } }] });
  expect((await state(page)).project.allMadeUp).toBe(false);
  turn = await ask(page, "look at this page");
  await expect(turn.locator(".agent-step.is-failed")).toContainText("Needs data access");
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await expect(pane(page)).toBeVisible();
  await expect(note(page)).toHaveCount(0);
  await expect(pane(page).getByRole("button", { name: "Let the agent see data", exact: true })).toBeVisible();
  if (shots) await page.screenshot({ path: `${shots}/pane-real.png` });
});

test("a visual shows the rows of a refresh, not those it had before", async ({ page }) => {
  await start(page, `${STEM}-refresh`);
  const csv = join(tmp, `${STEM}-refresh.csv`);
  writeFileSync(csv, "CustomerID,Name,City,Spend\n1,Before,Aarhus,2.5\n");
  let s = await state(page);
  await coreRpc(page, { type: "applyQueries", queries: [{ ...s.project.queries[0]!.definition, source: { kind: "csv", path: csv, header: true } }] });
  s = await state(page);
  const t = s.project.model.tables[0]!;
  const name = { field: { kind: "column", table: t.id, column: t.columns.find((c) => c.name === "Name")!.id }, aggregation: null };
  await coreRpc(page, { type: "commit", label: "Set up", changes: [{ op: "addVisual", page: s.project.model.report.pages[0]!.id, visual: visual("t", "table", 16, 300, { columns: [name] }, {}), index: null }] });
  await page.reload();
  const cells = page.locator(".report-view .table-visual tbody");
  await expect(cells).toContainText("Before", { timeout: 30_000 });
  writeFileSync(csv, "CustomerID,Name,City,Spend\n1,After!,Aarhus,2.5\n");
  await page.getByRole("button", { name: "Refresh", exact: true }).click();
  await expect(cells).toContainText("After!", { timeout: 20_000 });
});
