import { describe, expect, it } from "vitest";
import type { Page } from "../bridge/generated/Page";
import type { Visual } from "../bridge/generated/Visual";
import { checkFor, pageSurface, readHex, RECENT_COLORS_MAX, shade, tooLow, visualSurface, withRecentColor } from "./colorChoice";

const base = { page: "#ffffff", card: "#f5f5f5", text: "#202020" };
const page = (p: Partial<Page> = {}): Page => ({ id: "p", name: "P", width: 1280, height: 720, filters: [], interactions: [], visuals: [], ...p });
const visual = (visualType: string, objects: Visual["objects"] = {}): Visual => ({ id: "v", visualType, position: { x: 0, y: 0, width: 100, height: 100, z: 0 }, roles: {}, filters: [], sort: null, drill: [], selection: null, objects }) as unknown as Visual;

describe("a colour", () => {
  it("is read from hex, long or short", () => {
    expect(readHex("#abc")).toBe("#AABBCC");
    expect(readHex(" 118dff ")).toBe("#118DFF");
    for (const no of ["", "#12", "#12345g", "red", "#11223344"]) expect(readHex(no)).toBeNull();
  });
  it("is shaded as Power BI's theme colours are", () => {
    // The import's own examples (look.rs).
    expect(shade("#336699", 0)).toBe("#336699");
    expect(shade("#336699", 0.5)).toBe("#99B3CC");
    expect(shade("#336699", -0.5)).toBe("#1A334D");
  });
  it("comes first among the recent ones, once", () => {
    expect(withRecentColor(["#111111", "#222222"], "#222222")).toEqual(["#222222", "#111111"]);
    const many = Array.from({ length: 20 }, (_, i) => `#0000${String(i).padStart(2, "0")}`);
    expect(many.reduce(withRecentColor, [] as string[])).toHaveLength(RECENT_COLORS_MAX);
  });
  it("is too low in contrast under 4.5 for text and 3 for a mark", () => {
    expect(tooLow("#777777", { as: "text", against: "#ffffff" })).toBe(4.4);
    expect(tooLow("#767676", { as: "text", against: "#ffffff" })).toBeNull();
    expect(tooLow("#777777", { as: "mark", against: "#ffffff" })).toBeNull();
    expect(tooLow("#cccccc", { as: "mark", against: "#ffffff" })).toBe(1.6);
    expect(tooLow("", { as: "text", against: "#ffffff" })).toBeNull();
    expect(tooLow("#cccccc", null)).toBeNull();
  });
});

describe("what a colour is drawn on", () => {
  it("is the visual's background, over the page's where it lets that through", () => {
    expect(visualSurface(page(), visual("card"), base)).toBe("#f5f5f5");
    expect(visualSurface(page(), visual("card", { background: { color: "#000000", transparency: 50 } }), base)).toBe("#808080");
    expect(visualSurface(page({ background: { color: "#102030" } }), visual("card", { background: { show: false } }), base)).toBe("#102030");
  });
  it("is unknown over a picture", () => {
    expect(pageSurface(page({ background: { image: "data:image/png;base64,AA" } }), base)).toBeNull();
    expect(checkFor(page({ wallpaper: { image: "data:image/png;base64,AA" } }), visual("card", { background: { show: false } }), "title", "color", base)).toBeNull();
  });
  it("is the part's own background where it has one", () => {
    expect(checkFor(page(), visual("card", { title: { background: "#123456" } }), "title", "color", base)).toEqual({ as: "text", against: "#123456" });
    expect(checkFor(page(), visual("card"), "title", "color", base)).toEqual({ as: "text", against: "#f5f5f5" });
    expect(checkFor(page(), visual("table", { cells: { background: "#111111", altBackground: "#eeeeee" } }), "cells", "altColor", base)).toEqual({ as: "text", against: "#eeeeee" });
    expect(checkFor(page(), visual("actionButton", { button: { fill: "#0000ff" } }), "button", "color", base)).toEqual({ as: "text", against: "#0000ff" });
  });
  it("is checked the other way for a background: against the text on it", () => {
    expect(checkFor(page(), visual("card"), "background", "color", base)).toEqual({ as: "under", against: "#202020" });
    expect(checkFor(page(), visual("card", { title: { color: "#ffffff" } }), "title", "background", base)).toEqual({ as: "under", against: "#ffffff" });
  });
  it("is not checked for lines, borders and data labels", () => {
    expect(checkFor(page(), visual("columnChart"), "valueAxis", "gridlineColor", base)).toBeNull();
    expect(checkFor(page(), visual("columnChart"), "background", "borderColor", base)).toBeNull();
    expect(checkFor(page(), visual("columnChart"), "dataLabels", "color", base)).toBeNull();
    expect(checkFor(page(), visual("columnChart"), "colors", "fill", base)).toEqual({ as: "mark", against: "#f5f5f5" });
  });
});
