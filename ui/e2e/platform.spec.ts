// Platform basics: the keys a Mac and Windows have (Backspace, Ctrl+Y), what closing
// with unsaved changes asks, the window's title, and the screen for a render error.
import { expect, type Page, test } from "@playwright/test";
import { workPage } from "./sample";

const NAME = `Closing ${Date.now()}`;

async function openSample(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
}

const visuals = (page: Page) => page.getByTestId("visual");
const tabs = (page: Page) => page.getByRole("navigation", { name: "Pages" }).getByRole("tab");
const newPage = (page: Page) => page.getByRole("button", { name: "New page" }).click();

test("Backspace deletes like Delete, Ctrl+Y redoes, and a plain q does nothing", async ({ page }) => {
  await openSample(page);
  const pages = await tabs(page).count();
  await newPage(page);
  await expect(tabs(page)).toHaveCount(pages + 1);
  await page.locator(".viz-gallery").getByRole("button", { name: "Card", exact: true }).click();
  await expect(visuals(page)).toHaveCount(1);

  // Typing in a field: Backspace edits the text, not the report.
  const search = page.getByRole("textbox", { name: "Search visuals" });
  await search.fill("ca");
  await search.press("Backspace");
  await expect(search).toHaveValue("c");
  await expect(visuals(page)).toHaveCount(1);
  await search.fill("");

  // Ctrl or Cmd on the empty page keeps the selection; a plain click drops it.
  await visuals(page).first().click({ position: { x: 6, y: 6 } });
  const chosen = page.locator(".toolbar-lead");
  await expect(chosen).toHaveText("1 selected");
  const sheet = (await page.getByTestId("report-page").boundingBox())!;
  const empty = () => page.mouse.click(sheet.x + sheet.width - 20, sheet.y + sheet.height - 20);
  const menu = page.getByRole("menu", { name: "Canvas" });
  for (const key of ["Control", "Meta"]) {
    await page.keyboard.down(key);
    await empty();
    await page.keyboard.up(key);
    await page.waitForTimeout(200);
    await expect(chosen).toHaveText("1 selected");
    // On a Mac, Ctrl+click is a right-click.
    if (key === "Control" && process.platform === "darwin") {
      await expect(menu).toBeVisible();
      await page.keyboard.press("Escape");
    }
    await expect(menu).toHaveCount(0);
  }
  // The same click as a Mac sends it, on every system: closing the menu keeps the selection.
  await page.keyboard.down("Control");
  await page.mouse.click(sheet.x + sheet.width - 20, sheet.y + sheet.height - 20, { button: "right" });
  await page.keyboard.up("Control");
  await expect(menu).toBeVisible();
  await expect(chosen).toHaveText("1 selected");
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  await expect(chosen).toHaveText("1 selected");
  await empty();
  await expect(chosen).toHaveCount(0);
  await visuals(page).first().click({ position: { x: 6, y: 6 } });
  await page.keyboard.press("Backspace");
  await expect(visuals(page)).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(visuals(page)).toHaveCount(1);
  await page.keyboard.press("ControlOrMeta+y");
  await expect(visuals(page)).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(visuals(page)).toHaveCount(1);
  await page.keyboard.press("?");
  const help = page.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(help.locator(".shortcut-row", { has: page.locator("dt", { hasText: /^Redo$/ }) }).locator(".kbd")).toHaveCount(2);
  await page.keyboard.press("Escape");
  await expect(help).toBeHidden();

  // A plain q is just a letter; quitting is Ctrl+Q (Cmd+Q), and asks first.
  await expect(page.locator(".dirty-dot")).toBeVisible();
  const quit = page.getByRole("dialog", { name: "Save changes before quitting?" });
  await page.keyboard.press("q");
  await page.waitForTimeout(300);
  await expect(quit).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+q");
  await quit.getByRole("button", { name: "Cancel" }).click();
  await expect(quit).toBeHidden();

  // A page tab takes Backspace too.
  await tabs(page).nth(pages).press("Backspace");
  await expect(tabs(page)).toHaveCount(pages);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(tabs(page)).toHaveCount(pages + 1);
  // Back on that page, take the card and the page away again.
  await tabs(page).nth(pages).click();
  await expect(visuals(page)).toHaveCount(1);
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect(visuals(page)).toHaveCount(0);
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect(tabs(page)).toHaveCount(pages);

  // A relationship in the model view.
  await page.getByRole("button", { name: "Model view" }).click();
  const rels = page.locator(".model-rel");
  await expect(rels.first()).toBeVisible();
  const count = await rels.count();
  await rels.first().click();
  await page.keyboard.press("Backspace");
  await expect(rels).toHaveCount(count - 1);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(rels).toHaveCount(count);
});

