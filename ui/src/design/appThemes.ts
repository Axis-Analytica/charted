// App themes. A theme restyles charted itself (top bar, rail, panes, dialogs, status
// bar) and, for a report with no theme of its own, the report: page, cards and chart
// colours. Unlike the Omarchy theme, whose tokens are derived from the desktop's
// palette, a named theme supplies its surfaces, text and accent directly; only the
// secondary states (hover, pressed, selection, strong borders) are derived.
//
// Every value here is checked by appThemes.test.ts: text and muted text at 4.5:1 on
// each surface they sit on, the accent against its on-colour, and the chart palette's
// lightness band, chroma, colour-vision separation and contrast. Change a colour and
// run the tests.
import type { ReportTheme } from "../bridge/generated/ReportTheme";
import { contrast, ensureContrast, mix } from "./color";
import { markTokens, type Tokens } from "./theme";

export interface AppTheme {
  id: string;
  /** A proper name: shown as it is in every language. */
  name: string;
  mode: "light" | "dark";
  /** The app's background, behind everything. */
  app: string;
  /** Bars, rail, panes and dialogs. */
  panel: string;
  /** 1 px lines. */
  line: string;
  text: string;
  muted: string;
  accent: string;
  /** Text and icons on the accent. */
  on: string;
  /** The report page. */
  page: string;
  /** A visual's card on the page. */
  card: string;
  /** The categorical chart palette, in order. */
  charts: string[];
  /** A change for the better (and success). */
  up: string;
  /** A change for the worse (and errors). */
  down: string;
}

