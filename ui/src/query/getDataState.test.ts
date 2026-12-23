import { describe, expect, it } from "vitest";
import { projectNameFor, RECENT_FILES_MAX, searchSources, SOURCES, withRecent } from "./getDataState";

const same = (s: string) => s;

describe("Get data", () => {
  it("lists every source until something is typed, then the ones that match", () => {
    expect(searchSources("  ", same)).toBe(SOURCES);
    expect(searchSources("excel", same).map((s) => s.kind)).toEqual(["excel"]);
    expect(searchSources("database", same).map((s) => s.kind)).toEqual(["sqlite", "postgres"]);
    expect(searchSources("no such thing", same)).toEqual([]);
  });

  it("finds a source by its translated name too", () => {
    const da = (s: string) => (s === "Folder" ? "Mappe" : s);
    expect(searchSources("mappe", da).map((s) => s.kind)).toEqual(["folder"]);
  });

  it("keeps recent files newest first, once each, and only a few", () => {
    let list = withRecent([], "/a.csv", 1);
    list = withRecent(list, "/b.csv", 2);
    list = withRecent(list, "/a.csv", 3);
    expect(list).toEqual([
      { path: "/a.csv", at: 3 },
      { path: "/b.csv", at: 2 },
    ]);
    for (let i = 0; i < 10; i++) list = withRecent(list, `/f${i}.csv`, 10 + i);
    expect(list).toHaveLength(RECENT_FILES_MAX);
    expect(list[0]!.path).toBe("/f9.csv");
  });

  it("names a new project after the file", () => {
    expect(projectNameFor("/home/me/Sales 2026.csv")).toBe("Sales 2026");
    expect(projectNameFor("C:\\data\\orders.final.xlsx")).toBe("orders.final");
    expect(projectNameFor("a:b?.csv")).toBe("a b");
    expect(projectNameFor("...csv")).toBe("");
  });
});
