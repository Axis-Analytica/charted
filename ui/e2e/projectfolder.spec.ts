// Where new projects go: chosen for one project or for good, in New project and by itself.
import { expect, type Page, test } from "@playwright/test";
import { existsSync, mkdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { coreRpc } from "./sample";

const tmp = process.env.CHARTED_E2E_TMP!;
const shots = process.env.CHARTED_SHOTS;
const usual = join(tmp, "docs", "charted");

const pick = (page: Page, path: string) =>
  page.evaluate((p) => {
    (window as unknown as { __chartedPick: () => string }).__chartedPick = () => p;
  }, path);
const shot = async (page: Page, name: string) => {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png`, animations: "disabled" });
};
const folder = (name: string) => {
  const dir = join(tmp, name);
  mkdirSync(dir, { recursive: true });
  return realpathSync(dir);
};

async function newProject(page: Page) {
  await page.goto("/");
  await expect(page.locator(".welcome, .shell").first()).toBeVisible();
  await coreRpc(page, { type: "discardAndClose" });
  await page.goto("/");
  await page.getByRole("button", { name: "New project…" }).click();
  return page.getByRole("dialog", { name: "New project" });
}

test.afterEach(async ({ page }) => {
  await coreRpc(page, { type: "setProjectsDir", dir: null });
  await coreRpc(page, { type: "discardAndClose" });
  for (const name of ["PF one", "PF two", "PF three"]) for (const dir of [usual, join(tmp, "Dropbox"), join(tmp, "work")]) await coreRpc(page, { type: "forgetRecent", path: join(dir, name, `${name}.charted`) }).catch(() => {});
  rmSync(join(tmp, "home", ".dropbox"), { recursive: true, force: true });
});

test("a folder for one project, and a word when a service uploads it", async ({ page }) => {
  const dropbox = folder("Dropbox");
  mkdirSync(join(tmp, "home", ".dropbox"), { recursive: true });
  writeFileSync(join(tmp, "home", ".dropbox", "info.json"), JSON.stringify({ personal: { path: dropbox } }));

  const dialog = await newProject(page);
  await dialog.getByRole("textbox", { name: "Project name" }).fill("PF one");
  await expect(dialog.locator(".new-project-path")).toHaveText(`${usual}${usual.includes("\\") ? "\\" : "/"}PF one`);
  const keep = dialog.getByRole("checkbox", { name: "Put new projects here from now on" });
  await expect(keep).toHaveCount(0);
  await shot(page, "1-new-project");

  await pick(page, dropbox);
  await dialog.getByRole("button", { name: "Change…" }).click();
  await expect(dialog.locator(".new-project-path")).toContainText("Dropbox");
  await expect(keep).toBeChecked();
  // Windows keeps Dropbox's list in a folder of the real user, which a test leaves alone.
  if (process.platform !== "win32") await expect(dialog.getByRole("status")).toHaveText("Dropbox uploads this folder, so projects in it and their data leave this computer.");
  await shot(page, "2-uploaded-folder");

  await keep.click();
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".shell")).toBeVisible();
  expect(existsSync(join(dropbox, "PF one", "PF one.charted"))).toBe(true);
  // For this one only.
  const again = await newProject(page);
  await expect(again.locator(".new-project-path")).toContainText(usual);
});

test("a folder for good, from New project and from the File menu", async ({ page }) => {
  const work = folder("work");
  let dialog = await newProject(page);
  await dialog.getByRole("textbox", { name: "Project name" }).fill("PF two");
  await pick(page, work);
  await dialog.getByRole("button", { name: "Change…" }).click();
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".shell")).toBeVisible();

  dialog = await newProject(page);
  await dialog.getByRole("textbox", { name: "Project name" }).fill("PF three");
  await expect(dialog.locator(".new-project-path")).toContainText(work);
  await dialog.getByRole("button", { name: "Create" }).click();
  await expect(page.locator(".shell")).toBeVisible();
  expect(existsSync(join(work, "PF three", "PF three.charted"))).toBe(true);

  // The setting by itself. The palette has it on every system.
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("Folder for new");
  await page.getByRole("option", { name: /Folder for new projects/ }).click();
  const setting = page.getByRole("dialog", { name: "Folder for new projects" });
  await expect(setting.locator(".new-project-path")).toHaveText(work);
  await shot(page, "3-folder-for-new-projects");
  await setting.getByRole("button", { name: `Go back to ${usual}` }).click();
  await expect(setting.locator(".new-project-path")).toHaveText(usual);
  await expect(setting.getByRole("button", { name: /Go back/ })).toHaveCount(0);
  await setting.getByRole("button", { name: "Close" }).click();
  await expect(setting).toHaveCount(0);
  // What was made stays where it is.
  expect(existsSync(join(work, "PF two", "PF two.charted"))).toBe(true);
});
