import { describe, expect, it } from "vitest";
import { pbixGuide, pbixGuideFor } from "./pbixGuide";

describe("opening a Power BI Desktop file", () => {
  const refused = (detail: string) => ({ code: "powerBiDesktopFile", message: "from the core", detail });
  it("explains how to save a .pbix or .pbit as a project", () => {
    const pbix = pbixGuide(refused("pbix"));
    expect(pbix?.title).toContain(".pbix");
    expect(pbix?.detail).toContain("Save as");
    expect(pbix?.detail).toContain(".pbip");
    expect(pbixGuide(refused("pbit"))?.title).toContain(".pbit");
  });
  it("says a protected file can't be opened", () => {
    const guide = pbixGuide(refused("protected"));
    expect(guide?.title).toContain("sensitivity label");
    expect(guide?.detail).not.toContain("File > Save as");
  });
  it("leaves every other error alone", () => {
    expect(pbixGuide({ code: "invalid", message: "no" })).toBeNull();
    expect(pbixGuide(new Error("no"))).toBeNull();
  });
});

describe("a dropped Power BI Desktop file", () => {
  it("gets the guide by its name alone", () => {
    expect(pbixGuideFor("Sales Report.PBIX")?.title).toContain(".pbix");
    expect(pbixGuideFor("template.pbit")?.title).toContain(".pbit");
    expect(pbixGuideFor("sales.pbip")).toBeNull();
    expect(pbixGuideFor(undefined)).toBeNull();
  });
});
