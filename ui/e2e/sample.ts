// The sample project as the specs share it. It opens on its designed "Sales overview"
// page; the specs build on the blank page after it (Page 1, which m2 renames). The test
// server starts reports on their second page (VITE_CHARTED_START_PAGE in
// playwright.config.ts), so the overview is drawn only by the specs that are about it;
// `workPage` goes to the work page from wherever a spec is.
import { expect, type Page } from "@playwright/test";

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

/** The theme gallery, opened from the report toolbar. */
export async function openThemes(page: Page) {
  const gallery = page.getByRole("dialog", { name: "Themes" });
  if (!(await gallery.isVisible())) await page.getByRole("button", { name: "Themes", exact: true }).click();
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

const port = Number(process.env.CHARTED_E2E_PORT ?? 7421);

/** Sends the core one request, outside the page's own connection. */
export const coreRpc = (page: Page, request: unknown) =>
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
    [`ws://127.0.0.1:${port}/?token=`, request] as const,
  );
