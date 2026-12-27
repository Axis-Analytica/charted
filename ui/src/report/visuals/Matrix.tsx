// The matrix: a row hierarchy (stepped, with subtotals) against the members of a column
// hierarchy, with totals. The core sends every level at once (`level:rows`,
// `level:columns`), so expanding and collapsing is instant. Rows start collapsed to the
// first level, as in Power BI, or as an imported report has them (`objects.expansion`,
// written by crates/tmdl/src/pbir/expansion.rs); Expand all and Collapse all are in the
// visual's menu.
import { columnPaths, opener, pathOf, type SavedExpansion, type View } from "./calc";
import { ChevronDown, ChevronRight } from "lucide-react";
import { type CSSProperties, useMemo } from "react";
import { create } from "zustand";
import type { Model } from "../../bridge/generated/Model";
import type { Visual } from "../../bridge/generated/Visual";
import { useLanguage, useT } from "../../i18n";
import { projectionName } from "../../state/report";
import type { VisualData } from "../data";
import { prop, visualDef } from "../registry";
import { CfContent, lookStyle } from "./CfCell";
import { fmt, numberAt, projectionFormat } from "./common";
import { CF_KINDS, type CfKind, type CellLook, cellLook, cfColumn, cfKey, columnFormatting, stats } from "./conditional";
import { columnFormat, columnStyle, columnText, misreads, tableLook, wholeStyle } from "./tableStyle";
import { CellPicture, isPicture, pictureSource } from "./pictures";
import { TableBox } from "./TableBox";
import { ColumnEdge, type Resizable, type Resizing } from "./columnWidths";
import { additive, cellIndex, type Interact } from "./interact";

/** Per matrix visual (view state, not saved). */
interface Expansion {
  views: Record<string, View>;
  toggle(visual: string, path: string): void;
  setAll(visual: string, open: boolean): void;
}

export const useExpansion = create<Expansion>()((set) => ({
  views: {},
  toggle: (visual, path) =>
    set((s) => {
      const view = s.views[visual] ?? { all: null, flipped: new Set<string>() };
      const flipped = new Set(view.flipped);
      if (!flipped.delete(path)) flipped.add(path);
      return { views: { ...s.views, [visual]: { ...view, flipped } } };
    }),
  setAll: (visual, all) => set((s) => ({ views: { ...s.views, [visual]: { all, flipped: new Set() } } })),
}));

interface Node {
  path: string;
  keys: (string | null)[];
  labels: string[];
  depth: number;
  /** Values by column member path ("" for the row total). */
  cells: Map<string, unknown[]>;
  children: Node[];
}

interface Shaped {
  root: Node;
  columns: { path: string; labels: string[] }[];
}

/** `extra` names more columns to read into each cell after the values (conditional formatting's
 * fields); `depth` is how many of the column fields show. */
