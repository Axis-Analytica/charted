// The app themes' accessibility, pinned: a colour edited later that breaks one of these
// fails here, not in front of a user. Text contrast is WCAG 2 (4.5:1). The chart
// palettes follow the checks of a categorical palette: a lightness band per mode, a
// chroma floor, neighbours that stay apart for protanopia and deuteranopia (Machado,
// Oliveira and Fernandes 2009, severity 1) and for full colour vision, in lightness as
// well as hue, and 3:1 against the surfaces the marks sit on.
import { describe, expect, it } from "vitest";
import { APP_THEMES, OMARCHY, SYSTEM, appTokens, reportThemeOf, resolveAppTheme, worst } from "./appThemes";
import { SUGGEST_COLORS } from "../dax/suggestColors";
import { contrast, parseHex, type RGB } from "./color";

const lin = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
function oklab([r, g, b]: RGB): RGB {
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
}
const linear = (hex: string) => parseHex(hex)!.map(lin) as RGB;
const SIM: Record<string, RGB[]> = {
  protan: [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
  deutan: [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.01182, 0.04294, 0.968881]],
};
const seen = (hex: string, kind?: string): RGB => {
  const c = linear(hex);
  if (!kind) return oklab(c);
  return oklab(SIM[kind]!.map((row) => Math.min(1, Math.max(0, row[0] * c[0] + row[1] * c[1] + row[2] * c[2]))) as RGB);
};
const apart = (a: string, b: string, kind?: string) => {
  const [x, y] = [seen(a, kind), seen(b, kind)];
  return 100 * Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
};

