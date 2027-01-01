import { describe, expect, it } from "vitest";
import { pagesFor, placeView, shownWith, sideAt } from "./viewDrop";

it("only a report stands beside itself", () => {
  expect(shownWith("data", { view: "data" })).toEqual({ view: "data", second: null });
  expect(shownWith("report", { view: "report" })).toEqual({ view: "report", second: "report" });
  expect(shownWith("data", { view: "model" })).toEqual({ view: "data", second: "model" });
  expect(shownWith("data", undefined)).toEqual({ view: "data", second: null });
});

describe("a view let go on the page", () => {
  it("opens beside the one shown, on the side it was let go", () => {
    expect(placeView({ view: "report", second: null }, "model", "second")).toEqual({ view: "report", second: "model" });
    expect(placeView({ view: "report", second: null }, "model", "first")).toEqual({ view: "model", second: "report" });
  });
  it("beside itself is two pages for the report, and nothing for the others", () => {
    expect(placeView({ view: "report", second: null }, "report", "second")).toEqual({ view: "report", second: "report" });
    expect(placeView({ view: "data", second: null }, "data", "second")).toBeNull();
  });
  it("takes the place of the one it lands on", () => {
    expect(placeView({ view: "report", second: "model" }, "data", "second")).toEqual({ view: "report", second: "data" });
    expect(placeView({ view: "report", second: "model" }, "data", "first")).toEqual({ view: "data", second: "model" });
  });
  it("changes places when it is on the other side already", () => {
    expect(placeView({ view: "report", second: "model" }, "report", "second")).toEqual({ view: "model", second: "report" });
    expect(placeView({ view: "report", second: "model" }, "model", "first")).toEqual({ view: "model", second: "report" });
    expect(placeView({ view: "report", second: "model" }, "model", "second")).toBeNull();
    expect(placeView({ view: "report", second: "report" }, "report", "first")).toBeNull();
  });
});

describe("the side under the pointer", () => {
  const area = { left: 100, top: 50, right: 1100, bottom: 650 };
  const one = { area, slots: [], ratio: 0.5, rtl: false };
  it("is the half of the page, and nothing off it", () => {
    expect(sideAt(300, 300, one)).toEqual({ side: "first", box: { ...area, right: 600 } });
    expect(sideAt(900, 300, one)).toEqual({ side: "second", box: { ...area, left: 600 } });
    expect(sideAt(50, 300, one)).toBeNull();
    expect(sideAt(300, 700, one)).toBeNull();
  });
  it("shows the widths the views will have", () => {
    expect(sideAt(900, 300, { ...one, ratio: 0.7 })?.box.left).toBeCloseTo(800);
  });
  it("with two views is the one under the pointer", () => {
    const slots = [{ ...area, right: 800 }, { ...area, left: 802 }];
    expect(sideAt(700, 300, { ...one, slots })).toEqual({ side: "first", box: slots[0] });
    expect(sideAt(900, 300, { ...one, slots })).toEqual({ side: "second", box: slots[1] });
  });
  it("is mirrored right to left", () => {
    const rtl = { ...one, rtl: true };
    expect(sideAt(900, 300, rtl)).toEqual({ side: "first", box: { ...area, left: 600 } });
    expect(sideAt(300, 300, rtl)).toEqual({ side: "second", box: { ...area, right: 600 } });
    const slots = [{ ...area, left: 402 }, { ...area, right: 400 }];
    expect(sideAt(300, 300, { ...rtl, slots })?.side).toBe("second");
    expect(sideAt(500, 300, { ...rtl, slots })?.side).toBe("first");
  });
});

describe("the report's page", () => {
  const pages = { page: "a", page2: "b" };
  it("goes with the report to the other side", () => {
    expect(pagesFor({ view: "report", second: null }, { view: "model", second: "report" }, pages).page2).toBe("a");
    expect(pagesFor({ view: "model", second: "report" }, { view: "report", second: "model" }, pages).page).toBe("b");
  });
  it("stays when the report does, or when there are two", () => {
    expect(pagesFor({ view: "report", second: null }, { view: "report", second: "data" }, pages)).toEqual(pages);
    expect(pagesFor({ view: "report", second: null }, { view: "report", second: "report" }, pages)).toEqual(pages);
    expect(pagesFor({ view: "report", second: "report" }, { view: "data", second: "report" }, pages)).toEqual(pages);
  });
});
