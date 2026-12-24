import { describe, expect, it } from "vitest";
import { dropAt, type Floor } from "./paneDrop";

const box = (left: number, top: number, right: number, bottom: number) => ({ left, top, right, bottom });
// Filters and Visualizations as tabs, then Fields, at the right of a 1000 x 600 report.
const floor: Floor = {
  body: box(70, 100, 1070, 700),
  middle: box(70, 100, 570, 700),
  spots: [
    { place: "right", panes: ["fields"], box: box(830, 100, 1070, 700) },
    { place: "right", panes: ["visualizations", "filters"], box: box(570, 100, 830, 700) },
  ],
  rtl: false,
  narrow: false,
  pane: "fields",
  width: 248,
  height: 260,
  float: { width: 300, height: 400 },
  grip: { x: 40, y: 15 },
};

describe("a dragged pane", () => {
  it("docks at the page's edges", () => {
    expect(dropAt(90, 300, floor)).toMatchObject({ place: "left", box: box(70, 100, 295, 700) });
    expect(dropAt(560, 300, floor)).toMatchObject({ place: "right" });
    expect(dropAt(300, 690, floor)).toMatchObject({ place: "bottom", box: box(70, 440, 570, 700) });
    // Past the report (over the rail, or the status bar) counts as its edge.
    expect(dropAt(5, 300, floor)?.place).toBe("left");
    expect(dropAt(300, 900, floor)?.place).toBe("bottom");
  });
  it("goes before, after or together with another pane", () => {
    expect(dropAt(580, 300, floor)).toMatchObject({ near: { pane: "visualizations", how: "before" }, box: { left: 570, right: 700 } });
    expect(dropAt(820, 300, floor)).toMatchObject({ near: { pane: "visualizations", how: "after" }, box: { left: 700, right: 830 } });
    expect(dropAt(700, 300, floor)).toMatchObject({ near: { pane: "visualizations", how: "tabs" } });
    // Anywhere on the header is together.
    expect(dropAt(575, 110, floor)?.near?.how).toBe("tabs");
  });
  it("stays where it is over itself, and leaves its tabs at their sides", () => {
    expect(dropAt(900, 300, floor)).toBeNull();
    const tab = { ...floor, pane: "filters" as const };
    expect(dropAt(700, 300, tab)).toBeNull();
    expect(dropAt(580, 110, tab)).toBeNull();
    expect(dropAt(580, 300, tab)?.near).toEqual({ pane: "visualizations", how: "before" });
  });
  it("floats anywhere else, held where it was picked up", () => {
    const d = dropAt(300, 250, floor)!;
    expect(d.place).toBe("float");
    expect(d.float).toEqual({ x: 190, y: 135, width: 300, height: 400 });
    // Its own floating pane is not in the way; another's is a place to join.
    const spots = [{ place: "float" as const, panes: ["fields" as const], box: box(200, 200, 500, 600) }];
    expect(dropAt(300, 250, { ...floor, spots })?.place).toBe("float");
    expect(dropAt(300, 250, { ...floor, spots, pane: "agent" })?.near).toEqual({ pane: "fields", how: "tabs" });
  });
  it("is mirrored right to left", () => {
    const rtl = { ...floor, rtl: true, pane: "agent" as const };
    expect(dropAt(90, 300, rtl)?.place).toBe("right");
    expect(dropAt(560, 300, rtl)?.place).toBe("left");
    expect(dropAt(580, 300, rtl)?.near?.how).toBe("after");
    expect(dropAt(820, 300, rtl)?.near?.how).toBe("before");
  });
  it("joins the one column of a narrow window, and leaves it for the bottom or to float", () => {
    const spots = [{ place: "right" as const, panes: ["fields" as const, "filters" as const], box: box(798, 100, 1070, 700), column: true }];
    const narrow = { ...floor, middle: box(70, 100, 798, 700), spots, narrow: true };
    expect(dropAt(900, 300, narrow)).toBeNull();
    expect(dropAt(900, 300, { ...narrow, pane: "agent" })).toMatchObject({ place: "right", box: spots[0]!.box });
    expect(dropAt(400, 690, narrow)?.place).toBe("bottom");
    expect(dropAt(90, 300, narrow)?.place).toBe("float");
  });
});
