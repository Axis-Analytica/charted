// The first five minutes: the Welcome screen's actions, a file dropped on the window,
// and Get data (preview, Load, Transform first).
import { expect, type Locator, type Page, test } from "@playwright/test";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { crc32 } from "node:zlib";
import { coreRpc } from "./sample";

const shots = process.env.CHARTED_SHOTS;
// The projects this spec starts are named after its files.
const STEM = "ffm-orders";

const CSV =
  "order_id,order_date,region,product,quantity,amount\n" +
  Array.from({ length: 60 }, (_, i) => `${1000 + i},2026-0${1 + (i % 9)}-1${i % 9},${["North", "South", "East", "West"][i % 4]},${["Kayak", "Tent", "Stove"][i % 3]},${1 + (i % 6)},${(19.5 + i * 3.25).toFixed(2)}`).join("\n") +
  "\n";

type Picked = { title?: string; filters?: { extensions: string[] }[] };
/** Answers the next file dialogs with `path` and keeps what each one asked for. */
const pick = (page: Page, path: string | null) =>
  page.evaluate((p) => {
    const w = window as unknown as { __chartedPick: (o: unknown) => string | null; __picked: unknown[] };
    w.__picked = [];
    w.__chartedPick = (o) => (w.__picked.push(o), p);
  }, path);
const picked = (page: Page) => page.evaluate(() => (window as unknown as { __picked: Picked[] }).__picked);

/** A drag from the file manager carrying one file, as the web view reports it. */
const fileDrag = (page: Page, name: string, text: string) =>
  page.evaluateHandle(
    ([n, body]) => {
      const d = new DataTransfer();
      d.items.add(new File([body!], n!, { type: "text/plain" }));
      return d;
    },
    [name, text],
  );

async function drop(page: Page, name: string, text: string) {
  const dataTransfer = await fileDrag(page, name, text);
  await page.dispatchEvent("body", "dragenter", { dataTransfer });
  await page.dispatchEvent("body", "dragover", { dataTransfer });
  await expect(page.locator(".file-drop")).toBeVisible();
  await page.dispatchEvent("body", "drop", { dataTransfer });
  await expect(page.locator(".file-drop")).toHaveCount(0);
}

const getData = (page: Page) => page.getByRole("dialog", { name: "Get data" });
const fieldRow = (page: Page, field: string) => page.locator(".fields-pane .field-row", { has: page.locator(".field-name", { hasText: new RegExp(`^${field}$`) }) });
const visuals = (page: Page): Locator => page.getByTestId("visual");

async function welcome(page: Page) {
  await page.goto("/");
  const open = page.getByRole("button", { name: "Open a Power BI project…" });
  await expect(open.or(page.locator(".shell"))).toBeVisible();
  if (!(await open.isVisible())) {
    await coreRpc(page, { type: "discardAndClose" });
    await page.goto("/");
  }
  await expect(open).toBeVisible();
}

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

// The specs after this one expect a first start: no project open, none among the recent.
test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if ((await page.locator(".shell").count()) && (await page.locator(".topbar").textContent())?.includes(STEM)) await coreRpc(page, { type: "discardAndClose" });
  const state = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of state.recent.filter((r) => r.name.startsWith(STEM))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

