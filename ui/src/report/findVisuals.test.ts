import { describe, expect, it } from "vitest";
import { findVisuals } from "./findVisuals";
import { VISUALS } from "./registry";

const find = (search: string, t = (s: string) => s) => findVisuals(search, t).map((d) => d.type);

describe("searching the visual gallery", () => {
  it("finds a visual by what it is good for", () => {
    expect(find("over time")).toEqual(expect.arrayContaining(["lineChart", "areaChart", "stackedColumnChart"]));
    expect(find("long names")).toEqual(["barChart"]);
    expect(find("Step")).toEqual(["funnel"]);
  });
  it("puts names first, so Enter adds the one that was typed", () => {
    // The notes of the slicer and the button say "page" too, and both stand before it in the gallery.
    const page = find("page");
    expect(page[0]).toBe("pageNavigator");
    expect(page).toEqual(expect.arrayContaining(["slicer", "actionButton"]));
  });
  it("reads notes from the start of a word, and not for one letter", () => {
    expect(find("umber")).not.toContain("gauge");
    // "Shares of a whole with many parts".
    expect(find("w")).not.toContain("treemap");
    expect(find("wh")).toContain("treemap");
    expect(find(" ")).toHaveLength(VISUALS.length);
  });
  it("searches the notes in the interface's language", () => {
    expect(find("rangliste", (s) => (s.startsWith("Ranking") ? "Rangliste, eller grupper" : s))).toEqual(["barChart"]);
  });
});
