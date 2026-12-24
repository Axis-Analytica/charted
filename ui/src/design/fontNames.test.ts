import { describe, expect, it } from "vitest";
import { fontStack, textFont } from "./fontNames";

describe("font stacks", () => {
  it("adds the bundled face and a stand-in for Power BI's fonts", () => {
    expect(fontStack("Lora")).toBe('Lora, "Lora Variable", var(--font-ui, sans-serif)');
    expect(fontStack("Segoe UI")).toBe('"Segoe UI", Selawik, "charted Segoe UI", "Open Sans Variable", var(--font-ui, sans-serif)');
    expect(fontStack("'Segoe UI', wf_segoe-ui_normal, helvetica, sans-serif")).toMatch(/^"Segoe UI", Selawik, "charted Segoe UI", "Open Sans Variable", wf_segoe-ui_normal, /);
  });
  it("knows Power BI's own names for its fonts, and their weights", () => {
    expect(fontStack("'Segoe UI Bold', wf_segoe-ui_bold, helvetica")).toMatch(/^"Segoe UI Bold", "charted Segoe UI Bold", "Open Sans Variable"/);
    expect(fontStack("Segoe UI Semibold")).toContain('"charted Segoe UI Semibold"');
    expect(fontStack("wf_standard-font, helvetica, arial, sans-serif")).toMatch(/^wf_standard-font, DIN, Bahnschrift, "Roboto Variable", helvetica, Arial/);
    expect(fontStack("arial")).toContain("Liberation Sans");
    expect(fontStack("constructor")).toBe("constructor, var(--font-ui, sans-serif)");
  });
  it("gives a text box the theme's own fonts", () => {
    expect(textFont("Heading")).toMatch(/^var\(--report-title-font, DIN, .*\)$/);
    expect(textFont("Body")).toMatch(/^var\(--report-font, "Segoe UI", /);
    expect(textFont("Lora")).toBe(fontStack("Lora"));
  });
  it("keeps a user's font as it is, and strips what would break the CSS", () => {
    expect(fontStack("Brand Sans")).toBe('"Brand Sans", var(--font-ui, sans-serif)');
    expect(fontStack('Evil"; } body { color: red')).toBe('"Evil  body  color: red", var(--font-ui, sans-serif)');
    expect(fontStack("")).toBeUndefined();
  });
});
