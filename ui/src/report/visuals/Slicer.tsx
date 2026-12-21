// The slicer: a field's values to choose from, which filters the other visuals on the
// page (as its interactions say). Styles: a list, a dropdown, a range between two
// values (numbers and dates), or a relative date ("last 3 months"). The choice is
// saved with the report and is one undoable step.
import { fontStack } from "../../design/fontNames";
import { ChevronDown, Eraser, Search } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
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
import { prop, visualDef } from "../registry";
import { PERIODS, relativeLabel, UNITS } from "../relative";
import { fmt, projectionFormat } from "./common";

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
    <div className="slicer" data-style={style}>
      {showHeader && (label || active) && (
        <div className="slicer-head">
          <span className="slicer-title" style={{ fontSize: headerSize, fontFamily: fontStack(prop<string>(visual.objects, def, "header", "fontFamily")) }}>{label}</span>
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
        <ListSlicer visual={visual} page={page} model={model} data={data} dropdown={style === "dropdown" || cramped} />
      )}
    </div>
  );
}

/** The height of a `.slicer-item` in a windowed list (report.css). */
const ROW = 24;
/** Lists longer than this draw only the rows in view (and a few either side). */
const WINDOW_FROM = 200;
const OVERSCAN = 10;

/**
 * Which of a long list's `count` rows to draw: those in view in the scrolling element
 * `el`, whose first `lead` rows are something else ("Select all"). Thousands of rows cost
 * seconds to draw; a short list is drawn whole.
 */
function useWindow(el: HTMLElement | null, count: number, lead: number): { windowed: boolean; start: number; end: number; update?: () => void } {
  const windowed = count > WINDOW_FROM;
  const [range, setRange] = useState<[number, number]>([0, 2 * OVERSCAN]);
  const update = useCallback(() => {
    if (!el) return;
    const top = el.scrollTop - lead * ROW;
    // Not laid out (a test without a layout engine): a screenful.
    const height = el.clientHeight || 600;
    const start = Math.max(0, Math.floor(top / ROW) - OVERSCAN);
    const end = Math.ceil((top + height) / ROW) + OVERSCAN;
    setRange((r) => (r[0] === start && r[1] === end ? r : [start, end]));
  }, [el, lead]);
  useLayoutEffect(() => {
    if (!windowed || !el) return;
    update();
    if (typeof ResizeObserver === "undefined") return;
    const sized = new ResizeObserver(update);
    sized.observe(el);
    return () => sized.disconnect();
    // `count`: a shorter list may have pulled the scroll position up.
  }, [windowed, el, update, count]);
  if (!windowed) return { windowed, start: 0, end: count };
  const start = Math.min(range[0], Math.max(0, count - 1));
  return { windowed, start, end: Math.min(Math.max(range[1], start + 1), count), update };
}

function ListSlicer({ visual, page, model, data, dropdown }: { visual: Visual; page: Page; model: Model; data: VisualData | null; dropdown: boolean }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const def = visualDef("slicer");
  const field = visual.roles.field![0]!;
  const f = projectionFormat(model, field);
  const multi = prop<boolean>(visual.objects, def, "selection", "multi");
  const selectAll = prop<boolean>(visual.objects, def, "selection", "selectAll");
  const searchable = prop<boolean>(visual.objects, def, "selection", "search");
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
  const selection = visual.selection;
  const chosen = useMemo(() => (selection?.kind === "basic" && !selection.exclude ? selection.values : []), [selection]);
  // A set: a selection can hold thousands of values, each row asks, and so does every
  // "are all of these chosen".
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
  const here = q && !(truncated && coreSearch) ? q.toLowerCase() : "";
  const shown = useMemo(() => (here ? items.filter((i) => i.label.toLowerCase().includes(here)) : items), [items, here]);
  const shownChosen = useMemo(() => shown.reduce((n, i) => n + (chosenSet.has(i.key) ? 1 : 0), 0), [shown, chosenSet]);
  const allShown = shown.length > 0 && shownChosen === shown.length;
  const [listEl, setListEl] = useState<HTMLDivElement | null>(null);
  const win = useWindow(listEl, shown.length, selectAll && (!q || shown.length > 0) ? 1 : 0);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", close, true);
    return () => window.removeEventListener("mousedown", close, true);
  }, [open]);

  const pick = (key: string | null, add: boolean) => {
    let next: (string | null)[];
    if (multi || add) next = isChosen(key) ? chosen.filter((c) => c !== key) : [...chosen, key];
    else next = chosen.length === 1 && isChosen(key) ? [] : [key];
    setSelection(page, visual, next.length ? { kind: "basic", values: next, exclude: false } : null);
  };

  const list = (
    // data-search-pending: the core hasn't answered this search yet, so the values shown
    // are only those among the first SLICER_LIMIT. A long list holds only the rows in
    // view, so data-count and data-chosen say how many values it lists and how many of
    // them are selected.
    <div
      ref={setListEl}
      className="slicer-list"
      role="listbox"
      aria-multiselectable={multi}
      aria-label={projectionName(model, field, t)}
      data-search-pending={q && truncated && coreSearch !== q ? "" : undefined}
      data-count={shown.length}
      data-chosen={shownChosen}
      data-windowed={win.windowed ? "" : undefined}
      onScroll={win.update}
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
              const next = allShown ? chosen.filter((c) => !found.has(c)) : [...chosen, ...shown.filter((i) => !isChosen(i.key)).map((i) => i.key)];
              setSelection(page, visual, next.length ? { kind: "basic", values: next, exclude: false } : null);
            }}
          />
          <span>{t("Select all results")}</span>
        </label>
      )}
      {win.start > 0 && <div className="slicer-gap" aria-hidden style={{ height: win.start * ROW }} />}
      {(win.windowed ? shown.slice(win.start, win.end) : shown).map((i, n) => (
        <label
          key={String(i.key)}
          className={`slicer-item ${isChosen(i.key) ? "is-on" : ""}`}
          role="option"
          aria-selected={isChosen(i.key)}
          aria-setsize={win.windowed ? shown.length : undefined}
          aria-posinset={win.windowed ? win.start + n + 1 : undefined}
          onClick={(e) => {
            e.preventDefault();
            pick(i.key, e.ctrlKey || e.metaKey);
          }}
        >
          <input type={multi ? "checkbox" : "checkbox"} checked={isChosen(i.key)} readOnly tabIndex={-1} />
          <span>{i.label}</span>
        </label>
      ))}
      {win.end < shown.length && <div className="slicer-gap" aria-hidden style={{ height: (shown.length - win.end) * ROW }} />}
      {data && !shown.length && <div className="slicer-empty">{t("No values")}</div>}
    </div>
  );
  const searchBox = searchable && (
    <div className="slicer-search">
      <Search size={12} />
      <input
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
  const summary = chosen.length === 0 ? t("All") : chosen.length === 1 ? (items.find((i) => i.key === chosen[0])?.label ?? chosen[0] ?? t("(Blank)")) : t("Multiple selections");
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
  const sel = visual.selection?.kind === "advanced" ? visual.selection.conditions : [];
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
