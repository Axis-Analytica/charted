// Quick measures: common calculations written as DAX from a few picks. Every template
// here is checked on the sample by crates/core/tests/quickmeasures.rs.
import type { Model } from "../bridge/generated/Model";
import { msg } from "../i18n";
import { withoutAutoDates } from "./fieldTree";

export type Calc =
  | "sum"
  | "average"
  | "countRows"
  | "distinct"
  | "weightedAverage"
  | "averagePer"
  | "maxPer"
  | "minPer"
  | "shareOfTotal"
  | "runningTotal"
  | "filtered"
  | "ytd"
  | "qtd"
  | "mtd"
  | "yoyChange"
  | "yoyPercent"
  | "ratio"
  | "difference"
  | "percentDifference"
  | "sparkline"
  | "progress"
  | "bullet"
  | "trend";

/** A calculation and what it asks for. */
export interface CalcDef {
  calc: Calc;
  label: string;
  group: string;
  /** A value: a measure, or a numeric column (summed). */
  value?: boolean;
  second?: boolean;
  /** Any column (counted). */
  column?: boolean;
  table?: boolean;
  date?: boolean;
  category?: boolean;
  /** A text the category is compared with. */
  text?: boolean;
  /** A numeric column and its weight, from one table. */
  weighted?: boolean;
  /** What the value should reach. */
  target?: boolean;
  /** What a line has a point for (a month column, say). */
  axis?: boolean;
  color?: boolean;
  /** Draws a picture (SVG), so its data category is "Image URL". */
  picture?: boolean;
}

export const CALCS: CalcDef[] = [
  { calc: "sum", label: msg("Total"), group: msg("Aggregate"), value: true },
  { calc: "average", label: msg("Average"), group: msg("Aggregate"), value: true },
  { calc: "countRows", label: msg("Count of rows"), group: msg("Aggregate"), table: true },
  { calc: "distinct", label: msg("Count (distinct)"), group: msg("Aggregate"), column: true },
  { calc: "weightedAverage", label: msg("Weighted average"), group: msg("Aggregate"), weighted: true },
  { calc: "averagePer", label: msg("Average per category"), group: msg("Per category"), value: true, category: true },
  { calc: "maxPer", label: msg("Largest per category"), group: msg("Per category"), value: true, category: true },
  { calc: "minPer", label: msg("Smallest per category"), group: msg("Per category"), value: true, category: true },
  { calc: "shareOfTotal", label: msg("Percentage of total"), group: msg("Per category"), value: true, category: true },
  { calc: "runningTotal", label: msg("Running total"), group: msg("Totals"), value: true, category: true },
  { calc: "filtered", label: msg("Filtered value"), group: msg("Filters"), value: true, category: true, text: true },
  { calc: "ytd", label: msg("Year-to-date total"), group: msg("Time intelligence"), value: true, date: true },
  { calc: "qtd", label: msg("Quarter-to-date total"), group: msg("Time intelligence"), value: true, date: true },
  { calc: "mtd", label: msg("Month-to-date total"), group: msg("Time intelligence"), value: true, date: true },
  { calc: "yoyChange", label: msg("Year-over-year change"), group: msg("Time intelligence"), value: true, date: true },
  { calc: "yoyPercent", label: msg("Year-over-year change %"), group: msg("Time intelligence"), value: true, date: true },
  { calc: "ratio", label: msg("Ratio (divide)"), group: msg("Mathematical operations"), value: true, second: true },
  { calc: "difference", label: msg("Difference"), group: msg("Mathematical operations"), value: true, second: true },
  { calc: "percentDifference", label: msg("Percentage difference"), group: msg("Mathematical operations"), value: true, second: true },
  { calc: "sparkline", label: msg("Sparkline"), group: msg("Pictures in tables"), value: true, date: true, axis: true, color: true, picture: true },
  { calc: "progress", label: msg("Progress bar"), group: msg("Pictures in tables"), value: true, target: true, color: true, picture: true },
  { calc: "bullet", label: msg("Bar with a target mark"), group: msg("Pictures in tables"), value: true, target: true, color: true, picture: true },
  { calc: "trend", label: msg("Arrow: up or down on last year"), group: msg("Pictures in tables"), value: true, date: true, picture: true },
];

export interface FieldOption {
  /** The DAX reference: `[Measure]` or `'Table'[Column]`. */
  ref: string;
  label: string;
  short: string;
  kind: "measure" | "column";
  numeric: boolean;
  date: boolean;
  table: string;
}

export const quoteTable = (s: string) => (/^[A-Za-z_][A-Za-z0-9_]*$/.test(s) ? s : `'${s.replace(/'/g, "''")}'`);

