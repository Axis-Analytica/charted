// The Agent pane outside the report: it opens in the Data, Model and Transform data views,
// tells the agent what is open there, and keeps its query changes and the user's apart.
import { expect, type Page, test } from "@playwright/test";
import { closeExtraPanes, workPage } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const shot = async (page: Page, name: string) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
};

test.afterEach(async ({ page }) => {
  await page.keyboard.press("ControlOrMeta+1");
  await closeExtraPanes(page);
});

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

const pane = (page: Page) => page.locator(".agent-pane");
const turns = (page: Page) => pane(page).locator(".agent-turn");
const chip = (page: Page) => pane(page).locator(".agent-composer .agent-chip");
const views = (page: Page) => page.getByRole("navigation", { name: "Views" });

async function newChat(page: Page) {
  await expect(pane(page).locator(".agent-picker")).toContainText("Claude Code");
  const button = pane(page).getByRole("button", { name: "New chat" });
  if (await button.isEnabled()) await button.click();
  await expect(turns(page)).toHaveCount(0);
}

async function ask(page: Page, text: string) {
  const before = await turns(page).count();
  await pane(page).getByRole("textbox", { name: "Ask the agent" }).fill(text);
  await pane(page).getByRole("button", { name: "Send", exact: true }).click();
  const agree = page.getByRole("dialog").getByRole("button", { name: "Agree and send" });
  await expect(agree.or(turns(page).nth(before))).toBeVisible();
  if (await agree.isVisible()) await agree.click();
  await expect(turns(page)).toHaveCount(before + 1);
  const turn = turns(page).nth(before);
  await expect(turn.locator(".agent-working")).toHaveCount(0, { timeout: 30_000 });
  return turn;
}

test("the agent opens in every view and is told what is open there", async ({ page }) => {
  await openSample(page);
  await closeExtraPanes(page);
  await views(page).getByRole("button", { name: "Data view" }).click();
  await expect(page.locator(".data-view")).toBeVisible();
  await expect(pane(page)).toHaveCount(0);
  // With the table there, so that its own keys are too (Column statistics had this one).
  await expect(page.getByRole("button", { name: "Column statistics" })).toBeEnabled();
  await page.keyboard.press("ControlOrMeta+i");
  await expect(pane(page).getByRole("textbox", { name: "Ask the agent" })).toBeFocused();
  await newChat(page);
  // The examples are about a table here, not a page.
  await expect(pane(page).locator(".agent-example").first()).toContainText("this table");
  const tree = page.getByRole("tree", { name: "Tables" });
  const store = tree.locator("li", { has: page.locator(".tree-label", { hasText: /^Store$/ }) }).first();
  await store.locator(".tree-row").first().click();
  await expect(chip(page)).toContainText("Store");
  const region = store.locator(".tree-leaf", { hasText: "Region" });
  if (!(await region.isVisible())) await store.getByRole("button", { name: "Expand" }).click();
  await region.click();
  await expect(chip(page)).toContainText("Store · Region");
  await expect(page.locator(".statusbar")).toContainText(/Region: \d/);
  await shot(page, "agent-data");
  let turn = await ask(page, "what is open");
  await expect(turn.locator(".agent-text")).toContainText("in the Data view, on the table 'Store'. Selected: the column 'Store'[Region].");
  await expect(turn.locator(".agent-request .agent-chip")).toHaveText("Store · Region");

  // It stays open from view to view, with its conversation.
  await views(page).getByRole("button", { name: "Model view" }).click();
  await expect(turns(page)).toHaveCount(1);
  await page.locator(".model-rel").first().click();
  await expect(chip(page)).toContainText("→");
  turn = await ask(page, "what is open");
  await expect(turn.locator(".agent-text")).toContainText("Selected: the relationship '");
  await shot(page, "agent-model");
  // Delete in the pane is not about the relationship selected in the diagram.
  const count = await page.locator(".model-rel").count();
  await pane(page).getByRole("button", { name: "AI setup" }).focus();
  await page.keyboard.press("Delete");
  await expect(page.locator(".model-rel")).toHaveCount(count);

  await views(page).getByRole("button", { name: "Transform data" }).click();
  await page.locator(".qe-query", { hasText: "Store" }).first().click();
  turn = await ask(page, "what is open");
  await expect(turn.locator(".agent-text")).toContainText('in Transform data, on the query "Store".');
  await shot(page, "agent-transform");
  // What is open can be left out.
  await chip(page).getByRole("button").click();
  turn = await ask(page, "what is open");
  await expect(turn.locator(".agent-text")).toContainText("I was told nothing.");

  // The toolbar's button closes it, here and in the report.
  await page.getByRole("toolbar", { name: "Transform data" }).getByRole("button", { name: "Agent pane" }).click();
  await expect(pane(page)).toHaveCount(0);
  await views(page).getByRole("button", { name: "Report view" }).click();
  await expect(page.locator(".report-view")).toBeVisible();
  await expect(pane(page)).toHaveCount(0);
});

