import { expect, test } from "vitest";
import type { TemplateCheck } from "../bridge/generated/TemplateCheck";
import type { TemplateTable } from "../bridge/generated/TemplateTable";
import { folderOf, realTables, rowsOf, withEnding } from "./templateRows";

const table = (id: string, more: Partial<TemplateTable> = {}): TemplateTable => ({ id, table: id, kept: 5, all: 9, madeUp: false, source: true, ...more });
const check = (tables: TemplateTable[], more: Partial<TemplateCheck> = {}): TemplateCheck => ({ tables, asks: [], onlyHere: [], places: [], values: [], ...more });

test("real rows are agreed to by the tables that were shown, and nothing else asks for them", () => {
  const c = check([table("sales"), table("made", { madeUp: true }), table("empty", { kept: 0, all: 0 }), table("inside", { kept: 0, all: 0, source: false })]);
  expect(realTables(c).map((t) => t.id)).toEqual(["sales", "inside"]);
  expect(rowsOf(c, "real")).toEqual({ kind: "real", agreed: ["sales", "inside"] });
  expect(rowsOf(c, "madeUp")).toEqual({ kind: "madeUp" });
  expect(rowsOf(c, "empty")).toEqual({ kind: "empty" });
  // Never the real ones because the made-up ones can't be.
  expect(rowsOf(check([table("sales")], { noMadeUp: "too many tables" }), "madeUp")).toEqual({ kind: "empty" });
});

test("a path's folder and ending", () => {
  expect(folderOf("/Users/me/Desktop/Shop.pbit")).toBe("/Users/me/Desktop/");
  expect(folderOf("C:\\Users\\me\\Shop.pbit")).toBe("C:\\Users\\me\\");
  expect(withEnding("/tmp/Shop")).toBe("/tmp/Shop.pbit");
  expect(withEnding("/tmp/Shop.PBIT")).toBe("/tmp/Shop.PBIT");
});
