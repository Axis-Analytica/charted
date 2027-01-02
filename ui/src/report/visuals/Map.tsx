// The map: countries or states coloured by a value, or a bubble for each, or a bubble at
// each latitude and longitude. The shapes come with the app (maps/shapes.ts), so nothing
// is fetched and no place leaves the computer.
import { MapChart, ScatterChart } from "echarts/charts";
import { GeoComponent, TooltipComponent } from "echarts/components";
import * as echarts from "echarts/core";
import { CanvasRenderer } from "echarts/renderers";
import { useContext, useEffect, useMemo, useState } from "react";
import type { Model } from "../../bridge/generated/Model";
import type { Projection } from "../../bridge/generated/Projection";
import type { Visual } from "../../bridge/generated/Visual";
import { mix, parseHex } from "../../design/color";
import { useLanguage, useT } from "../../i18n";
import { useApp } from "../../state/app";
import { columnOf, isGrouping } from "../../state/report";
import { keysOf, type VisualData } from "../data";
import type { Area } from "../maps/places";
import type { Box, Shapes, XY } from "../maps/shapes";
import { prop, visualDef } from "../registry";
import { ThemeKey } from "../scale";
import { escape } from "./Cartesian";
import { labelParts, onColor } from "./chartParts";
import { axisLabel, fade, fmt, numberAt, palette, projectionFormat } from "./common";
import { chartTheme, useEChart } from "./echart";
import type { Interact } from "./interact";

echarts.use([MapChart, ScatterChart, GeoComponent, TooltipComponent, CanvasRenderer]);

interface Row {
  name: string;
  /** What choosing it filters on. */
  tuple: (string | null)[];
  value: number | null;
  /** The shape it is, where the map goes by names. */
  code?: string;
  at?: XY;
}

interface Drawn {
  shapes: Shapes;
  rows: Row[];
  /** Places the map doesn't have, and ones that are another row's place too. */
  lost: string[];
  twice: string[];
  /** Whether nearly every row has a place of its own by latitude and longitude. */
  points: boolean;
  /** Whether the rows were read with a value: a field just added has none to begin with. */
  valued: boolean;
}

const MAX_DOT = 28;

