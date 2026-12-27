// Dragging a table's or matrix' column wider or narrower. The width is the column's own
// setting (`objects.columnFormats[…].width`, also in the format pane and in Power BI's
// files), changed once, when the drag ends. While it lasts, a style sheet of one rule
// moves the column: a table can have thousands of rows to draw again.
//
// Widths are the report's own pixels, so they don't depend on the zoom. A number's
// column can't be made narrower than its widest number (see `misreads`), and what is
// saved is the width it ended with.
import { type KeyboardEvent, type PointerEvent, useEffect, useRef } from "react";
import type { Projection } from "../../bridge/generated/Projection";
import type { Visual } from "../../bridge/generated/Visual";
import { msg, useT } from "../../i18n";
import { useApp } from "../../state/app";
import { editVisual } from "../../state/report";
import { cfKey } from "./conditional";
import { columnFormat } from "./tableStyle";

export const MIN_WIDTH = 24;
export const MAX_WIDTH = 2000;

const clamp = (w: number) => Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(w)));

/** A column that can be resized: where its cells are, and what its width is saved under. */
export interface Resizable {
  field: Projection;
  name: string;
  /** Its cells in a row of the body, as `:nth-child` counts them. */
  nth: string;
  /** Its values are never cut (`misreads`). */
  whole: boolean;
  /** Whether it has a width now, of its own or the table's. */
  sized: boolean;
}

/** Who may resize: a report that can be edited, on its page. */
export interface Resizing {
  page: string;
  /** The visual is selected: its columns' edges are reached with Tab. */
  selected: boolean;
}

/** The change in width for a pointer that moved `dx` screen pixels. */
export const dragged = (width: number, dx: number, scale: number, rtl: boolean) => clamp(width + ((rtl ? -1 : 1) * dx) / (scale || 1));

/** What a key does to the width of the focused column; null for keys that do nothing.
 * The steps are those of moving a visual. The arrows move the edge, which in a table
 * that reads right to left is on the left. */
export function keyWidth(key: string, shift: boolean, width: number, rtl: boolean): number | "fit" | null {
  if (key === "Enter" || key === "Home") return "fit";
  const way = key === "ArrowRight" ? 1 : key === "ArrowLeft" ? -1 : 0;
  return way ? clamp(width + way * (rtl ? -1 : 1) * (shift ? 8 : 1)) : null;
}

/** The visual with these widths (by `cfKey`), everything else as it was. */
export function withWidths(v: Visual, widths: Record<string, number>): Visual {
  const formats = { ...((v.objects?.columnFormats ?? {}) as Record<string, Record<string, unknown>>) };
  for (const [key, width] of Object.entries(widths)) formats[key] = { ...formats[key], width };
  return { ...v, objects: { ...v.objects, columnFormats: formats } };
}

/** Told to a table's box when a column starts and stops being resized (TableBox.tsx). */
export const RESIZING = "charted:resizing";

let marks = 0;

/** Widths on their way to the core, by table. A drag that starts meanwhile, of this column
 * or another, starts from these and not from the report's, which are still the old ones. */
const saving = new WeakMap<HTMLTableElement, { widths: Record<string, number>; done: Promise<unknown> }>();

/** One table being resized: the widths shown, as a style sheet. */
class Live {
  private readonly mark = `r${++marks}`;
  private readonly sheet = document.createElement("style");
  widths: Record<string, number> = {};

  constructor(
    readonly table: HTMLTableElement,
    readonly columns: Resizable[],
  ) {
    table.dataset.resizing = this.mark;
    document.head.append(this.sheet);
    table.dispatchEvent(new Event(RESIZING, { bubbles: true }));
  }

  private cells(i: number): { body: string; head: string } {
    const t = `table[data-resizing="${this.mark}"]`;
    const nth = this.columns[i]!.nth;
    return { body: `${t} > :is(tbody, tfoot) > tr > :nth-child(${nth})`, head: `${t} > thead > tr > [data-col="${i}"]` };
  }

  private auto = () => `table[data-resizing="${this.mark}"] { width: auto !important; min-width: 0 !important; }`;

  /** Where the headers of column `i` are: one for a table, one per member for a matrix. */
  headers = (i: number) => [...this.table.querySelectorAll<HTMLElement>(`thead [data-col="${i}"]`)];

  show(widths: Record<string, number>) {
    this.widths = widths;
    const rules = this.columns.map((c, i) => {
      const w = widths[cfKey(c.field)];
      if (w === undefined) return "";
      const { body, head } = this.cells(i);
      const set = (most: string) => `{ width: ${w}px !important; min-width: ${w}px !important; max-width: ${most} !important; box-sizing: border-box; overflow: hidden; text-overflow: ellipsis; }`;
      return `${head} ${set(`${w}px`)}\n${body} ${set(c.whole ? "none" : `${w}px`)}${c.whole ? `\n${body} { white-space: nowrap; }` : ""}`;
    });
    this.sheet.textContent = [this.auto(), ...rules].join("\n");
  }