test("the agent's query changes don't undo the user's", async ({ page }) => {
  await openSample(page);
  await closeExtraPanes(page);
  await page.keyboard.press("ControlOrMeta+4");
  await expect(page.locator(".qe-query")).not.toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+i");
  await newChat(page);
  await ask(page, "draft a sort");
  const card = pane(page).getByRole("region", { name: "Query changes" });
  await expect(card).toContainText("Store");

  // The user changes another query meanwhile: the agent's wait.
  const steps = page.locator(".qe-step");
  const pick = async (name: string) => {
    await page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: new RegExp(`^${name}$`) }) }).click();
    await expect(page.getByRole("textbox", { name: "Query name" })).toHaveValue(name);
  };
  await pick("Product");
  const product = await steps.count();
  await page.getByRole("button", { name: "Column options for Category" }).click();
  await page.getByRole("menuitem", { name: "Sort ascending" }).click();
  await expect(steps).toHaveCount(product + 1);
  await expect(card).toContainText("Transform data has changes of yours");
  await expect(card.getByRole("button", { name: "Apply" })).toBeDisabled();
  await shot(page, "agent-draft-waits");

  // Applied, they are still there after the agent's are applied too.
  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await card.getByRole("button", { name: "Apply" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Apply" }).click();
  await expect(card).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+4");
  await pick("Product");
  await expect(steps).toHaveCount(product + 1);
  await steps.last().hover();
  await steps.last().getByRole("button", { name: /^Delete/ }).click();
  await expect(steps).toHaveCount(product);
  await pick("Store");
  await expect(steps.last()).toContainText("Sort");
  await steps.last().hover();
  await steps.last().getByRole("button", { name: /^Delete/ }).click();
  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
});