export const APP_THEMES: AppTheme[] = [
  {
    id: "pine",
    name: "Pine",
    mode: "light",
    app: "#eef1e7",
    panel: "#f9faf4",
    line: "#d3dac7",
    text: "#15241a",
    muted: "#526157",
    accent: "#1b5e3a",
    on: "#ffffff",
    page: "#fcfdf8",
    card: "#eff3e6",
    charts: ["#0a6337", "#ba6316", "#176c9a", "#8c6b14", "#7b4f91", "#009895", "#6d740c", "#c1496d"],
    up: "#22683f",
    down: "#a8321f",
  },
  {
    id: "evergreen",
    name: "Evergreen",
    mode: "dark",
    app: "#0f1a14",
    panel: "#14231b",
    line: "#27402f",
    text: "#eaf3ec",
    muted: "#a3b8a9",
    accent: "#4fbf7f",
    on: "#06170d",
    page: "#12201a",
    card: "#1a2d22",
    charts: ["#45b675", "#ba702b", "#4a9ac9", "#b79b27", "#a97bc1", "#47b299", "#c76260", "#9ba545"],
    up: "#4fbf7f",
    down: "#f08a80",
  },
  {
    id: "harbor",
    name: "Harbor",
    mode: "dark",
    app: "#0d1b2a",
    panel: "#12263a",
    line: "#24405a",
    text: "#e9f1f7",
    muted: "#9db4c7",
    accent: "#3fc1c9",
    on: "#062028",
    page: "#10223a",
    card: "#17304a",
    charts: ["#04a4ac", "#da8631", "#6791d5", "#bd6387", "#9ea538", "#9a7fd1", "#f36e57", "#01a989"],
    up: "#5fd3b0",
    down: "#f79489",
  },
  {
    id: "paper",
    name: "Paper",
    mode: "light",
    app: "#f4f5f7",
    panel: "#ffffff",
    line: "#dfe2e8",
    text: "#15181e",
    muted: "#5b6472",
    accent: "#2457d6",
    on: "#ffffff",
    page: "#ffffff",
    card: "#f7f8fa",
    charts: ["#2457d6", "#e16c20", "#12876b", "#8d62da", "#b88429", "#d1477a", "#6b7a2a", "#259ab5"],
    up: "#0f7a5c",
    down: "#b42318",
  },
  {
    id: "graphite",
    name: "Graphite",
    mode: "dark",
    app: "#16181c",
    panel: "#1e2126",
    line: "#30343c",
    text: "#eef0f3",
    muted: "#a3abb8",
    accent: "#6ea0ff",
    on: "#0c1220",
    page: "#1b1e23",
    card: "#24282f",
    charts: ["#5c8eeb", "#df8145", "#26a789", "#a889e4", "#b28937", "#3badc7", "#d56888", "#90a94c"],
    up: "#4cc3a2",
    down: "#f28b82",
  },
  {
    id: "ember",
    name: "Ember",
    mode: "dark",
    app: "#17120f",
    panel: "#201915",
    line: "#3a2d25",
    text: "#f6eee8",
    muted: "#b9a79a",
    accent: "#ff8a3d",
    on: "#2a1203",
    page: "#1c1612",
    card: "#28201a",
    charts: ["#dd6c13", "#59a5d8", "#ad8d16", "#bb6489", "#63a453", "#35adcb", "#dc685e", "#a78bde"],
    up: "#7fcf9d",
    down: "#f58f84",
  },
  {
    id: "orchid",
    name: "Orchid",
    mode: "light",
    app: "#f5f2fa",
    panel: "#ffffff",
    line: "#e2dbef",
    text: "#1d1630",
    muted: "#625a78",
    accent: "#6b3fd0",
    on: "#ffffff",
    page: "#ffffff",
    card: "#f7f4fc",
    charts: ["#6b3fd0", "#db3e7e", "#0484a4", "#b5761a", "#3d6fcf", "#cd5340", "#8a5a9e", "#4f8f3a"],
    up: "#1a7663",
    down: "#b3261e",
  },
  {
    id: "clay",
    name: "Clay",
    mode: "light",
    app: "#f6ece6",
    panel: "#fffaf7",
    line: "#e6d3c8",
    text: "#2a1710",
    muted: "#6d5548",
    accent: "#a8482a",
    on: "#ffffff",
    page: "#fffdfb",
    card: "#faf1ec",
    charts: ["#a8482a", "#2195b2", "#892f75", "#119d60", "#2653a8", "#b57f2f", "#7670c7", "#436d20"],
    up: "#22683f",
    down: "#a3221f",
  },
  {
    id: "lagoon",
    name: "Lagoon",
    mode: "light",
    app: "#e4f1f3",
    panel: "#f8fdfe",
    line: "#c5dfe3",
    text: "#0c2229",
    muted: "#48646c",
    accent: "#00718f",
    on: "#ffffff",
    page: "#fbfeff",
    card: "#e9f5f6",
    charts: ["#00779b", "#a87000", "#b66eb5", "#1c6e28", "#5e83e6", "#883474", "#479b52", "#a93121"],
    up: "#0c6b52",
    down: "#ad2a22",
  },
  {
    id: "blush",
    name: "Blush",
    mode: "light",
    app: "#f9edf0",
    panel: "#fffbfc",
    line: "#eed5dc",
    text: "#2c111b",
    muted: "#705560",
    accent: "#b02a5c",
    on: "#ffffff",
    page: "#ffffff",
    card: "#fcf1f4",
    charts: ["#b02a5c", "#1f91c8", "#a55313", "#049a77", "#3853a7", "#928e2e", "#a55fa4", "#137628"],
    up: "#1a6e4c",
    down: "#a8261c",
  },
  {
    id: "honey",
    name: "Honey",
    mode: "light",
    app: "#f5eeda",
    panel: "#fffcf2",
    line: "#e3d6b2",
    text: "#251c08",
    muted: "#655a3c",
    accent: "#835400",
    on: "#ffffff",
    page: "#fffefa",
    card: "#faf4e0",
    charts: ["#8a5a00", "#0398ac", "#683f94", "#918b1f", "#a255a2", "#227538", "#3c6fbb", "#c36551"],
    up: "#2f6a2c",
    down: "#a52f1c",
  },
  {
    id: "ink",
    name: "Ink",
    mode: "light",
    app: "#ececec",
    panel: "#ffffff",
    line: "#c9c9c9",
    text: "#0a0a0a",
    muted: "#4a4a4a",
    accent: "#111111",
    on: "#ffffff",
    page: "#ffffff",
    card: "#f3f3f3",
    charts: ["#1f4fbf", "#139b6c", "#8552b5", "#904e1e", "#0989a9", "#b5345a", "#9f8710", "#246b23"],
    up: "#0b6b43",
    down: "#b01c1c",
  },
  {
    id: "midnight",
    name: "Midnight",
    mode: "dark",
    app: "#0d0f20",
    panel: "#14172d",
    line: "#2b3056",
    text: "#eceefb",
    muted: "#a6abd0",
    accent: "#8f96ff",
    on: "#0c0e24",
    page: "#12142a",
    card: "#1b1e3b",
    charts: ["#7c83f2", "#ad5406", "#ce74bb", "#197e53", "#30a9d4", "#a78803", "#8c5ca5", "#0ab276"],
    up: "#5fd0a0",
    down: "#f7938f",
  },
  {
    id: "plum",
    name: "Plum",
    mode: "dark",
    app: "#180d1b",
    panel: "#221427",
    line: "#452c4b",
    text: "#f8ecf8",
    muted: "#c2a8c6",
    accent: "#e88bd0",
    on: "#2a0a26",
    page: "#1f1222",
    card: "#2c1b30",
    charts: ["#d065b4", "#807700", "#936edf", "#cf8128", "#1e74b5", "#20b489", "#b8564a", "#2fa1cc"],
    up: "#74d0a4",
    down: "#ff9a90",
  },
  {
    id: "carbon",
    name: "Carbon",
    mode: "dark",
    app: "#050606",
    panel: "#101212",
    line: "#2c3030",
    text: "#f2f5f4",
    muted: "#a5adab",
    accent: "#b6e34a",
    on: "#131a02",
    page: "#0c0d0d",
    card: "#171919",
    charts: ["#7fa61f", "#c03917", "#00adca", "#984db7", "#af7b09", "#d667a9", "#098248", "#5174e2"],
    up: "#6fd39a",
    down: "#ff8f85",
  },
];

