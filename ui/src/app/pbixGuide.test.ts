import { describe, expect, it } from "vitest";
import { pbixGuide } from "./pbixGuide";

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
