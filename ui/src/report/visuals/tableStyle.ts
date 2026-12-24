// How a table's or matrix' parts look: headers, values, totals and lines, and one
// column's own width, alignment, number format and colours (`objects.columnFormats`).
import type { CSSProperties } from "react";
import type { Projection } from "../../bridge/generated/Projection";
import type { Visual } from "../../bridge/generated/Visual";
import { fontStack } from "../../design/fontNames";
import { prop, type VisualDef } from "../registry";
import { type FieldFormat, fmt, withUnits } from "./common";
import { cfKey } from "./conditional";

export interface ColumnFormat {
  width?: number;
  align?: "left" | "center" | "right";
  displayUnits?: string;
  decimals?: string;
  color?: string;
  background?: string;
}

export function columnFormat(visual: Visual, p: Projection): ColumnFormat {
  return (visual.objects?.columnFormats as Record<string, ColumnFormat> | undefined)?.[cfKey(p)] ?? {};
}

/** The style of a column's cells. */
export function columnStyle(c: ColumnFormat): CSSProperties {
  const w = c.width === undefined ? undefined : Number(c.width);
  return {
    ...(w === undefined || !Number.isFinite(w) ? {} : { width: w, minWidth: w, maxWidth: w, overflow: "hidden", textOverflow: "ellipsis", boxSizing: "border-box", ...(w < 8 ? { paddingInline: 0 } : {}) }),
    ...(c.align ? { textAlign: c.align } : {}),
    ...(c.color ? { color: c.color } : {}),
    ...(c.background ? { background: c.background } : {}),
  };
}

/** Whether a cut value could be taken for another one: "$5,057,6…" for a smaller number,
 * "12/1…" for another day. */
export const misreads = (f: FieldFormat) => f.type !== "String" && f.type !== "Boolean" && f.type !== "Binary";

/** The style of cells whose value must be seen whole (`misreads`): the column is as wide
 * as set, or as its widest number. The set width stays as it is. A column narrower than
 * 8 pixels is one the report hides, and stays hidden. */
export function wholeStyle(s: CSSProperties): CSSProperties {
  return typeof s.width === "number" && s.width >= 8 ? { ...s, maxWidth: undefined, whiteSpace: "nowrap" } : s;
}

/** A value of a column as text. */
export function columnText(v: unknown, f: FieldFormat, c: ColumnFormat, locale: string): string {
  const own = c.displayUnits !== undefined || (c.decimals !== undefined && c.decimals !== "");
  const n = typeof v === "bigint" ? Number(v) : v;
  if (!own || typeof n !== "number" || f.type === "String") return fmt(v, f, locale);
  return withUnits(n, c.displayUnits ?? "none", f, locale, c.decimals);
}

export interface TableLook {
  /** The visual itself: its lines, as variables its style sheet reads. */
  box: CSSProperties;
  header: CSSProperties;
  rowHeader: CSSProperties;
  /** A row's cells, by its place. */
  cell(row: number): CSSProperties;
  total: CSSProperties;
  columnTotal: CSSProperties;
  subtotal: CSSProperties;
  indent: number;
}

export function tableLook(objects: Visual["objects"], def: VisualDef | undefined): TableLook {
  const get = (o: string, name: string) => prop<unknown>(objects, def, o, name);
  const text = (o: string, name: string) => (get(o, name) as string) || undefined;
  const part = (o: string): CSSProperties => {
    const out: CSSProperties = {};
    const color = text(o, "color");
    const background = text(o, "background");
    const size = Number(get(o, "fontSize"));
    const family = text(o, "fontFamily");
    const align = text(o, "align");
    if (color) out.color = color;
    if (background) out.background = background;
    if (size) out.fontSize = size;
    if (family) out.fontFamily = fontStack(family);
    if (align && align !== "auto") out.textAlign = align as "left";
    if (get(o, "wrap")) Object.assign(out, { whiteSpace: "normal", overflowWrap: "break-word" });
    return out;
  };
  const box: CSSProperties & Record<`--${string}`, string> = { fontSize: Number(get("grid", "fontSize")) };
  const px = (name: string) => `${Number(get("grid", name))}px`;
  if (get("grid", "rowLines")) box["--row-line"] = `${px("rowLineWidth")} solid ${text("grid", "rowLineColor") ?? "var(--border)"}`;
  if (get("grid", "columnLines")) box["--column-line"] = `${px("columnLineWidth")} solid ${text("grid", "columnLineColor") ?? "var(--border)"}`;
  const outline = text("grid", "outlineColor");
  const width = Number(get("grid", "outlineWidth"));
  if (outline || width !== 1) box["--outline"] = `${width}px solid ${outline ?? "var(--border-strong)"}`;
  const pad = Number(get("grid", "rowPadding"));
  if (pad !== 4) box["--row-pad"] = `${pad}px`;
  const first = part("cells");
  const alt: CSSProperties = { ...first };
  if (text("cells", "altColor")) alt.color = text("cells", "altColor");
  if (text("cells", "altBackground")) alt.background = text("cells", "altBackground");
  return {
    box,
    header: part("headers"),
    rowHeader: part("rowHeaders"),
    cell: (row) => (row % 2 ? alt : first),
    total: part("totals"),
    columnTotal: part("columnTotals"),
    subtotal: part("subtotals"),
    indent: Number(get("rowHeaders", "indent") ?? 16),
  };
}
