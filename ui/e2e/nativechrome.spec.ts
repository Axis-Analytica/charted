// Native chrome, as far as a browser can show it: the keys that must reach the app from
// any focus (quit, close, save), the question before a changed project is replaced, the
// menu bar the macOS app sends to the system (read here as data), and the top bar under
// a native title bar. The native menu itself is checked on a Mac (docs/demos/native-menu.md).
import { expect, type Locator, type Page, test } from "@playwright/test";
import { workPage } from "./sample";

const NAME = `Switching ${Date.now()}`;

async function openSample(page: Page, address = "/") {
  await page.goto(address);
  const explore = page.getByRole("button", { name: "Explore the sample" });
  await expect(explore.or(page.locator(".shell"))).toBeVisible();
  if (await explore.isVisible()) await explore.click();
  await expect(page.locator(".report-view")).toBeVisible({ timeout: 30_000 });
  await workPage(page);
}

const tabs = (page: Page) => page.getByRole("navigation", { name: "Pages" }).getByRole("tab");
const newPage = (page: Page) => page.getByRole("button", { name: "New page" }).click();
const dirty = (page: Page) => page.locator(".dirty-dot");
const askQuit = (page: Page) => page.getByRole("dialog", { name: "Save changes before quitting?" });
const askClose = (page: Page) => page.getByRole("dialog", { name: "Save changes before closing?" });
const canvas = (page: Page) => page.locator(".report-center").click({ position: { x: 10, y: 10 } });

/** Ctrl+Q and Ctrl+W, pressed with the keyboard in `field`, each ask about the changes. */
async function asksFrom(page: Page, field: Locator) {
  for (const [key, ask] of [
    ["q", askQuit(page)],
    ["w", askClose(page)],
  ] as const) {
    await field.focus();
    await page.keyboard.press(`ControlOrMeta+${key}`);
    await expect(ask).toBeVisible();
    await ask.getByRole("button", { name: "Cancel" }).click();
    await expect(ask).toBeHidden();
  }
}

test("Ctrl+Q, Ctrl+W and Ctrl+S reach the app from a Format text field and from the DAX editor", async ({ page }) => {
  await openSample(page);
  const pages = await tabs(page).count();
  await newPage(page);
  await expect(tabs(page)).toHaveCount(pages + 1);
  await expect(dirty(page)).toBeVisible();

  // A text field of the Format pane: it keeps its keys from the app's shortcuts
  // (stopPropagation), which used to keep these three from it as well.
  await page.locator(".viz-pane").getByRole("tab", { name: "Format" }).click();
  const name = page.locator(".format-pane").getByRole("textbox", { name: "Name" });
  await expect(name).toBeVisible();
  const before = await name.inputValue();
  await asksFrom(page, name);
  // Typing is still the field's own: a letter and Backspace change only the text.
  await name.focus();
  await page.keyboard.press("End");
  await page.keyboard.type("x");
  await expect(name).toHaveValue(`${before}x`);
  await page.keyboard.press("Backspace");
  await expect(name).toHaveValue(before);
  await expect(tabs(page)).toHaveCount(pages + 1);
  // Ctrl+S saves from there.
  await page.keyboard.press("ControlOrMeta+s");
  await expect(dirty(page)).toHaveCount(0, { timeout: 30_000 });

  // Take the page away again (unsaved once more), and do the same from the DAX editor.
  await tabs(page).nth(pages).press("Backspace");
  await expect(tabs(page)).toHaveCount(pages);
  await expect(dirty(page)).toBeVisible();
  await canvas(page);
  await page.keyboard.press("ControlOrMeta+m");
  const formula = page.getByRole("textbox", { name: "Measure formula" });
  await expect(formula).toBeVisible();
  await asksFrom(page, formula);
  // The editor still takes what is typed.
  await formula.focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.insertText("Typed = 1");
  await expect(page.locator(".formula-bar .monaco-editor .view-lines")).toContainText("Typed = 1");
  await page.keyboard.press("ControlOrMeta+s");
  await expect(dirty(page)).toHaveCount(0, { timeout: 30_000 });
  // The sample is saved as it was found; the measure was never committed.
  await page.keyboard.press("Escape");
  await expect(formula).toHaveCount(0);
  await expect(dirty(page)).toHaveCount(0);
});

