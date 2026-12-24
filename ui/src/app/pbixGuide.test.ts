import { describe, expect, it } from "vitest";
import { pbixGuide } from "./pbixGuide";

describe("a Power BI Desktop file that can't be opened", () => {
  const refused = (detail: string) => ({ code: "powerBiDesktopFile", message: "from the core", detail });
  it("explains how to save it as a project when that helps", () => {
    for (const kind of ["unsupported", "unreadable"]) {
      const guide = pbixGuide(refused(kind));
      expect(guide?.detail, kind).toContain("Save as");
      expect(guide?.detail, kind).toContain(".pbip");
    }
  });
  it("says why a protected or connected one can't be, where saving it wouldn't help", () => {
    expect(pbixGuide(refused("protected"))?.title).toContain("sensitivity label");
    expect(pbixGuide(refused("connected"))?.title).toContain("model");
    for (const kind of ["protected", "connected"]) expect(pbixGuide(refused(kind))?.detail, kind).not.toContain("File > Save as");
  });
  it("leaves every other error alone", () => {
    expect(pbixGuide({ code: "invalid", message: "no" })).toBeNull();
    expect(pbixGuide(new Error("no"))).toBeNull();
  });
});
