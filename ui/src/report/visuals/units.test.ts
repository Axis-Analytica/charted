import { describe, expect, it, vi } from "vitest";

// The app's state, which these are beside, reads the address as it loads.
vi.stubGlobal("location", { search: "", protocol: "http:", host: "", hash: "" });
const { axisLabel, percentText, projectionFormat, wholeOnly, withUnits } = await import("./common");

const change = { type: "Double" as const, format: "+\\$#,0;-\\$#,0;\\$0" };
const dollars = { type: "Double" as const, format: "\\$#,0" };

describe("a number in thousands or millions", () => {
  it("keeps the sign and the dollar of its format", () => {
    expect(withUnits(231_998, "K", change, "en-US", "0")).toBe("+$232K");
    expect(withUnits(-513_566, "K", change, "en-US", "0")).toBe("-$514K");
    expect(withUnits(0, "K", change, "en-US", "0")).toBe("$0K");
    expect(withUnits(231_998, "none", change, "en-US", "2")).toBe("+$231,998.00");
    expect(axisLabel(50_000, change, "en-US")).toBe("+$50K");
  });

  it("has no minus when it shows as nothing", () => {
    const growth = { type: "Double" as const, format: "+0.0%;-0.0%" };
    const plain = { type: "Double" as const, format: null };
    for (const v of [-0.0004, -0]) {
      for (const f of [growth, { type: "Double" as const, format: "0.0%" }, change, dollars])
        for (const decimals of [undefined, "", "0", "1", "2"].slice(0, f === growth || f.format === "0.0%" ? 4 : 5)) {
          for (const units of ["auto", "none", "K", "M"]) expect(withUnits(v, units, f, "en-US", decimals), `${v} ${f.format} ${units} ${decimals}`).not.toContain("-");
          expect(axisLabel(v, f, "en-US"), `${v} ${f.format} on an axis`).not.toContain("-");
        }
      expect(withUnits(v, "K", plain, "en-US")).toBe("0K");
      expect(percentText(v, "en-US", 1)).toBe("0%");
    }
    // As soon as a digit shows, so does the sign.
    expect(withUnits(-0.0006, "auto", growth, "en-US", "1")).toBe("-0.1%");
    expect(withUnits(-0.0004, "auto", growth, "en-US", "2")).toBe("-0.04%");
    expect(withUnits(-6, "K", dollars, "en-US", "2")).toBe("-$0.01K");
    expect(percentText(-0.0006, "en-US", 1)).toBe("-0.1%");
  });

  it("leaves dates alone", () => {
    const day = Date.UTC(2025, 11, 1);
    expect(withUnits(day, "auto", { type: "Date", format: "yyyy-mm-dd" }, "en-US")).toBe("2025-12-01");
    expect(withUnits(day, "auto", { type: "Date", format: null }, "en-US")).not.toContain("B");
    for (const format of ["General", "Percent", "Standard", "General Number"]) expect(withUnits(2_000_000, "auto", { type: "Double", format }, "en-US")).toContain("M");
  });

  it("has no plus when its format has none", () => {
    expect(withUnits(19_545_800, "M", dollars, "en-US", "1")).toBe("$19.5M");
    expect(withUnits(1_500, "K", { type: "Int64", format: "#,0" }, "en-US")).toBe("1.5K");
    expect(axisLabel(-2_000_000, dollars, "en-US")).toBe("-$2M");
  });
});

describe("a measure that gives a day", () => {
  const model = (formatString: string) => ({ tables: [{ id: "t", columns: [], measures: [{ id: "m", name: "Week shown", formatString }] }] }) as never;
  const of = (format: string) => projectionFormat(model(format), { field: { kind: "measure", table: "t", measure: "m" } } as never);

  it("is written as its format says, never in billions", () => {
    expect(withUnits(Date.UTC(2026, 10, 23), "auto", of("d MMM yyyy"), "en-US")).toBe("23 Nov 2026");
  });

  it("leaves numbers under a name and lengths of time alone", () => {
    for (const f of ["Currency", "Standard", "Percent", "hh:mm:ss", "#,0 \"days\"", "0.0%"]) expect(of(f).type).toBe("Double");
  });
});

it("an axis of whole numbers has none between them", () => {
  expect(wholeOnly({ type: "Double", format: "+#,0;-#,0;0" })).toBe(true);
  for (const format of ["0.0", "0%", null]) expect(wholeOnly({ type: "Double", format })).toBe(false);
});
