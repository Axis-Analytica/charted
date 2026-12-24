// Pictures in the cells of tables and matrices: a field with the data category "Image
// URL" whose value holds the picture itself (`data:image/…`, as measures that write SVG
// do). A picture is only ever the source of an <img>, where a browser runs no script and
// loads nothing from inside it, and never markup of the page. One at a web address isn't
// fetched: its address shows as text.
import type { Model } from "../../bridge/generated/Model";
import type { Projection } from "../../bridge/generated/Projection";

/** A measure's data category, as `Measure::data_category` in the core reads it. */
export function measureCategory(m: { extras?: Record<string, unknown> } | undefined): string | null {
  const c = (m?.extras?.powerbi as Record<string, unknown> | undefined)?.dataCategory;
  return typeof c === "string" && c ? c : null;
}

/** Whether a field's values are pictures. */
export function isPicture(model: Model, p: Projection): boolean {
  const f = p.field;
  const table = model.tables.find((t) => t.id === f.table);
  if (f.kind === "measure") return measureCategory(table?.measures.find((m) => m.id === f.measure)) === "ImageUrl";
  return (!p.aggregation || p.aggregation === "min" || p.aggregation === "max") && table?.columns.find((c) => c.id === f.column)?.dataCategory === "ImageUrl";
}

/** The largest picture drawn, in characters. */
const LARGEST = 7_000_000;

/** What an <img> shows a value from, or null when the value doesn't hold a picture. */
export function pictureSource(v: unknown): string | null {
  if (typeof v !== "string" || v.length > LARGEST) return null;
  const m = /^\s*data:image\/(png|jpe?g|gif|webp|bmp|svg\+xml)((?:;[\w=-]+)*),/i.exec(v);
  if (!m) return null;
  const type = m[1]!.toLowerCase();
  const body = v.slice(m[0].length);
  if (/;base64$/i.test(m[2]!)) return `data:image/${type};base64,${body.replace(/\s+/g, "")}`;
  if (type !== "svg+xml") return null;
  // Written into the address as it is, an SVG's `#` would end it.
  const text = body.replace(/(?:%[\da-f]{2})+/gi, (x) => {
    try {
      return decodeURIComponent(x);
    } catch {
      return x;
    }
  });
  try {
    return `data:image/svg+xml,${encodeURIComponent(text)}`;
  } catch {
    // Half a character: not text.
    return null;
  }
}

export function CellPicture({ src, alt, height }: { src: string; alt: string; height: number }) {
  return <img className="cell-picture" src={src} alt={alt} style={{ height }} decoding="async" draggable={false} />;
}
