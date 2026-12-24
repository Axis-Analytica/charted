// The parts charts share, as their format settings have them: axes, the legend and
// data labels, for ECharts.
import type { Visual } from "../../bridge/generated/Visual";
import { fontStack } from "../../design/fontNames";
import { prop, type VisualDef } from "../registry";
import { axisLabel, type FieldFormat, fade, withUnits } from "./common";

type Objects = Visual["objects"];
export interface Tones {
  fg: string;
  faint: string;
  border: string;
  font: string;
}

const family = (v: unknown) => (typeof v === "string" && v ? fontStack(v) : undefined);

/** A setting kept as text, empty for none, as a number. */
function maybe(v: unknown): number | undefined {
  const n = v === "" || v === null || v === undefined ? NaN : Number(v);
  return Number.isFinite(n) ? n : undefined;
}

/** A number on an axis or a label, in the units and decimals chosen. */
export function shortText(v: number, f: FieldFormat, locale: string, units: unknown, decimals: unknown): string {
  const auto = !units || units === "auto";
  if (auto && (decimals === "" || decimals === undefined || decimals === null)) return axisLabel(v, f, locale);
  return withUnits(v, auto ? "auto" : String(units), f, locale, decimals as string);
}

/** An axis: `object` is `categoryAxis`, `valueAxis` or `secondaryAxis`. */
export function axisParts(o: Objects, def: VisualDef | undefined, object: string, th: Tones, small = false) {
  const p = (name: string) => prop<unknown>(o, def, object, name);
  const size = Number(p("fontSize")) || 11;
  const min = maybe(p("min"));
  const max = maybe(p("max"));
  // A range that ends before it starts is none.
  const wrong = min !== undefined && max !== undefined && min >= max;
  const dashes = String(p("gridlineStyle") ?? "solid");
  const titleSize = Number(p("titleFontSize")) || 12;
  return {
    size,
    titleSize,
    title: (automatic: string | undefined) => (p("titleText") as string) || automatic,
    min: wrong ? undefined : min,
    max: wrong ? undefined : max,
    label: {
      color: (p("color") as string) || th.fg,
      fontFamily: family(p("fontFamily")) ?? th.font,
      fontSize: small && size === 11 ? 10 : size,
    },
    nameTextStyle: { color: (p("titleColor") as string) || th.faint, fontFamily: family(p("titleFontFamily")) ?? th.font, fontSize: titleSize },
    grid: { color: (p("gridlineColor") as string) || th.border, type: dashes as "solid", width: Number(p("gridlineWidth") ?? 1) },
    text: (v: number, f: FieldFormat, locale: string) => shortText(v, f, locale, p("displayUnits"), p("decimals")),
  };
}

/** Room for an axis' title, which ECharts leaves out of the plot's own. */
export const titleRoom = (title: string | undefined, look: { titleSize: number }) => (title ? look.titleSize + 8 : 0);

/** How far an axis' title is from it: past the labels' own width. */
export function gapFor(labels: string[], size: number, least: number, most = 400): number {
  const longest = labels.reduce((n, l) => Math.max(n, l.length), 0);
  return Math.max(least, Math.min(most, longest * size * 0.56) + 14);
}

/** The legend's place and text, and the room it takes from the plot. */
export function legendParts(o: Objects, def: VisualDef | undefined, show: boolean, names: string[], width: number, th: Tones) {
  const p = (name: string) => prop<unknown>(o, def, "legend", name);
  const at = String(p("position"));
  const size = Number(p("fontSize")) || 11;
  const side = at.startsWith("top") ? "top" : at.startsWith("bottom") ? "bottom" : at.startsWith("left") ? "left" : "right";
  const upright = side === "left" || side === "right";
  const middle = at.endsWith("Center");
  const longest = names.reduce((n, l) => Math.max(n, l.length), 0);
  const across = Math.min(width * 0.35, longest * size * 0.58 + 30);
  const room = { top: 0, bottom: 0, left: 0, right: 0 };
  if (show) room[side] = upright ? across : 20 + (size - 11) * 1.4;
  const color = (p("color") as string) || th.fg;
  return {
    side,
    room,
    option: {
      show,
      type: "scroll" as const,
      orient: upright ? ("vertical" as const) : ("horizontal" as const),
      ...(upright ? { [side]: 0, top: middle ? "middle" : 0 } : { [side]: 0, left: middle ? "center" : at.endsWith("Right") ? "right" : 0 }),
      textStyle: { color, fontSize: size, fontFamily: family(p("fontFamily")) ?? th.font, ...(upright ? { width: Math.max(20, across - 26), overflow: "truncate" as const } : {}) },
      icon: "circle",
      itemWidth: 8,
      itemHeight: 8,
      pageTextStyle: { color },
    },
  };
}

/** Data labels' text. `color` is undefined for the automatic one. */
export function labelParts(o: Objects, def: VisualDef | undefined, th: Tones) {
  const p = (name: string) => prop<unknown>(o, def, "dataLabels", name);
  return {
    color: (p("color") as string) || undefined,
    fontSize: Number(p("fontSize")) || 11,
    fontFamily: family(p("fontFamily")) ?? th.font,
    position: String(p("position") ?? "auto"),
    text: (v: number, f: FieldFormat, locale: string) => shortText(v, f, locale, p("displayUnits"), p("decimals")),
  };
}

const IN_BAR: Record<string, [upright: string, across: string]> = {
  insideEnd: ["insideTop", "insideRight"],
  outsideEnd: ["top", "right"],
  insideCenter: ["inside", "inside"],
  insideBase: ["insideBottom", "insideLeft"],
};

/** Where a bar's label goes. Stacked bars have no room past their end. */
export function barLabel(position: string, stacked: boolean, horizontal: boolean): string {
  const at = IN_BAR[stacked && position === "outsideEnd" ? "" : position];
  return at ? at[horizontal ? 1 : 0] : stacked ? "inside" : horizontal ? "right" : "top";
}

/** Dark or light text, whichever can be read on a colour. */
export function onColor(color: string): string {
  const [r = 0, g = 0, b = 0] = (fade(color, 1).match(/\d+/g) ?? []).map(Number);
  const part = (c: number) => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4);
  const light = 0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b);
  return light > 0.36 ? "#252423" : "#FFFFFF";
}

let ruler: CanvasRenderingContext2D | null | undefined;

/** A line of text's width in pixels. */
export function textWidth(text: string, size: number, font: string): number {
  if (ruler === undefined) ruler = typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d");
  if (!ruler) return text.length * size * 0.55;
  ruler.font = `${size}px ${font}`;
  return ruler.measureText(text).width;
}
