import { describe, expect, it } from "vitest";
import { columnPaths, opener, pathOf, periodLabels } from "./calc";

describe("matrix columns", () => {
  it("shows the values of a matrix without column fields", () => {
    expect(columnPaths([], false, false)).toEqual([""]);
  });
  it("puts the total after the members", () => {
    expect(columnPaths([{ path: "a" }, { path: "b" }], true, true)).toEqual(["a", "b", ""]);
    expect(columnPaths([{ path: "a" }], true, false)).toEqual(["a"]);
  });
});

describe("what is open in a matrix", () => {
  const north = pathOf(["North"]);
  const south = pathOf(["South"]);
  it("is closed until it is opened", () => {
    expect(opener(undefined, undefined)(north, 1)).toBe(false);
    expect(opener(undefined, { all: null, flipped: new Set([north]) })(north, 1)).toBe(true);
  });
  it("starts as the report has it, by level and by member", () => {
    const saved = { rows: [true, false], toggled: [["South"], ["North", null]] };
    const open = opener(saved, undefined);
    expect([open(north, 1), open(south, 1), open(pathOf(["North", "2024"]), 2), open(pathOf(["North", null]), 2)]).toEqual([true, false, false, true]);
    // The reader closes one and opens the other.
    const then = opener(saved, { all: null, flipped: new Set([north, south]) });
    expect([then(north, 1), then(south, 1)]).toEqual([false, true]);
  });
  it("opens and closes everything, then one", () => {
    const saved = { rows: [true] };
    expect(opener(saved, { all: false, flipped: new Set() })(north, 1)).toBe(false);
    const all = opener(saved, { all: true, flipped: new Set([south]) });
    expect([all(north, 3), all(south, 1)]).toEqual([true, false]);
  });
});

describe("periods on an axis", () => {
  it("are named by month or year when they are whole ones", () => {
    expect(periodLabels(["2024-01-01", "2024-02-01 00:00:00"], "en")).toEqual(["Jan 2024", "Feb 2024"]);
    expect(periodLabels(["2023-01-01", "2024-01-01"], "en")).toEqual(["2023", "2024"]);
  });
  it("stay as they are otherwise", () => {
    for (const keys of [["2024-01-01", "2024-02-02"], ["2024-01-01 08:00:00", "2024-02-01"], ["2024-01-01", null], ["2024-01-01"], ["1", "2"]]) expect(periodLabels(keys, "en")).toBeNull();
  });
});