test("a new project asks about unsaved changes first, and backing out loses nothing", async ({ page }) => {
  // A project of its own; whatever another spec left open is saved and closed first.
  await page.goto("/");
  const create = page.getByRole("button", { name: "New project…" });
  await expect(create.or(page.locator(".shell"))).toBeVisible();
  if (!(await create.isVisible())) {
    if (await dirty(page).count()) await page.keyboard.press("ControlOrMeta+s");
    await expect(dirty(page)).toHaveCount(0, { timeout: 30_000 });
    await page.keyboard.press("ControlOrMeta+w");
  }
  const ask = askClose(page);
  const project = page.getByRole("dialog", { name: "New project" });
  await create.click();
  await project.getByRole("textbox", { name: "Project name" }).fill(NAME);
  await project.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".topbar")).toContainText(NAME);
  await expect(tabs(page)).toHaveCount(1);
  await newPage(page);
  await expect(tabs(page)).toHaveCount(2);

  // Cancel: nothing happens.
  await page.keyboard.press("ControlOrMeta+n");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(ask).toBeHidden();
  await expect(project).toHaveCount(0);

  // Don't save, then back out of the New project dialog: the changes are still here.
  await page.keyboard.press("ControlOrMeta+n");
  await ask.getByRole("button", { name: "Don't save" }).click();
  await expect(project).toBeVisible();
  await project.getByRole("button", { name: "Cancel" }).click();
  await expect(project).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(2);
  await expect(dirty(page)).toBeVisible();

  // The File menu asks the same; this time the project is made, and the first one's
  // changes go when it takes its place.
  await page.getByRole("button", { name: "File", exact: true }).click();
  await page.getByRole("menuitem", { name: "New project…" }).click();
  await ask.getByRole("button", { name: "Don't save" }).click();
  await project.getByRole("textbox", { name: "Project name" }).fill(`${NAME} b`);
  await project.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".topbar")).toContainText(`${NAME} b`);
  await expect(dirty(page)).toHaveCount(0);
  await expect(tabs(page)).toHaveCount(1);

  // The new project is clean: Ctrl+N goes straight to the dialog.
  await page.keyboard.press("ControlOrMeta+n");
  await expect(project).toBeVisible();
  await expect(ask).toHaveCount(0);
  await project.getByRole("button", { name: "Cancel" }).click();

  // Opening a recent project from a changed one asks as well (Save, this time).
  await newPage(page);
  await expect(tabs(page)).toHaveCount(2);
  await page.keyboard.press("ControlOrMeta+k");
  const palette = page.getByRole("dialog", { name: "Commands" });
  await palette.getByRole("textbox", { name: "Type a command" }).fill("Open the sample project");
  await page.keyboard.press("Enter");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator(".topbar")).toContainText(`${NAME} b`);
  await page.locator(".topbar").getByRole("button", { name: /^Undo/ }).click();
  await expect(tabs(page)).toHaveCount(1);

  // Back in the first project the page is gone, and no recovery is offered: it was discarded.
  await page.keyboard.press("ControlOrMeta+w");
  const leave = ask.getByRole("button", { name: "Don't save" });
  await expect(create.or(leave)).toBeVisible();
  if (await leave.isVisible()) await leave.click();
  await expect(create).toBeVisible();
  await page.locator(".recent-item").filter({ has: page.locator(".recent-name", { hasText: new RegExp(`^${NAME}$`) }) }).click();
  await expect(page.locator(".topbar")).toContainText(NAME);
  await expect(tabs(page)).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Restore" })).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+w");
  await expect(create).toBeVisible();
});

/** Holds back the core's answers to the page's saves until `go`. While `failing`, a save
 * doesn't reach the core and is answered with an error. */
async function heldSaves(page: Page) {
  const held: (() => void)[] = [];
  const saves = {
    failing: false,
    async go() {
      await expect.poll(() => held.length).toBeGreaterThan(0);
      for (const h of held.splice(0)) h();
    },
  };
  await page.routeWebSocket(/^ws:.*:\d+\/\?token/, (ws) => {
    const core = ws.connectToServer();
    const ids = new Set<number>();
    ws.onMessage((m) => {
      const r = JSON.parse(String(m)) as { id: number; method: string; params?: { type?: string } };
      const save = r.method === "rpc" && r.params?.type === "save";
      if (save && saves.failing) return void held.push(() => ws.send(JSON.stringify({ id: r.id, err: { code: "io", message: "the disk is full" } })));
      if (save) ids.add(r.id);
      core.send(m);
    });
    core.onMessage((m) => {
      const id = typeof m === "string" ? (JSON.parse(m) as { id?: number }).id : undefined;
      if (id !== undefined && ids.delete(id)) held.push(() => ws.send(m));
      else ws.send(m);
    });
  });
  return saves;
}

