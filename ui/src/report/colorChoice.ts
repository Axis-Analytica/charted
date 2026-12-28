// What the colour picker knows about colours: the shades of a theme colour, the colours
// used lately, and whether a colour can be told from what it is drawn on.
import { create } from "zustand";
import type { Backdrop } from "../bridge/generated/Backdrop";
import type { Page } from "../bridge/generated/Page";
import type { Visual } from "../bridge/generated/Visual";
import { contrast, parseHex, toHex } from "../design/color";
import { prop, visualDef } from "./registry";

/** "#abc", "abc" or "#AABBCC" as "#AABBCC"; null for anything else. */
export function readHex(text: string): string | null {
  const h = text.trim().replace(/^#/, "");
  if (!/^(?:[0-9a-f]{3}|[0-9a-f]{6})$/i.test(h)) return null;
  return toHex(parseHex(h)!).toUpperCase();
}

/** A colour that much of the way to white (above 0) or black (below), worked out as
 * Power BI's theme colours are, and as the import does (crates/tmdl/src/pbir/look.rs): a
 * shade from an imported report is one of the shades offered. */
export function shade(color: string, percent: number): string {
  const c = parseHex(color);
  if (!c || !percent) return color.toUpperCase();
  const to = percent > 0 ? 1 : 0;
  return toHex(c.map((v) => v + (to - v) * Math.abs(percent)) as [number, number, number]).toUpperCase();
}

/** The rows of the theme colours: the colour itself, lighter, darker. The steps are those that
 * Power BI writes in report files (ThemeDataColor's Percent), as in microsoft/fabric-toolbox. */
export const SHADES = [0, 0.6, 0.4, 0.2, -0.25, -0.5];

const KEY = "charted.recentColors";
export const RECENT_COLORS_MAX = 10;

export const withRecentColor = (list: string[], color: string) => [color, ...list.filter((c) => c !== color)].slice(0, RECENT_COLORS_MAX);

function stored(): string[] {
  try {
    const list = JSON.parse(localStorage.getItem(KEY) ?? "[]") as unknown;
    return Array.isArray(list) ? list.flatMap((c) => (typeof c === "string" ? (readHex(c) ?? []) : [])).slice(0, RECENT_COLORS_MAX) : [];
  } catch {
    return [];
  }
}

/** Colours of the user's own, newest first. The web view keeps them on this computer. */
export const useRecentColors = create<{ list: string[]; add(color: string): void }>((set, get) => ({
  list: stored(),
  add: (color) => {
    const list = withRecentColor(get().list, color);
    set({ list });
    try {
      localStorage.setItem(KEY, JSON.stringify(list));
    } catch {
      // No storage (private mode): they last until the app closes.
    }
  },
}));

/** What a colour has to stand out from. */
export interface ColorCheck {
  /** Text, a mark (a bar, an icon), or what other text is drawn on. */
  as: "text" | "mark" | "under";
  /** The colour behind it, or for "under" that of the text on it. */
  against: string;
}

/** WCAG 2's least contrast for text, and for what isn't text. */
export const needed = (as: ColorCheck["as"]) => (as === "mark" ? 3 : 4.5);

/** The contrast of `color`, if it is too low. */
export function tooLow(color: string, check: ColorCheck | null | undefined): number | null {
  if (!check || !parseHex(color) || !parseHex(check.against)) return null;
  const c = contrast(color, check.against);
  // Rounded down: 4.49 is not to be shown as 4.5.
  return c < needed(check.as) ? Math.floor(c * 10) / 10 : null;
}

/** The colours drawn where nothing was chosen. */
export interface PageColors {
  page: string;
  card: string;
  text: string;
}

function over(color: string, under: string | null, transparency: number): string | null {
  const clear = Math.min(100, Math.max(0, transparency || 0)) / 100;
  if (!clear) return color;
  const [a, b] = [parseHex(color), under ? parseHex(under) : null];
  if (!a || !b) return null;
  return toHex(a.map((v, i) => v + (b[i]! - v) * clear) as [number, number, number]);
}

/** The colour of a page where no visual is. Null over a picture: it has no one colour. */
export function pageSurface(page: Page, base: PageColors): string | null {
  const layer = (b: Backdrop | undefined, under: string | null): string | null => {
    const clear = b?.transparency ?? 0;
    if (!b || (!b.color && !b.image) || clear >= 100) return under;
    if (b.image) return null;
    return over(b.color!, under, clear);
  };
  // The wallpaper lies over white, as Power BI has it.
  const wall = page.wallpaper && (page.wallpaper.color || page.wallpaper.image) ? layer(page.wallpaper, "#ffffff") : base.page;
  return layer(page.background, wall);
}

/** The colour a visual's content is drawn on. */
export function visualSurface(page: Page, v: Visual, base: PageColors): string | null {
  const under = pageSurface(page, base);
  const def = visualDef(v.visualType);
  if (!def?.objects.some((o) => o.name === "background") || !prop<boolean>(v.objects, def, "background", "show")) return under;
  return over(prop<string>(v.objects, def, "background", "color") || base.card, under, prop<number>(v.objects, def, "background", "transparency"));
}

/** Text settings that are not called "color". */
const TEXT = ["color", "altColor", "titleColor", "subtitleColor"];
const MARKS = ["fill", "iconColor", "accentColor", "increase", "decrease", "total", "target"];

/** What a colour setting of a visual is drawn on, or null when that can't be told: data
 * labels sit on bars or beside them, a picture has no one colour, and lines and borders
 * may be as faint as you like. */
export function checkFor(page: Page, v: Visual, object: string, name: string, base: PageColors): ColorCheck | null {
  const def = visualDef(v.visualType);
  const has = (p: string) => !!def?.objects.find((o) => o.name === object)?.props.some((x) => x.name === p);
  const own = (p: string) => (has(p) ? prop<string>(v.objects, def, object, p) : "");
  const surface = visualSurface(page, v, base);
  if (object === "dataLabels") return null;
  if (object === "background") return name === "color" && v.visualType !== "shape" ? { as: "under", against: base.text } : null;
  // Text on a surface of its own: a title's background, a button's fill.
  const filled = has("fill") && (!has("fillShow") || prop<boolean>(v.objects, def, object, "fillShow"));
  const ownSurface = name === "altColor" ? own("altBackground") || own("background") : own("background") || (filled && !own("image") ? own("fill") : "");
  const clear = has("fill") && has("transparency") ? prop<number>(v.objects, def, object, "transparency") : 0;
  if (TEXT.includes(name) || name === "iconColor") {
    if (has("image") && own("image")) return null;
    const behind = ownSurface ? over(ownSurface, surface, clear) : surface;
    return behind ? { as: name === "iconColor" ? "mark" : "text", against: behind } : null;
  }
  // A surface with its text set beside it.
  if (name === "background" || name === "altBackground" || (name === "fill" && has("color"))) return { as: "under", against: (name === "altBackground" ? own("altColor") : "") || own("color") || base.text };
  if (MARKS.includes(name) && v.visualType !== "shape") return surface ? { as: "mark", against: surface } : null;
  return null;
}
