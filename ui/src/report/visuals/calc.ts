// The arithmetic behind the v1.2 visuals, apart from their renderers (so it can be
// tested without a browser): trend lines, waterfall steps, a gauge's range and a KPI's
// state.

/** Least-squares line through the non-blank points: [value at the first index, at the last]. */
export function trend(values: (number | null)[]): [number, number] | null {
  const pts = values.flatMap((v, i) => (v === null || v === undefined ? [] : [[i, v] as const]));
  if (pts.length < 2) return null;
  const n = pts.length;
  const sx = pts.reduce((s, [x]) => s + x, 0);
  const sy = pts.reduce((s, [, y]) => s + y, 0);
  const sxx = pts.reduce((s, [x]) => s + x * x, 0);
  const sxy = pts.reduce((s, [x, y]) => s + x * y, 0);
  const d = n * sxx - sx * sx;
  if (d === 0) return null;
  const b = (n * sxy - sx * sy) / d;
  const a = (sy - b * sx) / n;
  return [a, a + b * (values.length - 1)];
}

export type StepKind = "increase" | "decrease" | "total";

export interface Step {
  label: string;
  start: number;
  end: number;
  kind: StepKind;
  /** The category's values at the levels shown. */
  keys: (string | null)[];
  /** The breakdown member's key (a breakdown step). */
  breakdown?: string | null;
}

/** The steps of a waterfall from rows of (category, breakdown, value). */
export function waterfallSteps(
  rows: { label: string; keys: (string | null)[]; breakdown: { key: string | null; label: string } | null; value: number | null }[],
  opts: { total: boolean; maxBreakdowns: number; totalLabel: string; otherLabel: string },
): Step[] {
  const steps: Step[] = [];
  const kind = (d: number): StepKind => (d >= 0 ? "increase" : "decrease");
  if (!rows.some((r) => r.breakdown)) {
    let run = 0;
    for (const r of rows) {
      const v = r.value ?? 0;
      steps.push({ label: r.label, start: run, end: run + v, kind: kind(v), keys: r.keys });
      run += v;
    }
    if (opts.total && rows.length) steps.push({ label: opts.totalLabel, start: 0, end: run, kind: "total", keys: [] });
    return steps;
  }
  // Categories in order, each with its breakdown members' values.
  const cats: { label: string; keys: (string | null)[]; by: Map<string, { key: string | null; label: string; value: number }> }[] = [];
  const index = new Map<string, number>();
  for (const r of rows) {
    const id = JSON.stringify(r.keys);
    let i = index.get(id);
    if (i === undefined) {
      i = cats.length;
      index.set(id, i);
      cats.push({ label: r.label, keys: r.keys, by: new Map() });
    }
    const b = r.breakdown ?? { key: null, label: "" };
    cats[i]!.by.set(String(b.key), { key: b.key, label: b.label, value: r.value ?? 0 });
  }
  const sum = (c: (typeof cats)[number]) => [...c.by.values()].reduce((s, x) => s + x.value, 0);
  let run = 0;
  cats.forEach((c, ci) => {
    if (ci > 0) {
      const prev = cats[ci - 1]!;
      const members = new Map([...prev.by].map(([k, v]) => [k, { key: v.key, label: v.label }]));
      for (const [k, v] of c.by) members.set(k, { key: v.key, label: v.label });
      const deltas = [...members].map(([k, m]) => ({ ...m, d: (c.by.get(k)?.value ?? 0) - (prev.by.get(k)?.value ?? 0) })).filter((x) => x.d !== 0);
      deltas.sort((a, b) => Math.abs(b.d) - Math.abs(a.d));
      const top = deltas.slice(0, opts.maxBreakdowns);
      const other = deltas.slice(opts.maxBreakdowns).reduce((s, x) => s + x.d, 0);
      for (const x of top) {
        steps.push({ label: x.label, start: run, end: run + x.d, kind: kind(x.d), keys: c.keys, breakdown: x.key });
        run += x.d;
      }
      if (other) {
        steps.push({ label: opts.otherLabel, start: run, end: run + other, kind: kind(other), keys: c.keys });
        run += other;
      }
    }
    run = sum(c);
    steps.push({ label: c.label, start: 0, end: run, kind: "total", keys: c.keys });
  });
  return steps;
}

