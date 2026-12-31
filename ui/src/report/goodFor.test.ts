import { describe, expect, it } from "vitest";
import { GOOD_FOR } from "./goodFor";
import { VISUALS } from "./registry";

describe("what each visual is good for", () => {
  it("is said of every visual, once, and briefly", () => {
    expect(Object.keys(GOOD_FOR).sort()).toEqual(VISUALS.map((v) => v.type).sort());
    const notes = Object.values(GOOD_FOR);
    expect(new Set(notes).size).toBe(notes.length);
    for (const n of notes) expect(n.length, n).toBeLessThanOrEqual(60);
  });
});