/** "system": Pine in light mode, Evergreen in dark. */
export const SYSTEM = "system";
/** Follows the Omarchy desktop's theme and Hyprland's rounding. */
export const OMARCHY = "omarchy";
export const SYSTEM_LIGHT = "pine";
export const SYSTEM_DARK = "evergreen";

export const appTheme = (id: string | null | undefined): AppTheme | undefined => APP_THEMES.find((t) => t.id === id);

/**
 * What a choice comes to on this desktop. `choice` is the stored one (null: none made);
 * the result names the choice in effect ("system", "omarchy" or a theme) and the theme
 * to draw, or null to follow the Omarchy desktop.
 */
export function resolveAppTheme(choice: string | null | undefined, onOmarchy: boolean, systemLight: boolean): { choice: string; theme: AppTheme | null } {
  const named = appTheme(choice);
  if (named) return { choice: named.id, theme: named };
  // Omarchy is the default there, and can't be followed anywhere else.
  if (onOmarchy && choice !== SYSTEM) return { choice: OMARCHY, theme: null };
  return { choice: SYSTEM, theme: appTheme(systemLight ? SYSTEM_LIGHT : SYSTEM_DARK)! };
}

/** Corner radii off Omarchy: controls, panels and cards, the report page. */
export const RADIUS = { control: 8, panel: 12, page: 14 };

/** The lowest contrast `fg` has on any of `surfaces`. */
export const worst = (fg: string, surfaces: string[]) => Math.min(...surfaces.map((s) => contrast(fg, s)));

