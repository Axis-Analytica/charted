import { expect, type Page, test } from "@playwright/test";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { coreRpc } from "./sample";

// What an imported Power BI report shows as Power BI does: the levels that are open, a
// scale in its own order, text with looks of its own, and pictures from measures. The
// project is written here, and closed at the end.

const tmp = process.env.CHARTED_E2E_TMP ?? "/tmp/charted-e2e";
const shots = process.env.CHARTED_SHOTS;
const NAME = "Levels";

const entity = { Expression: { SourceRef: { Entity: "Sales" } } };
const column = (n: string) => ({ Column: { ...entity, Property: n } });
const measure = (n: string) => ({ Measure: { ...entity, Property: n } });
const lit = (v: string) => ({ expr: { Literal: { Value: v } } });
const field = (n: string, active = true) => ({ field: column(n), queryRef: `Sales.${n}`, active });
const value = (n: string) => ({ field: measure(n), queryRef: `Sales.${n}` });
const roles = (r: Record<string, unknown[]>) => ({ queryState: Object.fromEntries(Object.entries(r).map(([k, projections]) => [k, { projections }])) });
const sorted = { sort: [{ field: measure("Total"), direction: "Descending" }] };
const run = (text: string, textStyle: object) => ({ value: text, textStyle });

const VISUALS: { at: [number, number, number, number]; visual: Record<string, unknown> }[] = [
  {
    at: [20, 90, 420, 290],
    visual: {
      visualType: "pivotTable",
      query: roles({ Rows: [field("Region"), field("Store")], Values: [value("Total"), value("Bar")] }),
      expansionStates: [{ roles: ["Rows"], levels: ["Region", "Store"].map((n) => ({ queryRefs: [`Sales.${n}`], isCollapsed: true, identityKeys: [column(n)] })), root: { children: [{ identityValues: [{ Literal: { Value: "'North'" } }], isToggled: true }] } }],
      objects: { grid: [{ properties: { imageHeight: lit("16D") } }] },      // Under its title, so that the visual's buttons don't lie over the last column's edge.
      visualContainerObjects: { title: [{ properties: { text: lit("'By store'") } }] },
    },
  },
  { at: [460, 90, 380, 290], visual: { visualType: "scatterChart", query: roles({ Category: [field("Region"), field("Store", false)], X: [value("Total")], Y: [value("Orders")] }) } },
  { at: [860, 90, 400, 290], visual: { visualType: "stackedAreaChart", query: { ...roles({ Category: [field("Period")], Y: [value("Total")] }), sortDefinition: sorted } } },
  { at: [20, 400, 420, 290], visual: { visualType: "lineChart", query: roles({ Category: [field("Month")], Y: [value("Total")] }) } },
  { at: [460, 400, 380, 290], visual: { visualType: "clusteredBarChart", query: { ...roles({ Category: [field("Store")], Y: [value("Total")] }), sortDefinition: sorted } } },
  { at: [860, 400, 400, 290], visual: { visualType: "tableEx", query: roles({ Values: [field("Store"), value("Bar"), value("Total")] }), objects: { grid: [{ properties: { imageHeight: lit("20D") } }] } } },
  {
    at: [20, 20, 1240, 50],
    visual: {
      visualType: "textbox",
      objects: { general: [{ properties: { paragraphs: [{ textRuns: [run("SALES REVIEW ", { fontSize: "24pt", fontWeight: "bold", color: "#1b4965" }), run("by region and month", { fontSize: "12pt", color: "#c1121f" })] }] } }] },
    },
  },
];