test("a table asked for in the Data view is in the model, and shows its new rows when changed", async ({ page }) => {
  await openSample(page);
  await closeExtraPanes(page);
  await views(page).getByRole("button", { name: "Data view" }).click();
  await expect(page.getByRole("button", { name: "Column statistics" })).toBeEnabled();
  await page.keyboard.press("ControlOrMeta+i");
  await newChat(page);
  let turn = await ask(page, "make a table of regions");
  await expect(turn.locator(".agent-text")).toContainText("related Store to it");
  const label = (name: string) => page.getByRole("tree", { name: "Tables" }).locator(".tree-label", { hasText: new RegExp(`^${name}$`) });
  await label("Region Summary").click();
  const head = page.locator(".dataview .preview-sub");
  // The grid is a canvas, so its rows are compared as drawn: the text of the first column
  // (rows are 28 high, under a header of 35), without the lines around it.
  const row = async (n: number) => {
    const grid = (await page.locator(".dataview .dvn-scroller").boundingBox())!;
    const clip = { x: grid.x + 38, y: grid.y + 35 + 28 * (n - 1) + 4, width: 130, height: 20 };
    return (await page.screenshot({ clip })).toString("base64");
  };
  const shows = (n: number, picture: string) => expect.poll(() => row(n), { timeout: 10_000 }).toBe(picture);
  await expect(head).toContainText("4 rows · 4 columns");
  // Sorted, as the rows of a calculated table have no order of their own: Online, North
  // America, Europe, Asia Pacific. Each is drawn, and none like another.
  const tables = page.getByRole("tree", { name: "Tables" });
  await tables.getByRole("treeitem").filter({ has: page.locator(".tree-label").getByText("Region Summary", { exact: true }) }).first().locator(".tree-chevron").click({ timeout: 8000 });
  await tables.locator(".tree-leaf .tree-label", { hasText: /^Region$/ }).click();
  await expect(page.getByRole("complementary", { name: "Column properties" }).locator(".props-title")).toHaveText("Region");
  await page.keyboard.press("Alt+ArrowDown");
  await page.getByRole("dialog", { name: "Sort and filter Region" }).getByRole("menuitem", { name: "Sort Z to A" }).click({ timeout: 8000 });
  await expect(page.locator(".chips .chip")).toContainText("Region ↓");
  // Off the first column, whose selected cell is drawn otherwise.
  await page.locator(".dataview .dvn-scroller").click({ position: { x: 240, y: 50 } });
  await page.mouse.move(5, 5);
  const five = () => Promise.all([1, 2, 3, 4, 5].map(row));
  // Drawn, and drawn the same twice over: nothing is still on its way.
  let last = "";
  await expect.poll(async () => {
    const now = await five();
    const still = now.join() === last;
    last = now.join();
    return still && new Set(now).size;
  }, { timeout: 10_000 }).toBe(5);
  const [online, america, europe, asia, none] = (await five()) as [string, string, string, string, string];
  await expect(chip(page)).toContainText("Region Summary");

  // Changed while it is open: the rows on screen are the new ones (they once stayed).
  turn = await ask(page, "only regions with more than five stores");
  await expect(head).toContainText("3 rows · 4 columns");
  await shows(1, america);
  await shows(2, europe);
  await shows(3, asia);
  await shows(4, none);
  await expect(page.locator(".statusbar")).toContainText("Region Summary: 3 rows");
  await shot(page, "agent-table-changed");

  await views(page).getByRole("button", { name: "Model view" }).click();
  await expect(page.locator(".model-rel", { hasText: "Region Summary" })).toHaveCount(1);

  // Each request goes back in one step.
  await page.keyboard.press("Escape");
  await turn.getByRole("button", { name: "Undo this request" }).click();
  await views(page).getByRole("button", { name: "Data view" }).click();
  await expect(head).toContainText("4 rows");
  await shows(1, online);
  await shows(4, asia);
  await turns(page).first().getByRole("button", { name: "Undo this request" }).click();
  await expect(label("Region Summary")).toHaveCount(0);
});

test("a table asked for in Transform data is in the model once the user applies it", async ({ page }) => {
  await openSample(page);
  await closeExtraPanes(page);
  await page.keyboard.press("ControlOrMeta+4");
  await expect(page.locator(".qe-query")).not.toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+i");
  await newChat(page);
  const turn = await ask(page, "combine stores with their managers");
  await expect(turn.locator(".agent-text")).toContainText("press Apply");
  const card = pane(page).getByRole("region", { name: "Query changes" });
  await expect(card).toContainText("Stores by region");
  await shot(page, "agent-new-queries");
  await card.getByRole("button", { name: "Apply" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Apply" }).click();
  await expect(card).toHaveCount(0);
  const query = (name: string) => page.locator(".qe-query", { has: page.locator(".qe-query-name", { hasText: new RegExp(`^${name}$`) }) });
  await query("Stores by region").click();
  await expect(page.locator(".qe-step").last()).toContainText("Merged Queries");
  await views(page).getByRole("button", { name: "Data view" }).click();
  await page.getByRole("tree", { name: "Tables" }).locator(".tree-label", { hasText: /^Stores by region$/ }).click();
  await expect(page.locator(".dataview .preview-sub")).toContainText("4 rows · 3 columns");
  await shot(page, "agent-new-table");

  // As it was, for the specs that follow.
  await page.keyboard.press("ControlOrMeta+4");
  for (const name of ["Stores by region", "Managers"]) {
    await query(name).click();
    await page.getByRole("button", { name: `Options for ${name}` }).click();
    await page.getByRole("menuitem", { name: /^Delete/ }).click();
    await expect(query(name)).toHaveCount(0);
  }
  await page.getByRole("button", { name: "Close & Apply" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
});