/** Every measure and column as a DAX reference; date columns of a marked date table first. */
export function fieldOptions(model: Model): FieldOption[] {
  const out: FieldOption[] = [];
  for (const tb of withoutAutoDates(model).tables) {
    for (const m of tb.measures) out.push({ ref: `[${m.name}]`, label: m.name, short: m.name, kind: "measure", numeric: true, date: false, table: tb.name });
    for (const c of tb.columns) {
      const numeric = c.dataType === "Int64" || c.dataType === "Double" || c.dataType === "Decimal";
      const date = c.dataType === "Date" || c.dataType === "DateTime" || c.dataType === "DateTimeTz";
      out.push({ ref: `${quoteTable(tb.name)}[${c.name}]`, label: `${tb.name}[${c.name}]`, short: c.name, kind: "column", numeric, date, table: tb.name });
    }
  }
  const marked = new Set(model.tables.filter((t) => t.isDateTable).map((t) => t.name));
  return out.sort((a, b) => Number(b.date && marked.has(b.table)) - Number(a.date && marked.has(a.table)));
}

export interface Picks {
  value: string;
  second: string;
  column: string;
  table: string;
  date: string;
  category: string;
  text: string;
  weight: string;
  axis: string;
  /** "#RRGGBB" */
  color: string;
}

/** The column a line over `date` has a point for: its table's months of a year, or each date. */
export function axisFor(date: string, fields: FieldOption[]): string {
  const table = fields.find((f) => f.ref === date)?.table;
  return fields.find((f) => f.table === table && f.kind === "column" && /year.?month|month.?year/i.test(f.short))?.ref ?? date;
}

/** Text in a DAX string that starts an SVG of this size. `#` and `%` are written as %23 and
 * %25: it is an address. Only whole numbers go in: a decimal is written with a comma where
 * the computer's language has one, and SVG doesn't read that. */
const svg = (width: number, height: number, scale: number) => `data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='${width}' height='${height}' viewBox='0 0 ${width * scale} ${height * scale}'>`;
const TRACK = "fill='%23888888' fill-opacity='0.25'";