function writeProject(): string {
  const dir = join(tmp, "levels");
  const csv = ["Region,Store,Month,Period,Amount"];
  const stores = { North: ["Harbour Street Central", "Old Mill Shopping Park"], South: ["Riverside Garden Centre", "Queen Victoria Market"] };
  // Later periods sell less, so an area sorted by value would run backwards.
  for (let p = 1; p <= 12; p++) for (const [region, names] of Object.entries(stores)) names.forEach((s, i) => csv.push(`${region},${s},2024-${String(p).padStart(2, "0")}-01,${p},${(13 - p) * 100 * (i + 1) + (region === "North" ? 50 : 0) + (p === 6 ? 900 : 0)}`));
  const types = ["Region", "Store"].map((n) => ({ name: n, dataType: "string", sourceColumn: n }));
  const m = `let\n    Source = Csv.Document(File.Contents(${JSON.stringify(join(dir, "sales.csv"))}), [Delimiter=",", Encoding=65001, QuoteStyle=QuoteStyle.Csv]),\n    #"Promoted Headers" = Table.PromoteHeaders(Source, [PromoteAllScalars=true]),\n    #"Changed Type" = Table.TransformColumnTypes(#"Promoted Headers", {{"Month", type date}, {"Period", Int64.Type}, {"Amount", type number}})\nin\n    #"Changed Type"`;
  const bar = `"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 20'><rect width='" & INT ( 100 * DIVIDE ( [Total], CALCULATE ( [Total], ALL ( Sales ) ) ) ) & "' height='20' fill='#1a7f37'/></svg>"`;
  const model = {
    compatibilityLevel: 1550,
    model: {
      tables: [
        {
          name: "Sales",
          columns: [...types, { name: "Month", dataType: "dateTime", sourceColumn: "Month", formatString: "Short Date" }, { name: "Period", dataType: "int64", sourceColumn: "Period", summarizeBy: "none" }, { name: "Amount", dataType: "double", sourceColumn: "Amount" }],
          measures: [
            { name: "Total", expression: "SUM ( Sales[Amount] )", formatString: "#,0" },
            { name: "Orders", expression: "COUNTROWS ( Sales )", formatString: "0" },
            { name: "Bar", expression: bar, dataCategory: "ImageUrl" },
          ],
          partitions: [{ name: "Sales", mode: "import", source: { type: "m", expression: m } }],
        },
      ],
    },
  };
  const put = (path: string, text: unknown) => {
    const to = join(dir, path);
    mkdirSync(join(to, ".."), { recursive: true });
    writeFileSync(to, typeof text === "string" ? text : JSON.stringify(text));
  };
  put("sales.csv", csv.join("\n") + "\n");
  put(`${NAME}.pbip`, { version: "1.0", artifacts: [{ report: { path: `${NAME}.Report` } }], settings: {} });
  put(`${NAME}.Report/definition.pbir`, { version: "4.0", datasetReference: { byPath: { path: `../${NAME}.SemanticModel` } } });
  put(`${NAME}.SemanticModel/definition.pbism`, { version: "1.0", settings: {} });
  put(`${NAME}.SemanticModel/model.bim`, model);
  const report = `${NAME}.Report/definition`;
  put(`${report}/report.json`, { themeCollection: { baseTheme: { name: "CY24SU10" } } });
  put(`${report}/pages/pages.json`, { pageOrder: ["p1"] });
  put(`${report}/pages/p1/page.json`, { name: "p1", displayName: "Review", width: 1280, height: 720 });
  VISUALS.forEach(({ at: [x, y, width, height], visual }, i) => put(`${report}/pages/p1/visuals/v${i}/visual.json`, { name: `v${i}`, position: { x, y, z: i, width, height }, visual }));
  return join(dir, `${NAME}.pbip`);
}

test.use({ actionTimeout: 15_000 });

const visual = (page: Page, i: number) => page.locator(`[data-visual="v${i}"]`);

/** An ECharts chart's option, once it has drawn. */
async function option(page: Page, i: number): Promise<{ xAxis: { data?: string[] }[]; yAxis: { data?: string[] }[]; series: { data: unknown[] }[] }> {
  const el = visual(page, i).locator(".cartesian");
  await expect.poll(() => el.evaluate((e) => ((e as unknown as { chart?: { getOption(): { series?: unknown[] } } }).chart?.getOption().series ?? []).length)).toBeGreaterThan(0);
  return el.evaluate((e) => JSON.parse(JSON.stringify((e as unknown as { chart: { getOption(): unknown } }).chart.getOption())));
}

// Closed however the test ends: the specs after it look for the sample.
test.afterEach(async ({ page }) => {
  if (page.url().startsWith("http")) await coreRpc(page, { type: "discardAndClose" });
});

