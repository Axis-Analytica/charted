// Start from an idea: some words on the Welcome screen become a ready-made model, or a
// request to the agent, which asks before it builds (fake-agent.mjs plays it).
import { expect, type Page, test } from "@playwright/test";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { closeExtraPanes, coreRpc } from "./sample";

const shots = process.env.CHARTED_SHOTS;
const agents = join(process.env.CHARTED_E2E_TMP!, "agent-state.json");
// The projects this spec makes: named after the ready-made model the words are closest to.
const NAMES = ["Café or restaurant"];
const IDEA = "A café with two shops. I want to see what sells.";

const idea = (page: Page) => page.getByRole("dialog", { name: "Start from an idea" });
const words = (page: Page) => idea(page).getByRole("textbox", { name: "Your idea" });
const near = (page: Page) => idea(page).getByRole("list", { name: "Closest to your words:" });
const pane = (page: Page) => page.locator(".agent-pane");

type State = { project: { allMadeUp: boolean; model: { tables: { name: string }[]; report: { pages: { name: string; visuals: unknown[] }[] } } } | null; recent: { name: string; path: string }[] };
const state = (page: Page) => coreRpc(page, { type: "state" }) as Promise<State>;
const shot = async (page: Page, name: string) => {
  if (shots) await page.screenshot({ path: `${shots}/idea-${name}.png`, animations: "disabled" });
};

async function welcome(page: Page) {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) {
    await coreRpc(page, { type: "discardAndClose" });
    await page.goto("/");
  }
  await expect(page.locator(".welcome")).toBeVisible();
}

/** Looks for agents anew: what an earlier look found is kept otherwise. */
async function checkAgents(page: Page) {
  await page.keyboard.press("ControlOrMeta+k");
  await page.locator(".palette-input").fill("AI setup");
  await page.keyboard.press("Enter");
  const setup = page.getByRole("dialog", { name: "AI setup" });
  await setup.getByRole("button", { name: "Check again" }).click();
  await expect(setup.getByRole("button", { name: "Check again" })).toBeEnabled();
  await setup.getByRole("button", { name: "Done" }).click();
  await expect(setup).toHaveCount(0);
}

async function say(page: Page, text: string) {
  const line = page.locator(".welcome-idea").getByRole("textbox");
  await line.fill(text);
  await line.press("Enter");
  await expect(idea(page)).toBeVisible();
  await expect(words(page)).toHaveValue(text);
}

test.setTimeout(120_000);
test.use({ actionTimeout: 15_000 });