export function shapeMatrix(visual: Visual, model: Model, data: VisualData, blank: string, locale: string, extra: string[] = [], depth = Infinity): Shaped {
  const rows = visual.roles.rows ?? [];
  const cols = (visual.roles.columns ?? []).slice(0, depth);
  const nValues = visual.roles.values?.length ?? 0;
  const rowFmt = rows.map((p) => projectionFormat(model, p));
  const colFmt = cols.map((p) => projectionFormat(model, p));
  const get = (name: string, r: number) => data.columns.get(name)?.get(r);
  const text = (v: unknown, f: (typeof rowFmt)[number]) => (v === null || v === undefined ? blank : fmt(v, f, locale));
  const keyAt = (name: string, r: number) => {
    const v = get(`key:${name}`, r);
    return v === null || v === undefined ? null : String(v);
  };

  // Rows of each level, in the order the core sent them (sorted within each level).
  const order: number[] = [];
  for (let r = 0; r < data.rows; r++) order.push(r);
  order.sort((a, b) => Number(get("level:rows", a)) - Number(get("level:rows", b)) || Number(get("level:columns", a)) - Number(get("level:columns", b)) || Number(get("order", a)) - Number(get("order", b)));

  const root: Node = { path: pathOf([]), keys: [], labels: [], depth: 0, cells: new Map(), children: [] };
  const nodes = new Map<string, Node>([[root.path, root]]);
  const columns: Shaped["columns"] = [];
  const seenCols = new Set<string>();
  for (const r of order) {
    const lr = Number(get("level:rows", r));
    const lc = Number(get("level:columns", r));
    const keys: (string | null)[] = [];
    const labels: string[] = [];
    for (let i = 0; i < lr; i++) {
      keys.push(keyAt(`rows:${i}`, r));
      labels.push(text(get(`rows:${i}`, r), rowFmt[i]!));
    }
    const path = pathOf(keys);
    let node = nodes.get(path);
    if (!node) {
      const parent = nodes.get(pathOf(keys.slice(0, -1)));
      if (!parent) continue;
      node = { path, keys, labels, depth: lr, cells: new Map(), children: [] };
      nodes.set(path, node);
      parent.children.push(node);
    }
    // Only the deepest column members shown (and the row total) become columns.
    if (lc !== 0 && lc !== cols.length) continue;
    const ckeys: (string | null)[] = [];
    const clabels: string[] = [];
    for (let i = 0; i < lc; i++) {
      ckeys.push(keyAt(`columns:${i}`, r));
      clabels.push(text(get(`columns:${i}`, r), colFmt[i]!));
    }
    const cpath = lc === 0 ? "" : pathOf(ckeys);
    if (lc !== 0 && lr === 0 && !seenCols.has(cpath)) {
      seenCols.add(cpath);
      columns.push({ path: cpath, labels: clabels });
    }
    const values: unknown[] = [];
    for (let v = 0; v < nValues; v++) values.push(get(`values:${v}`, r));
    for (const name of extra) values.push(get(name, r));
    node.cells.set(cpath, values);
  }
  // Columns only seen below the grand total (no values there) still need a place.
  if (cols.length && !columns.length) {
    for (const r of order) {
      if (Number(get("level:columns", r)) !== cols.length) continue;
      const ckeys = cols.map((_, i) => keyAt(`columns:${i}`, r));
      const cpath = pathOf(ckeys);
      if (seenCols.has(cpath)) continue;
      seenCols.add(cpath);
      columns.push({ path: cpath, labels: cols.map((_, i) => text(get(`columns:${i}`, r), colFmt[i]!)) });
    }
  }
  return { root, columns };
}

