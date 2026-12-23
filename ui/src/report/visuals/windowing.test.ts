import { describe, expect, it } from "vitest";
import { OVERSCAN, pageRows, rangeBetween, rowWindow, scrollToRow } from "./windowing";

describe("rowWindow", () => {
  it("draws the rows in view and a few either side", () => {
    // 5,000 rows of 24 px in a 240 px view, scrolled to row 100.
    const w = rowWindow(5000, 24, 2400, 240, 8);
    expect(w).toEqual({ start: 92, end: 118, before: 92 * 24, after: (5000 - 118) * 24 });
  });

  it("keeps the list's whole height, wherever it is scrolled", () => {
    for (const top of [0, 1, 23, 24, 1000, 59_999, 119_760, 200_000]) {
      const w = rowWindow(5000, 24, top, 240);
      expect(w.before + (w.end - w.start) * 24 + w.after).toBe(5000 * 24);
      expect(w.end - w.start).toBeLessThanOrEqual(Math.ceil(240 / 24) + 1 + 2 * OVERSCAN);
      expect(w.start).toBeGreaterThanOrEqual(0);
      expect(w.end).toBeLessThanOrEqual(5000);
    }
  });

  it("covers every pixel in view", () => {
    for (const top of [0, 7, 24, 25, 4777, 119_760]) {
      const w = rowWindow(5000, 24, top, 240, 0);
      expect(w.start * 24).toBeLessThanOrEqual(top);
      expect(w.end * 24).toBeGreaterThanOrEqual(Math.min(top + 240, 5000 * 24));
    }
  });

  it("starts at the top and stops at the end", () => {
    expect(rowWindow(5000, 24, 0, 240, 8)).toMatchObject({ start: 0, end: 18, before: 0 });
    expect(rowWindow(5000, 24, 5000 * 24 - 240, 240, 8)).toMatchObject({ start: 4982, end: 5000, after: 0 });
  });

  it("draws a short list whole", () => {
    expect(rowWindow(5, 24, 0, 240)).toEqual({ start: 0, end: 5, before: 0, after: 0 });
    expect(rowWindow(0, 24, 0, 240)).toEqual({ start: 0, end: 0, before: 0, after: 0 });
  });

  it("draws the last rows when scrolled past a list that got shorter", () => {
    const w = rowWindow(10, 24, 50_000, 240, 2);
    expect(w).toEqual({ start: 7, end: 10, before: 7 * 24, after: 0 });
  });

  it("allows for a row above the rows", () => {
    // "Select all" takes the first 24 px, so 24 px of scroll is still row 0.
    expect(rowWindow(5000, 24, 24, 240, 0, 24)).toMatchObject({ start: 0, end: 10 });
    expect(rowWindow(5000, 24, 48, 240, 0, 24)).toMatchObject({ start: 1, end: 11 });
  });

  it("draws nothing before the row height is known", () => {
    expect(rowWindow(5000, 0, 0, 240)).toEqual({ start: 0, end: 0, before: 0, after: 0 });
  });
});

describe("scrollToRow", () => {
  it("leaves a row in view where it is", () => {
    expect(scrollToRow(5, 24, 0, 240)).toBe(0);
    expect(scrollToRow(9, 24, 0, 240)).toBe(0);
  });

  it("scrolls down just far enough", () => {
    expect(scrollToRow(10, 24, 0, 240)).toBe(24);
    expect(scrollToRow(4999, 24, 0, 240)).toBe(5000 * 24 - 240);
  });

  it("scrolls up to the row's top", () => {
    expect(scrollToRow(3, 24, 2400, 240)).toBe(72);
    expect(scrollToRow(3, 24, 80, 240)).toBe(72);
  });

  it("shows what is above the rows with the first row", () => {
    expect(scrollToRow(0, 24, 300, 240, 24)).toBe(0);
    expect(scrollToRow(1, 24, 300, 240, 24)).toBe(48);
    expect(scrollToRow(10, 24, 0, 240, 24)).toBe(48);
  });
});

describe("keys", () => {
  it("pages by the rows that fit, less one", () => {
    expect(pageRows(24, 240)).toBe(9);
    expect(pageRows(24, 10)).toBe(1);
  });

  it("orders a range from its anchor", () => {
    expect(rangeBetween(3, 7)).toEqual([3, 7]);
    expect(rangeBetween(7, 3)).toEqual([3, 7]);
    expect(rangeBetween(4, 4)).toEqual([4, 4]);
  });
});
