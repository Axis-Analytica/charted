import { describe, expect, it } from "vitest";
import { columnPaths } from "./calc";

describe("matrix columns", () => {
  it("shows the values of a matrix without column fields", () => {
    expect(columnPaths([], false, false)).toEqual([""]);
  });
  it("puts the total after the members", () => {
    expect(columnPaths([{ path: "a" }, { path: "b" }], true, true)).toEqual(["a", "b", ""]);
    expect(columnPaths([{ path: "a" }], true, false)).toEqual(["a"]);
  });
});