/** The measure a calculation makes: its name, DAX and format string. */
export function quickMeasure(calc: Calc, p: Picks, fields: FieldOption[]): { name: string; expression: string; format: string | null } {
  const f = (r: string) => fields.find((x) => x.ref === r);
  const label = (r: string) => f(r)?.short ?? r;
  // A column is summed; a measure is used as it is.
  const v = (r: string) => (f(r)?.kind === "column" ? `SUM ( ${r} )` : r);
  const V = v(p.value);
  const prior = `CALCULATE ( ${V}, SAMEPERIODLASTYEAR ( ${p.date} ) )`;
  const out = (name: string, expression: string, format: string | null = null) => ({ name: name.replace(/[[\]]/g, ""), expression, format });
  const pct = "0.0%";
  const ink = p.color.replace("#", "%23");
  switch (calc) {
    case "sum":
      return out(`Total ${label(p.value)}`, V);
    case "average":
      return out(`Average ${label(p.value)}`, f(p.value)?.kind === "column" ? `AVERAGE ( ${p.value} )` : V);
    case "countRows":
      return out(`${p.table} rows`, `COUNTROWS ( ${quoteTable(p.table)} )`);
    case "distinct":
      return out(`Distinct ${label(p.column)}`, `DISTINCTCOUNT ( ${p.column} )`);
    case "weightedAverage":
      return out(`${label(p.value)} weighted by ${label(p.weight)}`, `DIVIDE ( SUMX ( ${quoteTable(f(p.value)?.table ?? p.table)}, ${p.value} * ${p.weight} ), SUM ( ${p.weight} ) )`);
    case "averagePer":
      return out(`Average ${label(p.value)} per ${label(p.category)}`, `AVERAGEX ( VALUES ( ${p.category} ), ${V} )`);
    case "maxPer":
      return out(`Largest ${label(p.value)} per ${label(p.category)}`, `MAXX ( VALUES ( ${p.category} ), ${V} )`);
    case "minPer":
      return out(`Smallest ${label(p.value)} per ${label(p.category)}`, `MINX ( VALUES ( ${p.category} ), ${V} )`);
    case "shareOfTotal":
      return out(`${label(p.value)} % of total`, `DIVIDE ( ${V}, CALCULATE ( ${V}, ALLSELECTED ( ${p.category} ) ) )`, pct);
    case "runningTotal":
      return out(`${label(p.value)} running total in ${label(p.category)}`, `CALCULATE ( ${V}, FILTER ( ALLSELECTED ( ${p.category} ), ${p.category} <= MAX ( ${p.category} ) ) )`);
    case "filtered":
      return out(`${label(p.value)} for ${p.text}`, `CALCULATE ( ${V}, ${p.category} = "${p.text.replace(/"/g, '""')}" )`);
    case "ytd":
      return out(`${label(p.value)} YTD`, `TOTALYTD ( ${V}, ${p.date} )`);
    case "qtd":
      return out(`${label(p.value)} QTD`, `TOTALQTD ( ${V}, ${p.date} )`);
    case "mtd":
      return out(`${label(p.value)} MTD`, `TOTALMTD ( ${V}, ${p.date} )`);
    case "yoyChange":
      return out(`${label(p.value)} YoY`, `${V} - ${prior}`);
    case "yoyPercent":
      return out(`${label(p.value)} YoY %`, `VAR prior = ${prior} RETURN DIVIDE ( ${V} - prior, prior )`, pct);
    case "ratio":
      return out(`${label(p.value)} per ${label(p.second)}`, `DIVIDE ( ${V}, ${v(p.second)} )`);
    case "difference":
      return out(`${label(p.value)} - ${label(p.second)}`, `${V} - ${v(p.second)}`);
    case "percentDifference":
      return out(`${label(p.value)} vs ${label(p.second)} %`, `DIVIDE ( ${V} - ${v(p.second)}, ${v(p.second)} )`, pct);
    case "sparkline":
      return out(
        `${label(p.value)} sparkline`,
        `VAR Points = FILTER ( ADDCOLUMNS ( VALUES ( ${p.axis} ), "@When", CALCULATE ( MIN ( ${p.date} ) ), "@Value", CALCULATE ( ${V} ) ), NOT ISBLANK ( [@Value] ) )
VAR FromDate = MINX ( Points, [@When] )
VAR ToDate = MAXX ( Points, [@When] )
VAR Low = MINX ( Points, [@Value] )
VAR High = MAXX ( Points, [@Value] )
VAR Newest = MAXX ( FILTER ( Points, [@When] = ToDate ), [@Value] )
VAR LinePoints = CONCATENATEX ( Points, ( 30 + INT ( DIVIDE ( [@When] - FromDate, ToDate - FromDate, 1 ) * 940 ) ) & "," & ( 210 - INT ( DIVIDE ( [@Value] - Low, High - Low, 0.5 ) * 180 ) ), " ", [@When], ASC )
RETURN IF ( NOT ISEMPTY ( Points ), "${svg(100, 24, 10)}<polyline fill='none' stroke='${ink}' stroke-width='16' stroke-linejoin='round' stroke-linecap='round' points='" & LinePoints & "'/><circle r='26' fill='${ink}' cx='970' cy='" & ( 210 - INT ( DIVIDE ( Newest - Low, High - Low, 0.5 ) * 180 ) ) & "'/></svg>" )`,
      );
    case "progress":
      return out(
        `${label(p.value)} progress`,
        `VAR Reached = DIVIDE ( ${V}, ${v(p.second)} )
VAR Filled = INT ( MIN ( 1, MAX ( 0, Reached ) ) * 1000 )
RETURN IF ( NOT ISBLANK ( Reached ), "${svg(100, 24, 10)}<rect y='70' width='1000' height='100' rx='50' ${TRACK}/><rect y='70' width='" & Filled & "' height='100' rx='50' fill='${ink}'/></svg>" )`,
      );
    case "bullet":
      // The mark is at the same place in every row, so the rows compare.
      return out(
        `${label(p.value)} against ${label(p.second)}`,
        `VAR Reached = DIVIDE ( ${V}, ${v(p.second)} )
VAR Filled = INT ( MIN ( 1000, MAX ( 0, Reached * 800 ) ) )
RETURN IF ( NOT ISBLANK ( Reached ), "${svg(100, 24, 10)}<rect y='40' width='1000' height='160' ${TRACK}/><rect y='80' width='" & Filled & "' height='80' fill='${ink}'/><rect x='790' y='20' width='20' height='200' fill='%23888888'/></svg>" )`,
      );
    case "trend":
      // The shape says it too, not the colour alone.
      return out(
        `${label(p.value)} up or down`,
        `VAR PriorYear = ${prior}
VAR Change = ${V} - PriorYear
VAR Arrow = SWITCH ( TRUE (), Change > 0, "<path d='M12 4 L21 19 L3 19 Z' fill='%232E9E5B'/>", Change < 0, "<path d='M12 20 L21 5 L3 5 Z' fill='%23D64550'/>", "<rect x='4' y='10' width='16' height='4' fill='%23888888'/>" )
RETURN IF ( NOT ISBLANK ( PriorYear ) && NOT ISBLANK ( ${V} ), "${svg(24, 24, 1)}" & Arrow & "</svg>" )`,
      );
  }
}
