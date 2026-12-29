// AI setup: a card for each agent, driven here by stand-ins for the agents' own programs
// (e2e/fake-probe.mjs) and for the terminal that sign-in opens (e2e/fake-terminal.mjs).
// The test steers them through agent-state.json: not installed, signed out, signed in.
// No real agent is found or started, and nothing is installed or signed in to.
import { expect, type Page, test } from "@playwright/test";
import { showPane } from "./sample";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const tmp = process.env.CHARTED_E2E_TMP!;
const stateFile = join(tmp, "agent-state.json");
const terminalLog = join(tmp, "terminal.log");
/** What Claude Code's stand-in answers from now on (Codex's too, when given; it is not
 * installed otherwise). */
const claudeIs = (state: "missing" | "signedOut" | "signedIn", codex?: "signedOut" | "signedIn") => writeFileSync(stateFile, JSON.stringify(codex ? { claude: state, codex } : { claude: state }));

const setup = (page: Page) => page.getByRole("dialog", { name: "AI setup" });
const card = (page: Page, name: string) => setup(page).getByRole("listitem", { name, exact: true });
const pane = (page: Page) => page.locator(".agent-pane");

async function checkAgain(page: Page) {
  const button = setup(page).getByRole("button", { name: "Check again" });
  await button.click();
  // Back to "Check again" once the check has ended.
  await expect(button).toBeEnabled();
}

async function welcome(page: Page) {
  await page.goto("/");
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (!(await explore.isVisible())) {
    await page.getByRole("button", { name: "File" }).click();
    await page.getByRole("menuitem", { name: "Close project" }).click();
  }
  await expect(explore).toBeVisible();
}

/** Sends the core one request, outside the page's own connection. */
const rpc = (page: Page, request: unknown) =>
  page.evaluate(
    ([url, req]) =>
      new Promise<unknown>((resolve, reject) => {
        const ws = new WebSocket(url as string);
        ws.onerror = () => reject(new Error("no connection to the core"));
        ws.onopen = () => ws.send(JSON.stringify({ id: 1, method: "rpc", params: req }));
        ws.onmessage = (ev) => {
          if (typeof ev.data !== "string") return;
          const m = JSON.parse(ev.data);
          if (m.id !== 1) return;
          ws.close();
          if ("err" in m) reject(new Error(JSON.stringify(m.err)));
          else resolve(m.ok);
        };
      }),
    [`ws://127.0.0.1:${Number(process.env.CHARTED_E2E_PORT ?? 7421)}/?token=`, request] as const,
  );

// The specs after this one find things as they would without it: Claude Code installed
// and signed in, the Agent pane closed, no project open and none among the recent ones.
test.afterEach(async ({ page }) => {
  claudeIs("signedIn");
  if (await setup(page).isVisible()) {
    await checkAgain(page);
    await setup(page).getByRole("button", { name: "Done" }).click();
  }
  const toggle = page.getByRole("button", { name: "Agent pane", exact: true });
  if ((await toggle.count()) && (await toggle.first().getAttribute("aria-pressed")) === "true") await toggle.first().click();
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Explore the sample" }).or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").isVisible()) await rpc(page, { type: "closeProject" });
  const state = (await rpc(page, { type: "state" })) as { recent: { path: string }[] };
  for (const r of state.recent) await rpc(page, { type: "forgetRecent", path: r.path });
});

