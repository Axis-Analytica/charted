import { ArrowDown, ArrowUp } from "lucide-react";
import type { Model } from "../../bridge/generated/Model";
import type { Visual } from "../../bridge/generated/Visual";
import { useLanguage, useT } from "../../i18n";
import { isGrouping, projectionName } from "../../state/report";
import { keysOf, type VisualData } from "../data";
import { prop, visualDef } from "../registry";
import { CfContent, lookStyle } from "./CfCell";
import { numberAt, projectionFormat } from "./common";
import { CF_KINDS, type CfKind, cellLook, cfColumn, cfKey, columnFormatting, stats } from "./conditional";
import { columnFormat, columnStyle, columnText, misreads, tableLook, wholeStyle } from "./tableStyle";
import { CellPicture, isPicture, pictureSource } from "./pictures";
import { ColumnEdge, type Resizable, type Resizing } from "./columnWidths";
import { TableBox } from "./TableBox";
import { additive, cellIndex, type Interact, noInteract } from "./interact";

export function TableVisual({ visual, model, data, onSort, interact = noInteract, resizing }: { visual: Visual; model: Model; data: VisualData; onSort(index: number): void; interact?: Interact; resizing?: Resizing }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const def = visualDef("table");
  const cols = visual.roles.columns ?? [];
  const formats = cols.map((p) => projectionFormat(model, p));
  const vectors = cols.map((_, i) => data.columns.get(`columns:${i}`));
  const pictures = cols.map((p) => isPicture(model, p));
  const imageHeight = prop<number>(visual.objects, def, "grid", "imageHeight");
  const content = (v: unknown, i: number) => {
    const src = pictures[i] ? pictureSource(v) : null;
    return src ? <CellPicture src={src} alt={projectionName(model, cols[i]!, t)} height={imageHeight} /> : columnText(v, formats[i]!, own[i]!, locale);
  };
  const numeric = formats.map((f, i) => !pictures[i] && (f.type === "Int64" || f.type === "Double" || f.type === "Decimal"));
  const look = tableLook(visual.objects, def);
  const own = cols.map((p) => columnFormat(visual, p));
  const style = own.map(columnStyle);
  // A number is never cut; a picture is drawn smaller.
  const uncut = (i: number) => misreads(formats[i]!) && !pictures[i];
  const cells = style.map((s, i) => (uncut(i) ? wholeStyle(s) : s));
  // A column with a width of its own keeps it: the table is as wide as its columns.
  const sized = own.some((c) => c.width !== undefined);
  const columns: Resizable[] = cols.map((p, i) => ({ field: p, name: projectionName(model, p, t), nth: String(i + 1), whole: uncut(i), sized: own[i]!.width !== undefined }));
  const banded = prop<boolean>(visual.objects, def, "grid", "banded");
  const totals = prop<boolean>(visual.objects, def, "totals", "show") && data.totals && cols.some((p) => !isGrouping(p));
  const rows = Math.min(data.rows, 5000);
  // A row is chosen by the values of its grouping columns.
  const groups = cols.map((p, i) => ({ p, i })).filter((g) => isGrouping(g.p));
  const keys = groups.map((g) => keysOf(data, `columns:${g.i}`));
  const tupleAt = (r: number) => keys.map((k) => k[r] ?? null);
  // Conditional formatting: per column, the numbers each kind is based on and their range.
  const formatting = cols.map((p, i) => {
    const cf = columnFormatting(visual, p);
    const kinds = CF_KINDS.filter((k) => cf[k]);
    if (!kinds.length) return null;
    const vecs = new Map(kinds.map((k) => [k, cf[k]!.field ? data.columns.get(cfColumn(cfKey(p), k)) : vectors[i]]));
    const ranges = new Map(kinds.map((k) => [k, stats(Array.from({ length: rows }, (_, r) => numberAt(vecs.get(k), r)))]));
    return { cf, at: (r: number) => cellLook(cf, (k: CfKind) => numberAt(vecs.get(k), r), (k: CfKind) => ranges.get(k) ?? null) };
  });
  return (
    <TableBox className={`${banded ? "is-banded" : ""} ${sized ? "is-sized" : ""}`} style={look.box}>
      <table>
        <thead>
          <tr>
            {cols.map((p, i) => {
              const sorted = visual.sort?.role === "columns" && visual.sort.index === i ? visual.sort : null;
              return (
                <th key={i} data-col={i} className={numeric[i] ? "is-num" : ""} style={{ ...style[i], color: undefined, background: undefined, ...look.header }} aria-sort={sorted ? (sorted.descending ? "descending" : "ascending") : "none"}>
                  <button type="button" style={{ justifyContent: { left: "flex-start", center: "center", right: "flex-end" }[String(look.header.textAlign ?? own[i]!.align)] }} onClick={() => onSort(i)}>
                    {projectionName(model, p, t)}
                    {sorted && (sorted.descending ? <ArrowDown size={11} /> : <ArrowUp size={11} />)}
                  </button>
                  {resizing && <ColumnEdge visual={visual} columns={columns} index={i} resizing={resizing} />}
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: rows }, (_, r) => {
            const chosen = groups.length ? interact.chosen(tupleAt(r)) : null;
            return (
              <tr
                key={r}
                className={chosen === false ? "is-dim" : chosen ? "is-chosen" : ""}
                onClick={(e) =>
                  groups.length &&
                  interact.choose(
                    groups.map((g) => g.p),
                    tupleAt(r),
                    additive(e),
                  )
                }
                onContextMenu={(e) => {
                  if (!groups.length || !interact.menu) return;
                  e.preventDefault();
                  interact.menu(
                    groups.map((g) => g.p),
                    tupleAt(r),
                    { x: e.clientX, y: e.clientY },
                    cols.filter((p) => !isGrouping(p)).find((p) => p === cols[cellIndex(e)]),
                  );
                }}
              >
                {cols.map((_, i) => {
                  const cf = formatting[i]?.at(r) ?? null;
                  return (
                    <td key={i} className={`${numeric[i] ? "is-num tabular" : ""} ${cf?.bar ? "has-bar" : ""}`} style={{ ...look.cell(r), ...cells[i], ...lookStyle(cf) }}>
                      <CfContent look={cf}>{content(vectors[i]?.get(r), i)}</CfContent>
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
        {totals && (
          <tfoot>
            <tr>
              {cols.map((p, i) => (
                <td key={i} className={numeric[i] ? "is-num tabular" : ""} style={{ ...cells[i], color: undefined, background: undefined, ...look.total }}>
                  {i === 0 && isGrouping(p) ? t("Total") : isGrouping(p) ? "" : content(data.totals?.get(`columns:${i}`), i)}
                </td>
              ))}
            </tr>
          </tfoot>
        )}
      </table>
    </TableBox>
  );
}
