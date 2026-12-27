// Tables where scroll bars take room, as they do on a Mac with a mouse: in a file of its
// own, as the browser is started for it (headless Chromium hides its bars otherwise).
// Like gallery.spec.ts it leaves no project behind.
import { expect, type Page, test } from "@playwright/test";
import { coreRpc } from "./sample";

const SAMPLES = [
  ["executive-summary", "Executive summary"],
  ["sales-target", "Sales against target"],
  ["budget-variance", "Budget variance"],
  ["support-desk", "Support desk"],
  ["retail-sales", "Sales overview"],
] as const;
const STEM = "gallery-bars";
const COMPANIES = ["Alder Lane Cycles", "Kestrel Row Supplies", "Quillmere Foods", "Wrenfield Software", "Harbor & Pine"];

test.use({
  launchOptions: { ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}), ignoreDefaultArgs: ["--hide-scrollbars"] },
  actionTimeout: 15_000,
});
test.setTimeout(120_000);
test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) await coreRpc(page, { type: "discardAndClose" });
  const state = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of state.recent.filter((r) => r.name.startsWith(STEM) || COMPANIES.includes(r.name))) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

/** Every table on the page: its bars, and whether it is larger than its box. */
const tables = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>(".table-visual")].map((el) => {
      const t = el.querySelector("table")!;
      return {
        name: el.closest(".visual")!.getAttribute("aria-label"),
        down: el.offsetWidth > el.clientWidth,
        across: el.offsetHeight > el.clientHeight,
        higher: t.offsetHeight > el.offsetHeight,
        wider: t.offsetWidth > el.offsetWidth,
        // What sticks out of the window: nothing may, unless a bar gets to it.
        hidden: [Math.max(0, el.scrollWidth - el.clientWidth), Math.max(0, el.scrollHeight - el.clientHeight)],
      };
    }),
  );

async function check(page: Page) {
  await expect(page.locator(".table-visual tbody tr").first()).toBeVisible({ timeout: 60_000 });
  await expect(page.locator(".visual-placeholder, .visual-loading")).toHaveCount(0, { timeout: 60_000 });
  const room = await page.evaluate(() => {
    const el = document.body.appendChild(document.createElement("div"));
    el.style.cssText = "width:100px;height:100px;overflow:scroll";
    const w = el.offsetWidth - el.clientWidth;
    el.remove();
    return w;
  });
  expect(room).toBeGreaterThan(5);
  await expect.poll(async () => (await tables(page)).filter((t) => t.down !== t.higher || t.across !== t.wider)).toEqual([]);
  for (const t of await tables(page)) {
    if (!t.across) expect(t.hidden[0], `${t.name}, sideways`).toBe(0);
    if (!t.down) expect(t.hidden[1], `${t.name}, down`).toBe(0);
  }
  return tables(page);
}

for (const [id, title] of SAMPLES)
  test(`${title}, and a report made from it: no scroll bar where a table fits`, async ({ page }) => {
    // The browser of this file starts last, after specs that leave a project open.
    await page.goto("/");
    await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible({ timeout: 30_000 });
    if (await page.locator(".shell").count()) await coreRpc(page, { type: "closeProject" });
    await coreRpc(page, { type: "openFromGallery", sample: id });
    await page.goto("/?page=1");
    // Every table of a sample fits: its page is designed so.
    for (const t of await check(page)) expect(t).toMatchObject({ down: false, across: false });
    await coreRpc(page, { type: "discardAndClose" });

    await page.goto("/");
    await page.getByRole("button", { name: "See the samples…" }).click();
    await page.getByRole("button", { name: `Use ${title} as a template` }).click();
    const d = page.getByRole("dialog", { name: `Use ${title} as a template` });
    await d.getByRole("textbox", { name: "Project name" }).fill(`${STEM} ${id}`);
    await d.getByRole("button", { name: "Create", exact: true }).click();
    await expect(d).toHaveCount(0, { timeout: 60_000 });
    const made = await check(page);
    // The headline row above all; and a list too long for its box has the one bar it needs.
    expect(made[0]).toMatchObject({ down: false, across: false });
    if (id === "sales-target") expect(made[1]).toMatchObject({ down: true, across: false });
  });
