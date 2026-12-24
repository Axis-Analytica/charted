import { describe, expect, it } from "vitest";
import { pieRoom } from "./calc";
import { fitSize } from "./useFit";

describe("text that must fit its box", () => {
  it("keeps its size where it fits, and else the largest that does", () => {
    expect(fitSize(37.3, 0.6, () => true)).toEqual({ size: 37.3, fits: true });
    const found = fitSize(37.3, 0.6, (s) => s <= 33.33);
    expect(found.fits).toBe(true);
    expect(found.size).toBeGreaterThan(33);
    expect(found.size).toBeLessThanOrEqual(33.33);
  });
  it("stops at a floor, and says that it is cut", () => {
    expect(fitSize(40, 0.6, () => false)).toEqual({ size: 24, fits: false });
    expect(fitSize(10, 0.5, () => false)).toEqual({ size: 8, fits: false });
    expect(fitSize(6, 0.5, () => false)).toEqual({ size: 6, fits: false });
    expect(fitSize(Number.NaN, 0.5, () => false).fits).toBe(true);
  });
});

describe("a pie beside its labels", () => {
  it("is its usual size with room for them, and smaller without", () => {
    expect(pieRoom(500, 300, 60, true)).toEqual({ radius: 108, labels: true, line: 15 });
    const small = pieRoom(200, 158, 34, true);
    expect(small.labels).toBe(true);
    expect(small.radius).toBeLessThan(158 * 0.36);
    expect(small.radius + 2 * small.line + 34).toBeLessThanOrEqual(100);
  });
  it("has none, rather than lines without text, where they can't be read", () => {
    expect(pieRoom(80, 158, 60, true).labels).toBe(false);
    expect(pieRoom(80, 158, 0, false)).toEqual({ radius: 80 * 0.36, labels: true, line: 0 });
  });
});
