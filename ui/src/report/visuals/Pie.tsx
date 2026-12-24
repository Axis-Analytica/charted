// Pie and donut charts (ECharts). Slices come from the legend role and are sized by
// the first value. Clicking a slice chooses it; a highlight from elsewhere fills each
// slice's highlighted share solid and leaves the rest faded.
import { PieChart } from "echarts/charts";
import { LegendComponent, TooltipComponent } from "echarts/components";
import * as echarts from "echarts/core";
import { CanvasRenderer } from "echarts/renderers";
import { useContext, useEffect, useMemo, useRef } from "react";
import type { Model } from "../../bridge/generated/Model";
import type { Visual } from "../../bridge/generated/Visual";
import { useLanguage, useT } from "../../i18n";
import { useApp } from "../../state/app";
import { hierarchy } from "../../state/drill";
import { keysOf, type VisualData } from "../data";
import { prop, visualDef } from "../registry";
import { CanvasScale, ThemeKey } from "../scale";
import { escape } from "./Cartesian";
import { labelParts, legendParts, onColor, textWidth } from "./chartParts";
import { pieRoom } from "./calc";
import { pointColor } from "./points";
import { fade, fmt, numberAt, palette, projectionFormat, token, withUnits } from "./common";
import { additive, type Interact } from "./interact";

echarts.use([PieChart, TooltipComponent, LegendComponent, CanvasRenderer]);

const MAX_SLICES = 60;