/** The arc's range and target: fields first, then the format pane, then defaults. */
export function gaugeRange(value: number | null, fields: { min: number | null; max: number | null; target: number | null }, typed: { min: string; max: string; target: string }) {
  const num = (s: string) => (s.trim() === "" || !Number.isFinite(Number(s)) ? null : Number(s));
  const min = fields.min ?? num(typed.min) ?? 0;
  const target = fields.target ?? num(typed.target);
  const max = fields.max ?? num(typed.max) ?? Math.max(min + 1, (value ?? 0) > 0 ? (value ?? 0) * 2 : 1, target !== null ? target * 1.2 : 0);
  return { min, max, target };
}

/** The KPI's state: its last value and target, and whether it is on target. */
export function kpiState(values: (number | null)[], goals: (number | null)[], highIsGood: boolean) {
  let last = values.length - 1;
  while (last >= 0 && (values[last] === null || values[last] === undefined)) last--;
  const value = last >= 0 ? values[last]! : null;
  const goal = last >= 0 ? (goals[last] ?? null) : (goals.at(-1) ?? null);
  const good = value === null || goal === null ? null : highIsGood ? value >= goal : value <= goal;
  const distance = value === null || goal === null || goal === 0 ? null : (value - goal) / Math.abs(goal);
  return { value, goal, good, distance };
}

/** The column members the cells are under, "" for a row's total. Without column fields
 * that total is the only column of values. */
export const columnPaths = (columns: { path: string }[], hasFields: boolean, totals: boolean): string[] =>
  hasFields ? [...columns.map((c) => c.path), ...(totals ? [""] : [])] : [""];

/** How big a pie is in its box, with text `widest` wide beside it: the usual size, or
 * smaller (to a bit over half) so the text fits; without the text when it then has no
 * room for even a cut word. `line`: the length of each half of a label's line. */
export function pieRoom(width: number, height: number, widest: number, beside: boolean): { radius: number; labels: boolean; line: number } {
  const usual = Math.min(width, height) * 0.36;
  if (!beside) return { radius: usual, labels: true, line: 0 };
  const line = Math.min(width, height) < 240 ? 7 : 15;
  const room = width / 2 - 2 * line - 8;
  const radius = Math.max(usual * 0.6, Math.min(usual, room - widest));
  const labels = room - radius >= Math.min(widest, 28);
  return { radius: labels ? radius : usual, labels, line };
}

/** Dates (as keys) as an axis of them names them: by month and year when all are the first
 * of a month, by year when all are the first of January. Null for others. */
export function periodLabels(keys: (string | null)[], locale: string): string[] | null {
  const days = keys.map((k) => /^(\d{4})-(\d\d)-01(?:[ T]00:00:00(?:\.0+)?)?$/.exec(k ?? ""));
  if (days.length < 2 || days.some((d) => !d)) return null;
  const years = days.every((d) => d![2] === "01");
  const f = new Intl.DateTimeFormat(locale, { year: "numeric", ...(years ? {} : { month: "short" }), timeZone: "UTC" });
  return days.map((d) => f.format(new Date(Date.UTC(Number(d![1]), Number(d![2]) - 1, 1))));
}

/** What is open in a matrix as it is saved: by level whether its members are, the members
 * that are the other way round, and how many column fields show. */
export interface SavedExpansion {
  rows?: boolean[];
  toggled?: (string | null)[][];
  columns?: number;
}

/** What the reader opened and closed since: from the saved state, or from everything open
 * or closed (`all`), the members that are the other way round. */
export interface View {
  all: boolean | null;
  flipped: Set<string>;
}

/** A matrix member, by its values from the top level down. */
export const pathOf = (keys: (string | null)[]) => JSON.stringify(keys);

/** Whether a row is open, by its path and level (from 1). */
export function opener(saved: SavedExpansion | undefined, view: View | undefined): (path: string, depth: number) => boolean {
  const toggled = new Set((saved?.toggled ?? []).map((keys) => pathOf(keys)));
  return (path, depth) => {
    const start = view?.all ?? (!!saved?.rows?.[depth - 1] !== toggled.has(path));
    return start !== !!view?.flipped.has(path);
  };
}
