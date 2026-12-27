// PostgreSQL through the window, against a real server: connecting (with what can go
// wrong), agreeing to the connector, choosing tables, loading, and a password asked for
// again by Refresh. Skipped unless a server is given that the test may make a database on:
//
//   CHARTED_TEST_POSTGRES=postgresql://postgres:PASSWORD@127.0.0.1:5432
//
// `psql` (or the program PSQL names) sets it up.
import { expect, type Page, test } from "@playwright/test";
import { execFileSync } from "node:child_process";
import { coreRpc } from "./sample";

const url = process.env.CHARTED_TEST_POSTGRES;
const shots = process.env.CHARTED_SHOTS;
const database = `charted e2e's "${process.pid}"`;
const psql = (db: string, sql: string) => {
  const u = new URL(url!);
  const args = ["-X", "-q", "-v", "ON_ERROR_STOP=1", "-h", u.hostname, "-p", u.port, "-U", decodeURIComponent(u.username), "-c", sql];
  execFileSync(process.env.PSQL ?? "psql", args, { env: { ...process.env, PGPASSWORD: decodeURIComponent(u.password), PGDATABASE: db }, stdio: ["ignore", "ignore", "pipe"] });
};
const ident = (s: string) => `"${s.replaceAll('"', '""')}"`;

test.skip(!url, "needs a PostgreSQL server: set CHARTED_TEST_POSTGRES");
test.setTimeout(180_000);
test.use({ actionTimeout: 15_000 });

test.beforeAll(() => {
  psql("postgres", `CREATE DATABASE ${ident(database)}`);
  psql(
    database,
    `CREATE TABLE customer (id int PRIMARY KEY, country text);
     INSERT INTO customer VALUES (1, 'Denmark'), (2, 'Egypt');
     CREATE TABLE orders (id int, customer_id int, price money, day date);
     INSERT INTO orders SELECT g, 1 + g % 2, (g * 1.5)::numeric::money, CASE WHEN g = 1 THEN 'infinity' ELSE date '2024-01-01' + g END FROM generate_series(1, 60) g;
     CREATE SCHEMA "Sales EU"; CREATE VIEW "Sales EU"."Late orders" AS SELECT * FROM orders WHERE id > 50;`,
  );
});

test.afterAll(() => {
  if (url) psql("postgres", `DROP DATABASE IF EXISTS ${ident(database)} WITH (FORCE)`);
});

test.afterEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) await coreRpc(page, { type: "discardAndClose" });
  const state = (await coreRpc(page, { type: "state" })) as { recent: { name: string; path: string }[] };
  for (const r of state.recent) await coreRpc(page, { type: "forgetRecent", path: r.path });
});

const shot = async (page: Page, name: string) => {
  if (shots) await page.screenshot({ path: `${shots}/postgres-${name}.png` });
};