// The specs after this one expect a first start: an agent that is ready, its pane closed, no
// project open and none among the recent.
test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (existsSync(agents) && !readFileSync(agents, "utf8").includes("signedIn")) {
    writeFileSync(agents, JSON.stringify({ claude: "signedIn" }));
    await checkAgents(page);
  }
  if (await page.locator(".shell").count()) {
    await closeExtraPanes(page);
    await coreRpc(page, { type: "discardAndClose" });
  }
  for (const r of (await state(page)).recent.filter((r) => NAMES.some((n) => r.name.startsWith(n)))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

test("an idea becomes a ready-made model with a page on made-up rows", async ({ page }) => {
  await welcome(page);
  await shot(page, "welcome");
  await say(page, IDEA);
  await expect(near(page).getByRole("button").first()).toHaveAttribute("data-idea", "cafe");
  await shot(page, "dialog");

  // Words that fit nothing still leave every model to choose from.
  await words(page).fill("xylophones");
  await expect(idea(page).getByRole("status")).toContainText("None of these matches your words");
  await expect(near(page)).toHaveCount(0);
  await expect(idea(page).locator("[data-idea]")).toHaveCount(16);
  await words(page).fill(IDEA);

  // Its tables are shown first. Back keeps the words.
  await near(page).getByRole("button").first().click();
  const model = page.getByRole("dialog", { name: "Start with Café or restaurant" });
  await expect(model).toContainText("Every visual of the page finds its fields in these tables.");
  await shot(page, "model");
  await model.getByRole("button", { name: "Back to your idea" }).click();
  await expect(words(page)).toHaveValue(IDEA);
  await near(page).getByRole("button").first().click();
  await model.getByRole("button", { name: "Create", exact: true }).click();
  await expect(model).toHaveCount(0, { timeout: 60_000 });

  await expect(page.getByTestId("status-madeup")).toHaveText("Made-up data");
  const made = (await state(page)).project!;
  expect(made.allMadeUp).toBe(true);
  const visuals = page.getByTestId("visual");
  await expect(visuals).toHaveCount(made.model.report.pages[0]!.visuals.length);
  await expect(page.locator(".report-view .table-visual tbody tr").first()).toBeVisible();
  await expect(page.locator(".report-view").getByRole("alert")).toHaveCount(0);
  await shot(page, "page");

  // The idea is a project now: the next one starts with an empty box.
  await page.getByRole("button", { name: "File" }).click();
  await page.getByRole("menuitem", { name: "Close project" }).click();
  await expect(page.locator(".welcome-idea").getByRole("textbox")).toHaveValue("");
});

test("an agent asks first, and builds once the answer is given", async ({ page }) => {
  await welcome(page);
  await say(page, IDEA);
  await idea(page).getByRole("button", { name: "Ask Claude Code" }).click();
  await expect(idea(page)).toHaveCount(0);

  // The consent of a first request; the words wait in the box meanwhile.
  const agree = page.getByRole("dialog").getByRole("button", { name: "Agree and send" });
  const turns = pane(page).locator(".agent-turn");
  await expect(agree.or(turns.first())).toBeVisible();
  if (await agree.isVisible()) {
    await expect(pane(page).getByRole("textbox", { name: "Ask the agent" })).toHaveValue(`Start from this idea: ${IDEA}`);
    await agree.click();
  }
  await expect(turns.first().locator(".agent-text")).toContainText("How many shops are there?", { timeout: 40_000 });
  await expect(pane(page).getByRole("textbox", { name: "Ask the agent" })).toHaveValue("");
  expect((await state(page)).project!.model.tables).toEqual([]);
  await shot(page, "asked");

  await pane(page).getByRole("textbox", { name: "Ask the agent" }).fill("yes, build it");
  await pane(page).getByRole("button", { name: "Send", exact: true }).click();
  await expect(turns.nth(1).locator(".agent-text")).toContainText("Built the page Café on made-up rows.", { timeout: 60_000 });
  await expect(page.getByTestId("status-madeup")).toHaveText("Made-up data");
  const made = (await state(page)).project!;
  expect(made.model.tables.map((t) => t.name).sort()).toEqual(["Sales", "Shop"]);
  await page.getByRole("tab", { name: "Café", exact: true }).click();
  await expect(page.getByTestId("visual")).toHaveCount(1);
  await shot(page, "built");
});

test("without an agent the idea offers AI setup, and keeps the words", async ({ page }) => {
  writeFileSync(agents, JSON.stringify({ claude: "missing" }));
  await welcome(page);
  await checkAgents(page);

  await say(page, IDEA);
  const set = idea(page).getByRole("button", { name: "Set up AI…" });
  await expect(set).toBeEnabled();
  await expect(idea(page).getByRole("button", { name: /^Ask / })).toHaveCount(0);
  await set.click();
  const setup = page.getByRole("dialog", { name: "AI setup" });
  await expect(setup).toBeVisible();
  await shot(page, "setup");
  writeFileSync(agents, JSON.stringify({ claude: "signedIn" }));
  await setup.getByRole("button", { name: "Check again" }).click();
  await expect(setup.getByRole("button", { name: "Check again" })).toBeEnabled();
  await setup.getByRole("button", { name: "Done" }).click();
  await expect(setup).toHaveCount(0);
  await expect(words(page)).toHaveValue(IDEA);
  await expect(idea(page).getByRole("button", { name: "Ask Claude Code" })).toBeEnabled();
});

test("in a small window every model and both ways on can be reached", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await welcome(page);
  await say(page, IDEA);
  await shot(page, "small");
  await expect(idea(page).getByRole("button", { name: "Cancel" })).toBeInViewport({ ratio: 1 });
  await expect(idea(page).getByRole("button", { name: "Ask Claude Code" })).toBeInViewport({ ratio: 1 });
  const last = idea(page).locator("[data-idea]").last();
  await last.focus();
  await expect(last).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Start with Support desk" })).toBeVisible();
});

test.describe("in Arabic", () => {
  // A browser that isn't on Linux follows its own language.
  test.use({ locale: "ar", colorScheme: "dark", userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143 Safari/537.36" });

  test("the idea is read in its own language, from right to left", async ({ page }) => {
    await welcome(page);
    const line = page.locator(".welcome-idea").getByRole("textbox");
    await line.fill("مقهى له فرعان");
    await line.press("Enter");
    const dialog = page.getByRole("dialog");
    await expect(dialog.locator(".is-near [data-idea]").first()).toHaveAttribute("data-idea", "cafe");
    expect(await dialog.evaluate((el) => getComputedStyle(el).direction)).toBe("rtl");
    await shot(page, "ar-dark");
  });
});
