// Report themes. With none set, a report follows the app theme live: the named theme
// the user chose for charted, or the Omarchy desktop's. A theme is Power BI theme JSON
// (imported files keep everything in them); the page's design tokens are derived from
// its background, foreground, accent and data colours, and from Power BI's secondary
// colours when it has them (cards, lines, muted text, good and bad).
import type { Desktop } from "../bridge/generated/Desktop";
import type { ReportTheme } from "../bridge/generated/ReportTheme";
import { APP_THEMES, reportThemeOf, type AppTheme } from "../design/appThemes";
import { ensureContrast, mix } from "../design/color";
import { deriveTokens, type Tokens } from "../design/theme";
import { textTokens } from "./themeStyles";

/** The app themes as report themes, so a report can pin one. */
export const APP_REPORT_THEMES: ReportTheme[] = APP_THEMES.map(reportThemeOf);

/** The other built-in themes. Classic is Power BI's default palette; Daylight and
 * Nightfall are colour-vision-checked palettes (validated for lightness, chroma and
 * colour-blind separation). */
export const CLASSIC_THEMES: ReportTheme[] = [
  {
    name: "Classic",
    json: {
      name: "Classic",
      dataColors: ["#118DFF", "#12239E", "#E66C37", "#6B007B", "#E044A7", "#744EC2", "#D9B300", "#D64550"],
      background: "#FFFFFF",
      foreground: "#252423",
      tableAccent: "#118DFF",
    },
  },
  {
    name: "Daylight",
    json: {
      name: "Daylight",
      dataColors: ["#2a78d6", "#eb6834", "#1baf7a", "#eda100", "#e87ba4", "#008300", "#6250d6", "#e34948"],
      background: "#fcfcfb",
      foreground: "#0b0b0b",
      tableAccent: "#2a78d6",
    },
  },
  {
    name: "Nightfall",
    json: {
      name: "Nightfall",
      dataColors: ["#3987e5", "#d95926", "#199e70", "#c98500", "#d55181", "#008300", "#9085e9", "#e66767"],
      background: "#1a1a19",
      foreground: "#f0efec",
      tableAccent: "#3987e5",
    },
  },
];

/** Every built-in report theme: the app themes, then Classic, Daylight and Nightfall. */
export const BUILT_IN: ReportTheme[] = [...APP_REPORT_THEMES, ...CLASSIC_THEMES];

/** The theme a report draws with: its own, else the app theme's (null under Omarchy). */
export function effectiveTheme(own: ReportTheme | null | undefined, app: AppTheme | null): ReportTheme | null {
  // A theme of only fonts (`followDesktop`) keeps the app's colours and adds its fonts.
  if (own && (own.json as { followDesktop?: unknown })?.followDesktop !== true) return own;
  if (!app) return own ?? null;
  const base = reportThemeOf(app);
  return own ? { name: base.name, json: { ...(own.json as object), ...(base.json as object), followDesktop: undefined } } : base;
}

const str = (v: unknown) => (typeof v === "string" && /^#[0-9a-f]{3,8}$/i.test(v) ? v : undefined);

function luminance(hex: string): number {
  const h = hex.replace("#", "");
  const full = h.length === 3 ? h.replace(/./g, (c) => c + c) : h.slice(0, 6);
  const c = (i: number) => parseInt(full.slice(i, i + 2), 16) / 255;
  return 0.2126 * c(0) + 0.7152 * c(2) + 0.0722 * c(4);
}

/** A theme's data colours (as written in it). */
export function dataColors(theme: ReportTheme): string[] {
  const c = (theme.json as { dataColors?: unknown }).dataColors;
  return Array.isArray(c) ? c.map(str).filter((x): x is string => !!x) : [];
}

/** The page's design tokens for a report theme, or null to follow the desktop (the
 * Omarchy theme, whose tokens the whole app already has). */
export function themeTokens(theme: ReportTheme | null | undefined, desktop: Desktop): Tokens | null {
  // A theme of only fonts (`followDesktop`) keeps the desktop's colours.
  if (!theme || (theme.json as { followDesktop?: unknown })?.followDesktop === true) return null;
  const j = theme.json as Record<string, unknown>;
  const colors = dataColors(theme);
  const background = str(j.background) ?? "#ffffff";
  const foreground = str(j.foreground) ?? (luminance(background) > 0.5 ? "#252423" : "#f0efec");
  const accent = str(j.tableAccent) ?? colors[0] ?? "#118DFF";
  const mode = luminance(background) > 0.5 ? "light" : "dark";
  const tokens = deriveTokens({ name: theme.name, mode, colors: { background, foreground, accent }, fromOmarchy: false }, desktop);
  // Corners and shadows are the app's, not the report theme's.
  for (const k of Object.keys(tokens)) if (k.startsWith("--radius") || k.startsWith("--shadow")) delete tokens[k];
  // Power BI's secondary colours, where the theme has them.
  const card = str(j.backgroundLight);
  const line = str(j.backgroundNeutral);
  const muted = str(j.foregroundNeutralSecondary);
  const surfaces = [background, card ?? background];
  const on = (c: string, min: number) => surfaces.reduce((out, s) => ensureContrast(out, s, min), c);
  if (card) {
    tokens["--bg-raised"] = card;
    tokens["--bg-card"] = card;
    tokens["--bg-hover"] = mix(card, foreground, mode === "dark" ? 0.08 : 0.06);
    tokens["--fg-faint"] = on(tokens["--fg-faint"]!, 3);
    tokens["--accent-text"] = on(tokens["--accent-text"]!, 4.5);
  }
  if (line) {
    tokens["--border"] = line;
    tokens["--border-strong"] = mix(line, foreground, 0.22);
  }
  if (muted) tokens["--fg-muted"] = on(muted, 4.5);
  const good = str(j.good);
  const bad = str(j.bad);
  if (good) tokens["--success"] = on(good, 4.5);
  if (bad) tokens["--danger"] = on(bad, 4.5);
  tokens["--bg-page"] = background;
  // The data colours as the theme gives them, in order.
  for (const k of Object.keys(tokens)) if (k.startsWith("--chart-")) delete tokens[k];
  // The palette ends at `--chart-count`, so none of the desktop's colours show
  // through a shorter list.
  const list = colors.length ? colors.slice(0, 10) : ["#118DFF"];
  list.forEach((c, i) => (tokens[`--chart-${i + 1}`] = c));
  tokens["--chart-count"] = String(list.length);
  tokens["--mode"] = mode;
  Object.assign(tokens, textTokens(theme.json));
  return tokens;
}

/** Inline style for a themed page: its tokens as CSS custom properties. */
export function themeStyle(tokens: Tokens | null): Record<string, string> {
  if (!tokens) return {};
  const style: Record<string, string> = { colorScheme: tokens["--mode"] === "light" ? "light" : "dark" };
  for (const [k, v] of Object.entries(tokens)) style[k] = v;
  return style;
}
