// Pictures that measures write (SVG): a quick measure makes one without an agent, a table
// draws it in each row, and an image shows it large and follows a click in the table.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { coreRpc, newPage, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const NAME = "Drawn by measures";
type State = { project: { model: { tables: { id: string; name: string; measures: { id: string; name: string }[] }[]; report: { pages: { id: string; name: string }[] } } } | null };

const visuals = (page: Page) => page.getByTestId("visual");
const row = (page: Page, table: string, field: string) =>
  page
    .locator(".fields-pane li[role=treeitem]", { has: page.locator(".field-table-btn", { hasText: new RegExp(`^${table}$`) }) })
    .locator(".field-row", { has: page.locator(".field-name", { hasText: new RegExp(`^${field}$`) }) });

async function expand(page: Page, table: string) {
  const btn = page.locator(".fields-pane .field-table-btn", { hasText: new RegExp(`^${table}$`) });
  if ((await btn.locator("xpath=ancestor::li[1]").getAttribute("aria-expanded")) !== "true") await btn.click();
}

/** An empty spot of the page, then a visual of this type there. */
async function add(page: Page, label: string, at: { x: number; y: number }): Promise<Locator> {
  const box = (await page.getByTestId("report-page").boundingBox())!;
  await page.mouse.click(box.x + (at.x * box.width) / 1280, box.y + (at.y * box.width) / 1280);
  const before = await visuals(page).count();
  await page.locator(".viz-gallery").getByRole("button", { name: label, exact: true }).click();
  await expect(visuals(page)).toHaveCount(before + 1);
  return visuals(page).nth(before);
}

async function quickPicture(page: Page, calculation: string, name: string) {
  await page.locator(".fields-pane .field-table-btn", { hasText: /^Sales$/ }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "New quick measure…" }).click();
  const dialog = page.getByRole("dialog", { name: "Quick measure" });
  await dialog.getByRole("combobox", { name: "Calculation" }).selectOption({ label: calculation });
  await dialog.getByRole("combobox", { name: "Value", exact: true }).selectOption({ label: "Total Sales" });
  await expect(dialog.locator(".quick-dax")).toContainText("data:image/svg+xml");
  if (shots) await dialog.screenshot({ animations: "disabled", path: `${shots}/pictures-${calculation.split(" ")[0]}.png` });
  await dialog.getByRole("button", { name: "Add" }).click();
  await expect(dialog).toBeHidden({ timeout: 15_000 });
  await expect(row(page, "Sales", name)).toBeVisible();
}

/** Loaded and drawn by the browser, which a broken SVG never is. */
const drawn = (img: Locator) => expect.poll(() => img.evaluate((i) => (i as HTMLImageElement).complete && (i as HTMLImageElement).naturalWidth)).toBeGreaterThan(0);

// The specs after this one share the project.
test.afterEach(async ({ page }) => {
  const { project } = (await coreRpc(page, { type: "state" })) as State;
  if (!project) return;
  const pages = project.model.report.pages.filter((p) => p.name === NAME).map((p) => ({ op: "removePage", page: p.id }));
  const measures = project.model.tables.flatMap((t) => t.measures.filter((m) => /^Total Sales (sparkline|up or down)$/.test(m.name)).map((m) => ({ op: "removeMeasure", table: t.id, measure: m.id })));
  if (pages.length + measures.length) await coreRpc(page, { type: "commit", label: "Tidy", changes: [...pages, ...measures] });
});

test("a quick measure draws a picture in a table and in an image, which follows a click", async ({ page }) => {
  test.setTimeout(120_000);
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
  await newPage(page, NAME);
  await expand(page, "Sales");
  await expand(page, "Product");
  await quickPicture(page, "Sparkline", "Total Sales sparkline");
  await quickPicture(page, "Arrow: up or down on last year", "Total Sales up or down");

  const table = await add(page, "Table", { x: 700, y: 120 });
  for (const [t, f] of [["Product", "Category"], ["Sales", "Total Sales"], ["Sales", "Total Sales sparkline"], ["Sales", "Total Sales up or down"]] as const) await row(page, t, f).locator("input").click();
  const pictures = table.locator("tbody img");
  await expect(pictures).toHaveCount(12);
  await drawn(pictures.first());
  await drawn(pictures.nth(1));

  // An image takes a picture that is ticked, and nothing else that is.
  const image = await add(page, "Image", { x: 200, y: 600 });
  await row(page, "Sales", "Total Sales").locator("input").click();
  await expect(image.getByRole("button", { name: "Choose an image" })).toBeVisible();
  await row(page, "Sales", "Total Sales sparkline").locator("input").click();
  const large = image.locator("img.image-visual");
  await drawn(large);
  await expect(large).toHaveAttribute("alt", "Total Sales sparkline");
  const whole = await large.getAttribute("src");
  if (shots) await page.screenshot({ path: `${shots}/pictures-page.png` });

  // The line of the category that is clicked, and then of all again.
  const camping = table.locator("tbody tr", { hasText: "Camping" }).locator("td").first();
  await camping.click();
  await expect(large).not.toHaveAttribute("src", whole!);
  await expect(large).toHaveAttribute("src", (await table.locator("tbody tr", { hasText: "Camping" }).locator("img").first().getAttribute("src"))!);
  await camping.click();
  await expect(large).toHaveAttribute("src", whole!);
});