test("the Welcome screen: three equal ways in, the sample drawn, the guide and Get data", async ({ page, context }) => {
  await welcome(page);
  await expect(page.getByRole("heading", { name: "charted" })).toBeVisible();
  // Three ways in that weigh the same: as wide and as high as each other, none filled in.
  const cards = page.locator(".welcome-card");
  await expect(cards).toHaveCount(3);
  await expect(cards.locator(".btn")).toHaveText(["Start from a schema…", "Get data…", "Open a Power BI project…"]);
  await expect(page.locator(".welcome .btn-primary")).toHaveCount(0);
  const sizes = await cards.evaluateAll((els) => els.map((e) => `${Math.round(e.getBoundingClientRect().width)}x${Math.round(e.getBoundingClientRect().height)}`));
  expect(new Set(sizes).size).toBe(1);
  // In a laptop's window the recent projects are on the first screen.
  await page.setViewportSize({ width: 1280, height: 760 });
  await expect(page.locator(".welcome-none")).toBeInViewport({ ratio: 1 });
  await page.setViewportSize({ width: 1600, height: 1000 });
  await pick(page, null);
  await page.getByRole("button", { name: "Open a Power BI project…" }).click();
  await expect.poll(() => picked(page)).toHaveLength(1);
  expect((await picked(page))[0]!.filters!.flatMap((f) => f.extensions)).toContain("pbip");
  await expect(page.locator(".welcome")).toBeVisible();

  // The other ways in are still there, and the sample shows its page.
  for (const name of ["Open project…", "New project…", "Explore the sample", "See the samples…", "Open a bundle or Power BI project…", "Get data…"]) await expect(page.getByRole("button", { name })).toBeVisible();
  await expect(page.locator(".welcome-sample .sample-preview")).toBeVisible();
  const art = (await page.locator(".sample-preview").boundingBox())!;
  expect(art.width).toBeGreaterThan(120);
  if (shots) await page.screenshot({ path: `${shots}/ffm-01-welcome.png` });

  // The guide is charted's own page on GitHub.
  const popup = context.waitForEvent("page");
  await page.getByRole("button", { name: "Documentation" }).click();
  const guide = await popup;
  expect(guide.url() === "about:blank" || guide.url().startsWith("https://github.com/Axis-Analytica/charted")).toBe(true);
  await guide.close();

  // Get data opens with nothing chosen, its sources listed and searchable.
  await page.getByRole("button", { name: "Get data…" }).click();
  const dialog = getData(page);
  await expect(dialog).toContainText("See your data before you load it");
  await expect(dialog.getByRole("button", { name: "Load", exact: true })).toBeDisabled();
  await expect(dialog.locator(".gd-item")).toHaveCount(8);
  await dialog.getByRole("textbox", { name: "Search sources" }).fill("database");
  await expect(dialog.locator(".gd-item")).toHaveCount(2);
  await dialog.getByRole("textbox", { name: "Search sources" }).fill("zzz");
  await expect(dialog).toContainText('No source matches "zzz".');
  await dialog.getByRole("button", { name: "Cancel" }).click();
  // Nothing was chosen, so no project was made.
  await expect(page.locator(".welcome")).toBeVisible();
});