describe.each(APP_THEMES)("the $name theme", (t) => {
  const tokens = appTokens(t);
  const chrome = [t.app, t.panel, tokens["--bg-hover"]!, tokens["--bg-active"]!, tokens["--accent-soft"]!];
  const report = [t.page, t.card];

  it("has text that reads on every surface it sits on", () => {
    for (const s of [...chrome, ...report]) {
      expect(contrast(t.text, s), `text on ${s}`).toBeGreaterThanOrEqual(4.5);
      expect(contrast(t.muted, s), `muted text on ${s}`).toBeGreaterThanOrEqual(4.5);
    }
    for (const k of ["--fg", "--fg-strong", "--fg-muted", "--fg-faint", "--accent-text", "--danger", "--warning", "--success", "--info"]) expect(worst(tokens[k]!, chrome), k).toBeGreaterThanOrEqual(4.5);
  });

  it("has suggestions in the DAX editor that read, the chosen one too", () => {
    const of = (name: keyof typeof SUGGEST_COLORS) => tokens[SUGGEST_COLORS[name]]!;
    const list = of("editorSuggestWidget.background");
    const chosen = of("editorSuggestWidget.selectedBackground");
    for (const k of ["foreground", "highlightForeground"] as const) expect(contrast(of(`editorSuggestWidget.${k}`), list), k).toBeGreaterThanOrEqual(4.5);
    for (const k of ["selectedForeground", "selectedIconForeground", "focusHighlightForeground"] as const) expect(contrast(of(`editorSuggestWidget.${k}`), chosen), k).toBeGreaterThanOrEqual(4.5);
  });

  it("has an accent that works as a fill and as a focus ring", () => {
    expect(contrast(t.on, t.accent)).toBeGreaterThanOrEqual(4.5);
    expect(worst(t.accent, [t.app, t.panel, t.page])).toBeGreaterThanOrEqual(3);
  });

  it("has a mark whose axes and point stand out, and apart", () => {
    const [axes, dot] = [tokens["--mark-axes"]!, tokens["--mark-dot"]!];
    expect(worst(axes, [t.app, t.panel])).toBeGreaterThanOrEqual(3);
    expect(worst(dot, [t.app, t.panel])).toBeGreaterThanOrEqual(2.4);
    expect(apart(axes, dot)).toBeGreaterThanOrEqual(20);
  });

  it("marks a change for the better or worse readably on the page and its cards", () => {
    expect(worst(t.up, report)).toBeGreaterThanOrEqual(4.5);
    expect(worst(t.down, report)).toBeGreaterThanOrEqual(4.5);
  });

  it("supplies its surfaces directly, with round corners", () => {
    expect(tokens["--bg"]).toBe(t.app);
    expect(tokens["--bg-panel"]).toBe(t.panel);
    expect(tokens["--border"]).toBe(t.line);
    expect(tokens["--accent"]).toBe(t.accent);
    expect(tokens["--accent-fg"]).toBe(t.on);
    expect(tokens["--radius-sm"]).toBe("8px");
    expect(tokens["--radius"]).toBe("12px");
    expect(tokens["--chart-count"]).toBe("8");
    expect(tokens["--chart-8"]).toBe(t.charts[7]);
  });

  it("has a chart palette that holds up, with and without full colour vision", () => {
    expect(t.charts).toHaveLength(8);
    expect(new Set(t.charts).size).toBe(8);
    const [lo, hi] = t.mode === "light" ? [0.43, 0.78] : [0.48, 0.7];
    for (const c of t.charts) {
      const [L, a, b] = seen(c);
      expect(L, `lightness of ${c}`).toBeGreaterThanOrEqual(lo);
      expect(L, `lightness of ${c}`).toBeLessThanOrEqual(hi);
      expect(Math.hypot(a, b), `chroma of ${c}`).toBeGreaterThanOrEqual(0.1);
      expect(worst(c, report), `${c} on the page and its cards`).toBeGreaterThanOrEqual(3);
    }
    for (let i = 0; i + 1 < t.charts.length; i++) {
      const [a, b] = [t.charts[i]!, t.charts[i + 1]!];
      expect(apart(a, b), `${a} and ${b}`).toBeGreaterThanOrEqual(15);
      expect(apart(a, b, "protan"), `${a} and ${b}, protanopia`).toBeGreaterThanOrEqual(8);
      expect(apart(a, b, "deutan"), `${a} and ${b}, deuteranopia`).toBeGreaterThanOrEqual(8);
      // Neighbours differ in lightness too, not only in hue.
      expect(Math.abs(seen(a)[0] - seen(b)[0]), `lightness between ${a} and ${b}`).toBeGreaterThanOrEqual(0.03);
    }
  });

  it("is a plain Power BI theme when a report pins it", () => {
    const { name, json } = reportThemeOf(t);
    expect(name).toBe(t.name);
    expect(json).toEqual({ name: t.name, dataColors: t.charts, background: t.page, foreground: t.text, foregroundNeutralSecondary: t.muted, backgroundLight: t.card, backgroundNeutral: t.line, tableAccent: t.accent, good: t.up, bad: t.down });
  });
});

describe("the theme in effect", () => {
  it("follows the system off Omarchy: Pine in light mode, Evergreen in dark", () => {
    expect(resolveAppTheme(null, false, true)).toMatchObject({ choice: SYSTEM, theme: { id: "pine" } });
    expect(resolveAppTheme(null, false, false)).toMatchObject({ choice: SYSTEM, theme: { id: "evergreen" } });
    // Omarchy can't be followed where there is none.
    expect(resolveAppTheme(OMARCHY, false, false)).toMatchObject({ choice: SYSTEM, theme: { id: "evergreen" } });
  });

  it("follows the desktop under Omarchy unless a theme is chosen", () => {
    expect(resolveAppTheme(null, true, true)).toEqual({ choice: OMARCHY, theme: null });
    expect(resolveAppTheme(OMARCHY, true, true)).toEqual({ choice: OMARCHY, theme: null });
    expect(resolveAppTheme(SYSTEM, true, false)).toMatchObject({ choice: SYSTEM, theme: { id: "evergreen" } });
    expect(resolveAppTheme("harbor", true, true)).toMatchObject({ choice: "harbor", theme: { name: "Harbor", mode: "dark" } });
    expect(resolveAppTheme("no-such-theme", false, true)).toMatchObject({ choice: SYSTEM, theme: { id: "pine" } });
  });
});
