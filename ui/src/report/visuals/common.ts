// Shared helpers for visual renderers: how each projection's values are formatted.
import type { DataType } from "../../bridge/generated/DataType";
import type { Model } from "../../bridge/generated/Model";
import type { Projection } from "../../bridge/generated/Projection";
import { formatValue, isDateFormat, unsignedZero } from "../../format";
import { columnOf } from "../../state/report";

export interface FieldFormat {
  type: DataType;
  format: string | null;
}

/** Whether a format writes a day ("d MMM yyyy"), not a number under a name ("Standard")
 * or a time that may be a length. */
const isDay = (format: string) => isDateFormat(format) && /[yd]/.test(format.replace(/\\.|"[^"]*"/g, "")) && !/^(general number|currency|fixed|standard|percent|scientific|yes\/no|true\/false|on\/off)$/i.test(format.trim());

/** The type and format string a projection's values are shown with. */
export function projectionFormat(model: Model, p: Projection): FieldFormat {
  if (p.field.kind === "measure") {
    const f = p.field;
    const m = model.tables.find((t) => t.id === f.table)?.measures.find((x) => x.id === f.measure);
    // A measure's type is that of its format: a date comes as a number too.
    const format = m?.formatString ?? null;
    return { type: format && isDay(format) ? "DateTime" : "Double", format };
  }
  const c = columnOf(model, p.field);
  if (!c) return { type: "String", format: null };
  switch (p.aggregation) {
    case "count":
    case "distinctCount":
      return { type: "Int64", format: "#,0" };
    case "average":
      return { type: "Double", format: c.formatString ?? "#,0.00" };
    case "sum":
      return { type: c.dataType === "Int64" ? "Int64" : "Double", format: c.formatString ?? (c.dataType === "Int64" ? "#,0" : null) };
    default:
      return { type: c.dataType, format: c.formatString ?? null };
  }
}

export function fmt(v: unknown, f: FieldFormat, locale: string): string {
  return formatValue(typeof v === "bigint" ? Number(v) : v, f.type, f.format, locale);
}

/** Display units for a big number: "auto" picks K, M or B by size, like Power BI. */
export function withUnits(v: number, units: string, f: FieldFormat, locale: string, decimals?: string | number): string {
  if (f.type === "Date" || f.type === "DateTime" || f.type === "DateTimeTz" || f.type === "Time") return fmt(v, f, locale);
  const abs = Math.abs(v);
  const places = decimalPlaces(decimals);
  const unit = units === "auto" ? (abs >= 1e9 ? "B" : abs >= 1e6 ? "M" : abs >= 1e4 ? "K" : "none") : units;
  const div = unit === "K" ? 1e3 : unit === "M" ? 1e6 : unit === "B" ? 1e9 : 1;
  if (div === 1) return places === undefined ? fmt(v, f, locale) : withPlaces(v, f, locale, places);
  // Keep the format's currency prefix and percent sign, but show one or two decimals.
  const scaled = v / div;
  const nf = new Intl.NumberFormat(locale, places === undefined ? { maximumFractionDigits: Math.abs(scaled) < 10 ? 2 : 1 } : fixed(places));
  const { prefix, plus } = signs(f.format);
  if (prefix) return `${signOf(scaled, nf, plus)}${prefix}${nf.format(Math.abs(scaled))}${unit}`;
  return `${scaled > 0 ? plus : ""}${unsignedZero(nf, scaled)}${unit}`;
}

/** What a format puts before a number: a dollar sign, and a plus for more than nothing
 * (`+\\$#,0;-\\$#,0`). */
function signs(format: string | null): { prefix: string; plus: string } {
  const m = /^(\+)?(\\?\$|"\$")?/.exec(format ?? "");
  return { prefix: m?.[2] ? "$" : "", plus: m?.[1] ?? "" };
}

/** The sign before a number's prefix: none for a loss that `nf` shows as nothing. */
function signOf(v: number, nf: Intl.NumberFormat, plus: string): string {
  return v > 0 ? plus : v < 0 && nf.format(-v) !== nf.format(0) ? "-" : "";
}

/** A share or a change as a percentage, with at most this many decimals. */
export const percentText = (v: number, locale: string, most: number) => unsignedZero(new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: most }), v);

