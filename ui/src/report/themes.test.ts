import { describe, expect, it } from "vitest";
import { APP_THEMES, appTheme, reportThemeOf } from "../design/appThemes";
import { contrast } from "../design/color";
import { APP_REPORT_THEMES, BUILT_IN, effectiveTheme, themeTokens } from "./themes";

const desktop = { rounding: 0, animations: true, hyprland: false };

describe("report themes", () => {
  it("offers every app theme, then Classic, Daylight and Nightfall", () => {
    expect(BUILT_IN.map((t) => t.name)).toEqual([...APP_THEMES.map((t) => t.name), "Classic", "Daylight", "Nightfall"]);
    expect(APP_REPORT_THEMES).toEqual(APP_THEMES.map(reportThemeOf));
  });

  it("a report with no theme draws with the app theme's page, cards and chart colours", () => {
    const pine = appTheme("pine")!;
    const theme = effectiveTheme(null, pine);
    expect(theme?.name).toBe("Pine");
    const tokens = themeTokens(theme, desktop)!;
    expect(tokens["--bg"]).toBe(pine.page);
    expect(tokens["--bg-raised"]).toBe(pine.card);
    expect(tokens["--border"]).toBe(pine.line);
    expect(tokens["--fg"]).toBe(pine.text);
    expect(tokens["--fg-muted"]).toBe(pine.muted);
    expect(tokens["--accent"]).toBe(pine.accent);
    expect(tokens["--success"]).toBe(pine.up);
    expect(tokens["--danger"]).toBe(pine.down);
    expect(tokens["--chart-1"]).toBe(pine.charts[0]);
    expect(tokens["--chart-count"]).toBe("8");
    // Corners and shadows stay the app's.
    expect(Object.keys(tokens).filter((k) => k.startsWith("--radius") || k.startsWith("--shadow"))).toEqual([]);
    // Under Omarchy it follows the desktop, as before.
    expect(effectiveTheme(null, null)).toBeNull();
    expect(themeTokens(null, desktop)).toBeNull();
  });

  it("a pinned theme stays when the app theme changes, and draws as the app theme would", () => {
    const harbor = BUILT_IN.find((t) => t.name === "Harbor")!;
    for (const app of [appTheme("pine")!, appTheme("ember")!, null]) expect(effectiveTheme(harbor, app)).toBe(harbor);
    expect(themeTokens(harbor, desktop)).toEqual(themeTokens(effectiveTheme(null, appTheme("harbor")!), desktop));
  });

  it("a theme of only fonts keeps its fonts over the app theme's colours", () => {
    const fonts = { name: "Fonts", json: { followDesktop: true, textClasses: { title: { fontFace: "Georgia" } } } };
    const theme = effectiveTheme(fonts, appTheme("paper")!)!;
    const tokens = themeTokens(theme, desktop)!;
    expect(tokens["--bg"]).toBe("#ffffff");
    expect(tokens["--report-title-font"]).toContain("Georgia");
    expect(effectiveTheme(fonts, null)).toBe(fonts);
  });

  it("a Power BI theme's secondary colours are used where it has them, readably", () => {
    const tokens = themeTokens({ name: "Imported", json: { dataColors: ["#118DFF"], background: "#FFFFFF", foreground: "#252423", backgroundLight: "#F3F2F1", backgroundNeutral: "#C8C6C4", foregroundNeutralSecondary: "#B3B0AD" } }, desktop)!;
    expect(tokens["--bg-raised"]).toBe("#F3F2F1");
    expect(tokens["--border"]).toBe("#C8C6C4");
    // Too pale to read as written: moved until it does.
    expect(contrast(tokens["--fg-muted"]!, "#F3F2F1")).toBeGreaterThanOrEqual(4.5);
    // Without them, nothing changes.
    const plain = themeTokens(BUILT_IN.find((t) => t.name === "Classic")!, desktop)!;
    expect(plain["--bg-raised"]!.toLowerCase()).toBe(plain["--bg"]!.toLowerCase());
  });
});