test("leaving right after a save waits for it: nothing is asked, unless it fails or more was changed", async ({ page }) => {
  const saves = await heldSaves(page);
  await openSample(page);
  const pages = await tabs(page).count();
  const start = page.getByRole("button", { name: "New project…" });
  const change = async (count: number) => {
    await newPage(page);
    await expect(tabs(page)).toHaveCount(count);
    await expect(dirty(page)).toBeVisible();
  };

  // Close: the save goes through, and the project closes without a question.
  await change(pages + 1);
  await page.keyboard.press("ControlOrMeta+s");
  await page.keyboard.press("ControlOrMeta+w");
  await page.waitForTimeout(300);
  await expect(askClose(page)).toHaveCount(0);
  await expect(page.locator(".report-view")).toBeVisible();
  await saves.go();
  await expect(start).toBeVisible();
  await expect(askClose(page)).toHaveCount(0);

  // Quit, with a save that fails: the question, as ever.
  await openSample(page);
  await expect(tabs(page)).toHaveCount(pages + 1);
  await change(pages + 2);
  saves.failing = true;
  await page.keyboard.press("ControlOrMeta+s");
  await page.keyboard.press("ControlOrMeta+q");
  await page.waitForTimeout(300);
  await expect(askQuit(page)).toHaveCount(0);
  await saves.go();
  saves.failing = false;
  await expect(askQuit(page)).toBeVisible();
  await askQuit(page).getByRole("button", { name: "Cancel" }).click();
  await expect(tabs(page)).toHaveCount(pages + 2);

  // Another project, with a change made while the save is under way: it is not in the
  // save, so it is asked about.
  await page.keyboard.press("ControlOrMeta+s");
  await page.waitForTimeout(300);
  await newPage(page);
  await expect(tabs(page)).toHaveCount(pages + 3);
  // A save that takes a moment says so.
  const saving = page.getByRole("button", { name: "Saving…" });
  await expect(saving).toBeVisible();
  if (process.env.CHARTED_SHOTS) await page.screenshot({ path: `${process.env.CHARTED_SHOTS}/saving.png`, animations: "disabled" });
  await page.keyboard.press("ControlOrMeta+n");
  await page.waitForTimeout(300);
  await expect(askClose(page)).toHaveCount(0);
  await saves.go();
  await expect(askClose(page)).toBeVisible();
  await askClose(page).getByRole("button", { name: "Cancel" }).click();
  await expect(tabs(page)).toHaveCount(pages + 3);
  await expect(saving).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Save", exact: true })).toBeEnabled();

  // Take the pages away again.
  for (let n = pages + 3; n > pages; n--) {
    await tabs(page).nth(n - 1).press("Backspace");
    await expect(tabs(page)).toHaveCount(n - 1);
  }
  await page.keyboard.press("ControlOrMeta+s");
  await saves.go();
  await expect(dirty(page)).toHaveCount(0);
});

interface Item {
  kind: string;
  id?: string;
  label?: string | null;
  accelerator?: string | null;
  enabled?: boolean;
  checked?: boolean | null;
  role?: string | null;
  items?: Item[];
}

/** An item of the menu bar the app last sent (in a browser it is kept on the window). */
const menuItem = (page: Page, id: string) =>
  page.evaluate((id) => {
    const find = (items: Item[]): Item | null => {
      for (const i of items) {
        if (i.id === id) return i;
        const inside = i.items ? find(i.items) : null;
        if (inside) return inside;
      }
      return null;
    };
    return find((window as unknown as { __chartedMenu?: { menus: Item[] } }).__chartedMenu?.menus ?? []);
  }, id);
/** The wording of a system item of that menu bar, by its role. */
const systemLabel = (page: Page, role: string) =>
  page.evaluate((role) => {
    const find = (items: Item[]): string | null => {
      for (const i of items) {
        if (i.kind === "system" && i.role === role) return i.label ?? null;
        const inside = i.items ? find(i.items) : null;
        if (inside) return inside;
      }
      return null;
    };
    return find((window as unknown as { __chartedMenu?: { menus: Item[] } }).__chartedMenu?.menus ?? []);
  }, role);
/** Chooses a menu item, as the shell reports it. */
const choose = (page: Page, id: string) => page.evaluate((id) => void window.dispatchEvent(new CustomEvent("charted:menu-command", { detail: id })), id);