/** `fg` moved until it reads at `min` on the surface where it reads worst. */
function readable(fg: string, surfaces: string[], min: number): string {
  const hardest = surfaces.reduce((a, b) => (contrast(fg, a) <= contrast(fg, b) ? a : b));
  let out = ensureContrast(fg, hardest, min);
  for (const s of surfaces) out = ensureContrast(out, s, min);
  return out;
}

/** The design tokens of the app's chrome for a named theme. */
export function appTokens(t: AppTheme): Tokens {
  const dark = t.mode === "dark";
  const hover = mix(t.panel, t.text, dark ? 0.08 : 0.06);
  const active = mix(t.panel, t.text, dark ? 0.14 : 0.11);
  const soft = mix(t.panel, t.accent, dark ? 0.2 : 0.14);
  // Text sits on the app background, panels and the hover and selected states.
  const surfaces = [t.app, t.panel, hover, active, soft];
  const warning = dark ? "#e9b949" : "#8a5a00";
  const info = dark ? "#7fb0ff" : "#1d5fd0";
  const tokens: Tokens = {
    "--bg": t.app,
    "--bg-sunken": t.app,
    "--bg-raised": t.panel,
    "--bg-panel": t.panel,
    "--bg-page": t.page,
    "--bg-card": t.card,
    "--bg-overlay": dark ? mix(t.panel, t.text, 0.05) : t.panel,
    "--bg-hover": hover,
    "--bg-active": active,
    "--scrim": dark ? "rgb(0 0 0 / 0.55)" : `color-mix(in srgb, ${t.text} 32%, transparent)`,
    "--fg": t.text,
    "--fg-strong": dark ? mix(t.text, "#ffffff", 0.5) : mix(t.text, "#000000", 0.4),
    "--fg-muted": readable(t.muted, surfaces, 4.5),
    "--fg-faint": readable(mix(t.muted, t.panel, 0.22), surfaces, 4.5),
    "--border": t.line,
    "--border-strong": mix(t.line, t.text, 0.22),
    "--selection": mix(t.panel, t.accent, 0.28),
    "--accent": t.accent,
    "--accent-fg": t.on,
    "--accent-soft": soft,
    "--accent-text": readable(t.accent, surfaces, 4.5),
    ...markTokens(t.accent, t.text, t.panel, dark),
    "--danger": readable(t.down, surfaces, 4.5),
    "--warning": readable(warning, surfaces, 4.5),
    "--success": readable(t.up, surfaces, 4.5),
    "--info": readable(info, surfaces, 4.5),
    "--danger-soft": mix(t.panel, t.down, 0.16),
    "--warning-soft": mix(t.panel, warning, 0.16),
    "--radius": `${RADIUS.panel}px`,
    "--radius-sm": `${RADIUS.control}px`,
    "--radius-visual": `${RADIUS.panel}px`,
    "--radius-page": `${RADIUS.page}px`,
    "--shadow": dark ? "0 12px 32px rgb(0 0 0 / 0.5)" : "0 12px 32px rgb(20 30 25 / 0.14)",
    "--shadow-page": dark ? "0 1px 2px rgb(0 0 0 / 0.3)" : "0 1px 2px rgb(20 30 25 / 0.05)",
    "--chart-count": String(t.charts.length),
  };
  t.charts.forEach((c, i) => (tokens[`--chart-${i + 1}`] = c));
  return tokens;
}

/**
 * A theme as a report theme: plain Power BI theme JSON, so a report that pins it
 * exports and imports like any other, and a report that follows the app draws the same.
 */
export function reportThemeOf(t: AppTheme): ReportTheme {
  return {
    name: t.name,
    json: {
      name: t.name,
      dataColors: t.charts,
      background: t.page,
      foreground: t.text,
      foregroundNeutralSecondary: t.muted,
      backgroundLight: t.card,
      backgroundNeutral: t.line,
      tableAccent: t.accent,
      good: t.up,
      bad: t.down,
    },
  };
}
