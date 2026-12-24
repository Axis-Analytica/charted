import { existsSync } from "node:fs";
import { expect, type Page, test } from "@playwright/test";
import { coreRpc } from "./sample";

// The export report: what Power BI shows differently, listed before anything is written.

const tmp = process.env.CHARTED_E2E_TMP!;

async function exportDialog(page: Page, dir: string) {
  await page.evaluate((dir) => {
    (window as unknown as { __chartedPick: () => string }).__chartedPick = () => dir;
  }, dir);
  await page.getByRole("button", { name: "File", exact: true }).click();
  await page.getByRole("menuitem", { name: "Export Power BI project…" }).click();
  const dialog = page.getByRole("dialog", { name: "Export Power BI project" });
  await expect(dialog.getByRole("button", { name: "Export", exact: true })).toBeEnabled();
  return dialog;
}

test("an export says first what Power BI shows differently", async ({ page }) => {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });

  // The sample itself has nothing to say. Two cards as Power BI's can't be.
  type State = { project: { model: { report: { pages: { id: string }[] }; tables: { id: string; name: string; measures: { id: string; name: string }[] }[] } } };
  const { model } = ((await coreRpc(page, { type: "state" })) as State).project;
  const sales = model.tables.find((t) => t.name === "Sales")!;
  const card = (name: string, title: string, x: number) => ({
    op: "addVisual",
    page: model.report.pages[1]!.id,
    index: null,
    visual: {
      id: `export-spec-${x}`,
      visualType: "card",
      position: { x, y: 0, width: 240, height: 140, z: 90_000 + x },
      roles: { values: [{ field: { kind: "measure", table: sales.id, measure: sales.measures.find((m) => m.name === name)!.id }, aggregation: null, displayName: title }] },
      filters: [],
      objects: { label: { position: "above" } },
    },
  });
  await coreRpc(page, { type: "commit", label: "Two cards", changes: [card("Total Sales", "Total sales", 0), card("Orders", "Orders", 260)] });

  const dir = `${tmp}/export-report`;
  const dialog = await exportDialog(page, dir);
  const report = dialog.getByRole("region", { name: "What Power BI does differently" });
  // Both cards, on one line for each thing.
  const label = report.getByRole("listitem").filter({ hasText: "The label above the value" });
  await expect(label).toHaveCount(1);
  await expect(label).toContainText('Card "Total sales"');
  await expect(label).toContainText('Card "Orders"');
  await expect(label).toContainText("Power BI's card has its label below the value.");
  await expect(label).toContainText("Use the visual's title instead of the label.");
  // The app's theme goes along, so there is nothing to say of the colors.
  await expect(report).not.toContainText("The report's colors");
  // Reading it has written nothing; the export goes ahead all the same.
  expect(existsSync(dir)).toBe(false);
  await expect(report).toContainText(/Different in Power BI, or left out \(\d+\)/);
  if (process.env.CHARTED_SHOTS) await page.screenshot({ path: `${process.env.CHARTED_SHOTS}/export-report.png`, animations: "disabled" });
  await dialog.getByRole("button", { name: "Export", exact: true }).click();
  await expect(page.locator(".toast", { hasText: "Exported a Power BI project" })).toBeVisible();
  expect(existsSync(`${dir}/Harbor & Pine.Report/definition/report.json`)).toBe(true);
  await coreRpc(page, { type: "undo" });
});
