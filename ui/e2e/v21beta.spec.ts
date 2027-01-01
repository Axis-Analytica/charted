// What came before the beta: the three looks of the visual gallery, Settings and About in the
// left bar, unapplied changes in Transform data asked about, and views dragged onto the page.
import { expect, type Page, test } from "@playwright/test";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { coreRpc, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const shoot = async (page: Page, name: string) => {
  if (!shots) return;
  // Motion ends first.
  await page.waitForTimeout(400);
  await page.screenshot({ path: `${shots}/${name}.png` });
};

async function openSample(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (!(await explore.isVisible()) && !(await page.locator(".topbar").textContent())?.includes("Harbor & Pine")) {
    await page.getByRole("button", { name: "File" }).click();
    await page.getByRole("menuitem", { name: "Close project" }).click();
    await expect(explore).toBeVisible();
  }
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
}

test("the visual gallery as icons, as names, and with what each is good for", async ({ page }) => {
  await openSample(page);
  const gallery = page.locator(".viz-gallery");
  const looks = page.getByRole("group", { name: "Show visual types as" });
  const bar = gallery.getByRole("button", { name: "Clustered bar chart", exact: true });
  await expect(looks.getByRole("button", { name: "Icons", exact: true })).toHaveAttribute("aria-pressed", "true");
  await expect(bar).toHaveText("");
  await shoot(page, "gallery-icons");

  await looks.getByRole("button", { name: "Names", exact: true }).click();
  await expect(bar).toHaveText("Clustered bar chart");
  await shoot(page, "gallery-names");

  await looks.getByRole("button", { name: "Names, and what each is good for" }).click();
  await expect(bar).toContainText("Ranking, or groups with long names");
  // The name stays the name: what it is good for is its description.
  await expect(bar).toHaveAccessibleName("Clustered bar chart");
  await expect(bar).toHaveAccessibleDescription("Ranking, or groups with long names");
  // Every row has room for its words (they once lay over each other).
  const rows = await gallery.locator(".viz-type").evaluateAll((els) => els.map((e) => ({ top: e.getBoundingClientRect().top, bottom: e.getBoundingClientRect().bottom, over: e.scrollHeight - e.clientHeight })));
  rows.forEach((r, i) => {
    expect(r.over).toBeLessThanOrEqual(0);
    if (i) expect(r.top).toBeGreaterThanOrEqual(rows[i - 1]!.bottom);
  });
  // The list scrolls inside itself, so the fields and formatting below keep their room.
  const pane = (await page.locator(".viz-pane").boundingBox())!;
  const tabs = (await page.locator(".viz-pane .pane-tabs").boundingBox())!;
  expect(tabs.y).toBeLessThan(pane.y + pane.height * 0.7);
  await shoot(page, "gallery-notes");

  // Typing in the list searches it.
  await bar.focus();
  await page.keyboard.type("donut");
  await expect(gallery.locator(".viz-type")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(gallery.locator(".viz-type").nth(5)).toBeVisible();

  // What a visual is good for is searched too, also where only the icons show.
  await looks.getByRole("button", { name: "Icons", exact: true }).click();
  await expect(bar).toHaveText("");
  await page.getByRole("textbox", { name: "Search visuals" }).fill("long names");
  await expect(gallery.locator(".viz-type")).toHaveCount(1);
  await expect(bar).toBeVisible();
  await page.keyboard.press("Escape");
  await looks.getByRole("button", { name: "Names, and what each is good for" }).click();

  // Remembered on this computer.
  await page.reload();
  await expect(bar).toContainText("Ranking, or groups with long names");
  await looks.getByRole("button", { name: "Icons", exact: true }).click();
  await expect(bar).toHaveText("");
});

test("Settings and About are at the bottom of the left bar, also in a low window", async ({ page }) => {
  await openSample(page);
  const app = page.getByRole("group", { name: "charted", exact: true });
  const settings = page.getByRole("dialog", { name: "Settings", exact: true });
  const row = (name: string) => settings.getByRole("listitem").filter({ hasText: name });
  await app.getByRole("button", { name: "Settings", exact: true }).click();
  // Each row says what is set now.
  await expect(row("Themes")).toContainText(/Match system \(.+\)|Pine/);
  await expect(row("AI setup")).toContainText("Claude Code");
  await expect(row("Folder for new projects")).toContainText("charted");
  await shoot(page, "settings");
  // Changing one opens the dialog that has it, and the row follows.
  await settings.getByRole("button", { name: "Change: Themes" }).click();
  await expect(settings).toBeHidden();
  const themes = page.getByRole("dialog", { name: "Themes" });
  await themes.getByRole("radiogroup", { name: "App theme" }).getByRole("radio", { name: "Pine", exact: true }).click();
  await page.keyboard.press("Escape");
  await expect(themes).toBeHidden();
  await page.keyboard.press("ControlOrMeta+,");
  await expect(row("Themes")).toContainText("Pine");
  // The folder is chosen right here, and so is the way back.
  const folder = row("Folder for new projects");
  const elsewhere = join(process.env.CHARTED_E2E_TMP!, "settings-folder");
  mkdirSync(elsewhere, { recursive: true });
  await page.evaluate((p) => {
    (window as unknown as { __chartedPick: () => string }).__chartedPick = () => p;
  }, elsewhere);
  await folder.getByRole("button", { name: "Change: Folder for new projects" }).click();
  await expect(folder).toContainText("settings-folder");
  await expect(settings).toBeVisible();
  // A long path gives way, not the buttons (they once stood outside the window).
  const inside = (await settings.boundingBox())!;
  for (const b of await settings.getByRole("button").all()) {
    const box = (await b.boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(inside.x + inside.width - 12);
  }
  await shoot(page, "settings-folder");
  await folder.getByRole("button", { name: /^Go back to/ }).click();
  await expect(folder).not.toContainText("settings-folder");
  await expect(folder.getByRole("button", { name: /^Go back to/ })).toHaveCount(0);
  await settings.getByRole("button", { name: "Change: AI setup" }).click();
  await expect(page.getByRole("dialog", { name: "AI setup" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.setViewportSize({ width: 900, height: 600 });
  const about = app.getByRole("button", { name: "About charted" });
  const bar = (await page.locator(".rail").boundingBox())!;
  const last = (await about.boundingBox())!;
  expect(last.y + last.height).toBeLessThanOrEqual(bar.y + bar.height);
  expect(await page.locator(".rail").evaluate((e) => e.scrollHeight - e.clientHeight)).toBeLessThanOrEqual(0);
  await shoot(page, "settings-low");
  await about.click();
  await expect(page.getByRole("dialog", { name: "About charted" })).toContainText("Version");
  await page.keyboard.press("Escape");
});

test.afterAll(async ({ browser }) => {
  // The app theme is the server's, not the project's: it would outlive this file.
  const page = await browser.newPage();
  await page.goto("/");
  await coreRpc(page, { type: "setAppTheme", theme: null });
  await coreRpc(page, { type: "setProjectsDir", dir: null });
  await page.close();
});

test("changes in Transform data that weren't applied are asked about before the project is left", async ({ page }) => {
  await openSample(page);
  const ask = page.getByRole("dialog", { name: "Apply your changes in Transform data?" });
  const save = page.getByRole("dialog", { name: /^Save changes before/ });
  const explore = page.getByRole("button", { name: "Explore the sample" });
  const applyButton = page.getByRole("button", { name: "Close & Apply" });
  const steps = page.locator(".qe-step");
  const sort = async () => {
    await page.keyboard.press("ControlOrMeta+4");
    await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: /^Product$/ }) }).click();
    await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue("Product");
    const before = await steps.count();
    await page.getByRole("button", { name: "Column options for Category" }).click();
    await page.getByRole("menuitem", { name: "Sort ascending" }).click();
    await expect(steps).toHaveCount(before + 1);
    return before;
  };
  const before = await sort();

  // Quitting and closing ask, from another view too, and Cancel keeps everything.
  await page.keyboard.press("ControlOrMeta+q");
  await expect(ask).toContainText("Saving doesn't include them");
  await shoot(page, "unapplied");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await page.keyboard.press("ControlOrMeta+1");
  await expect(page.locator(".report-view")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toBeHidden();
  await page.keyboard.press("ControlOrMeta+4");
  await expect(applyButton).toBeEnabled();
  await expect(steps).toHaveCount(before + 1);

  // Applied and saved with one answer: the project closes, and has them the next time.
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Apply and save" }).click();
  await expect(explore).toBeVisible({ timeout: 30_000 });
  await expect(save).toBeHidden();
  await explore.click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  await page.keyboard.press("ControlOrMeta+4");
  await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: /^Product$/ }) }).click();
  await expect(steps).toHaveCount(before + 1);
  await expect(applyButton).toBeDisabled();
  // As it was, for the specs that follow.
  await steps.last().hover();
  await steps.last().getByRole("button", { name: /^(Delete|Remove)/ }).click();
  await expect(steps).toHaveCount(before);
  await applyButton.click();
  await expect(page.locator(".report-view, .data-view").first()).toBeVisible({ timeout: 30_000 });
  await page.keyboard.press("ControlOrMeta+s");
  await expect(page.getByText(/^Saved /).first()).toBeVisible();

  // Left behind: neither the project nor the next look at it has them.
  expect(await sort()).toBe(before);
  await page.keyboard.press("ControlOrMeta+w");
  await ask.getByRole("button", { name: "Leave without them" }).click();
  await expect(explore.or(save)).toBeVisible();
  if (await save.isVisible()) await save.getByRole("button", { name: "Don't save" }).click();
  await explore.click();
  await expect(page.locator(".shell")).toBeVisible({ timeout: 30_000 });
  await page.keyboard.press("ControlOrMeta+4");
  await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: /^Product$/ }) }).click();
  await expect(steps).toHaveCount(before);
  await expect(applyButton).toBeDisabled();
  await page.keyboard.press("ControlOrMeta+1");
});