test("a CSV dropped on the window reaches a chart in three steps, and fields still drag", async ({ page }) => {
  await welcome(page);

  // Step 1: drop the file. Its first rows and the detected types show before anything loads.
  await drop(page, `${STEM}.csv`, CSV);
  const dialog = getData(page);
  await expect(dialog.locator(".qe-preview th .qe-name")).toHaveText(["order_id", "order_date", "region", "product", "quantity", "amount"], { timeout: 30_000 });
  await expect(dialog.locator(".qe-preview th .qe-type-name")).toHaveText(["Whole number", "Date", "Text", "Text", "Whole number", "Decimal number"]);
  await expect(dialog.locator(".qe-preview tbody tr")).toHaveCount(50);
  await expect(dialog).toContainText(`Copied into the project as data/${STEM}.csv`);
  await expect(dialog).toContainText("6 columns, the first 50 rows");
  await expect(page.locator(".topbar")).toContainText(STEM);
  if (shots) await page.screenshot({ path: `${shots}/ffm-02-get-data.png` });

  // Step 2: Load.
  await dialog.getByRole("button", { name: "Load", exact: true }).click();
  await expect(dialog).toHaveCount(0, { timeout: 30_000 });
  await expect(page.locator(".report-view")).toBeVisible();
  await expect(page.locator(".toast", { hasText: `Loaded ${STEM}` })).toBeVisible();

  // Step 3: tick fields. The table is open, and the first tick makes the visual.
  await expect(fieldRow(page, "region")).toBeVisible();
  await fieldRow(page, "amount").locator("input").click();
  await expect(visuals(page)).toHaveCount(1);
  await expect(visuals(page).first()).toHaveClass(/is-selected/);
  await fieldRow(page, "region").locator("input").click();
  await expect(visuals(page).first().locator("canvas, svg, table").first()).toBeVisible();
  if (shots) await page.screenshot({ path: `${shots}/ffm-03-chart.png` });

  // A file dragged over and away leaves the app's own drags alone: a field still
  // drops into a well.
  const dataTransfer = await fileDrag(page, "other.csv", "a\n1\n");
  await page.dispatchEvent("body", "dragenter", { dataTransfer });
  await expect(page.locator(".file-drop")).toBeVisible();
  await page.dispatchEvent("body", "dragleave", { dataTransfer });
  await expect(page.locator(".file-drop")).toHaveCount(0);
  const wells = page.locator(".well .chip-name");
  const before = await wells.count();
  await fieldRow(page, "product").dragTo(page.locator(".well .well-empty").first());
  await expect(wells).toHaveCount(before + 1);
  await expect(page.locator(".file-drop")).toHaveCount(0);
  await expect(page.locator(".well .chip-name", { hasText: "product" })).toBeVisible();

  // A dropped file that is then cancelled leaves no copy in the project: the next drop
  // of the same name gets the plain name again, not "other (2).csv".
  const previews = async (name: string, kept: string) => {
    await drop(page, name, "a,b\n1,2\n");
    await expect(getData(page)).toContainText(`Copied into the project as data/${kept}`, { timeout: 30_000 });
  };
  const cancel = async () => {
    await getData(page).getByRole("button", { name: "Cancel" }).click();
    await expect(getData(page)).toHaveCount(0);
  };
  for (let i = 0; i < 2; i++) {
    await previews("other.csv", "other.csv");
    await cancel();
  }
  // Another file dropped over the preview takes the first one's place, copy and all.
  await previews("other.csv", "other.csv");
  await previews("third.csv", "third.csv");
  await cancel();
  await previews("other.csv", "other.csv");
  await previews("third.csv", "third.csv");
  await cancel();
  // The file that was loaded is the project's: a drop of the same name is kept beside
  // it, and cancelling takes only that new copy away.
  for (let i = 0; i < 2; i++) {
    await previews(`${STEM}.csv`, `${STEM} (2).csv`);
    await cancel();
  }
  await expect(page.locator(".well .chip-name", { hasText: "product" })).toBeVisible();

  // A file charted can't open says so and changes nothing. Said twice, it is one
  // message, not two.
  const refused = page.locator(".toast", { hasText: "charted can't open holiday.png" });
  await drop(page, "holiday.png", "not a picture");
  await expect(refused).toBeVisible();
  await drop(page, "holiday.png", "not a picture");
  await expect(refused).toHaveCount(1);
  // A project file arrives without its folder: the app says why and offers the dialog.
  await drop(page, "Contoso.pbip", "{}");
  const locate = page.getByRole("dialog", { name: "Choose Contoso.pbip to open it" });
  await expect(locate).toBeVisible();
  await locate.getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator(".topbar")).toContainText(STEM);
});

test("a .pbix dropped with no project open is read from its bytes, and one that can't be read says so", async ({ page }) => {
  await welcome(page);
  await drop(page, "Broken.pbix", "not a report");
  await expect(page.locator(".toast", { hasText: "charted couldn't read this Power BI file" })).toContainText("Save as");
  await expect(page.getByRole("button", { name: "Open a Power BI project…" })).toBeVisible();
});

/** A zip of these parts, stored uncompressed. */
function zip(parts: Record<string, Buffer>): Buffer {
  const files: Buffer[] = [];
  const list: Buffer[] = [];
  let at = 0;
  for (const [name, body] of Object.entries(parts)) {
    const common = Buffer.alloc(26);
    common.writeUInt16LE(20, 0);
    common.writeUInt32LE(crc32(body), 10);
    common.writeUInt32LE(body.length, 14);
    common.writeUInt32LE(body.length, 18);
    common.writeUInt16LE(name.length, 22);
    files.push(Buffer.from("PK\x03\x04", "latin1"), common, Buffer.from(name), body);
    const rest = Buffer.alloc(14);
    rest.writeUInt32LE(at, 10);
    list.push(Buffer.from("PK\x01\x02\x14\x00", "latin1"), common, rest, Buffer.from(name));
    at += 30 + name.length + body.length;
  }
  const directory = Buffer.concat(list);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(Object.keys(parts).length, 8);
  end.writeUInt16LE(Object.keys(parts).length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...files, directory, end]);
}