export function MapVisual({ visual, model, data, interact }: { visual: Visual; model: Model; data: VisualData; interact: Interact }) {
  const { t, tn } = useT();
  const locale = useLanguage((s) => s.locale);
  const env = useApp((s) => s.env);
  const themeKey = useContext(ThemeKey);
  const def = visualDef(visual.visualType);
  const o = visual.objects;
  const place = visual.roles.location?.[0];
  const lat = visual.roles.latitude?.[0];
  const lon = visual.roles.longitude?.[0];
  const val = visual.roles.values?.[0];
  const wanted = prop<string>(o, def, "map", "area");
  const points = !!(lat && lon);
  const fields = useMemo<Projection[]>(() => (place ? [place] : lat && lon && isGrouping(lat) && isGrouping(lon) ? [lat, lon] : []), [place, lat, lon]);

  // The names and the shapes are read when a map first needs them.
  const [drawn, setDrawn] = useState<Drawn | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let gone = false;
    const column = place && columnOf(model, place.field)?.name;
    void prepare({ data, wanted, field: column ?? "", locale, points, placed: !!place, valued: !!val, blank: t("(Blank)"), format: (v) => (place ? fmt(v, projectionFormat(model, place), locale) : String(v)) }).then(
      (d) => !gone && (setDrawn(d), setFailed(false)),
      () => !gone && setFailed(true),
    );
    return () => {
      gone = true;
    };
  }, [data, wanted, place, points, val, model, locale, t]);

  const { el, chart } = useEChart(interact, (p) => {
    const row = drawn?.rows[(p.data as { row?: number } | undefined)?.row ?? -1];
    return row && fields.length ? { fields, tuple: row.tuple } : null;
  });

  const vf = useMemo(() => (val ? projectionFormat(model, val) : { type: "Double" as const, format: null }), [val, model]);
  const bubbles = points || prop<string>(o, def, "map", "show") === "bubbles";
  const range = useMemo(() => {
    const all = (drawn?.rows ?? []).flatMap((r) => (r.value === null ? [] : [r.value]));
    return all.length ? ([Math.min(...all), Math.max(...all)] as const) : null;
  }, [drawn]);
  const [ramp, setRamp] = useState<[string, string] | null>(null);

  useEffect(() => {
    const c = chart.current;
    if (!c || !el.current || !drawn) return;
    const th = chartTheme(el.current);
    const color = (name: string, other: string) => {
      const v = prop<string>(o, def, "fill", name);
      return parseHex(v ?? "") ? v! : other;
    };
    const first = palette(el.current)[0] ?? "#4e79a7";
    const high = color("high", first);
    const low = color("low", mix(th.bg, high, 0.22));
    setRamp((r) => (r?.[0] === low && r[1] === high ? r : [low, high]));
    const land = mix(th.bg, th.strong, 0.09);
    const edge = mix(th.bg, th.strong, 0.02);
    const look = labelParts(o, def, th);
    const labels = prop<boolean>(o, def, "dataLabels", "show");
    const values = prop<boolean>(o, def, "dataLabels", "values");
    const size = Number(prop<number>(o, def, "map", "bubbleSize")) || MAX_DOT;
    const zoomed = prop<boolean>(o, def, "map", "zoom");
    const share = (v: number | null) => (v === null || !range ? null : range[1] === range[0] ? 1 : (v - range[0]) / (range[1] - range[0]));
    const most = range ? Math.max(Math.abs(range[0]), Math.abs(range[1])) : 0;
    const text = (r: Row) => (values && r.value !== null ? `${r.name}\n${axisLabel(r.value, vf, locale)}` : r.name);
    const box = zoomed ? around(drawn) : drawn.shapes.box;
    const frame = { map: drawn.shapes.map, roam: false, aspectScale: 1, left: 10, right: 10, top: 6, bottom: 6, preserveAspect: "contain", boundingCoords: [[box[0], box[3]], [box[2], box[1]]], selectedMode: false };
    const plain = { areaColor: land, borderColor: edge, borderWidth: 0.6 };
    const label = { show: labels, color: look.color ?? th.strong, fontSize: look.fontSize, fontFamily: look.fontFamily };
    const order = drawn.rows.map((_, i) => i);
    // The small ones are drawn over the large.
    if (bubbles) order.sort((a, b) => Math.abs(drawn.rows[b]!.value ?? 0) - Math.abs(drawn.rows[a]!.value ?? 0));
    c.setOption(
      {
        animation: th.animation,
        animationDuration: 250,
        textStyle: { fontFamily: th.font },
        tooltip: {
          trigger: "item",
          ...th.tooltip,
          formatter: (p: unknown) => {
            const r = drawn.rows[(p as { data?: { row?: number } }).data?.row ?? -1];
            return r ? `<div style="font-weight:600">${escape(r.name)}</div>${val ? `<div>${escape(r.value === null ? t("(Blank)") : fmt(r.value, vf, locale))}</div>` : ""}` : "";
          },
        },
        ...(bubbles ? { geo: { ...frame, silent: true, itemStyle: plain, emphasis: { disabled: true } } } : {}),
        series: [
          bubbles
            ? {
                type: "scatter",
                id: "map",
                coordinateSystem: "geo",
                data: order.flatMap((i) => {
                  const r = drawn.rows[i]!;
                  const at = r.at ?? drawn.shapes.shapes.get(r.code!)?.middle;
                  // By area, so that twice the value is twice the ink. Nothing has no dot.
                  const d = drawn.valued ? (r.value && most ? Math.max(4, Math.sqrt(Math.abs(r.value) / most) * size) : 0) : Math.min(8, size);
                  const dim = interact.chosen(r.tuple) === false;
                  return at && d ? [{ row: i, name: r.name, value: at, symbolSize: d, itemStyle: { color: fade(high, dim ? 0.15 : 0.65), borderColor: dim ? fade(high, 0.3) : high, borderWidth: 1 } }] : [];
                }),
                label: { ...label, position: "right", formatter: (p: { data: { row: number } }) => text(drawn.rows[p.data.row]!) },
                labelLayout: { hideOverlap: true },
              }
            : {
                type: "map",
                id: "map",
                ...frame,
                itemStyle: plain,
                label: { show: false },
                labelLayout: { hideOverlap: true },
                emphasis: { label: { show: labels }, itemStyle: { areaColor: undefined, borderColor: th.strong, borderWidth: 1 } },
                data: order.map((i) => {
                  const r = drawn.rows[i]!;
                  const s = share(r.value);
                  const fill = s === null ? (drawn.valued ? land : high) : mix(low, high, s);
                  const on = interact.chosen(r.tuple) !== false;
                  const areaColor = on ? fill : mix(fill, th.bg, 0.7);
                  // A name is often wider than its place, so it has an edge of the place's colour.
                  const ink = { color: look.color ?? onColor(areaColor), textBorderColor: areaColor, textBorderWidth: 3 };
                  return { row: i, name: r.code, value: r.value ?? undefined, itemStyle: { areaColor }, emphasis: { itemStyle: { areaColor }, label: ink }, label: { ...label, ...ink, formatter: () => text(r) } };
                }),
              },
        ],
      },
      { notMerge: true },
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drawn, o, def, val, vf, range, bubbles, locale, t, env, themeKey, interact.chosen]);

  const none = drawn && !drawn.rows.length;
  const legend = !bubbles && val && range && range[0] !== range[1] && ramp && prop<boolean>(o, def, "fill", "legend");
  const notes = drawn && !none ? [drawn.lost.length ? { text: tn("%n places not found", drawn.lost.length, "%n place not found"), all: drawn.lost } : null, drawn.twice.length ? { text: tn("%n places are there twice", drawn.twice.length, "%n place is there twice"), all: drawn.twice } : null].filter((n) => n !== null) : [];
  return (
    <div className="cartesian map-visual" data-ready={drawn ? "" : undefined}>
      <div ref={el} className={`map-canvas ${none ? "is-empty" : ""}`} />
      {(legend || notes.length > 0) && (
        <div className="map-foot">
          {legend && (
            <div className="map-legend" dir="ltr">
              <span>{axisLabel(range[0], vf, locale)}</span>
              <i style={{ background: `linear-gradient(to right, ${[0, 0.25, 0.5, 0.75, 1].map((x) => mix(ramp[0], ramp[1], x)).join(", ")})` }} />
              <span>{axisLabel(range[1], vf, locale)}</span>
            </div>
          )}
          {notes.map((n) => (
            <span key={n.text} className="map-note" title={n.all.slice(0, 40).join("\n")}>
              {n.text}
            </span>
          ))}
        </div>
      )}
      {none && (
        <div className="visual-message map-none">
          <span>{points ? t("No row has a latitude and a longitude.") : t("None of these places is on the map.")}</span>
          {!points && <span>{t("It knows countries, and the states of %1 of them. For cities and addresses, add a latitude and a longitude.", "9")}</span>}
        </div>
      )}
      {failed && <div className="visual-message is-error map-none">{t("Couldn't display the visual")}</div>}
    </div>
  );
}

