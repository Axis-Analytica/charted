// The Parse JSON dialog's field list and the queries "Extract to new table" makes
// (crates/core/tests/jsoncolumns.rs runs queries of the same shape against the core).
import { describe, expect, it } from "vitest";
import type { Query } from "../bridge/generated/Query";
import type { StructureInfo } from "../bridge/generated/StructureInfo";
import { chosenFields, extractJsonTable, fieldProblem, fieldRows } from "./json";
import { stepDisplayNames, transformById, transformFor } from "./transforms";

const info = (shape: StructureInfo["shape"], fields: StructureInfo["fields"], more: Partial<StructureInfo> = {}): StructureInfo => ({
  format: "json",
  rows: 3,
  complete: true,
  blank: 0,
  objects: shape === "objects" ? 3 : 0,
  arrays: shape === "arrays" ? 3 : 0,
  scalars: 0,
  invalid: 0,
  shape,
  items: 0,
  itemObjects: 0,
  fields,
  ...more,
});

const found: StructureInfo["fields"] = [
  { key: "sku", kind: "text", dataType: "String", sample: "A1", count: 3, share: 1 },
  { key: "qty", kind: "wholeNumber", dataType: "Int64", sample: "2", count: 3, share: 1 },
  { key: "size", kind: "object", dataType: "String", sample: '{"w":1}', count: 1, share: 1 / 3 },
];

const orders: Query = {
  id: "q1",
  name: "Orders",
  table: "orders",
  source: { kind: "csv", path: "data/orders.csv", header: true },
  steps: [
    { op: "changeTypes", columns: [["id", "Int64"]] },
    { op: "renameColumns", renames: [["id", "Order"]] },
  ],
  stepNames: { 0: "Typed", 1: "Named" },
  noLoad: false,
};

describe("the Parse JSON field list", () => {
  it("ticks every field found and names its column after the column and the key", () => {
    const rows = fieldRows("items", info("objects", found), null);
    expect(rows.map((r) => [r.key, r.on, r.name, r.dataType])).toEqual([
      ["sku", true, "items.sku", "String"],
      ["qty", true, "items.qty", "Int64"],
      ["size", true, "items.size", "String"],
    ]);
    expect(chosenFields(rows)).toEqual([
      { key: "sku", name: "items.sku", dataType: "String" },
      { key: "qty", name: "items.qty", dataType: "Int64" },
      { key: "size", name: "items.size", dataType: "String" },
    ]);
    expect(fieldRows("items", null, null)).toEqual([]);
  });

  it("keeps a step's own fields first when it is edited, and offers the rest unticked", () => {
    const rows = fieldRows("items", info("objects", found), [
      { key: "qty", name: "Quantity", dataType: "Double" },
      { key: "gone", name: "items.sku", dataType: "String" },
    ]);
    expect(rows.map((r) => [r.key, r.on, r.name, r.dataType, r.kind])).toEqual([
      ["qty", true, "Quantity", "Double", "wholeNumber"],
      // No longer in the data: kept as the step has it.
      ["gone", true, "items.sku", "String", null],
      // Its usual name is taken by the step's field.
      ["sku", false, "items.sku_2", "String", "text"],
      ["size", false, "items.size", "String", "object"],
    ]);
  });

  it("says what stops the ticked fields from becoming columns", () => {
    const rows = fieldRows("items", info("objects", found), null);
    expect(fieldProblem(rows)).toBeNull();
    expect(fieldProblem(rows.map((r) => ({ ...r, on: false })))).toBe("Tick at least one field.");
    expect(fieldProblem(rows.map((r, i) => (i === 0 ? { ...r, name: "  " } : r)))).toBe("Every ticked field needs a column name.");
    expect(fieldProblem(rows.map((r) => ({ ...r, name: "same" })))).toBe("Two ticked fields have the same column name.");
    // An unticked row's name doesn't matter.
    expect(fieldProblem(rows.map((r, i) => (i === 0 ? { ...r, on: false, name: "" } : r)))).toBeNull();
  });
});

