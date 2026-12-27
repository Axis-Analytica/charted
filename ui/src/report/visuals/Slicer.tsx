// The slicer: a field's values to choose from, which filters the other visuals on the
// page (as its interactions say). Styles: a list, a dropdown, a range between two
// values (numbers and dates), or a relative date ("last 3 months"). The choice is
// saved with the report and is one undoable step. The list and the dropdown draw only
// the rows in view (windowing.ts), since a field can have thousands of values.
import { fontStack } from "../../design/fontNames";
import { ChevronDown, Eraser, Search } from "lucide-react";
import { useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { DateUnit } from "../../bridge/generated/DateUnit";
import type { FilterKind } from "../../bridge/generated/FilterKind";
import type { Model } from "../../bridge/generated/Model";
import type { Page } from "../../bridge/generated/Page";
import type { RelativePeriod } from "../../bridge/generated/RelativePeriod";
import type { Visual } from "../../bridge/generated/Visual";
import { useLanguage, useT } from "../../i18n";
import { useApp } from "../../state/app";
import { columnOf, editVisual, projectionName } from "../../state/report";
import { SLICER_LIMIT, useSlicerSearch } from "../../state/slicersearch";
import { keysOf, type VisualData } from "../data";
import { isPlain, ShotContext } from "../plainShot";
import { prop, visualDef } from "../registry";
import { PERIODS, relativeLabel, UNITS } from "../relative";
import { fmt, projectionFormat } from "./common";
import { OVERSCAN, pageRows, rangeBetween, rowWindow, scrollToRow, useScrollWindow } from "./windowing";
import { SearchInput } from "../../kit/misc";

/** No selection: one shared array, so hooks keyed on it stay quiet. */
const NONE: (string | null)[] = [];
/** A row's height until the first one is measured (the style sheet's minimum). */
const ROW_HEIGHT = 24;

/** The most values drawn as tiles, which are all drawn at once. */
const MOST_TILES = 200;

function setSelection(page: Page, visual: Visual, selection: FilterKind | null, label = "Slicer selection") {
  return useApp.getState().edit(label, editVisual(page.id, visual.id, (v) => ({ ...v, selection })));
}

export function Slicer({ visual, page, model, data }: { visual: Visual; page: Page; model: Model; data: VisualData | null }) {
  const { t } = useT();
  const def = visualDef("slicer");
  const field = visual.roles.field?.[0];
  const style = prop<string>(visual.objects, def, "slicer", "style");
  const showHeader = prop<boolean>(visual.objects, def, "header", "show");
  const headerText = prop<string>(visual.objects, def, "header", "text");
  const headerSize = prop<number>(visual.objects, def, "header", "fontSize");
  // With the visual's own title on as well, the header would repeat the name ("Store
  // Store"), so it keeps only its button, unless it was given text of its own.
  const titled = prop<boolean>(visual.objects, def, "title", "show");
  const name = field ? projectionName(model, field, t) : "";
  const own = visual.objects?.title?.text;
  const titleText = (typeof own === "string" && own.trim()) || name;
  const label = titled ? (headerText && headerText !== titleText ? headerText : "") : headerText || name;
  // A list too short to show any values (a slicer in a row of filters) drops down.
  const cramped = visual.position.height < (showHeader ? 120 : 96);
  const sel = visual.selection ?? null;
  const active = !!sel && sel.kind !== "all";
  if (!field) return null;
  return (
    <div className={`slicer ${visual.position.height >= 104 ? "is-tall" : ""}`} data-style={style} style={slicerText(visual, def)}>
      {showHeader && (label || active) && (
        <div className="slicer-head" style={{ background: prop<string>(visual.objects, def, "header", "background") || undefined }}>
          <span className="slicer-title" style={{ fontSize: headerSize, color: prop<string>(visual.objects, def, "header", "color") || undefined, fontFamily: fontStack(prop<string>(visual.objects, def, "header", "fontFamily")) }}>{label}</span>
          {active && (
            <button type="button" className="slicer-clear" aria-label={t("Clear selections")} title={t("Clear selections")} onClick={() => setSelection(page, visual, null, "Clear slicer")}>
              <Eraser size={13} />
            </button>
          )}
        </div>
      )}
      {style === "between" ? (
        <RangeSlicer visual={visual} page={page} model={model} data={data} />
      ) : style === "relative" ? (
        <RelativeSlicer visual={visual} page={page} />
      ) : (
        <ListSlicer visual={visual} page={page} model={model} data={data} dropdown={style === "dropdown" || (cramped && style !== "tiles")} tiles={style === "tiles"} />
      )}
    </div>
  );
}

/** The look of the values, whatever the style: variables the style sheet reads. */
function slicerText(visual: Visual, def: ReturnType<typeof visualDef>): React.CSSProperties {
  const p = (name: string) => prop<unknown>(visual.objects, def, "items", name);
  const out: React.CSSProperties & Record<`--${string}`, string> = { fontSize: Number(p("fontSize")), fontFamily: fontStack(p("fontFamily") as string) };
  if (p("color")) out["--slicer-fg"] = String(p("color"));
  if (p("background")) out["--slicer-bg"] = String(p("background"));
  return out;
}

function ListSlicer({ visual, page, model, data, dropdown, tiles }: { visual: Visual; page: Page; model: Model; data: VisualData | null; dropdown: boolean; tiles: boolean }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const def = visualDef("slicer");
  const field = visual.roles.field![0]!;
  const f = projectionFormat(model, field);
  const multi = prop<boolean>(visual.objects, def, "selection", "multi");
  // Tiles are the values and nothing else.
  const selectAll = !tiles && prop<boolean>(visual.objects, def, "selection", "selectAll");
  const searchable = !tiles && prop<boolean>(visual.objects, def, "selection", "search");
  // A value chosen when there was other data is still the choice, but not for an agent
  // that may only see made-up rows.
  const plain = isPlain(useContext(ShotContext));
  const [search, setSearch] = useState("");
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const items = useMemo(() => {
    if (!data) return [];
    const keys = keysOf(data, "field:0");
    const vals = data.columns.get("field:0");
    return keys.map((key, r) => {
      const raw = vals?.get(r);
      return { key, label: raw === null || raw === undefined ? t("(Blank)") : fmt(raw, f, locale) };
    });
  }, [data, f, locale, t]);
  const chosen = visual.selection?.kind === "basic" && !visual.selection.exclude ? visual.selection.values : NONE;
  // A set, not a scan of the selection per row: with thousands chosen the scan made
  // every redraw quadratic.
  const chosenSet = useMemo(() => new Set(chosen), [chosen]);
  const isChosen = (k: string | null) => chosenSet.has(k);
  const q = search.trim();
  // A field with more values than the slicer lists is searched in the core.
  const coreSearch = useSlicerSearch((s) => s.byVisual[visual.id] ?? "");
  const [truncated, setTruncated] = useState(false);
  useEffect(() => {
    if (data && !coreSearch) setTruncated(data.rows >= SLICER_LIMIT);
  }, [data, coreSearch]);
  useEffect(() => {
    const set = useSlicerSearch.getState().set;
    if (!truncated) return set(visual.id, "");
    const id = window.setTimeout(() => set(visual.id, q), 150);
    return () => window.clearTimeout(id);
  }, [q, truncated, visual.id]);
  useEffect(() => () => useSlicerSearch.getState().set(visual.id, ""), [visual.id]);
  const local = q && !(truncated && coreSearch) ? q.toLowerCase() : "";
  const shown = useMemo(() => (local ? items.filter((i) => i.label.toLowerCase().includes(local)) : items), [items, local]);
  const allShown = useMemo(() => shown.length > 0 && shown.every((i) => chosenSet.has(i.key)), [shown, chosenSet]);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", close, true);
    return () => window.removeEventListener("mousedown", close, true);
  }, [open]);

  const select = (next: (string | null)[]) => setSelection(page, visual, next.length ? { kind: "basic", values: next, exclude: false } : null);
  const pick = (key: string | null, add: boolean) => {
    if (multi || add) select(isChosen(key) ? chosen.filter((c) => c !== key) : [...chosen, key]);
    else select(chosen.length === 1 && isChosen(key) ? [] : [key]);
  };
  /** Adds the rows from the last one picked to `to` (Shift+click, Shift+Space). */
  const pickRange = (to: number) => {
    const [lo, hi] = rangeBetween(Math.min(anchor.current, shown.length - 1), to);
    select([...chosen, ...shown.slice(lo, hi + 1).map((i) => i.key).filter((k) => !isChosen(k))]);
  };

  // Only the rows in view are drawn: a field can have thousands of values, and drawing
  // them all took seconds. The rows are all one height, measured from the first drawn.
  const { el: listEl, ref: listRef, scrollTop, viewport, onScroll } = useScrollWindow<HTMLDivElement>();
  const [rowHeight, setRowHeight] = useState(ROW_HEIGHT);
  const header = selectAll && (!q || shown.length > 0);
  const offset = header ? rowHeight : 0;
  const win = tiles ? { start: 0, end: Math.min(shown.length, MOST_TILES), before: 0, after: 0 } : rowWindow(shown.length, rowHeight, scrollTop, viewport, OVERSCAN, offset);
  useLayoutEffect(() => {
    const h = listEl.current?.querySelector<HTMLElement>("[role=option]")?.offsetHeight;
    if (h && h !== rowHeight) setRowHeight(h);
  });
  // The row the keyboard is on, and the row a Shift range starts from.
  const [activeRow, setActiveRow] = useState(0);
  const anchor = useRef(0);
  const active = Math.max(0, Math.min(activeRow, shown.length - 1));
  const optionId = (r: number) => `slicer-${visual.id}-${r}`;
  const moveTo = (r: number) => {
    const next = Math.max(0, Math.min(r, shown.length - 1));
    setActiveRow(next);
    const el = listEl.current;
    if (el) el.scrollTop = scrollToRow(next, rowHeight, el.scrollTop, el.clientHeight, offset);
  };
  const onListKey = (e: React.KeyboardEvent<HTMLDivElement>) => {
    // Keys on the "Select all" box are its own, and modified arrows are shortcuts.
    if (e.target !== e.currentTarget || e.altKey || !shown.length) return;
    const step = pageRows(rowHeight, e.currentTarget.clientHeight);
    const to = { ArrowDown: active + 1, ArrowUp: active - 1, Home: 0, End: shown.length - 1, PageDown: active + step, PageUp: active - step }[e.key];
    if (to !== undefined) {
      if (e.ctrlKey || e.metaKey) return;
      moveTo(to);
    } else if (e.key === " " || e.key === "Enter") {
      if (e.shiftKey) pickRange(active);
      else {
        anchor.current = active;
        pick(shown[active]!.key, e.ctrlKey || e.metaKey);
      }
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const list = (
    // data-search-pending: the core hasn't answered this search yet, so the values shown
    // are only those among the first SLICER_LIMIT. data-count and data-chosen: how many
    // values are listed and chosen, drawn or not.
    <div
      ref={listRef}
      className="slicer-list"
      role="listbox"
      tabIndex={0}
      aria-multiselectable={multi}
      aria-label={projectionName(model, field, t)}
      aria-activedescendant={shown.length && active >= win.start && active < win.end ? optionId(active) : undefined}
      data-search-pending={q && truncated && coreSearch !== q ? "" : undefined}
      data-count={shown.length}
      data-chosen={chosen.length}
      onScroll={onScroll}
      onKeyDown={onListKey}
    >
      {selectAll && !q && (
        <label className="slicer-item">
          <input type="checkbox" checked={chosen.length === 0} onChange={() => setSelection(page, visual, null, "Clear slicer")} />
          <span>{t("Select all")}</span>
        </label>
      )}
      {selectAll && q && shown.length > 0 && (
        // While searching, "Select all" means the values found; the rest of the
        // selection stays.
        <label className="slicer-item">
          <input
            type="checkbox"
            checked={allShown}
            onChange={() => {
              const found = new Set(shown.map((i) => i.key));
              select(allShown ? chosen.filter((c) => !found.has(c)) : [...chosen, ...shown.map((i) => i.key).filter((k) => !isChosen(k))]);
            }}
          />
          <span>{t("Select all results")}</span>
        </label>
      )}
      {shown.length > 0 && (
        <div className="slicer-rows" role="presentation" style={{ paddingTop: win.before, paddingBottom: win.after }}>
          {shown.slice(win.start, win.end).map((i, n) => {
            const r = win.start + n;
            return (
              <label
                key={String(i.key)}
                id={optionId(r)}
                className={`slicer-item ${isChosen(i.key) ? "is-on" : ""} ${r === active ? "is-active" : ""}`}
                role="option"
                aria-selected={isChosen(i.key)}
                aria-setsize={shown.length}
                aria-posinset={r + 1}
                onClick={(e) => {
                  e.preventDefault();
                  setActiveRow(r);
                  if (e.shiftKey) return pickRange(r);
                  anchor.current = r;
                  pick(i.key, e.ctrlKey || e.metaKey);
                }}
              >
                <input type="checkbox" checked={isChosen(i.key)} readOnly tabIndex={-1} />
                <span>{i.label}</span>
              </label>
            );
          })}
        </div>
      )}
      {data && !shown.length && <div className="slicer-empty">{t("No values")}</div>}
    </div>
  );
  const searchBox = searchable && (
    <div className="slicer-search">
      <Search size={12} />
      <SearchInput
        value={search}
        placeholder={t("Search")}
        aria-label={t("Search %1", projectionName(model, field, t))}
        onChange={(e) => setSearch(e.target.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Escape") setSearch("");
        }}
      />
    </div>
  );

  if (!dropdown)
    return (
      <>
        {searchBox}
        {list}
      </>
    );
  const summary = chosen.length === 0 ? t("All") : chosen.length === 1 ? (items.find((i) => i.key === chosen[0])?.label ?? (plain ? t("Another value") : (chosen[0] ?? t("(Blank)")))) : t("Multiple selections");
  return (
    <div className="slicer-dropdown" ref={root}>
      <button type="button" className="slicer-dropdown-btn" aria-expanded={open} aria-haspopup="listbox" onClick={() => setOpen((o) => !o)}>
        <span>{summary}</span>
        <ChevronDown size={14} />
      </button>
      {open && (
        <div className="slicer-popover" onPointerDown={(e) => e.stopPropagation()}>
          {searchBox}
          {list}
        </div>
      )}
    </div>
  );
}

const isDateType = (t: string | undefined) => t === "Date" || t === "DateTime" || t === "DateTimeTz";

/** A date or number as the text a filter compares (dates as YYYY-MM-DD). */
function boundText(v: unknown, date: boolean): string {
  if (v === null || v === undefined) return "";
  if (date) {
    const d = typeof v === "number" || typeof v === "bigint" ? new Date(Number(v)) : new Date(String(v));
    return Number.isNaN(d.getTime()) ? String(v) : d.toISOString().slice(0, 10);
  }
  return String(typeof v === "bigint" ? Number(v) : v);
}

function RangeSlicer({ visual, page, model, data }: { visual: Visual; page: Page; model: Model; data: VisualData | null }) {
  const { t } = useT();
  const field = visual.roles.field![0]!;
  const col = columnOf(model, field.field);
  const date = isDateType(col?.dataType);
  const min = boundText(data?.columns.get("min")?.get(0), date);
  const max = boundText(data?.columns.get("max")?.get(0), date);
  const plain = isPlain(useContext(ShotContext));
  const sel = visual.selection?.kind === "advanced" && !plain ? visual.selection.conditions : [];
  const lo = sel.find((c) => c.op === "greaterOrEqual")?.value ?? "";
  const hi = sel.find((c) => c.op === "lessOrEqual")?.value ?? "";
  const [from, setFrom] = useState(lo || min);
  const [to, setTo] = useState(hi || max);
  useEffect(() => setFrom(lo || min), [lo, min]);
  useEffect(() => setTo(hi || max), [hi, max]);
  const apply = (a: string, b: string) => {
    const conditions = [];
    if (a && a !== min) conditions.push({ op: "greaterOrEqual" as const, value: a, value2: null });
    if (b && b !== max) conditions.push({ op: "lessOrEqual" as const, value: b, value2: null });
    if (a === lo && b === hi) return;
    setSelection(page, visual, conditions.length ? { kind: "advanced", conditions, or: false } : null);
  };
  const num = (s: string) => (date ? new Date(s).getTime() : Number(s));
  const span = num(max) - num(min);
  const pos = (s: string) => {
    const p = ((num(s) - num(min)) / span) * 100;
    return span > 0 && Number.isFinite(p) ? Math.min(100, Math.max(0, p)) : 0;
  };
  const fromSlider = (pct: number) => {
    const v = num(min) + (span * pct) / 100;
    return date ? new Date(v).toISOString().slice(0, 10) : String(Math.round(v * 100) / 100);
  };
  const input = (value: string, set: (s: string) => void, label: string, commit: (s: string) => void) => (
    <input
      type={date ? "date" : "number"}
      value={value}
      aria-label={label}
      min={min}
      max={max}
      onChange={(e) => set(e.target.value)}
      onBlur={(e) => commit(e.target.value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") commit((e.target as HTMLInputElement).value);
      }}
    />
  );
  if (!data) return null;
  return (
    <div className="slicer-range">
      <div className="slicer-range-inputs">
        {input(from, setFrom, t("Start"), (s) => apply(s, to))}
        {input(to, setTo, t("End"), (s) => apply(from, s))}
      </div>
      <div className="slicer-track" style={{ ["--lo" as string]: `${pos(from)}%`, ["--hi" as string]: `${pos(to)}%` }}>
        <input type="range" min={0} max={100} step={0.1} value={pos(from)} aria-label={t("Start")} onChange={(e) => setFrom(fromSlider(Math.min(Number(e.target.value), pos(to))))} onPointerUp={() => apply(from, to)} onKeyUp={() => apply(from, to)} onPointerDown={(e) => e.stopPropagation()} />
        <input type="range" min={0} max={100} step={0.1} value={pos(to)} aria-label={t("End")} onChange={(e) => setTo(fromSlider(Math.max(Number(e.target.value), pos(from))))} onPointerUp={() => apply(from, to)} onKeyUp={() => apply(from, to)} onPointerDown={(e) => e.stopPropagation()} />
      </div>
    </div>
  );
}

function RelativeSlicer({ visual, page }: { visual: Visual; page: Page }) {
  const { t } = useT();
  const sel = visual.selection?.kind === "relativeDate" ? visual.selection : null;
  const [period, setPeriod] = useState<RelativePeriod>(sel?.period ?? "last");
  const [count, setCount] = useState(sel?.count ?? 1);
  const [unit, setUnit] = useState<DateUnit>(sel?.unit ?? "months");
  useEffect(() => {
    if (sel) {
      setPeriod(sel.period);
      setCount(sel.count);
      setUnit(sel.unit);
    }
  }, [sel]);
  const apply = (p: RelativePeriod, c: number, u: DateUnit) => setSelection(page, visual, { kind: "relativeDate", period: p, count: Math.max(1, Math.round(c) || 1), unit: u });
  return (
    <div className="slicer-relative">
      <select aria-label={t("Period")} value={period} onChange={(e) => (setPeriod(e.target.value as RelativePeriod), apply(e.target.value as RelativePeriod, count, unit))}>
        {PERIODS.map((p) => (
          <option key={p.value} value={p.value}>
            {t(p.label)}
          </option>
        ))}
      </select>
      {period !== "this" && (
        <input
          type="number"
          min={1}
          aria-label={t("Number")}
          value={count}
          onChange={(e) => setCount(Number(e.target.value))}
          onBlur={() => apply(period, count, unit)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter") apply(period, count, unit);
          }}
        />
      )}
      <select aria-label={t("Unit")} value={unit} onChange={(e) => (setUnit(e.target.value as DateUnit), apply(period, count, e.target.value as DateUnit))}>
        {UNITS.map((u) => (
          <option key={u.value} value={u.value}>
            {t(u.label)}
          </option>
        ))}
      </select>
      <div className="slicer-relative-note">{sel ? relativeLabel(sel.period, sel.count, sel.unit, t) : t("Not filtering")}</div>
    </div>
  );
}
