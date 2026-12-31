import { describe, expect, it } from "vitest";
import { findVisuals } from "./findVisuals";
import ar from "../../../i18n/ar.json";
import da from "../../../i18n/da.json";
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
  it("puts the visual with that very name first, in every language", () => {
    // KPI is another word for a card, which stands before it.
    for (const words of [{}, da, ar] as Record<string, unknown>[]) {
      const t = (s: string) => (typeof words[s] === "string" ? (words[s] as string) : s);
      for (const d of VISUALS) {
        expect(find(t(d.label), t)[0], t(d.label)).toBe(d.type);
        expect(find(d.label.toUpperCase(), t)[0], d.label).toBe(d.type);
      }
    }
  });
  it("puts the names that begin with what was typed first, as far as it was typed", () => {
    expect(find("stacked column")[0]).toBe("stackedColumnChart");
    for (const words of [{}, da, ar] as Record<string, unknown>[]) {
      const t = (s: string) => (typeof words[s] === "string" ? (words[s] as string) : s);
      for (const d of VISUALS)
        for (let n = 1; n <= t(d.label).length; n++) {
          const typed = t(d.label).slice(0, n);
          if (!typed.trim()) continue;
          const first = VISUALS.find((v) => v.type === find(typed, t)[0])!;
          const names = [t(first.label), first.label].map((l) => l.toLowerCase());
          expect(names.some((l) => l.startsWith(typed.trim().toLowerCase())), `${typed}: ${first.label}`).toBe(true);
        }
    }
  });
  it("goes from names to other words to notes", () => {
    const all = find("table");
    const named = VISUALS.filter((d) => d.label.toLowerCase().includes("table")).map((d) => d.type);
    expect(all.slice(0, named.length).sort()).toEqual(named.sort());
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
