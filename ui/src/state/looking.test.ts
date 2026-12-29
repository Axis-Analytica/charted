import { describe, expect, it } from "vitest";
import type { Model } from "../bridge/generated/Model";
import type { Query } from "../bridge/generated/Query";
import { lookingAtData, lookingAtQuery, lookingLabel } from "./looking";

const query = (id: string, steps: number) => ({ id, name: id.toUpperCase(), table: id, source: { kind: "reference", query: "x" }, steps: Array.from({ length: steps }, () => ({ op: "removeDuplicates", columns: [] })) }) as unknown as Query;
const model = {
  tables: [
    { id: "o", name: "Orders", columns: [{ id: "c", name: "Customer" }] },
    { id: "k", name: "Customers", columns: [{ id: "i", name: "ID" }] },
  ],
  relationships: [{ id: "r", fromTable: "o", fromColumn: "c", toTable: "k", toColumn: "i" }],
} as unknown as Model;

describe("what the agent is told is open", () => {
  it("is the table and its selected column", () => {
    expect(lookingAtData("o", { o: "c", k: "i" })).toEqual({ view: "data", table: "o", column: "c" });
    expect(lookingAtData("o", { k: "i" })).toEqual({ view: "data", table: "o", column: null });
    expect(lookingAtData(null, {})).toEqual({ view: "data", table: null, column: null });
  });
  it("is the query, and its step when that isn't the last", () => {
    const queries = [query("a", 3), query("b", 2)];
    expect(lookingAtQuery({ base: queries, queries, selected: "b", upto: { b: 0 } })).toEqual({ view: "query", query: "b", step: 0, unapplied: false });
    expect(lookingAtQuery({ base: queries, queries, selected: "b", upto: {} })).toMatchObject({ step: null });
    // The first query is shown while none is chosen.
    expect(lookingAtQuery({ base: queries, queries, selected: null, upto: {} })).toMatchObject({ query: "a" });
    expect(lookingAtQuery({ base: [], queries: [], selected: null, upto: {} })).toEqual({ view: "query", query: null, step: null, unapplied: false });
  });
  it("leaves the step out while the editor's steps aren't the project's", () => {
    const base = [query("a", 3)];
    expect(lookingAtQuery({ base, queries: [query("a", 2)], selected: "a", upto: { a: 1 } })).toEqual({ view: "query", query: "a", step: null, unapplied: true });
  });
  it("has a short name", () => {
    expect(lookingLabel({ view: "data", table: "o", column: "c" }, model, [])).toBe("Orders · Customer");
    expect(lookingLabel({ view: "model", relationship: "r" }, model, [])).toBe("Orders[Customer] → Customers[ID]");
    expect(lookingLabel({ view: "model", relationship: null }, model, [])).toBeNull();
    expect(lookingLabel({ view: "query", query: "a", step: null, unapplied: false }, model, [query("a", 0)])).toBe("A");
  });
});
