// The sample project as the specs share it. It opens on its designed "Sales overview"
// page; the specs build on the blank page after it (Page 1, which m2 renames). The test
// server starts reports on their second page (VITE_CHARTED_START_PAGE in
// playwright.config.ts), so the overview is drawn only by the specs that are about it;
// `workPage` goes to the work page from wherever a spec is.
import { expect, type Locator, type Page, test } from "@playwright/test";

export const OVERVIEW = "Sales overview";

/** Opens the sample's designed page (the specs don't start on it). */
export async function overviewPage(page: Page) {
  const overview = page.getByRole("tab", { name: OVERVIEW, exact: true });
  await overview.click();
  await expect(overview).toHaveAttribute("aria-selected", "true");
}

/** Leaves the sample's designed page for the page the specs work on. */
export async function workPage(page: Page) {
  const overview = page.getByRole("tab", { name: OVERVIEW, exact: true });
  if ((await overview.count()) !== 1 || (await overview.getAttribute("aria-selected")) !== "true") return;
  const work = page.locator(".page-tab").nth(1).getByRole("tab");
  await work.click();
  await expect(work).toHaveAttribute("aria-selected", "true");
}

/** Adds a page called `name` and shows it. */
export async function newPage(page: Page, name: string) {
  if (test.info().retry) await freeName(page, name);
  const tabs = page.locator(".page-tab");
  const before = await tabs.count();
  await page.getByRole("button", { name: "New page" }).click();
  await expect(tabs).toHaveCount(before + 1);
  const tab = tabs.last().getByRole("tab");
  await expect(tab).toHaveAttribute("aria-selected", "true");
  await tab.dblclick();
  await page.getByRole("textbox", { name: "Page name" }).fill(name);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("tab", { name })).toHaveAttribute("aria-selected", "true");
}

/** A retry finds the page of the try before it, and two pages can't have one name: without
 * this no retry of a spec that names a page could pass. */
async function freeName(page: Page, name: string) {
  const state = (await coreRpc(page, { type: "state" })) as { project: { model: { report: { pages: { id: string; name: string }[] } } } | null };
  const old = state.project?.model.report.pages.find((p) => p.name === name);
  if (!old) return;
  await coreRpc(page, { type: "commit", label: "Delete page", changes: [{ op: "removePage", page: old.id }] });
  await page.reload();
  await expect(page.locator(".report-view")).toBeVisible();
  await expect(page.getByRole("tab", { name, exact: true })).toHaveCount(0);
}

/** Shows (or closes) a report pane, in front of its tabs, from the toolbar's Panes menu. */
export async function showPane(page: Page, name: string, show = true) {
  await page.getByRole("button", { name: "Panes", exact: true }).click();
  const item = page.getByRole("menuitemcheckbox", { name, exact: true });
  await expect(item).toBeVisible();
  if ((await item.getAttribute("aria-checked")) === String(show)) await page.keyboard.press("Escape");
  else await item.click();
  await expect(item).toBeHidden();
}

/** Closes the panes a test may have opened: the core keeps the layout across tests. */
export async function closeExtraPanes(page: Page) {
  if (!(await page.getByRole("button", { name: "Panes", exact: true }).isVisible())) return;
  for (const [id, name] of [["bookmarks", "Bookmarks pane"], ["selection", "Selection pane"], ["sync", "Sync slicers pane"], ["agent", "Agent pane"]] as const) {
    if (!(await page.locator(`.pane-host[data-panes~="${id}"]`).count())) continue;
    // One behind another tab comes forward first.
    await showPane(page, name);
    await showPane(page, name, false);
  }
}

/** Closes the agent, which is open to begin with: the conversation of an earlier spec in it
 * has words that other specs look for ("Floated the fields pane"). Seen from the next load. */
export const closeAgent = (page: Page) => coreRpc(page, { type: "movePane", pane: "agent", place: "hidden" });

/** Brings a pane forward from the tabs it shares its place with. */
export async function paneTab(page: Page, name: string) {
  const tab = page.locator(".pane-switch").getByRole("tab", { name, exact: true });
  await tab.click();
  await expect(tab).toHaveAttribute("aria-selected", "true");
}

/** One of the report's own tools: on the toolbar, or under More while visuals are selected. */
export async function reportTool(page: Page, button: string, item: string) {
  await expect(page.locator(".toolbar")).toBeVisible();
  const onBar = page.locator(".toolbar").getByRole("button", { name: button, exact: true });
  if (await onBar.count()) return onBar.click();
  await page.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: item, exact: true }).click();
}

/** The theme gallery, opened from the report toolbar. */
export async function openThemes(page: Page) {
  const gallery = page.getByRole("dialog", { name: "Themes" });
  if (!(await gallery.isVisible())) await reportTool(page, "Themes", "Themes…");
  await expect(gallery).toBeVisible();
  return gallery;
}

/** A card in one of the gallery's groups ("App theme" or "This report"). */
export const themeCard = (page: Page, group: "App theme" | "This report", name: string) => page.getByRole("dialog", { name: "Themes" }).getByRole("radiogroup", { name: group }).getByRole("radio", { name, exact: true });

/** Picks a theme in the gallery and closes it. */
export async function pickTheme(page: Page, group: "App theme" | "This report", name: string) {
  const gallery = await openThemes(page);
  await themeCard(page, group, name).click();
  await expect(themeCard(page, group, name)).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  await expect(gallery).toBeHidden();
}

/** Chooses a colour by hex in the colour picker of the setting `name` within `box`. */
export async function pickColor(page: Page, box: Locator, name: string, hex: string) {
  await box.getByRole("button", { name: new RegExp(`^${name}: `) }).click();
  const picker = page.getByRole("dialog", { name, exact: true });
  await picker.getByRole("textbox", { name: "Hex color" }).fill(hex);
  await page.keyboard.press("Enter");
  await expect(picker).toBeHidden();
}

const port = Number(process.env.CHARTED_E2E_PORT ?? 7421);

/** Sends the core one request, outside the page's own connection. */
export const coreRpc = (page: Page, request: unknown) =>
  page.evaluate(
    ([url, req]) =>
      new Promise<unknown>((resolve, reject) => {
        const ws = new WebSocket(url as string);
        const what = (req as { type: string }).type;
        let sent = false;
        // Without these a lost answer is a test that waits until its time is up, and no reason.
        setTimeout(() => reject(new Error(`the core didn't answer ${what} in 45 s (${sent ? "sent" : "never connected"}, socket ${ws.readyState})`)), 45_000);
        ws.onclose = (ev) => reject(new Error(`the core closed the connection before it answered ${what} (${sent ? "sent" : "not sent"}, ${ev.code})`));
        ws.onerror = () => reject(new Error("no connection to the core"));
        ws.onopen = () => {
          ws.send(JSON.stringify({ id: 1, method: "rpc", params: req }));
          sent = true;
        };
        ws.onmessage = (ev) => {
          if (typeof ev.data !== "string") return;
          const m = JSON.parse(ev.data);
          if (m.id !== 1) return;
          ws.close();
          if ("err" in m) reject(new Error(JSON.stringify(m.err)));
          else resolve(m.ok);
        };
      }),
    [`ws://127.0.0.1:${port}/?token=`, request] as const,
  );