/** A setting for decimal places: undefined for as many as fit. */
export function decimalPlaces(v: unknown): number | undefined {
  const n = v === "" || v === null || v === undefined ? NaN : Number(v);
  return Number.isFinite(n) ? Math.min(10, Math.max(0, Math.round(n))) : undefined;
}

const fixed = (places: number) => ({ minimumFractionDigits: places, maximumFractionDigits: places });

/** A number with this many decimals, with its format's currency or percent sign. */
function withPlaces(v: number, f: FieldFormat, locale: string, places: number): string {
  if (f.format && /%/.test(f.format.replace(/\\%|"[^"]*"/g, ""))) return unsignedZero(new Intl.NumberFormat(locale, { style: "percent", ...fixed(places) }), v);
  const { prefix, plus } = signs(f.format);
  const nf = new Intl.NumberFormat(locale, fixed(places));
  return `${signOf(v, nf, plus)}${prefix}${nf.format(Math.abs(v))}`;
}

/** Compact axis labels (1.2K, 3.4M), keeping a currency sign. */
export function axisLabel(v: number, f: FieldFormat, locale: string): string {
  if (f.format && /%/.test(f.format.replace(/\\%|"[^"]*"/g, ""))) return fmt(v, f, locale);
  const { prefix, plus } = signs(f.format);
  const nf = new Intl.NumberFormat(locale, { notation: "compact", maximumFractionDigits: 1 });
  return `${signOf(v, nf, plus)}${prefix}${nf.format(Math.abs(v))}`;
}

/** The live chart palette from the theme tokens (the report theme's when `el` is on a
 * themed page). */
export function palette(el?: Element | null): string[] {
  const s = getComputedStyle(el ?? document.documentElement);
  const out: string[] = [];
  // A report theme with fewer colours marks where its list ends.
  const n = Number(s.getPropertyValue("--chart-count").trim()) || 10;
  for (let i = 1; i <= n; i++) {
    const c = s.getPropertyValue(`--chart-${i}`).trim();
    if (c) out.push(c);
  }
  return out.length ? out : ["#4e79a7", "#f28e2b", "#59a14f", "#e15759"];
}

export function token(name: string, el?: Element | null): string {
  return getComputedStyle(el ?? document.documentElement).getPropertyValue(name).trim();
}

const rgbCache = new Map<string, [number, number, number]>();

/** `color` (any CSS colour) at `alpha` (0–1), as `rgba()` for the chart canvas. */
export function fade(color: string, alpha: number): string {
  let rgb = rgbCache.get(color);
  if (!rgb) {
    const c = document.createElement("canvas");
    c.width = c.height = 1;
    const ctx = c.getContext("2d", { willReadFrequently: true });
    rgb = [136, 136, 136];
    if (ctx) {
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, 1, 1);
      const d = ctx.getImageData(0, 0, 1, 1).data;
      rgb = [d[0] ?? 0, d[1] ?? 0, d[2] ?? 0];
    }
    rgbCache.set(color, rgb);
  }
  return `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${alpha})`;
}

/** A cell of an Arrow column as a number, null for blank. */
export function numberAt(v: { get(i: number): unknown } | undefined, r: number): number | null {
  const x = v?.get(r);
  return x === null || x === undefined ? null : Number(x);
}

/** Whether a format has whole numbers only, so that an axis has none between them. */
export const wholeOnly = (f: FieldFormat) => f.type === "Int64" || (f.type === "Double" && !!f.format && /[0#]/.test(f.format) && !/[.%]/.test(f.format));