test("connect, choose tables, load, and give a refused password again", async ({ page }) => {
  const u = new URL(url!);
  const right = decodeURIComponent(u.password);
  await page.goto("/");
  await expect(page.locator(".welcome").or(page.locator(".shell"))).toBeVisible();
  if (await page.locator(".shell").count()) {
    await coreRpc(page, { type: "discardAndClose" });
    await page.goto("/");
  }
  await page.getByRole("button", { name: "Get data…" }).click();
  await page.getByRole("button", { name: /PostgreSQL database/ }).click();
  const form = page.getByRole("dialog", { name: "PostgreSQL database" });
  const field = (name: string) => form.getByLabel(name, { exact: true });
  await form.getByRole("button", { name: "Connect" }).click();
  await expect(form.getByRole("alert")).toHaveText("Fill in the server, the database and the user name.");

  // The connector is asked for once, here, before anything is sent to the server.
  await field("Server").fill(u.hostname);
  await field("Port").fill("1");
  await field("Database").fill(database);
  await field("User name").fill(decodeURIComponent(u.username));
  await field("Password").fill("made-up-wrong-pass");
  await form.getByRole("button", { name: "Connect" }).click();
  const consent = page.getByRole("dialog", { name: "Download a database connector?" });
  await expect(consent.or(form.getByRole("alert"))).toBeVisible();
  if (await consent.isVisible()) {
    await shot(page, "1-consent");
    await consent.getByRole("button", { name: "Download" }).click();
  }
  await expect(form.getByRole("alert")).toContainText("port 1. Check the port", { timeout: 60_000 });
  await field("Port").fill(u.port);
  await form.getByRole("button", { name: "Connect" }).click();
  await expect(form.getByRole("alert")).toContainText("didn't accept the password");
  await expect(form.getByRole("alert")).not.toContainText("made-up-wrong-pass");
  await shot(page, "2-refused");

  await field("Password").fill(right);
  await field("Password").press("Enter");
  const tables = form.getByRole("group", { name: "Tables" });
  await expect(tables.getByRole("checkbox")).toHaveCount(3);
  await expect(tables.getByRole("group", { name: "Sales EU" })).toContainText("Late orders");
  await form.getByRole("textbox", { name: "Search tables" }).fill("order");
  await expect(tables.getByRole("checkbox")).toHaveCount(2);
  await form.getByRole("textbox", { name: "Search tables" }).fill("");
  await tables.getByRole("checkbox", { name: "customer" }).check();
  await tables.getByRole("checkbox", { name: "orders", exact: true }).check();
  await shot(page, "3-tables");
  await form.getByRole("button", { name: "OK" }).click();

  const dialog = page.getByRole("dialog", { name: "Get data" });
  await dialog.getByRole("button", { name: "orders", exact: true }).click();
  await expect(dialog.locator(".qe-preview th .qe-name")).toHaveText(["id", "customer_id", "price", "day"]);
  await expect(dialog.locator(".gd-status")).toContainText("Types come from the database");
  // Money is a number, and a date without a day (infinity) is blank.
  await expect(dialog.locator(".qe-preview tbody tr").first()).toContainText("1.5");
  await expect(dialog.locator(".qe-preview")).not.toContainText(/NaN|Invalid|infinity|\$/i);
  await shot(page, "4-preview");
  await dialog.getByRole("button", { name: "Load", exact: true }).click();
  const names = page.locator(".fields-pane .field-table-btn");
  await expect(names).toHaveText([/customer/, /orders/], { timeout: 30_000 });

  // Refresh with a password the server no longer takes asks for it, then goes on.
  const at = { host: u.hostname, port: Number(u.port), database, user: decodeURIComponent(u.username) };
  await coreRpc(page, { type: "setPassword", ...at, password: "made-up-wrong-pass" });
  psql(database, "ALTER TABLE orders ADD COLUMN qty int DEFAULT 5");
  await page.locator(".toolbar").getByRole("button", { name: /^Refresh/ }).click();
  const password = page.getByRole("dialog", { name: "Password" });
  await expect(password.getByRole("alert")).toContainText("didn't accept the password");
  await shot(page, "5-password");
  await password.getByLabel(/^Password for/).fill(right);
  await password.getByRole("button", { name: "Connect" }).click();
  await expect(password).toHaveCount(0);
  const orders = names.filter({ hasText: "orders" });
  if ((await orders.locator("xpath=ancestor::li[1]").getAttribute("aria-expanded")) !== "true") await orders.click();
  await expect(page.locator(".fields-pane .field-name", { hasText: /^qty$/ })).toBeVisible();

  // A table that is gone is named, with what to do, and its rows stay.
  psql(database, "DROP TABLE customer");
  await page.locator(".toolbar").getByRole("button", { name: /^Refresh/ }).click();
  await expect(page.locator(".toast-error")).toContainText(/no table or view called public\.customer/);
  await expect(names).toHaveCount(2);
  await shot(page, "6-gone");
});
