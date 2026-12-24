import { describe, expect, it } from "vitest";
import { dropIndex } from "./dropIndex";

describe("a page tab dropped among the others", () => {
  it("goes after those whose middle it has passed", () => {
    const middles = [50, 150, 250];
    expect([10, 60, 160, 400].map((x) => dropIndex(x, middles, false))).toEqual([0, 1, 2, 3]);
  });
  it("counts from the right where the tabs run right to left", () => {
    const middles = [250, 150, 50];
    expect([400, 200, 100, 10].map((x) => dropIndex(x, middles, true))).toEqual([0, 1, 2, 3]);
  });
});
