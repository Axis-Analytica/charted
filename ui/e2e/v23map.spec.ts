// The map: countries and states by their names, a bubble at each latitude and longitude,
// what it says of places it doesn't have, and a click that filters the page.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { coreRpc, newPage, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const NAME = "On the map";
type Table = { id: string; name: string; columns: { id: string; name: string }[] };
type State = { project: { model: { tables: Table[]; report: { pages: { id: string; name: string }[] } } } | null };
const TABLES: Record<string, string> = {
  "Map countries": 'DATATABLE ( "Country", STRING, "Units", INTEGER, { { "USA", 980 }, { "Germany", 610 }, { "UK", 540 }, { "Brazil", 330 }, { "India", 720 }, { "Australia", 410 }, { "Japan", 450 }, { "South Africa", 160 }, { "Canada", 380 }, { "France", 495 }, { "Kenya", 90 }, { "Atlantis", 5 } } )',
  "Map states": 'DATATABLE ( "State", STRING, "Units", INTEGER, { { "CA", 90 }, { "IN", 35 }, { "ID", 12 }, { "DE", 9 }, { "GA", 48 }, { "AK", 6 }, { "HI", 14 }, { "TX", 77 }, { "NY", 64 } } )',
  "Map shops": 'DATATABLE ( "Shop", STRING, "Lat", DOUBLE, "Long", DOUBLE, "Units", INTEGER, { { "Melbourne", -37.81, 144.96, 300 }, { "Sydney", -33.87, 151.21, 420 }, { "Perth", -31.95, 115.86, 120 }, { "Darwin", -12.46, 130.84, 40 }, { "Hobart", -42.88, 147.33, 60 }, { "Nowhere", 120.0, 10.0, 1 } } )',
};

const visuals = (page: Page) => page.getByTestId("visual");
const row = (page: Page, table: string, field: string) =>
  page
    .locator(".fields-pane li[role=treeitem]", { has: page.locator(".field-table-btn", { hasText: new RegExp(`^${table}$`) }) })
    .locator(".field-row", { has: page.locator(".field-name", { hasText: new RegExp(`^${field}$`) }) });

async function expand(page: Page, table: string) {
  const btn = page.locator(".fields-pane .field-table-btn", { hasText: new RegExp(`^${table}$`) });
  if ((await btn.locator("xpath=ancestor::li[1]").getAttribute("aria-expanded")) !== "true") await btn.click();
}

/** A visual of this type around a spot of the page, with these fields ticked. */
async function add(page: Page, label: string, at: { x: number; y: number }, table: string, fields: string[]): Promise<Locator> {
  const box = (await page.getByTestId("report-page").boundingBox())!;
  await page.mouse.click(box.x + (at.x * box.width) / 1280, box.y + (at.y * box.width) / 1280);
  const before = await visuals(page).count();
  await page.locator(".viz-gallery").getByRole("button", { name: label, exact: true }).click();
  await expect(visuals(page)).toHaveCount(before + 1);
  for (const f of fields) await row(page, table, f).locator("input").click();
  return visuals(page).nth(before);
}

type Datum = { row: number; name: string; value: unknown; symbolSize?: number; itemStyle: { areaColor?: string } };
interface Chart {
  getOption(): { series?: { type: string; map?: string; data: Datum[] }[]; geo?: { map: string }[] } | undefined;
  convertToPixel(finder: unknown, at: unknown): number[];
}
const read = (visual: Locator) =>
  visual.locator(".map-canvas").evaluate((el) => {
    const o = (el as unknown as { chart: Chart }).chart.getOption();
    // Before its first data a chart has no options at all.
    const s = o?.series?.[0];
    // The chart adds every shape of the map that has no row.
    const rows = s?.data.filter((d) => d.row !== undefined) ?? [];
    return s ? { type: s.type, map: s.map ?? o!.geo?.[0]?.map, names: rows.map((d) => d.name), sizes: rows.map((d) => d.symbolSize), colors: rows.map((d) => d.itemStyle.areaColor) } : null;
  });

// The specs after this one share the project.
test.afterEach(async ({ page }) => {
  const { project } = (await coreRpc(page, { type: "state" })) as State;
  if (!project) return;
  const pages = project.model.report.pages.filter((p) => p.name === NAME).map((p) => ({ op: "removePage", page: p.id }));
  const tables = project.model.tables.filter((t) => t.name in TABLES).map((t) => ({ op: "removeTable", table: t.id }));
  if (pages.length + tables.length) await coreRpc(page, { type: "commit", label: "Tidy", changes: [...pages, ...tables] });
});