describe("the Parse JSON transform", () => {
  const parse = transformById("parseJson")!;
  const values = (more: Record<string, unknown>) => ({ ...parse.init(null, "items"), ...more });
  const ctx = { columns: ["Order", "items"], query: orders, queries: [orders], upto: 2, analyze: async () => null, newId: () => "new" };

  it("expands objects into columns and lists into rows", async () => {
    const objects = values({ info: info("objects", found), rows: fieldRows("items", info("objects", found), null).slice(0, 2), keep: true });
    expect(parse.check!(objects)).toBeNull();
    expect(await parse.build(objects, ctx)).toEqual({
      op: "expandJsonColumns",
      column: "items",
      fields: [
        { key: "sku", name: "items.sku", dataType: "String" },
        { key: "qty", name: "items.qty", dataType: "Int64" },
      ],
      keep: true,
    });
    const lists = values({ info: info("arrays", found, { items: 5, itemObjects: 3 }), rows: [] });
    expect(parse.check!(lists)).toBeNull();
    expect(await parse.build(lists, ctx)).toEqual({ op: "expandJsonRows", column: "items" });
    expect(parse.extract!(lists, ctx)).toBeNull();
  });

  it("waits for the column to be read and refuses what can't be expanded", () => {
    expect(parse.check!(values({ column: null }))).toBe("Choose a column");
    expect(parse.check!(values({}))).toBe("Reading the column…");
    expect(parse.check!(values({ info: info("mixed", []) }))).toBe("There is nothing to expand in this column.");
    expect(parse.check!(values({ info: info("none", []) }))).toBe("There is nothing to expand in this column.");
    expect(parse.check!(values({ info: info("objects", found), rows: [] }))).toBe("Tick at least one field.");
    expect(parse.check!(values({ info: info("objects", found), rows: fieldRows("items", info("objects", found), null), extract: true, keys: ["items"] }))).toBe("Choose at least one column to keep with it.");
  });

  it("reopens a step with its settings, and names the steps as the core does", () => {
    const step = { op: "expandJsonColumns" as const, column: "items", fields: [{ key: "sku", name: "SKU", dataType: "String" as const }], keep: true };
    expect(transformFor(step)?.id).toBe("parseJson");
    expect(parse.init(step, null)).toMatchObject({ column: "items", keep: true, step });
    // Edited: its fields stand even if the column now reads as something else.
    const edited = { ...parse.init(step, null), info: info("none", []), rows: fieldRows("items", info("none", []), step.fields) };
    expect(parse.check!(edited)).toBeNull();
    expect(parse.build(edited, ctx)).toEqual(step);
    expect(parse.extract!(edited, ctx)).toBeNull();
    expect(transformFor({ op: "expandJsonRows", column: "items" })?.id).toBe("expandJsonRows");
    expect(transformById("expandJsonRows")?.hidden).toBe(true);
    expect(stepDisplayNames({ ...orders, stepNames: {}, steps: [{ op: "expandJsonRows", column: "items" }, step, step] })).toEqual(["Source", "Expanded JSON to Rows", "Expanded JSON", "Expanded JSON 2"]);
  });
});

describe("extract to new table", () => {
  const fields = [{ key: "sku", name: "sku", dataType: "String" as const }];
  const base = { query: orders, queries: [orders], column: "items", keys: ["Order"], fields, id: "new" };

  it("removes the column here and starts the new query from the same source and steps", () => {
    const x = extractJsonTable({ ...base, upto: 2, rows: true, remove: true });
    expect(x.created).toEqual({
      id: "new",
      name: "Orders items",
      table: "orders_items",
      noLoad: false,
      source: orders.source,
      steps: [...orders.steps, { op: "selectColumns", columns: ["Order", "items"] }, { op: "expandJsonRows", column: "items" }, { op: "expandJsonColumns", column: "items", fields, keep: false }],
      stepNames: { 0: "Typed", 1: "Named" },
    });
    expect(x.queries).toHaveLength(2);
    expect(x.queries[0]!.steps).toEqual([...orders.steps, { op: "removeColumns", columns: ["items"] }]);
    expect(x.queries[1]).toBe(x.created);
  });

  it("works from a step in the middle: only the steps up to it are copied, and the removal goes after it", () => {
    const x = extractJsonTable({ ...base, upto: 1, rows: false, remove: true });
    expect(x.created.steps).toEqual([orders.steps[0], { op: "selectColumns", columns: ["Order", "items"] }, { op: "expandJsonColumns", column: "items", fields, keep: false }]);
    expect(x.created.stepNames).toEqual({ 0: "Typed" });
    const changed = x.queries[0]!;
    expect(changed.steps).toEqual([orders.steps[0], { op: "removeColumns", columns: ["items"] }, orders.steps[1]]);
    // The later step keeps its name.
    expect(changed.stepNames).toEqual({ 0: "Typed", 2: "Named" });
  });

  it("references this query when the column stays and the last step is selected", () => {
    const x = extractJsonTable({ ...base, upto: 2, rows: true, remove: false, keys: ["Order", "items"] });
    expect(x.created.source).toEqual({ kind: "reference", query: "q1" });
    expect(x.created.steps).toEqual([{ op: "selectColumns", columns: ["Order", "items"] }, { op: "expandJsonRows", column: "items" }, { op: "expandJsonColumns", column: "items", fields, keep: false }]);
    expect(x.queries[0]).toBe(orders);
    // Kept, but from an earlier step: a reference would read the last step's result.
    expect(extractJsonTable({ ...base, upto: 1, rows: true, remove: false }).created.source).toEqual(orders.source);
  });

  it("gives the new query a free name and table, and leaves out the expand when there are no fields", () => {
    const taken: Query = { ...orders, id: "q2", name: "Orders items", table: "orders_items" };
    const x = extractJsonTable({ ...base, queries: [orders, taken], upto: 2, rows: true, remove: true, fields: [] });
    expect([x.created.name, x.created.table]).toEqual(["Orders items (2)", "orders_items_2"]);
    expect(x.created.steps.slice(2)).toEqual([{ op: "selectColumns", columns: ["Order", "items"] }, { op: "expandJsonRows", column: "items" }]);
    expect(x.queries).toHaveLength(3);
  });
});
