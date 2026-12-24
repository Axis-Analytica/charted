import { describe, expect, it } from "vitest";
import { dropKind, dropPlan, extension } from "./dropKinds";

describe("what a dropped file is", () => {
  it("goes by the extension, whatever its case", () => {
    expect(extension("Sales.2026.CSV")).toBe("csv");
    expect(extension("README")).toBe("");
    expect(dropKind("orders.csv")).toBe("data");
    expect(dropKind("Book.XLSX")).toBe("data");
    expect(dropKind("events.parquet")).toBe("data");
    expect(dropKind("Contoso.pbip")).toBe("project");
    expect(dropKind("shared.chartedz")).toBe("project");
    expect(dropKind("photo.png")).toBe("other");
    expect(dropKind("Contoso.PBIX")).toBe("project");
    expect(dropKind("Template.pbit")).toBe("project");
  });

  it("takes a project before data, and one file of several", () => {
    expect(dropPlan(["a.csv", "Contoso.pbip"])).toEqual({ take: "project", index: 1, left: 1 });
    expect(dropPlan(["notes.docx", "a.csv", "b.csv"])).toEqual({ take: "data", index: 1, left: 2 });
    expect(dropPlan(["photo.png"])).toEqual({ take: "none" });
    expect(dropPlan([])).toEqual({ take: "none" });
  });
});
