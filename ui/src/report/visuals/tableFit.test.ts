import { describe, expect, it } from "vitest";
import { type Fitted, fitTable } from "./tableFit";

/** A table in a box, whose columns can be made `least` wide. */
const table = (box: [number, number], size: [number, number], more: Partial<Fitted> & { least?: number } = {}): Fitted => {
  const rows = more.rows ?? 1;
  let [width, height] = size;
  return {
    box: { width: box[0], height: box[1] },
    table: { width, height },
    bar: 11,
    sized: true,
    rows,
    rowPad: 4,
    squeeze: (w) => ({ width: (width = Math.max(w, more.least ?? 0)), height }),
    flatten: (by) => (height = Math.ceil(size[1] - 2 * rows * by)),
    ...more,
  };
};

describe("fitting a table into its box", () => {
  it("gives a headline row that fits no bar: the far margins go, and a little of the columns' slack", () => {
    const f = fitTable(table([1237, 84], [1236, 78]));
    expect(f).toMatchObject({ across: false, down: false, start: 8, end: 0, width: 1229, top: 4, bottom: 2 });
  });

  it("takes from the near margin what the columns can't give", () => {
    expect(fitTable(table([1237, 84], [1236, 78], { least: 1234 }))).toMatchObject({ across: false, start: 3, end: 0 });
    expect(fitTable(table([560, 100], [555, 80], { sized: false }))).toMatchObject({ across: false, start: 5, end: 0 });
  });

  it("scrolls down without scrolling sideways", () => {
    expect(fitTable(table([560, 456], [545, 741], { rows: 34 }))).toMatchObject({ down: true, across: false, top: 4, bottom: 8 });
    expect(fitTable(table([560, 456], [558, 741], { rows: 34 }))).toMatchObject({ down: true, across: false, width: 541 });
  });

  it("scrolls sideways without scrolling down", () => {
    const f = fitTable(table([400, 200], [900, 195], { rows: 9 }));
    expect(f).toMatchObject({ across: true, down: false });
    expect(f.width).toBeUndefined();
    expect(f.give).toBeGreaterThan(0);
    // One row has not that much to give.
    expect(fitTable(table([400, 60], [900, 60]))).toMatchObject({ across: true, down: true });
  });

  it("evens out a pixel too many, and scrolls for more", () => {
    expect(fitTable(table([560, 456], [545, 457], { rows: 20 }))).toMatchObject({ down: false, across: false });
    expect(fitTable(table([560, 456], [545, 470], { rows: 20 }))).toMatchObject({ down: true });
  });

  it("leaves a table larger both ways as it is", () => {
    expect(fitTable(table([400, 200], [900, 900], { rows: 40 }))).toEqual({ across: true, down: true, top: 4, end: 8, bottom: 8, start: 8 });
  });

  it("does the same where bars take no room", () => {
    expect(fitTable(table([1237, 84], [1236, 78], { bar: 0 }))).toMatchObject({ across: false, down: false, start: 8 });
  });
});
