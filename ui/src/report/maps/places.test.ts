import { describe, expect, it } from "vitest";
import { AREAS, areaOf, placeOf } from "./places";
import { countryOf, loadShapes } from "./shapes";

describe("finding places", () => {
  it("knows a country by its names and codes", () => {
    for (const v of ["United States", "USA", "us", "U.S.A.", "United States of America"]) expect(placeOf(v, "world", "en-GB"), v).toBe("US");
    for (const v of ["UK", "United Kingdom", "GBR", "Great Britain"]) expect(placeOf(v, "world", "en-GB"), v).toBe("GB");
    for (const [v, c] of [["South Korea", "KR"], ["Korea, Republic of", "KR"], ["Côte d'Ivoire", "CI"], ["Ivory Coast", "CI"], ["Turkey", "TR"], ["Türkiye", "TR"], ["Czech Republic", "CZ"], ["Viet Nam", "VN"], ["Iran (Islamic Republic of)", "IR"], ["Kosovo", "XK"], ["Monaco", "MC"], ["Vatican City", "VA"], ["Somalia", "SO"], ["Hong Kong", "HK"], ["Russia", "RU"], ["The Gambia", "GM"], ["Georgia", "GE"]]) expect(placeOf(v, "world", "en-GB"), v).toBe(c);
  });
  it("knows countries in the language charted is in", () => {
    expect(placeOf("Tyskland", "world", "da")).toBe("DE");
    expect(placeOf("Tyskland", "world", "en-GB")).toBeNull();
    expect(placeOf("ألمانيا", "world", "ar")).toBe("DE");
  });
  it("knows states by name and by the letters people write", () => {
    for (const [v, c] of [["NSW", "AU-NSW"], ["VIC", "AU-VIC"], ["Queensland", "AU-QLD"], ["ACT", "AU-ACT"]]) expect(placeOf(v, "AU", "en-GB")).toBe(c);
    expect(placeOf("Washington", "US", "en-US")).toBe("US-WA");
    expect(placeOf("Washington DC", "US", "en-US")).toBe("US-DC");
    expect(placeOf("US-CA", "US", "en-US")).toBe("US-CA");
  });
  it("knows states with the kind of place written or left out", () => {
    for (const [v, c] of [["Omsk Oblast", "RU-OMS"], ["Omsk", "RU-OMS"], ["Perm", "RU-PER"], ["Republic of Tatarstan", "RU-TA"], ["Moscow", "RU-MOW"], ["Moscow Oblast", "RU-MOS"]]) expect(placeOf(v, "RU", "en-GB"), v).toBe(c);
    expect(placeOf("New York State", "US", "en-US")).toBe("US-NY");
    expect(placeOf("Western Cape Province", "ZA", "en-GB")).toBe("ZA-WC");
    // Two places are called so.
    expect(placeOf("Moscow Region", "RU", "en-GB")).toBeNull();
    expect(placeOf("Altai", "RU", "en-GB")).toBeNull();
  });
  it("says so when there is no such place", () => {
    for (const v of ["Atlantis", "", null, undefined, 12]) expect(placeOf(v, "world", "en-GB")).toBeNull();
  });
  it("picks the area the values are in", () => {
    const codes = ["CA", "IN", "ID", "DE", "GA"];
    expect(areaOf(codes, "State", "en")).toBe("US");
    expect(areaOf(codes, "Country", "en")).toBe("world");
    expect(areaOf(codes, "Code", "en")).toBe("US");
    expect(areaOf([...codes, "FR"], "State", "en")).toBe("world");
    expect(areaOf(["NSW", "VIC", "WA", "SA"], "State", "en")).toBe("AU");
    expect(areaOf(["France", "Germany", "Georgia"], "Where", "en")).toBe("world");
    expect(areaOf(["Georgia"], "Where", "en")).toBe("world");
    expect(areaOf(["Nowhere"], "Where", "en")).toBe("world");
    expect(areaOf([], "Where", "en")).toBe("world");
  });
});

describe("the shapes", () => {
  it("has one for each place with a name, with sums that come out", async () => {
    const names = (await import("./places.json")).default as unknown as Record<string, Record<string, string[]>>;
    for (const a of AREAS) {
      const { shapes, box } = await loadShapes(a);
      expect([...shapes.keys()].sort(), a).toEqual(Object.keys(names[a]!).sort());
      for (const s of shapes.values()) expect([...s.middle, ...s.box].every(Number.isFinite), `${a} ${s.code}`).toBe(true);
      expect(box.every(Number.isFinite) && box[2] > box[0] && box[3] > box[1]).toBe(true);
    }
  });
  it("keeps equal areas equal", async () => {
    // A square degree at 60° north is half of one at the equator.
    for (const a of ["world", "CA", "ID"] as const) {
      const { project } = await loadShapes(a);
      const size = (lon: number, lat: number) => {
        const p = [[0, 0], [1, 0], [1, 1], [0, 1]].map(([x, y]) => project(lon + x!, lat + y!));
        return Math.abs(p.reduce((s, [x, y], i) => s + x * p[(i + 1) % 4]![1] - p[(i + 1) % 4]![0] * y, 0) / 2);
      };
      expect(size(-90, 59.5) / size(-90, -0.5), a).toBeCloseTo(0.5, 2);
    }
  });
  it("finds the country points are in", async () => {
    const world = await loadShapes("world");
    expect(countryOf([[144.96, -37.81], [151.2, -33.87], [115.86, -31.95]], world)).toBe("AU");
    expect(countryOf([[34.3, 45.2]], world)).toBe("UA");
    expect(countryOf([[2.35, 48.85], [13.4, 52.5]], world)).toBeNull();
    expect(countryOf([[-30, 30]], world)).toBeNull();
  });
});