export function Pie({ visual, model, data, interact }: { visual: Visual; model: Model; data: VisualData; interact: Interact }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const env = useApp((s) => s.env);
  const themeKey = useContext(ThemeKey);
  const scale = useContext(CanvasScale);
  const el = useRef<HTMLDivElement>(null);
  const chart = useRef<echarts.ECharts | null>(null);
  const def = visualDef(visual.visualType);
  // The levels of the legend hierarchy shown.
  const levels = useMemo(() => hierarchy(visual)?.shown ?? [], [visual]);
  const legFields = useMemo(() => levels.map((i) => visual.roles.legend![i]!), [levels, visual.roles.legend]);
  const val = visual.roles.values?.[0];
  const donut = visual.visualType === "donutChart";

  const slices = useMemo(() => {
    const fmts = legFields.map((p) => projectionFormat(model, p));
    const lvs = levels.map((i) => data.columns.get(`legend:${i}`));
    const keyCols = levels.map((i) => keysOf(data, `legend:${i}`));
    const name = (r: number) =>
      lvs
        .map((lv, j) => {
          const raw = lv?.get(r);
          const f = fmts[j];
          return raw === null || raw === undefined ? t("(Blank)") : f ? fmt(raw, f, locale) : String(raw);
        })
        .join(" ");
    const vv = data.columns.get("values:0");
    const hv = data.columns.get("hl:values:0");
    const out: { name: string; keys: (string | null)[]; value: number; hl: number | null }[] = [];
    for (let r = 0; r < Math.min(data.rows, MAX_SLICES); r++) {
      const v = numberAt(vv, r);
      if (v === null || v <= 0) continue;
      out.push({ name: name(r), keys: keyCols.map((k) => k[r] ?? null), value: v, hl: hv ? numberAt(hv, r) : null });
    }
    return { out, highlighted: !!hv };
  }, [data, legFields, levels, model, locale, t]);

  const pageTipsOn = !!interact.hover;
  const ref = useRef({ slices, interact, legFields });
  ref.current = { slices, interact, legFields };

  useEffect(() => {
    if (!el.current) return;
    const c = echarts.init(el.current, undefined, { renderer: "canvas", devicePixelRatio: (window.devicePixelRatio || 1) * Math.max(1, scale) });
    chart.current = c;
    // Tests find points through the chart (`convertToPixel`).
    (el.current as unknown as { chart: echarts.ECharts }).chart = c;
    const ro = new ResizeObserver(() => c.resize());
    ro.observe(el.current);
    let onItem = false;
    c.on("click", (p) => {
      onItem = true;
      const params = p as unknown as { data?: { slice?: number }; event?: { event?: MouseEvent } };
      const { slices, interact, legFields } = ref.current;
      const s = slices.out[params.data?.slice ?? -1];
      if (!s || !legFields.length) return;
      if (interact.drill) interact.drill(s.keys);
      else interact.choose(legFields, s.keys, additive(params.event?.event));
    });
    c.on("contextmenu", (p) => {
      const params = p as unknown as { data?: { slice?: number }; event?: { event?: MouseEvent } };
      const { slices, interact, legFields } = ref.current;
      const s = slices.out[params.data?.slice ?? -1];
      const ev = params.event?.event;
      if (!s || !ev || !legFields.length || !interact.menu) return;
      ev.preventDefault();
      interact.menu(legFields, s.keys, { x: ev.clientX, y: ev.clientY });
    });
    c.getZr().on("click", () => {
      if (!onItem) ref.current.interact.clear();
      onItem = false;
    });
    // A report page as the tooltip: the slice under the pointer.
    c.on("mousemove", (p) => {
      const params = p as unknown as { data?: { slice?: number }; event?: { event?: MouseEvent } };
      const { slices, interact, legFields } = ref.current;
      const s = slices.out[params.data?.slice ?? -1];
      const ev = params.event?.event;
      if (interact.hover && s && ev && legFields.length) interact.hover(legFields, s.keys, { x: ev.clientX, y: ev.clientY });
    });
    c.on("mouseout", () => ref.current.interact.hover?.(null, [], { x: 0, y: 0 }));
    c.getZr().on("globalout", () => ref.current.interact.hover?.(null, [], { x: 0, y: 0 }));
    return () => {
      ro.disconnect();
      c.dispose();
      chart.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const c = chart.current;
    if (!c || !el.current) return;
    const o = visual.objects;
    const colors = palette(el.current);
    const fg = token("--fg-muted", el.current);
    const bg = token("--bg-raised", el.current) || token("--bg", el.current);
    const font = token("--font-ui") || "Inter Variable, sans-serif";
    const vf = val ? projectionFormat(model, val) : { type: "Double" as const, format: null };
    const showLegend = prop<boolean>(o, def, "legend", "show");
    const tones = { fg, faint: fg, border: bg, font };
    const legendLook = legendParts(o, def, showLegend, slices.out.map((s) => s.name), el.current.offsetWidth, tones);
    const labels = prop<boolean>(o, def, "dataLabels", "show") ? prop<string>(o, def, "dataLabels", "content") : "none";
    const labelLook = labelParts(o, def, tones);
    const inside = labelLook.position === "inside";
    const units = prop<string>(o, def, "dataLabels", "displayUnits");
    const amount = (v: number) => withUnits(v, units, vf, locale, prop<string>(o, def, "dataLabels", "decimals"));
    const total = slices.out.reduce((s, x) => s + x.value, 0);
    const pageTips = pageTipsOn;
    const color = (i: number) => pointColor(visual, slices.out[i]?.keys.at(-1)) ?? colors[i % colors.length] ?? "#888";
    // Highlighted: each slice is its highlighted share, then the rest faded.
    const data = slices.out.flatMap((s, i) => {
      const dim = interact.chosen(s.keys) === false;
      const solid = { name: s.name, value: slices.highlighted ? (s.hl ?? 0) : s.value, slice: i, ...(inside && !labelLook.color ? { label: { color: onColor(color(i)) } } : {}), itemStyle: { color: color(i), opacity: dim ? 0.35 : 1 } };
      if (!slices.highlighted) return [solid];
      return [solid, { name: s.name, value: s.value - (s.hl ?? 0), slice: i, rest: true, itemStyle: { color: fade(color(i), 0.3) }, label: { show: false }, labelLine: { show: false } }];
    });
    const pct = (v: number) => new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 1 }).format(total ? v / total : 0);
    const say = (s: (typeof slices.out)[number]) => {
      if (labels === "percent") return pct(s.value);
      if (labels === "value") return amount(s.value);
      if (labels === "name") return s.name;
      if (labels === "categoryValue") return `${s.name}\n${amount(s.value)}`;
      if (labels === "valuePercent") return `${amount(s.value)} (${pct(s.value)})`;
      if (labels === "all") return `${s.name}\n${amount(s.value)} (${pct(s.value)})`;
      return `${s.name}\n${pct(s.value)}`;
    };
    // Room for the text beside the pie: a small one gets smaller for it, and says nothing
    // (not a line to nowhere) where that isn't enough.
    const [w, h] = [el.current.offsetWidth, el.current.offsetHeight];
    const beside = labels !== "none" && !inside;
    const widest = beside ? Math.max(0, ...slices.out.flatMap((s) => say(s).split("\n")).map((l) => textWidth(l, labelLook.fontSize, labelLook.fontFamily))) : 0;
    const pie = pieRoom(w, h, widest, beside);
    c.setOption(
      {
        animation: document.documentElement.dataset.motion !== "off",
        animationDuration: 250,
        textStyle: { fontFamily: font },
        legend: {
          ...legendLook.option,
          data: slices.out.map((s, i) => ({ name: s.name, itemStyle: { color: color(i) } })),
        },
        tooltip: {
          trigger: "item",
          showContent: !pageTips,
          backgroundColor: token("--bg-overlay"),
          borderColor: token("--border"),
          textStyle: { color: token("--fg"), fontSize: 12, fontFamily: font },
          formatter: (p: unknown) => {
            const d = (p as { data: { slice: number } }).data;
            const s = slices.out[d.slice];
            if (!s) return "";
            const hl = slices.highlighted ? `<div style="opacity:.7">${t("highlighted")}: ${s.hl === null ? t("(Blank)") : escape(fmt(s.hl, vf, locale))}</div>` : "";
            return `<div style="font-weight:600">${escape(s.name)}</div><div>${escape(fmt(s.value, vf, locale))} (${pct(s.value)})</div>${hl}`;
          },
        },
        series: [
          {
            type: "pie",
            radius: donut ? [(pie.radius * 2) / 3, pie.radius] : [0, pie.radius],
            center: ["50%", showLegend && (legendLook.side === "top" || legendLook.side === "bottom") ? (legendLook.side === "top" ? "54%" : "47%") : "50%"],
            avoidLabelOverlap: true,
            itemStyle: { borderColor: bg, borderWidth: 1 },
            label: {
              show: labels !== "none" && pie.labels,
              position: inside ? "inside" : "outside",
              color: labelLook.color ?? fg,
              fontSize: labelLook.fontSize,
              fontFamily: labelLook.fontFamily,
              formatter: (p: { data: { slice: number } }) => {
                const s = slices.out[p.data.slice];
                return s ? say(s) : "";
              },
            },
            labelLine: { show: beside && pie.labels, length: pie.line, length2: pie.line, lineStyle: { color: token("--border-strong", el.current) } },
            emphasis: { scale: true, scaleSize: 4 },
            data,
          },
        ],
      },
      { notMerge: true },
    );
  }, [slices, visual.objects, def, val, model, locale, t, env, themeKey, donut, interact.chosen, pageTipsOn]);

  return <div ref={el} className="cartesian" />;
}