test("a Power BI template dropped on the window becomes a project, and a network path in it waits", async ({ page }) => {
  const name = `${STEM}-far.pbit`;
  const m = 'let\n    Source = Csv.Document(File.Contents("\\\\no-such-server.invalid\\share\\far.csv"), [Delimiter=",", Encoding=65001, QuoteStyle=QuoteStyle.Csv]),\n    #"Promoted Headers" = Table.PromoteHeaders(Source, [PromoteAllScalars=true])\nin\n    #"Promoted Headers"';
  const model = { model: { tables: [{ name: "Far", columns: [{ name: "a", dataType: "int64", sourceColumn: "a" }], partitions: [{ name: "p", mode: "import", source: { type: "m", expression: m } }] }] } };
  const layout = { config: "{}", sections: [{ name: "p1", displayName: "Overview", width: 1280, height: 720, visualContainers: [] }] };
  const wide = (x: unknown) => Buffer.from(JSON.stringify(x), "utf16le");
  const bytes = zip({ DataModelSchema: wide(model), "Report/Layout": wide(layout) }).toString("base64");
  await welcome(page);
  const dataTransfer = await page.evaluateHandle(([name, b]) => {
    const d = new DataTransfer();
    d.items.add(new File([Uint8Array.from(atob(b!), (c) => c.charCodeAt(0))], name!));
    return d;
  }, [name, bytes]);
  await page.dispatchEvent("body", "dragenter", { dataTransfer });
  await page.dispatchEvent("body", "drop", { dataTransfer });
  const report = page.getByRole("dialog", { name: `Imported ${name}` });
  await expect(report).toBeVisible({ timeout: 30_000 });
  await expect(report).toContainText("1 tables (0 with data)");
  await expect(report).toContainText("is on a network");
  await report.getByRole("button", { name: "Done" }).click();
  await expect(page.getByRole("tab", { name: "Overview", exact: true })).toBeVisible();
  // The banner asks before anything looks for the file.
  const banner = page.locator(".banner", { hasText: "Far reads a network location" });
  await expect(banner.getByRole("button", { name: "Refresh" })).toBeVisible();
  await expect(banner.getByRole("button", { name: "Locate…" })).toBeVisible();
  const file = `${tmpdir()}/ffm-far-${Date.now()}.csv`;
  writeFileSync(file, "a\n1\n2\n");
  await pick(page, file);
  await banner.getByRole("button", { name: "Locate…" }).click();
  await expect(banner).toHaveCount(0, { timeout: 30_000 });
  await coreRpc(page, { type: "discardAndClose" });
});

test("Get data from a chosen file: preview, then Transform first opens the query editor on it", async ({ page }) => {
  const file = `${tmpdir()}/${STEM}-${Date.now()}.csv`;
  writeFileSync(file, CSV);
  await welcome(page);
  await page.getByRole("button", { name: "Get data…" }).click();
  const dialog = getData(page);
  await pick(page, file);
  await dialog.locator(".gd-item", { hasText: "Text/CSV" }).click();
  await expect(dialog.locator(".qe-preview th .qe-name")).toHaveCount(6, { timeout: 30_000 });
  // A chosen file is read where it is, and remembered.
  await expect(dialog.locator(".gd-where")).toHaveText(file);
  await expect(dialog).toContainText("Types are detected from the file.");
  await dialog.getByRole("button", { name: "Transform first" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator(".qe")).toBeVisible();
  await expect(page.locator(".qe-query.is-on")).toContainText(STEM);
  await expect(page.locator(".qe-preview th .qe-name")).toHaveCount(6);

  // From the editor, Get data adds to the queries being edited: there is no Load.
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.getByRole("dialog", { name: "Commands" })).toBeVisible();
  await page.keyboard.type("Get data");
  await page.getByRole("option", { name: /Get data…/ }).click();
  await expect(dialog.locator(".gd-recent .gd-item")).toHaveCount(1);
  await expect(dialog.locator(".gd-recent")).toContainText(STEM);
  await expect(dialog.getByRole("button", { name: "Load", exact: true })).toHaveCount(0);
  await dialog.getByRole("button", { name: "Cancel" }).click();

  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".fields-pane .field-table-btn")).toHaveCount(1);
});