test("AI setup takes Claude Code from not installed to signed in and working", async ({ page }) => {
  claudeIs("missing");
  await welcome(page);
  // Pages the app opens in the browser are noted instead.
  await page.evaluate(() => {
    const w = window as unknown as { opened: string[]; open: unknown };
    w.opened = [];
    w.open = (url: string) => void w.opened.push(url);
  });

  // From the command palette, with the keyboard alone.
  await page.keyboard.press("ControlOrMeta+k");
  await page.locator(".palette-input").fill("AI setup");
  await page.keyboard.press("Enter");
  await expect(setup(page)).toBeVisible();
  await checkAgain(page);

  // Every agent has a card; none is installed.
  await expect(setup(page).getByRole("listitem")).toHaveCount(6);
  const claude = card(page, "Claude Code");
  await expect(claude).toContainText("Not installed");
  await expect(claude).toContainText("Runs the Claude Code app on this computer and uses your Claude Code sign-in.");
  await expect(claude).toContainText("Pages, rows and values only if Let the agent see data is on, or while charted made up all of the project's data.");
  await expect(claude.getByRole("button", { name: "Sign in" })).toHaveCount(0);
  await expect(claude.getByRole("button", { name: "Test" })).toHaveCount(0);
  await expect(card(page, "Codex")).toContainText("Not installed");
  await expect(card(page, "Gemini CLI")).toContainText("Opens in a terminal");
  await expect(card(page, "Gemini CLI").getByRole("button", { name: "Test" })).toHaveCount(0);
  // Nowhere is a sign-in offered in charted's own name.
  await expect(setup(page)).not.toContainText(/sign in with/i);

  // Install… opens the vendor's own page, and nothing else.
  await claude.getByRole("button", { name: "Install…" }).click();
  await card(page, "Codex").getByRole("button", { name: "Install…" }).click();
  expect(await page.evaluate(() => (window as unknown as { opened: string[] }).opened)).toEqual(["https://code.claude.com/docs/en/setup", "https://developers.openai.com/codex/cli"]);

  // Escape closes it; the Welcome screen offers it while no agent is ready.
  await page.keyboard.press("Escape");
  await expect(setup(page)).toBeHidden();
  const callout = page.getByRole("button", { name: /Set up AI…/ });
  await expect(callout).toBeVisible();
  await callout.focus();
  await page.keyboard.press("Enter");
  await expect(setup(page)).toBeVisible();

  // Installed since: Check again finds it without a restart, signed out.
  claudeIs("signedOut");
  await checkAgain(page);
  await expect(claude).toContainText("Installed, not signed in");
  await expect(claude).toContainText("Version 2.1.99");
  await expect(claude.getByRole("button", { name: "Install…" })).toHaveCount(0);
  await expect(claude.getByRole("button", { name: "Test" })).toBeDisabled();
  await expect(claude.locator("code")).toHaveText("claude auth login");

  // Sign in runs the vendor's own sign-in in a terminal (the stand-in signs in there).
  await claude.getByRole("button", { name: "Sign in" }).click();
  await expect(page.locator(".toast")).toContainText("Finish signing in to Claude Code in the terminal");
  await expect.poll(() => (existsSync(terminalLog) ? readFileSync(terminalLog, "utf8") : "")).toContain("claude auth login\n");
  await checkAgain(page);
  await expect(claude).toContainText("Signed in · Claude account");
  await expect(claude).toContainText("In use");
  await expect(claude.getByRole("button", { name: "Sign in" })).toHaveCount(0);
  // The stand-in's answer names an account, as the real one does: none of it is shown.
  await expect(setup(page)).not.toContainText("example.com");

  // Test sends one real request through the stand-in agent, with no project open.
  await expect(claude).toContainText("It uses a little of your plan");
  await claude.getByRole("button", { name: "Test" }).click();
  await expect(claude.getByRole("status")).toContainText("It works", { timeout: 30_000 });

  // The model is chosen here too.
  const model = claude.getByRole("combobox", { name: "Model for Claude Code" });
  await model.selectOption("opus");
  await expect(model).toHaveValue("opus");
  await model.selectOption("");
  await expect(model).toHaveValue("");

  // With an agent ready the Welcome screen stops offering setup.
  await setup(page).getByRole("button", { name: "Done" }).click();
  await expect(setup(page)).toBeHidden();
  await expect(callout).toHaveCount(0);
});

