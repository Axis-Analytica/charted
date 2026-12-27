// The box a table or matrix scrolls in, with a scroll bar only where there is something to
// scroll to (tableFit.ts says when). Nothing is measured twice for a table that fits.
import { type CSSProperties, type ReactNode, useEffect, useLayoutEffect, useRef } from "react";
import { RESIZING } from "./columnWidths";
import { type Fit, fitTable, MARGIN } from "./tableFit";

const PADS = { top: "--fit-top", end: "--fit-end", bottom: "--fit-bottom", start: "--fit-start" } as const;

function draw(box: HTMLElement, fit: Fit | null, who?: Tight) {
  // Said outright: two bars that only need each other stay once they are there.
  box.style.overflowX = fit && !fit.across ? "hidden" : "";
  box.style.overflowY = fit && !fit.down ? "hidden" : "";
  for (const side of Object.keys(PADS) as (keyof typeof PADS)[]) {
    if (fit && fit[side] !== MARGIN[side]) box.style.setProperty(PADS[side], `${fit[side]}px`);
    else box.style.removeProperty(PADS[side]);
  }
  squeeze(box, fit?.width, who);
  flatten(box, fit?.give);
}
/** Which columns give: the last one, so that the others stay in line with what is above and
 * below the table, or all of them when it hasn't enough. */
type Tight = "last" | "all";
function squeeze(box: HTMLElement, width?: number, who: Tight = "last") {
  if (width === undefined) {
    box.style.removeProperty("--fit-width");
    delete box.dataset.tight;
  } else {
    box.style.setProperty("--fit-width", `${width}px`);
    box.dataset.tight = who;
  }
}
const flatten = (box: HTMLElement, by?: number) => (by ? box.style.setProperty("--row-give", `${by}px`) : box.style.removeProperty("--row-give"));

function plain(box: HTMLElement, table: HTMLTableElement) {
  draw(box, null);
  table.style.minWidth = "";
}

/** Fits the table into its box anew, if the plain margins don't do. */
function fit(box: HTMLElement, table: HTMLTableElement) {
  plain(box, table);
  if (!box.offsetWidth || (box.scrollWidth <= box.clientWidth && box.scrollHeight <= box.clientHeight)) return;
  const size = () => ({ width: table.offsetWidth, height: table.offsetHeight });
  const cell = table.querySelector("tbody td");
  const sized = box.classList.contains("is-sized");
  const css = getComputedStyle(box);
  const across = box.offsetWidth - parseFloat(css.borderLeftWidth) - parseFloat(css.borderRightWidth);
  const down = box.offsetHeight - parseFloat(css.borderTopWidth) - parseFloat(css.borderBottomWidth);
  let who: Tight = "last";
  const found = fitTable({
    box: { width: across, height: down },
    table: size(),
    bar: Math.max(across - box.clientWidth, down - box.clientHeight),
    sized,
    rows: (table.tBodies[0]?.rows.length ?? 0) + (table.tFoot?.rows.length ?? 0),
    rowPad: cell ? parseFloat(getComputedStyle(cell).paddingTop) : 0,
    squeeze: (width) => {
      squeeze(box, width, (who = "last"));
      if (table.offsetWidth > width) squeeze(box, width, (who = "all"));
      return size();
    },
    flatten: (by) => (flatten(box, by), table.offsetHeight),
  });
  draw(box, found, who);
  // It fills its box as it is. WebKit keeps the width it had beside a bar that is gone
  // unless something about the table itself changes.
  if (!sized) table.style.minWidth = "100%";
}

export function TableBox({ className, style, children }: { className: string; style?: CSSProperties; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const done = useRef("");
  const run = useRef((_always: boolean) => {});
  run.current = (always) => {
    const box = ref.current;
    const table = box?.querySelector("table");
    if (!box || !table) return;
    // While a column is dragged, all of them have the widths they are given.
    if (table.dataset.resizing) {
      plain(box, table);
      done.current = "";
      return;
    }
    const sizes = () => [box.offsetWidth, box.offsetHeight, table.offsetWidth, table.offsetHeight].join();
    if (!always && sizes() === done.current) return;
    fit(box, table);
    done.current = sizes();
  };
  useLayoutEffect(() => run.current(true));
  useEffect(() => {
    const box = ref.current!;
    const ro = new ResizeObserver(() => run.current(false));
    ro.observe(box);
    ro.observe(box.querySelector("table")!);
    const resized = () => run.current(true);
    box.addEventListener(RESIZING, resized);
    return () => {
      ro.disconnect();
      box.removeEventListener(RESIZING, resized);
    };
  }, []);
  return (
    <div ref={ref} className={`table-visual ${className}`} style={style}>
      {children}
    </div>
  );
}