test("closing with unsaved changes: cancel, don't save, save; the title follows the project", async ({ page }) => {
  // A project of its own; whatever another spec left open is saved and closed first.
  await page.goto("/");
  const create = page.getByRole("button", { name: "New project…" });
  await expect(create.or(page.locator(".shell"))).toBeVisible();
  if (!(await create.isVisible())) {
    if (await page.locator(".dirty-dot").count()) await page.keyboard.press("ControlOrMeta+s");
    await expect(page.locator(".dirty-dot")).toHaveCount(0, { timeout: 30_000 });
    await page.keyboard.press("ControlOrMeta+w");
  }
  await expect(page).toHaveTitle("charted");
  await create.click();
  const project = page.getByRole("dialog", { name: "New project" });
  await project.getByRole("textbox", { name: "Project name" }).fill(NAME);
  await project.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".topbar")).toContainText(NAME);
  await expect(page).toHaveTitle(NAME);
  await expect(tabs(page)).toHaveCount(1);

  const ask = page.getByRole("dialog", { name: "Save changes before closing?" });
  const reopen = async () => {
    await page.getByRole("button", { name: new RegExp(NAME) }).first().click();
    await expect(page.locator(".topbar")).toContainText(NAME);
  };

  await newPage(page);
  await expect(tabs(page)).toHaveCount(2);
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toBeHidden();
  await expect(tabs(page)).toHaveCount(2);

  await page.getByRole("button", { name: "Close project" }).click();
  await ask.getByRole("button", { name: "Don't save" }).click();
  await expect(create).toBeVisible();
  await expect(page).toHaveTitle("charted");
  await reopen();
  await expect(tabs(page)).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Restore" })).toHaveCount(0);

  await newPage(page);
  await page.getByRole("button", { name: "File", exact: true }).click();
  await page.getByRole("menuitem", { name: "Close project" }).click();
  await ask.getByRole("button", { name: "Save", exact: true }).click();
  await expect(create).toBeVisible();
  await reopen();
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.locator(".dirty-dot")).toHaveCount(0);

  // The window's own close button asks the same (the app sends this event).
  await newPage(page);
  await expect(tabs(page)).toHaveCount(3);
  await page.evaluate(() => window.dispatchEvent(new Event("charted:close-requested")));
  await page.getByRole("dialog", { name: "Save changes before quitting?" }).getByRole("button", { name: "Quit without saving" }).click();
  // In a browser there is nothing to quit: the project is closed without the changes.
  await expect(create).toBeVisible();
  await reopen();
  await expect(tabs(page)).toHaveCount(2);
  await page.keyboard.press("ControlOrMeta+w");
  await expect(create).toBeVisible();
});

test("a render error shows a screen to reload or report from, not a blank window", async ({ page }) => {
  await openSample(page);
  // The model view's code fails to load, which throws while rendering.
  await page.route("**/src/model/ModelView.tsx*", (route) => route.abort());
  await page.getByRole("button", { name: "Model view" }).click();
  const screen = page.getByRole("alert").filter({ hasText: "Something went wrong" });
  await expect(screen).toBeVisible();
  await expect(screen.getByRole("button", { name: "Report a problem…" })).toBeVisible();
  await page.unroute("**/src/model/ModelView.tsx*");
  await screen.getByRole("button", { name: "Reload" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
});