test("an imported report opens as Power BI has it", async ({ page }) => {
  const project = writeProject();
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Explore the sample" }).or(page.locator(".shell"))).toBeVisible();
  await coreRpc(page, { type: "discardAndClose" });
  await coreRpc(page, { type: "openProject", path: project });
  await page.reload();
  const report = page.getByRole("dialog", { name: `Imported ${NAME}.pbip` });
  await expect(report).toBeVisible({ timeout: 30_000 });
  // Text, pictures and levels all came across.
  for (const lost of ["Text box text", "pictures show as text", "one by one"]) await expect(report).not.toContainText(lost);
  await report.getByRole("button", { name: "Done" }).click();
  await expect(page.locator('[data-testid="visual"][data-loading]')).toHaveCount(0, { timeout: 30_000 });

  if (shots) await page.getByTestId("report-page").screenshot({ path: join(shots, "imported-page.png") });

  // One region is open, as someone left it; the other is as its level is.
  const matrix = visual(page, 0);
  const heads = matrix.locator("tbody th");
  await expect(heads).toHaveText(["North", "Harbour Street Central", "Old Mill Shopping Park", "South"]);
  await matrix.getByRole("button", { name: "Expand South" }).click();
  await expect(heads).toHaveCount(6);
  await matrix.getByRole("button", { name: "Collapse North" }).click();
  await expect(heads).toHaveText(["North", "South", "Queen Victoria Market", "Riverside Garden Centre"]);
  await matrix.hover();
  await matrix.getByRole("button", { name: "More options" }).click();
  await matrix.getByRole("menuitem", { name: "Expand all" }).click();
  await expect(heads).toHaveCount(6);

  // The measure's pictures are images, drawn as they are, and nothing of the page.
  const picture = matrix.locator("tbody td img").first();
  await expect(picture).toHaveAttribute("src", /^data:image\/svg\+xml,%3Csvg/);
  await expect.poll(() => picture.evaluate((i) => (i as HTMLImageElement).naturalWidth)).toBeGreaterThan(0);
  expect((await picture.boundingBox())!.height).toBeGreaterThan(5);
  await expect(visual(page, 5).locator("tbody img")).toHaveCount(4);
  await expect(page.locator(".table-visual svg rect")).toHaveCount(0);

  // Its columns can be dragged as any: a picture gets smaller with its column, and what is
  // open stays so.
  const edge = matrix.getByRole("separator", { name: "Width of Bar" });
  const grip = (await edge.boundingBox())!;
  await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
  await page.mouse.down();
  await page.mouse.move(grip.x - 200, grip.y + grip.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect(edge).toHaveAttribute("aria-valuenow", "24");
  await expect(heads).toHaveCount(6);
  const cut = await matrix.locator("tbody td:nth-child(3)").first().evaluate((td) => [td.clientWidth, td.querySelector("img")!.offsetWidth]);
  expect(cut[0]).toBeLessThanOrEqual(24);
  expect(cut[1]).toBeLessThanOrEqual(cut[0]!);

  // A point for each region, not for each store; the next level down has the stores.
  const scatter = visual(page, 1);
  const points = async () => (await option(page, 1)).series.flatMap((s) => s.data).length;
  expect(await points()).toBe(2);
  await scatter.hover();
  await scatter.getByRole("button", { name: "Go to the next level in the hierarchy" }).click();
  await expect.poll(points).toBe(4);
  await scatter.hover();
  await scatter.getByRole("button", { name: "Drill up" }).click();
  await expect.poll(points).toBe(2);

  // Periods go from the first to the last though the chart is sorted by value, until its
  // axis is one of categories.
  const periods = async () => (await option(page, 2)).xAxis[0]!.data!.map(Number);
  const inOrder = Array.from({ length: 12 }, (_, i) => i + 1);
  expect(await periods()).toEqual(inOrder);
  const area = visual(page, 2);
  await area.hover();
  await area.getByRole("button", { name: "More options" }).click();
  await area.getByRole("menuitem", { name: "Sort by Total, descending" }).click();
  await expect.poll(async () => (await periods())[0]).toBe(6);

  // Text has two sizes and two colors, in proportion.
  const text = visual(page, 6).locator(".textbox");
  await expect(text).toHaveText("SALES REVIEW by region and month");
  const looks = await text.evaluate((el) => {
    const of = (e: Element) => [getComputedStyle(e).color, parseFloat(getComputedStyle(e).fontSize)] as const;
    return { box: of(el), styled: [...el.querySelectorAll(".md-styled")].map(of) };
  });
  expect(looks.styled).toHaveLength(1);
  const [small, large] = looks.box[1] < looks.styled[0]![1] ? [looks.box, looks.styled[0]!] : [looks.styled[0]!, looks.box];
  expect([small[0], large[0]]).toEqual(["rgb(193, 18, 31)", "rgb(27, 73, 101)"]);
  expect(large[1] / small[1]).toBeCloseTo(2, 1);
});