test("the Agent pane says what is in the way, and works once it is gone", async ({ page }) => {
  await welcome(page);
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await showPane(page, "Agent pane");
  await expect(pane(page)).toBeVisible();

  // Nothing installed: the pane says so, with the way to setup.
  claudeIs("missing");
  await pane(page).getByRole("button", { name: "AI setup" }).click();
  await checkAgain(page);
  await setup(page).getByRole("button", { name: "Done" }).click();
  await expect(pane(page)).toContainText("No AI agent is set up yet");
  await expect(pane(page).getByRole("textbox", { name: "Ask the agent" })).toHaveCount(0);
  await pane(page).getByRole("button", { name: "Set up AI…" }).click();
  await expect(card(page, "Claude Code")).toContainText("Not installed");
  await setup(page).getByRole("button", { name: "Done" }).click();

  // Installed but signed out: it names the agent.
  claudeIs("signedOut");
  await pane(page).getByRole("button", { name: "Check again" }).click();
  await expect(pane(page)).toContainText("Claude Code isn't signed in");

  // Signed in: the pane is back, and a request goes to the stand-in agent as ever.
  claudeIs("signedIn");
  await pane(page).getByRole("button", { name: "Check again" }).click();
  await expect(pane(page).locator(".agent-picker")).toContainText("Claude Code");
  const turns = pane(page).locator(".agent-turn");
  const newChat = pane(page).getByRole("button", { name: "New chat" });
  if (await newChat.isEnabled()) await newChat.click();
  await expect(turns).toHaveCount(0);
  await pane(page).getByRole("textbox", { name: "Ask the agent" }).fill("hello");
  await pane(page).getByRole("button", { name: "Send", exact: true }).click();
  const agree = page.getByRole("dialog").getByRole("button", { name: "Agree and send" });
  await expect(agree.or(turns.first())).toBeVisible();
  if (await agree.isVisible()) await agree.click();
  await expect(turns).toHaveCount(1);
  await expect(turns.first().locator(".agent-text")).toContainText("Nothing to do.", { timeout: 30_000 });
  await expect(turns.first().locator(".agent-working")).toHaveCount(0);
  // The picker leads to setup as well.
  await pane(page).getByRole("button", { name: "Agent and model" }).click();
  await page.getByRole("menuitem", { name: "AI setup…" }).click();
  await expect(card(page, "Claude Code")).toContainText("Signed in · Claude account");
  await setup(page).getByRole("button", { name: "Done" }).click();
  await newChat.click();
  await expect(turns).toHaveCount(0);
});

test("the Agent pane says when the selected agent is signed out though another is ready", async ({ page }) => {
  await welcome(page);
  await page.getByRole("button", { name: "Explore the sample" }).click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await showPane(page, "Agent pane");
  await expect(pane(page)).toBeVisible();
  await expect(pane(page).locator(".agent-picker")).toContainText("Claude Code");
  const notice = pane(page).getByRole("status").filter({ hasText: "isn't signed in" });
  await expect(notice).toHaveCount(0);

  // Claude Code is the one selected, and signs out; Codex is installed and signed in.
  claudeIs("signedOut", "signedIn");
  await pane(page).getByRole("button", { name: "AI setup" }).click();
  await checkAgain(page);
  await expect(card(page, "Codex")).toContainText("Signed in");
  await setup(page).getByRole("button", { name: "Done" }).click();

  // The pane is not blocked (an agent is ready), but it says where a request would go.
  await expect(notice).toContainText("Claude Code isn't signed in, so it can't answer requests.");
  await expect(pane(page).getByRole("textbox", { name: "Ask the agent" })).toBeVisible();
  await expect(pane(page)).not.toContainText("No AI agent is set up yet");
  // Its two ways out: setup, and the agent that is ready.
  await notice.getByRole("button", { name: "Set up AI…" }).click();
  await expect(card(page, "Claude Code")).toContainText("Installed, not signed in");
  await setup(page).getByRole("button", { name: "Done" }).click();
  await notice.getByRole("button", { name: "Use Codex" }).click();
  await expect(notice).toHaveCount(0);
  await expect(pane(page).locator(".agent-picker")).toContainText("Codex");

  // Back to Claude Code for the specs that follow; signed out, it is named again.
  await pane(page).getByRole("button", { name: "Agent and model" }).click();
  await page.getByRole("menuitem", { name: "Claude Code", exact: true }).click();
  await expect(notice).toBeVisible();
  claudeIs("signedIn");
  await pane(page).getByRole("button", { name: "AI setup" }).click();
  await checkAgain(page);
  await setup(page).getByRole("button", { name: "Done" }).click();
  await expect(notice).toHaveCount(0);
  await expect(pane(page).locator(".agent-picker")).toContainText("Claude Code");
});
