import { describe, expect, it } from "vitest";
import type { Model } from "../../bridge/generated/Model";
import type { Table } from "../../bridge/generated/Table";
import { calculatedFrom } from "./calculatedFrom";

const table = (name: string, expression?: string, measure?: string) =>
  ({ name, calculated: expression ? { expression } : null, columns: [{ name: "A", kind: { kind: "data" } }], measures: measure ? [{ name: "M", expression: measure }] : [] }) as unknown as Table;
const model = (...tables: Table[]) => ({ tables, relationships: [] }) as unknown as Model;
const of = (m: Model, i: number) => calculatedFrom(m, m.tables[i]!);

describe("what a calculated table's rows are worked out from", () => {
  it("changes with its own expression", () => {
    expect(of(model(table("S"), table("C", "FILTER(S, TRUE())")), 1)).not.toBe(of(model(table("S"), table("C", "FILTER(S, FALSE())")), 1));
  });
  it("changes with a measure it may read", () => {
    expect(of(model(table("S", undefined, "1"), table("C", "ROW(\"x\", [M])")), 1)).not.toBe(of(model(table("S", undefined, "2"), table("C", "ROW(\"x\", [M])")), 1));
  });
  it("is nothing for a table that is only loaded, so its rows stay when a measure changes", () => {
    expect(of(model(table("S", undefined, "1")), 0)).toBe("");
    expect(of(model(table("S", undefined, "2")), 0)).toBe("");
  });
});