interface Asked {
  data: VisualData;
  wanted: string;
  field: string;
  locale: string;
  points: boolean;
  placed: boolean;
  valued: boolean;
  blank: string;
  format(v: unknown): string;
}

/** Where each row goes. */
async function prepare({ data, wanted, field, locale, points, placed, valued, blank, format }: Asked): Promise<Drawn> {
  const [{ areaOf, isArea, placeOf }, { countryOf, loadShapes }] = await Promise.all([import("../maps/places"), import("../maps/shapes")]);
  const names = data.columns.get("location:0");
  const keys = placed ? keysOf(data, "location:0") : [];
  const value = (r: number) => (valued ? numberAt(data.columns.get("values:0"), r) : null);
  const name = (v: unknown) => (v === null || v === undefined || v === "" ? blank : format(v));
  const lost = new Set<string>();
  const rows: Row[] = [];
  if (points) {
    const [lats, lons] = [keysOf(data, "latitude:0"), keysOf(data, "longitude:0")];
    const at: XY[] = [];
    for (let r = 0; r < data.rows; r++) {
      const [y, x] = [numberAt(data.columns.get("latitude:0"), r), numberAt(data.columns.get("longitude:0"), r)];
      const own = placed ? name(names?.get(r)) : `${y}, ${x}`;
      // What isn't on Earth has no place on the map.
      if (x === null || y === null || Math.abs(y) > 90 || Math.abs(x) > 180) {
        lost.add(own);
        continue;
      }
      at.push([x, y]);
      rows.push({ name: own, tuple: placed ? [keys[r] ?? null] : [lats[r] ?? null, lons[r] ?? null], value: value(r) });
    }
    let shapes = await loadShapes(isArea(wanted) ? wanted : "world");
    if (wanted === "auto") {
      const country = countryOf(at, shapes);
      if (isArea(country)) shapes = await loadShapes(country);
    }
    rows.forEach((r, i) => (r.at = shapes.project(...at[i]!)));
    return { shapes, rows, lost: [...lost], twice: [], points, valued };
  }
  const all = Array.from({ length: data.rows }, (_, r) => names?.get(r) as unknown);
  const area: Area = isArea(wanted) ? wanted : areaOf(all, field, locale);
  const shapes = await loadShapes(area);
  const taken = new Set<string>();
  const twice = new Set<string>();
  all.forEach((v, r) => {
    const code = placeOf(v, area, locale);
    if (!code) lost.add(name(v));
    else if (taken.has(code)) twice.add(name(v));
    else {
      taken.add(code);
      rows.push({ name: name(v), tuple: [keys[r] ?? null], value: value(r), code });
    }
  });
  return { shapes, rows, lost: [...lost], twice: [...twice], points, valued };
}

/** The part of the map the rows are in, with room around it, when it is a small part. */
function around({ rows, shapes, points }: Drawn): Box {
  const whole = shapes.box;
  const boxes = rows.flatMap((r): Box[] => (r.at ? [[...r.at, ...r.at]] : r.code ? [shapes.shapes.get(r.code)!.box] : []));
  if (!boxes.length) return whole;
  const [l, b, r, t] = [Math.min(...boxes.map((x) => x[0])), Math.min(...boxes.map((x) => x[1])), Math.max(...boxes.map((x) => x[2])), Math.max(...boxes.map((x) => x[3]))];
  const [w, h] = [whole[2] - whole[0], whole[3] - whole[1]];
  if ((r - l) / w > 0.6 || (t - b) / h > 0.75) return whole;
  // One town isn't shown closer than about 400 km across: the outlines say nothing there.
  const least = 6;
  const room = points ? 0.15 : 0.08;
  const [dx, dy] = [Math.max((r - l) * room, (least - (r - l)) / 2, 0), Math.max((t - b) * room, (least - (t - b)) / 2, 0)];
  return [l - dx, b - dy, r + dx, t + dy];
}