test("a view dragged from the left bar opens on the side of the page it is let go on", async ({ page }) => {
  await openSample(page);
  const bar = page.getByRole("navigation", { name: "Views" });
  const button = (name: string) => bar.getByRole("button", { name, exact: true });
  const chip = page.locator(".pane-drag-chip");
  const preview = page.locator(".pane-drop");
  const area = async () => (await page.locator(".view-area").boundingBox())!;
  /** What is shown, in the order it stands on screen. */
  const shown = () => page.locator(".views > .view-slot").evaluateAll((els) => els.sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left).map((e) => [...e.classList].find((c) => c.startsWith("is-"))));
  const hold = async (name: string, across: number) => {
    const b = (await button(name).boundingBox())!;
    const a = await area();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
    await page.mouse.down();
    await page.mouse.move(a.x + a.width * across, a.y + a.height / 2, { steps: 6 });
    return a;
  };
  const tab = page.locator(".page-tabs").getByRole("tab", { selected: true });
  const pageName = (await tab.textContent())!;

  // Escape leaves everything as it was.
  await hold("Model view", 0.8);
  await expect(chip).toContainText("Open on the right");
  await page.keyboard.press("Escape");
  await expect(chip).toHaveCount(0);
  await page.mouse.up();
  await expect(page.locator(".views")).toHaveCount(0);
  await expect(page.locator(".report-view")).toBeVisible();

  // Let go on the right half: the model beside the report, where the preview was.
  const a = await hold("Model view", 0.8);
  // It glides there.
  await expect.poll(async () => Math.abs((await preview.boundingBox())!.x - (a.x + a.width / 2))).toBeLessThan(3);
  await shoot(page, "drag-view");
  await page.mouse.up();
  await expect.poll(shown).toEqual(["is-report", "is-model"]);
  await expect(page.getByRole("status").filter({ hasText: "Model is now on the right" })).toHaveCount(1);
  await expect(page.locator(".model-node, .react-flow, .model-view").first()).toBeVisible();
  await shoot(page, "drag-view-done");

  // The report onto the other side: they change places, and it keeps its page.
  await hold("Report view", 0.8);
  await page.mouse.up();
  await expect.poll(shown).toEqual(["is-model", "is-report"]);
  await expect(tab).toHaveText(pageName);

  // The data takes the place of the one it lands on.
  await hold("Data view", 0.2);
  await expect(chip).toContainText("Open on the left");
  await page.mouse.up();
  await expect.poll(shown).toEqual(["is-data", "is-report"]);
  await expect(tab).toHaveText(pageName);

  // Off the page nothing happens; and a press that hardly moves is still a press.
  const b = (await button("Model view").boundingBox())!;
  await page.mouse.move(b.x + 20, b.y + 20);
  await page.mouse.down();
  await page.mouse.move(b.x + 28, b.y + 26, { steps: 3 });
  await page.mouse.up();
  await expect.poll(shown).toEqual(["is-model", "is-report"]);

  // The second view closes with its own ×, whichever it is, and the keyboard has a place to go.
  const close = page.getByRole("button", { name: "Close this view" });
  const report = ["Report view", "is-report", ".report-view"] as const;
  const model = ["Model view", "is-model", ".model-card"] as const;
  const data = ["Data view", "is-data", ".dataview"] as const;
  const query = ["Transform data", "is-query", ".qe-step"] as const;
  if (await close.count()) await close.click();
  for (const [[first, isFirst, inside], [name, is, inside2]] of [[report, model], [report, data], [report, query], [report, report], [model, data], [data, query], [query, report], [query, model]] as const) {
    await button(first).click();
    await expect(page.locator(".views")).toHaveCount(0);
    await hold(name, 0.8);
    await page.mouse.up();
    await expect.poll(shown).toEqual([isFirst, is]);
    // Nothing of the view lies under the ×.
    await expect(page.locator(".view-slot").nth(1).locator(inside2).first()).toBeVisible({ timeout: 20_000 });
    await expect(close).toBeVisible();
    const under = () =>
      page.locator(".view-slot").nth(1).locator("button, [role=tab], input").evaluateAll((els) => {
        const x = document.querySelector(".view-close button")!.getBoundingClientRect();
        return els.filter((e) => !e.closest(".view-close")).filter((e) => { const r = e.getBoundingClientRect(); return r.width && r.left < x.right && r.right > x.left && r.top < x.bottom && r.bottom > x.top; }).map((e) => e.getAttribute("aria-label") ?? e.textContent);
      });
    await expect.poll(under).toEqual([]);
    await shoot(page, `close-${is}`);
    await close.click();
    await expect(page.locator(".views")).toHaveCount(0);
    // The first one stays, whichever it is.
    await expect(page.locator(inside).first()).toBeVisible();
    await expect(button(first)).toBeFocused();
  }
  await button("Report view").click();

  // The menu does it too.
  await hold("Model view", 0.8);
  await page.mouse.up();
  await expect.poll(shown).toEqual(["is-report", "is-model"]);
  await page.getByRole("button", { name: "Layout" }).click();
  await page.getByRole("menuitem", { name: "One view", exact: true }).click();
  await expect(page.locator(".views")).toHaveCount(0);
});