  /** The width at which nothing in column `i` is cut. */
  natural(i: number): number {
    const { body, head } = this.cells(i);
    this.sheet.textContent = `${this.auto()}\n${head}, ${body} { width: auto !important; min-width: 0 !important; max-width: none !important; white-space: nowrap !important; }`;
    const w = Math.max(...this.headers(i).map((h) => h.getBoundingClientRect().width / scaleOf(h)));
    this.show(this.widths);
    return clamp(Math.ceil(w));
  }

  end() {
    this.sheet.remove();
    if (this.table.dataset.resizing === this.mark) delete this.table.dataset.resizing;
    this.table.dispatchEvent(new Event(RESIZING, { bubbles: true }));
  }
}

/** How much larger an element is on screen than in the report (the zoom). */
const scaleOf = (el: HTMLElement) => (el.offsetWidth ? el.getBoundingClientRect().width / el.offsetWidth : 1);

/** The edge of a column's header: drag it, double-click it to fit, or use the arrows. */
export function ColumnEdge({ visual, columns, index, resizing, first = true }: { visual: Visual; columns: Resizable[]; index: number; resizing: Resizing; first?: boolean }) {
  const { t } = useT();
  const ref = useRef<HTMLSpanElement>(null);
  const live = useRef<{ live: Live; from: number; x: number; scale: number; pointer: number | null } | null>(null);
  const idle = useRef(0);
  const column = columns[index]!;
  const key = cfKey(column.field);

  const header = () => ref.current!.parentElement as HTMLElement;
  const rtl = () => getComputedStyle(ref.current!).direction === "rtl";

  /** Starts a change. The first width given to a table without any stops it from filling
   * its box, so the other columns are given the widths they have: nothing else moves. */
  const begin = (pointer: PointerEvent | null) => {
    if (live.current) return live.current;
    const h = header();
    const l = new Live(h.closest("table")!, columns);
    const widths: Record<string, number> = { ...saving.get(l.table)?.widths };
    if (Object.keys(widths).length) l.show(widths);
    else if (!columns.some((c) => c.sized))
      columns.forEach((c, i) => {
        const w = l.headers(i).map((x) => x.offsetWidth);
        if (w.length) widths[cfKey(c.field)] = Math.max(1, Math.round(w.reduce((a, b) => a + b, 0) / w.length));
      });
    const from = h.offsetWidth;
    l.show({ ...widths, [key]: from });
    live.current = { live: l, from, x: pointer?.clientX ?? 0, scale: scaleOf(h), pointer: pointer?.pointerId ?? null };
    return live.current;
  };
  const set = (width: number) => {
    const s = live.current;
    if (s) s.live.show({ ...s.live.widths, [key]: width });
  };
  const cancel = () => {
    window.clearTimeout(idle.current);
    live.current?.live.end();
    live.current = null;
  };
  const finish = async () => {
    window.clearTimeout(idle.current);
    const s = live.current;
    if (!s) return;
    live.current = null;
    // As it was drawn: a number's column stops at its widest number.
    const width = clamp(header().offsetWidth);
    const table = s.live.table;
    if (width !== s.from) {
      const widths = { ...s.live.widths, [key]: width };
      const mine = { widths, done: useApp.getState().edit(msg("Resize column"), editVisual(resizing.page, visual.id, (v) => withWidths(v, widths))) };
      saving.set(table, mine);
      void mine.done.catch(() => {}).then(() => saving.get(table) === mine && saving.delete(table));
    }
    // Only when the core has answered, or the old width would show until then.
    await saving.get(table)?.done.catch(() => {});
    s.live.end();
  };
  const fit = () => {
    const s = begin(null);
    set(s.live.natural(index));
    return finish();
  };
  // Gone in the middle of a drag (another page): nothing is changed.
  useEffect(() => cancel, []);

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" && live.current) {
      e.preventDefault();
      e.stopPropagation();
      return cancel();
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const w = keyWidth(e.key, e.shiftKey, header().offsetWidth, rtl());
    if (w === null) return;
    // Not to the canvas, which would move the visual.
    e.preventDefault();
    e.stopPropagation();
    if (w === "fit") return void fit();
    begin(null);
    set(w);
    // One step to undo for a run of keys.
    window.clearTimeout(idle.current);
    idle.current = window.setTimeout(() => void finish(), 700);
  };

  return (
    <span
      ref={ref}
      className="col-edge"
      role="separator"
      aria-orientation="vertical"
      aria-label={t("Width of %1", column.name)}
      aria-valuenow={columnFormat(visual, column.field).width ?? undefined}
      aria-valuemin={MIN_WIDTH}
      aria-valuemax={MAX_WIDTH}
      title={t("Drag to resize, double-click to fit")}
      tabIndex={resizing.selected && first ? 0 : -1}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        e.preventDefault();
        cancel();
        ref.current!.focus({ preventScroll: true });
        ref.current!.setPointerCapture(e.pointerId);
        begin(e);
      }}
      onPointerMove={(e) => {
        const s = live.current;
        if (s && s.pointer === e.pointerId) set(dragged(s.from, e.clientX - s.x, s.scale, rtl()));
      }}
      onPointerUp={(e) => {
        if (live.current?.pointer === e.pointerId) void finish();
      }}
      onPointerCancel={cancel}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => {
        e.stopPropagation();
        void fit();
      }}
      onKeyDown={onKeyDown}
      onBlur={() => live.current?.pointer === null && void finish()}
    />
  );
}
