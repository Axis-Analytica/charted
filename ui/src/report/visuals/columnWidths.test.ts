import { expect, test, vi } from "vitest";
import type { Visual } from "../../bridge/generated/Visual";

// The app's store reads the address of the page when it loads.
vi.stubGlobal("location", { search: "" });
const { dragged, keyWidth, MAX_WIDTH, MIN_WIDTH, withWidths } = await import("./columnWidths");

test("a drag counts in the report's pixels, and the other way right to left", () => {
  expect(dragged(100, 30, 1, false)).toBe(130);
  expect(dragged(100, 30, 0.5, false)).toBe(160);
  expect(dragged(100, 30, 2, false)).toBe(115);
  expect(dragged(100, 30, 1, true)).toBe(70);
  expect(dragged(100, -500, 1, false)).toBe(MIN_WIDTH);
  expect(dragged(100, 9999, 1, false)).toBe(MAX_WIDTH);
});

test("arrows move the edge as it is drawn, and Enter fits", () => {
  expect(keyWidth("ArrowRight", false, 100, false)).toBe(101);
  expect(keyWidth("ArrowRight", true, 100, true)).toBe(92);
  expect(keyWidth("ArrowLeft", true, 100, true)).toBe(108);
  expect(keyWidth("Enter", false, 100, false)).toBe("fit");
  expect(keyWidth("ArrowUp", false, 100, false)).toBeNull();
});

test("a width is set beside the column's other settings", () => {
  const v = { objects: { grid: { banded: true }, columnFormats: { a: { width: 50, align: "right" }, b: { color: "#fff" } } } } as unknown as Visual;
  expect(withWidths(v, { a: 80, c: 60 }).objects).toEqual({ grid: { banded: true }, columnFormats: { a: { width: 80, align: "right" }, b: { color: "#fff" }, c: { width: 60 } } });
  expect(v.objects!.columnFormats).toEqual({ a: { width: 50, align: "right" }, b: { color: "#fff" } });
});
