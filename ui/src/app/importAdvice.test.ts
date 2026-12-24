import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { IN_QUERY_EDITOR, KEPT, NEXT_STEP } from "./importAdvice";

describe("the import report's next steps", () => {
  it("has one for every reason the core gives", () => {
    // The generated type lists the codes: `"a" | "b" | …`.
    const source = readFileSync(new URL("../bridge/generated/SkipCode.ts", import.meta.url), "utf8");
    const codes = [...source.matchAll(/"([A-Za-z]+)"/g)].map((m) => m[1]!);
    expect(codes.length).toBeGreaterThan(15);
    for (const code of codes) expect(NEXT_STEP[code as keyof typeof NEXT_STEP], code).toBeTruthy();
    expect(Object.keys(NEXT_STEP).sort()).toEqual([...new Set(codes)].sort());
  });

  it("says something different for each, in a sentence", () => {
    const steps = Object.values(NEXT_STEP);
    expect(new Set(steps).size).toBe(steps.length);
    for (const s of steps) expect(s).toMatch(/\.$/);
    for (const code of [...IN_QUERY_EDITOR, ...KEPT]) expect(NEXT_STEP[code]).toBeTruthy();
  });
});
