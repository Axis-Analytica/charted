import type { Desktop } from "../bridge/generated/Desktop";
import type { Theme } from "../bridge/generated/Theme";
import { contrast, distance, ensureContrast, mix } from "./color";

export const DEFAULT_ACCENT = "#f97316";

export interface Tokens {
  [name: string]: string;
}

/** The orange point on charted's mark. */
const MARK_DOT = { dark: "#f08a3c", light: "#e8791f" };

/**
 * The colours of charted's mark. The point is always orange; the axes have the accent, or
 * the text's colour in a theme whose accent is too close to the point's.
 */
export function markTokens(accent: string, fg: string, bg: string, dark: boolean): Tokens {
  const dot = ensureContrast(dark ? MARK_DOT.dark : MARK_DOT.light, bg, 2.5);
  return { "--mark-axes": distance(accent, dot) < 20 ? fg : ensureContrast(accent, bg, 3), "--mark-dot": dot };
}

/**
 * Derives the app's semantic design tokens from an Omarchy theme (the named app themes
 * supply theirs: appThemes.ts), and a report page's from a report theme's colours. Keys missing from a
 * theme's colors.toml are derived from the ones present, and text colours are nudged
 * until they meet WCAG contrast against the surfaces they sit on.
 */
export function deriveTokens(theme: Theme, desktop: Desktop): Tokens {
  const c = theme.colors;
  const dark = theme.mode !== "light";
  const bg = c.background ?? (dark ? "#121212" : "#fafafa");
  const fg = c.foreground ?? (dark ? "#e8e8e8" : "#1a1a1a");
  const toward = dark ? "#000000" : fg;
  const sunken = c.dark_background ?? mix(bg, toward, dark ? 0.25 : 0.04);
  const raised = c.lighter_background ?? mix(bg, fg, dark ? 0.05 : 0.0);
  const overlay = c.darker_background ?? mix(bg, toward, dark ? 0.4 : 0.08);
  const panel = dark ? raised : mix(bg, "#ffffff", 0.6);
  const accent = c.accent ?? DEFAULT_ACCENT;
  const accentFg = contrast("#000000", accent) >= contrast("#ffffff", accent) ? "#000000" : "#ffffff";
  const border = c.muted && contrast(c.muted, bg) > 1.25 ? c.muted : mix(bg, fg, dark ? 0.16 : 0.14);
  const muted = ensureContrast(c.dark_foreground ?? mix(fg, bg, 0.42), bg, 4.5);
  const faint = ensureContrast(mix(fg, bg, 0.6), bg, 3);

  const tokens: Tokens = {
    "--bg": bg,
    "--bg-sunken": sunken,
    "--bg-raised": raised,
    "--bg-panel": panel,
    "--bg-page": bg,
    "--bg-card": raised,
    "--bg-overlay": overlay,
    "--bg-hover": mix(bg, fg, dark ? 0.08 : 0.06),
    "--bg-active": mix(bg, fg, dark ? 0.13 : 0.1),
    "--scrim": `color-mix(in srgb, ${overlay} 60%, transparent)`,
    "--fg": fg,
    "--fg-strong": c.bright_foreground ?? c.light_foreground ?? (dark ? mix(fg, "#ffffff", 0.5) : mix(fg, "#000000", 0.5)),
    "--fg-muted": muted,
    "--fg-faint": faint,
    "--border": border,
    "--border-strong": mix(border, fg, 0.25),
    "--selection": c.selection ?? mix(bg, accent, 0.25),
    "--accent": accent,
    "--accent-fg": accentFg,
    "--accent-soft": mix(bg, accent, dark ? 0.16 : 0.14),
    "--accent-text": ensureContrast(accent, bg, 4.5),
    ...markTokens(accent, fg, bg, dark),
    "--danger": ensureContrast(c.red ?? "#e5484d", bg, 3),
    "--warning": ensureContrast(c.yellow ?? "#f5a524", bg, 3),
    "--success": ensureContrast(c.green ?? "#30a46c", bg, 3),
    "--info": ensureContrast(c.blue ?? "#3e8ef7", bg, 3),
    "--danger-soft": mix(bg, c.red ?? "#e5484d", 0.16),
    "--warning-soft": mix(bg, c.yellow ?? "#f5a524", 0.16),
    "--radius": `${desktop.rounding}px`,
    "--radius-sm": `${Math.min(4, desktop.rounding)}px`,
    // A visual's corners and the report page's: Hyprland's rounding, as the rest.
    "--radius-visual": `${Math.min(4, desktop.rounding)}px`,
    "--radius-page": "0px",
    "--shadow": dark ? "0 8px 28px rgb(0 0 0 / 0.45)" : "0 8px 28px rgb(0 0 0 / 0.14)",
  };
  tokens["--shadow-page"] = tokens["--shadow"]!;
  const charts = chartPalette(theme, bg);
  charts.forEach((color, i) => {
    tokens[`--chart-${i + 1}`] = color;
  });
  tokens["--chart-count"] = String(charts.length);
  return tokens;
}

/**
 * A categorical chart palette built from the theme's own colours: the accent first,
 * then the ANSI hues, dropping any too close to the background or to an earlier pick.
 */
export function chartPalette(theme: Theme, bg: string): string[] {
  const c = theme.colors;
  const keys = ["accent", "blue", "green", "magenta", "cyan", "yellow", "red", "orange", "bright_blue", "bright_green", "bright_magenta", "bright_cyan", "bright_yellow", "bright_red"];
  const out: string[] = [];
  for (const k of keys) {
    const v = c[k];
    if (!v) continue;
    const color = ensureContrast(v, bg, 3);
    if (out.every((o) => distance(o, color) > 9)) out.push(color);
    if (out.length === 10) break;
  }
  const fallbacks = ["#4e79a7", "#f28e2b", "#59a14f", "#e15759", "#76b7b2", "#edc948", "#b07aa1", "#ff9da7"];
  for (const f of fallbacks) {
    if (out.length >= 8) break;
    const color = ensureContrast(f, bg, 3);
    if (out.every((o) => distance(o, color) > 9)) out.push(color);
  }
  return out;
}

/** macOS and Windows: there is no Omarchy theme or language to follow, so the system's. */
export const followsSystem = () => !/Linux/.test(navigator.userAgent);

let applied: string[] = [];

export function applyTokens(tokens: Tokens, mode: string, animations: boolean) {
  const root = document.documentElement;
  // A token the last theme set and this one doesn't must not linger.
  for (const k of applied) if (!(k in tokens)) root.style.removeProperty(k);
  applied = Object.keys(tokens);
  for (const [k, v] of Object.entries(tokens)) root.style.setProperty(k, v);
  root.style.colorScheme = mode === "light" ? "light" : "dark";
  // For pictures there are two of (the sample gallery's).
  root.dataset.mode = mode === "light" ? "light" : "dark";
  root.dataset.motion = animations && !matchMedia("(prefers-reduced-motion: reduce)").matches ? "on" : "off";
}