test("on macOS the menus go to the system's menu bar and the top bar drops what the title bar shows", async ({ page }) => {
  await openSample(page, "/?chrome=mac");
  const pages = await tabs(page).count();
  const title = await page.title();

  // One title, one File menu: neither is drawn again in the window, nor a close button.
  await expect(page.locator(".topbar")).toBeVisible();
  await expect(page.locator(".project-name")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "File", exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Close project" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Layout" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Command palette" })).toBeVisible();

  // The menu bar, as sent: the Mac's menus, with charted's own Quit.
  await expect.poll(async () => (await menuItem(page, "menu:file"))?.label).toBe("File");
  const menus = await page.evaluate(() => (window as unknown as { __chartedMenu: { menus: Item[] } }).__chartedMenu.menus.map((m) => m.label));
  expect(menus).toEqual(["charted", "File", "Edit", "View", "Insert", "Arrange", "Window", "Help"]);
  expect(await menuItem(page, "quit")).toMatchObject({ kind: "command", label: "Quit charted", accelerator: "CmdOrCtrl+Q", enabled: true });
  expect(await menuItem(page, "close")).toMatchObject({ label: "Close project", accelerator: "CmdOrCtrl+W", enabled: true });
  expect(await menuItem(page, "report-view")).toMatchObject({ checked: true, accelerator: "CmdOrCtrl+1" });
  expect(await menuItem(page, "toolbar-pane-fields")).toMatchObject({ checked: true, enabled: true });
  expect((await menuItem(page, "menu:recent"))?.items?.length).toBeGreaterThan(0);

  // It follows the app: Save and Undo come alive with a change, and the title says so.
  await expect.poll(async () => (await menuItem(page, "save"))?.enabled).toBe(false);
  await canvas(page);
  await newPage(page);
  await expect(tabs(page)).toHaveCount(pages + 1);
  await expect.poll(async () => (await menuItem(page, "save"))?.enabled).toBe(true);
  await expect.poll(async () => (await menuItem(page, "edit:undo"))?.label).toMatch(/^Undo .+/);
  expect(await menuItem(page, "edit:undo")).toMatchObject({ enabled: true, accelerator: "CmdOrCtrl+Z" });
  await expect(page).toHaveTitle(`${title} — Edited`);

  // In a text field Undo is the text's, under its plain name.
  const search = page.getByRole("textbox", { name: "Search visuals" });
  await search.fill("ca");
  await expect.poll(async () => (await menuItem(page, "edit:undo"))?.label).toBe("Undo");
  expect(await menuItem(page, "edit:undo")).toMatchObject({ enabled: true });
  expect(await menuItem(page, "edit:delete")).toMatchObject({ enabled: true });
  // Redo is the text's too: off until some typing was undone.
  await expect.poll(async () => (await menuItem(page, "edit:redo"))?.enabled).toBe(false);
  expect(await menuItem(page, "edit:redo")).toMatchObject({ label: "Redo", accelerator: "CmdOrCtrl+Shift+Z" });
  // Chosen there, Undo undoes the typing, not the report's change.
  await choose(page, "edit:undo");
  await expect(search).not.toHaveValue("ca");
  await expect(tabs(page)).toHaveCount(pages + 1);
  // Nothing else says that the field can now redo: the menu is sent again by itself.
  await expect.poll(async () => (await menuItem(page, "edit:redo"))?.enabled).toBe(true);
  await choose(page, "edit:redo");
  await expect(search).toHaveValue("ca");
  await expect.poll(async () => (await menuItem(page, "edit:redo"))?.enabled).toBe(false);
  await search.fill("");

  // Chosen with the keyboard on the canvas, it undoes the report's change.
  await canvas(page);
  await expect.poll(async () => (await menuItem(page, "edit:undo"))?.label).toMatch(/^Undo .+/);
  await choose(page, "edit:undo");
  await expect(tabs(page)).toHaveCount(pages);

  // Other items run their commands: a view, the palette.
  await choose(page, "data-view");
  await expect.poll(async () => (await menuItem(page, "data-view"))?.checked).toBe(true);
  expect(await menuItem(page, "report-view")).toMatchObject({ checked: false });
  // The report's panes are not on screen in the data view.
  expect(await menuItem(page, "toolbar-pane-fields")).toMatchObject({ enabled: false });
  await choose(page, "report-view");
  await expect(page.locator(".report-view")).toBeVisible();
  await choose(page, "palette");
  const palette = page.getByRole("dialog", { name: "Commands" });
  await expect(palette).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(palette).toBeHidden();

  // The full-screen item says what it would do, as the shell reports the window.
  expect(await systemLabel(page, "fullscreen")).toBe("Enter full screen");
  const fullscreen = (on: boolean) => page.evaluate((on) => void window.dispatchEvent(new CustomEvent("charted:fullscreen", { detail: on })), on);
  await fullscreen(true);
  await expect.poll(() => systemLabel(page, "fullscreen")).toBe("Exit full screen");
  await fullscreen(false);
  await expect.poll(() => systemLabel(page, "fullscreen")).toBe("Enter full screen");
});

test("on Windows the top bar has no second close button; Close project is in the File menu", async ({ page }) => {
  await openSample(page, "/?chrome=windows");
  await expect(page.locator(".project-name")).toBeVisible();
  await expect(page.locator(".topbar").getByRole("button", { name: "Close project" })).toHaveCount(0);
  await page.getByRole("button", { name: "File", exact: true }).click();
  await expect(page.getByRole("menuitem", { name: "Close project" })).toBeVisible();
  await page.keyboard.press("Escape");
  // No native menu bar is sent there.
  expect(await page.evaluate(() => "__chartedMenu" in window)).toBe(false);
});