test("places by name and by coordinates, on a map that is part of the app", async ({ page, context }) => {
  test.setTimeout(120_000);
  // Nothing is asked of any other computer.
  const asked: string[] = [];
  context.on("request", (r) => {
    const { hostname, protocol } = new URL(r.url());
    if (/^(http|ws)/.test(protocol) && !["localhost", "127.0.0.1"].includes(hostname)) asked.push(r.url());
  });
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  const changes = Object.entries(TABLES).map(([name, expression]) => ({
    op: "addTable",
    table: { id: crypto.randomUUID(), name, source: "", columns: [], measures: [], hidden: false, isDateTable: false, calculated: { expression, language: "Dax" } },
  }));
  await coreRpc(page, { type: "commit", label: "Places", changes });
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
  await newPage(page, NAME);
  for (const t of Object.keys(TABLES)) await expand(page, t);

  // Countries, by whatever name; one that isn't there is said, not left out in silence.
  const world = await add(page, "Map", { x: 290, y: 180 }, "Map countries", ["Country", "Units"]);
  await expect.poll(() => read(world)).toMatchObject({ type: "map", map: "charted-world" });
  const shown = (await read(world))!;
  expect(shown.names).toHaveLength(11);
  expect(shown.names).toEqual(expect.arrayContaining(["US", "GB", "DE", "ZA"]));
  expect(new Set(shown.colors).size).toBe(11);
  await expect(world.locator(".map-note")).toHaveText("1 place not found");
  await expect(world.locator(".map-note")).toHaveAttribute("title", "Atlantis");

  // Letters that are countries too are states in a column called State.
  const states = await add(page, "Map", { x: 850, y: 180 }, "Map states", ["State", "Units"]);
  await expect.poll(() => read(states)).toMatchObject({ type: "map", map: "charted-US" });
  expect((await read(states))!.names).toHaveLength(9);

  // Columns called Lat and Long find their places, and the points theirs: Australia.
  const shops = await add(page, "Map", { x: 290, y: 540 }, "Map shops", ["Shop", "Lat", "Long", "Units"]);
  await expect.poll(() => read(shops)).toMatchObject({ type: "scatter", map: "charted-AU" });
  // The largest first, so that small ones are drawn over them.
  await expect.poll(async () => (await read(shops))!.names).toEqual(["Sydney", "Melbourne", "Perth", "Hobart", "Darwin"]);
  const dots = (await read(shops))!;
  expect(dots.sizes![0]! / dots.sizes![4]!).toBeCloseTo(Math.sqrt(420 / 40), 1);
  await expect(shops.locator(".map-note")).toHaveAttribute("title", "Nowhere");
  // It is named by its places, not by where they are.
  await expect(shops).toHaveAttribute("aria-label", "Sum of Units by Shop");

  // A click on Melbourne leaves the table its rows alone, by the value in the data.
  const table = await add(page, "Table", { x: 850, y: 540 }, "Map shops", ["Shop", "Units"]);
  await expect(table.locator("tbody tr")).toHaveCount(6);
  if (shots) await page.screenshot({ path: `${shots}/map-page.png` });
  const at = await shops.locator(".map-canvas").evaluate((el) => {
    const c = (el as unknown as { chart: Chart }).chart;
    const d = c.getOption()!.series![0]!.data.find((x) => x.name === "Melbourne")!;
    const [x, y] = c.convertToPixel({ seriesIndex: 0 }, d.value) as [number, number];
    const canvas = el.querySelector("canvas")!.getBoundingClientRect();
    const [w, h] = [(el as HTMLElement).clientWidth, (el as HTMLElement).clientHeight];
    return { x: canvas.x + (x * canvas.width) / w, y: canvas.y + (y * canvas.height) / h };
  });
  await page.mouse.click(at.x, at.y);
  await expect(table.locator("tbody tr")).toHaveCount(1);
  await expect(table.locator("tbody tr")).toContainText("Melbourne");
  await page.mouse.click(at.x, at.y);
  await expect(table.locator("tbody tr")).toHaveCount(6);
  expect(asked).toEqual([]);
});
