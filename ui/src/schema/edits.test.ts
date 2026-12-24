import { describe, expect, it } from "vitest";
import type { DataType } from "../bridge/generated/DataType";
import type { Schema } from "../bridge/generated/Schema";
import type { SchemaRelationship } from "../bridge/generated/SchemaRelationship";
import { addRelationship, applyEdits, mismatches, NO_EDITS, removeRelationship, setType } from "./edits";
import { messageText, SCHEMA_MESSAGES } from "./messages";

const column = (name: string, dataType: DataType, guessed = true) => ({ name, dataType, sqlType: "", guessed, unique: false, required: false, values: [] });
const rel = (fromTable: string, fromColumn: string, toTable: string, toColumn: string, guessed = true): SchemaRelationship => ({ fromTable, fromColumn, toTable, toColumn, guessed, active: true });
const read = (): Schema => ({
  tables: [
    { name: "Sales", key: ["SaleID"], columns: [column("SaleID", "Int64"), column("CustomerID", "Int64"), column("Amount", "String")] },
    { name: "Customer", key: ["CustomerID"], columns: [column("CustomerID", "Int64"), column("City", "String")] },
  ],
  relationships: [rel("Sales", "CustomerID", "Customer", "CustomerID")],
});

describe("corrections to a schema", () => {
  it("leave what was read alone when there are none", () => {
    const r = read();
    expect(applyEdits(r, NO_EDITS)).toBe(r);
  });

  it("set a type, which is then no longer a guess, and stay when the text grows", () => {
    const e = setType(NO_EDITS, "sales", "AMOUNT", "Decimal");
    const longer = read();
    longer.tables[0]!.columns.push(column("Note", "String"));
    const s = applyEdits(longer, e);
    expect(s.tables[0]!.columns[2]).toMatchObject({ dataType: "Decimal", guessed: false });
    expect(s.tables[0]!.columns).toHaveLength(4);
    // A column that went from the text takes its correction along.
    const gone = read();
    gone.tables[0]!.columns.pop();
    expect(applyEdits(gone, e).tables[0]!.columns).toHaveLength(2);
  });

  it("take a relationship away and put it back, whichever way round it is written", () => {
    const r = read().relationships[0]!;
    const away = removeRelationship(NO_EDITS, r);
    expect(applyEdits(read(), away).relationships).toEqual([]);
    const back = addRelationship(away, rel("Customer", "customerid", "sales", "CustomerID", false));
    expect(applyEdits(read(), back).relationships).toHaveLength(1);
    expect(applyEdits(read(), removeRelationship(back, r)).relationships).toEqual([]);
  });

  it("add a relationship once, and only between columns that are there", () => {
    const e = addRelationship(addRelationship(NO_EDITS, rel("Sales", "Amount", "Customer", "City")), rel("Sales", "Gone", "Customer", "City"));
    expect(applyEdits(read(), e).relationships.map((r) => r.fromColumn)).toEqual(["CustomerID", "Amount"]);
  });

  it("find relationships whose types differ", () => {
    expect(mismatches(read())).toEqual([]);
    const s = applyEdits(read(), setType(NO_EDITS, "Customer", "CustomerID", "String"));
    expect(mismatches(s)).toMatchObject([{ from: "Int64", to: "String" }]);
  });
});

describe("messages", () => {
  // Stands for a translation: marks what went through it.
  const t = (s: string, ...args: (string | number)[]) => `<${args.reduce<string>((a, x, i) => a.replaceAll(`%${i + 1}`, String(x)), s)}>`;
  it("translate the types among their arguments, not names that look like them", () => {
    const op = SCHEMA_MESSAGES.find((m) => m.includes("has no type here"))!;
    expect(messageText({ problem: false, op, args: ["a date", "a date"], text: "" }, t)).toBe("<\"a date\" has no type here, so it was taken from its name: <a date>.>");
  });
});