export function Matrix({ visual, model, data, interact, resizing }: { visual: Visual; model: Model; data: VisualData; interact: Interact; resizing?: Resizing }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const def = visualDef("matrix");
  const saved = visual.objects?.expansion as SavedExpansion | undefined;
  const view = useExpansion((s) => s.views[visual.id]);
  const isOpen = useMemo(() => opener(saved, view), [saved, view]);
  const toggle = useExpansion((s) => s.toggle);
  const rows = visual.roles.rows ?? [];
  const depth = view?.all ? Infinity : Math.max(1, Number(saved?.columns) || Infinity);
  const cols = (visual.roles.columns ?? []).slice(0, depth);
  const values = visual.roles.values ?? [];
  const vfmt = values.map((p) => projectionFormat(model, p));
  const pictures = values.map((p) => isPicture(model, p));
  const imageHeight = prop<number>(visual.objects, def, "grid", "imageHeight");
  // Conditional formatting's own fields come after the values in each cell.
  const cfs = useMemo(() => values.map((p) => columnFormatting(visual, p)), [values, visual]);
  const extra = useMemo(() => values.flatMap((p, v) => CF_KINDS.filter((k) => cfs[v]![k]?.field).map((k) => cfColumn(cfKey(p), k))), [values, cfs]);
  const shaped = useMemo(() => shapeMatrix(visual, model, data, t("(Blank)"), locale, extra, depth), [visual, model, data, t, locale, extra, depth]);
  const parts = tableLook(visual.objects, def);
  // One width for the columns that have none of their own.
  const width = prop<string>(visual.objects, def, "grid", "columns") === "fixed" ? prop<number>(visual.objects, def, "grid", "columnWidth") : undefined;
  const own = values.map((p) => ({ width, ...columnFormat(visual, p) }));
  const buttons = prop<boolean>(visual.objects, def, "rowHeaders", "buttons");
  const buttonColor = prop<string>(visual.objects, def, "rowHeaders", "buttonColor") || undefined;
  const buttonSize = prop<number>(visual.objects, def, "rowHeaders", "buttonSize");
  const style = own.map(columnStyle);
  // A number is never cut; a picture is drawn smaller.
  const uncut = (v: number) => misreads(vfmt[v]!) && !pictures[v];
  const whole = style.map((s, v) => (uncut(v) ? wholeStyle(s) : s));
  // The row headers are one column, as wide as their first field's.
  const headWidth = rows[0] ? columnFormat(visual, rows[0]).width : undefined;
  const head = columnStyle({ width: headWidth });
  const heads = rows.map((p) => (misreads(projectionFormat(model, p)) ? wholeStyle(head) : head));
  const sized = headWidth !== undefined || own.some((c) => c.width !== undefined);
  const banded = prop<boolean>(visual.objects, def, "grid", "banded");
  const rowTotals = prop<boolean>(visual.objects, def, "totals", "rows");
  const colTotals = prop<boolean>(visual.objects, def, "totals", "columns") && cols.length > 0;
  const showSub = prop<boolean>(visual.objects, def, "totals", "subtotals");

  // Visible rows: depth-first through expanded nodes.
  const visible: Node[] = [];
  const walk = (n: Node) => {
    for (const c of n.children) {
      visible.push(c);
      if (isOpen(c.path, c.depth)) walk(c);
    }
  };
  walk(shaped.root);
  const colPaths = columnPaths(shaped.columns, cols.length > 0, colTotals);
  const valueHeads = values.map((p) => projectionName(model, p, t));
  // The number a kind is based on in a cell, and the range over the cells shown (values
  // only, not totals, as Power BI applies it by default).
  const basedOn = (n: Node, cpath: string, v: number, k: CfKind): number | null => {
    const cells = n.cells.get(cpath);
    const cf = cfs[v]!;
    if (cf[k]?.field) {
      const name = cfColumn(cfKey(values[v]!), k);
      return numberAt({ get: (i: number) => cells?.[i] }, values.length + extra.indexOf(name));
    }
    return numberAt({ get: (i: number) => cells?.[i] }, v);
  };
  const shownRows = visible.filter((n) => !isOpen(n.path, n.depth) || !n.children.length);
  const leafCols = shaped.columns.length ? shaped.columns.map((c) => c.path) : [""];
  const ranges = values.map((_, v) => new Map(CF_KINDS.filter((k) => cfs[v]![k]).map((k) => [k, stats(shownRows.flatMap((n) => leafCols.map((cp) => basedOn(n, cp, v, k))))])));
  const look = (n: Node, cpath: string, v: number): CellLook | null => {
    const cf = cfs[v]!;
    if (!CF_KINDS.some((k) => cf[k]) || n.depth === 0 || cpath === "" && cols.length > 0) return null;
    return cellLook(cf, (k) => basedOn(n, cpath, v, k), (k) => ranges[v]?.get(k) ?? null);
  };
  const cell = (n: Node, cpath: string, v: number) => {
    const raw = n.cells.get(cpath)?.[v];
    if (raw === null || raw === undefined) return "";
    const src = pictures[v] ? pictureSource(raw) : null;
    return src ? <CellPicture src={src} alt={valueHeads[v]!} height={imageHeight} /> : columnText(raw, vfmt[v]!, own[v]!, locale);
  };
  const rowLabel = (n: Node) => {
    const field = rows[n.depth - 1];
    const src = field && isPicture(model, field) ? pictureSource(n.keys.at(-1)) : null;
    return src ? <CellPicture src={src} alt={projectionName(model, field!, t)} height={imageHeight} /> : n.labels.at(-1);
  };
  // Every member's column of a value has one width; the row headers come last.
  const columns: Resizable[] = [
    ...values.map((p, v) => ({ field: p, name: valueHeads[v]!, nth: `${values.length}n + ${v + 2}`, whole: uncut(v), sized: own[v]!.width !== undefined })),
    ...rows.slice(0, 1).map((p) => ({ field: p, name: rows.map((r) => projectionName(model, r, t)).join(" / "), nth: "1", whole: rows.some((r) => misreads(projectionFormat(model, r))), sized: headWidth !== undefined })),
  ];
  const edge = (i: number, first = true) => resizing && columns[i] && <ColumnEdge visual={visual} columns={columns} index={i} resizing={resizing} first={first} />;
  // With one value, the members' own headers are the columns' headers, and take the
  // width; a number or a date among them is not cut either.
  const single = cols.length > 0 && values.length === 1;
  const memberStyle = (level: number) => (!single || level < cols.length - 1 ? {} : misreads(projectionFormat(model, cols[level]!)) ? wholeStyle(sizeOnly(style[0]!)) : sizeOnly(style[0]!));
  const headerDepth = Math.max(1, cols.length) + (values.length > 1 || !cols.length ? 1 : 0);

  return (
    <TableBox className={`matrix-visual ${banded ? "is-banded" : ""} ${sized ? "is-sized" : ""}`} style={parts.box}>
      <table>
        <thead>
          {cols.length > 0 &&
            cols.map((_, level) => (
              <tr key={level}>
                {level === 0 && <th rowSpan={headerDepth} className="matrix-corner" data-col={values.length} style={{ ...head, ...parts.header }}>{rows.map((p) => projectionName(model, p, t)).join(" / ")}{edge(values.length)}</th>}
                {groupHeads(shaped.columns, level).map((g, i) => (
                  <th key={i} colSpan={g.span * Math.max(1, values.length)} className="is-num matrix-col-head" data-col={single && level === cols.length - 1 ? 0 : undefined} title={single && own[0]!.width !== undefined ? g.label : undefined} style={{ ...memberStyle(level), ...parts.header }}>
                    {g.label}
                    {single && level === cols.length - 1 && edge(0, i === 0)}
                  </th>
                ))}
                {colTotals && level === 0 && (
                  <th rowSpan={cols.length} colSpan={Math.max(1, values.length)} className="is-num matrix-col-head" data-col={single ? 0 : undefined} style={{ ...(single ? sizeOnly(style[0]!) : {}), ...parts.header, ...parts.columnTotal }}>
                    {t("Total")}
                    {single && edge(0, false)}
                  </th>
                )}
              </tr>
            ))}
          {(values.length > 1 || !cols.length) && (
            <tr>
              {!cols.length && <th className="matrix-corner" data-col={values.length} style={{ ...head, ...parts.header }}>{rows.map((p) => projectionName(model, p, t)).join(" / ")}{edge(values.length)}</th>}
              {colPaths.flatMap((cp, c) =>
                valueHeads.map((h, v) => (
                  <th key={`${cp}${v}`} data-col={v} className="is-num" style={{ ...style[v], color: undefined, background: undefined, ...parts.header }}>
                    {h}
                    {edge(v, c === 0)}
                  </th>
                )),
              )}
            </tr>
          )}
        </thead>
        <tbody>
          {visible.map((n, r) => {
            const hasKids = n.children.length > 0 && n.depth < rows.length;
            const expanded = n.children.length > 0 && isOpen(n.path, n.depth);
            const chosen = interact.chosen(n.keys);
            return (
              <tr
                key={n.path}
                onContextMenu={(e) => {
                  // A cell: its row's member and its column's. (The row's own header is below.)
                  const at = cellIndex(e) - 1;
                  if (!interact.menu || at < 0 || !values.length) return;
                  const cp = colPaths[Math.floor(at / values.length)];
                  const keys = cp ? (JSON.parse(cp) as (string | null)[]) : [];
                  interact.menu([...rows.slice(0, n.depth), ...cols.slice(0, keys.length)], [...n.keys, ...keys], { x: e.clientX, y: e.clientY }, values[at % values.length]);
                }}
                className={`${expanded && showSub ? "is-subtotal" : ""} ${chosen === false ? "is-dim" : ""} ${chosen ? "is-chosen" : ""}`}>
                <th
                  scope="row"
                  className="matrix-row-head"
                  style={{ ...heads[n.depth - 1], background: parts.cell(r).background, color: parts.cell(r).color, ...parts.rowHeader, ...(expanded && showSub ? parts.subtotal : {}), paddingInlineStart: 8 + (n.depth - 1) * parts.indent }}
                  onClick={(e) => interact.choose(rows.slice(0, n.depth), n.keys, additive(e))}
                  onContextMenu={(e) => {
                    if (!interact.menu) return;
                    e.preventDefault();
                    interact.menu(rows.slice(0, n.depth), n.keys, { x: e.clientX, y: e.clientY });
                  }}
                >
                  {hasKids && buttons ? (
                    <button
                      type="button"
                      className="matrix-toggle"
                      style={{ color: buttonColor }}
                      aria-label={expanded ? t("Collapse %1", n.labels.at(-1) ?? "") : t("Expand %1", n.labels.at(-1) ?? "")}
                      aria-expanded={!!expanded}
                      onClick={(e) => {
                        e.stopPropagation();
                        toggle(visual.id, n.path);
                      }}
                    >
                      {expanded ? <ChevronDown size={buttonSize} /> : <ChevronRight size={buttonSize} />}
                    </button>
                  ) : (
                    <span className="matrix-toggle-space" />
                  )}
                  {rowLabel(n)}
                </th>
                {colPaths.flatMap((cp) =>
                  values.map((_, v) => {
                    const lk = expanded ? null : look(n, cp, v);
                    return (
                      <td key={`${cp}${v}`} className={`is-num tabular ${lk?.bar ? "has-bar" : ""}`} style={{ ...parts.cell(r), ...whole[v], ...(cp === "" && cols.length ? parts.columnTotal : {}), ...(expanded && showSub ? parts.subtotal : {}), ...lookStyle(lk) }}>
                        <CfContent look={lk}>{expanded && !showSub ? "" : cell(n, cp, v)}</CfContent>
                      </td>
                    );
                  }),
                )}
              </tr>
            );
          })}
        </tbody>
        {rowTotals && values.length > 0 && (
          <tfoot>
            <tr>
              <th scope="row" className="matrix-row-head" style={{ ...head, ...parts.total }}>
                {t("Total")}
              </th>
              {colPaths.flatMap((cp) =>
                values.map((_, v) => (
                  <td key={`${cp}${v}`} className="is-num tabular" style={{ ...whole[v], color: undefined, background: undefined, ...parts.total }}>
                    {cell(shaped.root, cp, v)}
                  </td>
                )),
              )}
            </tr>
          </tfoot>
        )}
      </table>
    </TableBox>
  );
}

/** Only what of a column's style is its width. */
function sizeOnly({ width, minWidth, maxWidth, overflow, textOverflow, boxSizing }: CSSProperties): CSSProperties {
  return width === undefined ? {} : { width, minWidth, maxWidth, overflow, textOverflow, boxSizing };
}

/** Column header cells at one level of the column hierarchy: runs of members that
 * share their labels down to that level. */
function groupHeads(columns: { labels: string[] }[], level: number): { label: string; span: number }[] {
  const out: { label: string; span: number; prefix: string }[] = [];
  for (const c of columns) {
    const prefix = JSON.stringify(c.labels.slice(0, level + 1));
    const last = out.at(-1);
    if (last && last.prefix === prefix) last.span += 1;
    else out.push({ label: c.labels[level] ?? "", span: 1, prefix });
  }
  return out;
}
