// The capability registry: what each visual type accepts (data roles), how it can be
// formatted (objects → generated format pane) and how big it starts. Every pane reads
// this, so adding a visual type is one entry plus its renderer.
import { msg } from "../i18n";
import { extendRegistry } from "./moreVisuals";
import { themeDefault } from "./themeStyles";
import {
  ChartBarBig,
  ChartBarStacked,
  ChartColumnBig,
  ChartColumnStacked,
  ChartLine,
  ChartPie,
  ChartScatter,
  CreditCard,
  Disc,
  Grid3x3,
  Image,
  ListFilter,
  GalleryHorizontal,
  RectangleHorizontal,
  Shapes,
  Table2,
  Type,
  type LucideIcon,
} from "lucide-react";

export type RoleKind = "grouping" | "value" | "any";

export interface RoleDef {
  name: string;
  /** English label; translated when shown. */
  label: string;
  kind: RoleKind;
  max?: number;
  /** How many fields the role takes when they are added without a target (a ticked
   * field); more can be dragged in (an axis hierarchy). */
  autoMax?: number;
}

export type PropDef =
  | { name: string; label: string; type: "bool"; default: boolean }
  | { name: string; label: string; type: "text"; default: string; placeholder?: string; multiline?: boolean }
  | { name: string; label: string; type: "number"; default: number; min?: number; max?: number; step?: number }
  | { name: string; label: string; type: "select"; default: string; options: { value: string; label: string }[] }
  | { name: string; label: string; type: "color"; default: string }
  /** A font name ("" for the theme's). */
  | { name: string; label: string; type: "font"; default: string }
  /** A picture, kept as a data URL. */
  | { name: string; label: string; type: "image"; default: string }
  /** A page or a bookmark of the report, by id (a button's destination). */
  | { name: string; label: string; type: "page" | "bookmark"; default: string };

export interface ObjectDef {
  name: string;
  label: string;
  /** A boolean prop shown as the section's own switch. */
  toggle?: string;
  props: PropDef[];
  /** A custom editor shown in the section instead of generated controls (formatEditors.tsx). */
  editor?: string;
}

export interface VisualDef {
  type: string;
  label: string;
  icon: LucideIcon;
  roles: RoleDef[];
  objects: ObjectDef[];
  size: { width: number; height: number };
  /** Shows no data by itself (text, images, shapes): no fields, no interactions. An image
   * with a field does (`isDataVisual`). */
  decor?: boolean;
}

/** Other words people search the gallery with (English; labels are matched translated too). */
export const VISUAL_KEYWORDS: Record<string, string[]> = {
  card: ["kpi", "number", "big number", "single value", "total"],
  columnChart: ["bar", "vertical", "histogram"],
  barChart: ["horizontal", "column", "ranking"],
  lineChart: ["trend", "time", "series"],
  stackedColumnChart: ["bar", "stacked", "vertical"],
  stackedBarChart: ["column", "stacked", "horizontal"],
  pieChart: ["share", "proportion", "circle"],
  donutChart: ["doughnut", "ring", "pie", "share"],
  scatterChart: ["bubble", "correlation", "xy", "points"],
  table: ["grid", "list", "rows", "details"],
  matrix: ["pivot", "crosstab", "grid", "table"],
  slicer: ["filter", "dropdown", "list", "picker", "date range"],
  textbox: ["text", "label", "heading", "title"],
  image: ["picture", "logo", "photo", "svg"],
  shape: ["rectangle", "line", "box", "decoration"],
};

const title: ObjectDef = {
  name: "title",
  label: "Title",
  toggle: "show",
  props: [
    { name: "show", label: "Show", type: "bool", default: true },
    { name: "text", label: "Text", type: "text", default: "", placeholder: msg("Automatic") },
    { name: "fontSize", label: "Text size", type: "number", default: 13, min: 6, max: 96 },
    { name: "fontFamily", label: "Font", type: "font", default: "" },
    { name: "color", label: "Text color", type: "color", default: "" },
    { name: "bold", label: "Bold", type: "bool", default: true },
    { name: "italic", label: "Italic", type: "bool", default: false },
    { name: "align", label: "Alignment", type: "select", default: "left", options: [{ value: "left", label: "Left" }, { value: "center", label: "Center" }, { value: "right", label: "Right" }] },
    { name: "background", label: "Background color", type: "color", default: "" },
    { name: "subtitleShow", label: "Show subtitle", type: "bool", default: false },
    { name: "subtitle", label: "Subtitle", type: "text", default: "" },
    { name: "subtitleFontSize", label: "Subtitle size", type: "number", default: 12, min: 6, max: 96 },
    { name: "subtitleColor", label: "Subtitle color", type: "color", default: "" },
    { name: "subtitleFontFamily", label: "Subtitle font", type: "font", default: "" },
  ],
};

const background: ObjectDef = {
  name: "background",
  label: "Background",
  toggle: "show",
  props: [
    { name: "show", label: "Show", type: "bool", default: true },
    { name: "color", label: "Color", type: "color", default: "" },
    { name: "transparency", label: "Transparency (%)", type: "number", default: 0, min: 0, max: 100 },
    // The border shows with the background off too.
    { name: "border", label: "Border", type: "bool", default: true },
    { name: "borderColor", label: "Border color", type: "color", default: "" },
    { name: "radius", label: "Rounded corners (px)", type: "number", default: 0, min: 0, max: 100 },
  ],
};
/** The same object, off (and without a border) until it is turned on. */
const off = (o: ObjectDef): ObjectDef => ({ ...o, props: o.props.map((p) => (p.type === "bool" && (p.name === "show" || p.name === "border") ? { ...p, default: false } : p)) });

const textColor: PropDef = { name: "color", label: "Text color", type: "color", default: "" };
const LEGEND_PLACES = [
  { value: "top", label: "Top" },
  { value: "topCenter", label: "Top center" },
  { value: "topRight", label: "Top right" },
  { value: "bottom", label: "Bottom" },
  { value: "bottomCenter", label: "Bottom center" },
  { value: "bottomRight", label: "Bottom right" },
  { value: "left", label: "Left" },
  { value: "leftCenter", label: "Left center" },
  { value: "right", label: "Right" },
  { value: "rightCenter", label: "Right center" },
];
const legend: ObjectDef = {
  name: "legend",
  label: "Legend",
  toggle: "show",
  props: [
    { name: "show", label: "Show", type: "bool", default: true },
    { name: "position", label: "Position", type: "select", default: "top", options: LEGEND_PLACES },
    { name: "fontSize", label: "Text size", type: "number", default: 11, min: 6, max: 96 },
    textColor,
    { name: "fontFamily", label: "Font", type: "font", default: "" },
  ],
};

const unitsProp: PropDef = { name: "displayUnits", label: "Display units", type: "select", default: "auto", options: [{ value: "auto", label: "Automatic" }, { value: "none", label: "None" }, { value: "K", label: "Thousands" }, { value: "M", label: "Millions" }, { value: "B", label: "Billions" }] };
/** An axis' text, title and gridlines, and for numbers its range and units. */
const axisText = (numbers: boolean, grid = true): PropDef[] => [
  { name: "fontSize", label: "Text size", type: "number", default: 11, min: 6, max: 96 },
  { name: "color", label: "Text color", type: "color", default: "" },
  { name: "fontFamily", label: "Font", type: "font", default: "" },
  ...(numbers
    ? ([
        { name: "min", label: "Start", type: "text", default: "", placeholder: msg("Automatic") },
        { name: "max", label: "End", type: "text", default: "", placeholder: msg("Automatic") },
        unitsProp,
        { name: "decimals", label: "Decimal places", type: "text", default: "", placeholder: msg("Automatic") },
      ] as PropDef[])
    : []),
  { name: "titleText", label: "Title text", type: "text", default: "", placeholder: msg("Automatic") },
  { name: "titleFontSize", label: "Title size", type: "number", default: 12, min: 6, max: 96 },
  { name: "titleColor", label: "Title color", type: "color", default: "" },
  { name: "titleFontFamily", label: "Title font", type: "font", default: "" },
  ...(grid
    ? ([
        { name: "gridlineColor", label: "Gridline color", type: "color", default: "" },
        { name: "gridlineWidth", label: "Gridline width", type: "number", default: 1, min: 0, max: 20 },
        { name: "gridlineStyle", label: "Gridline style", type: "select", default: "solid", options: [{ value: "solid", label: "Solid" }, { value: "dashed", label: "Dashed" }, { value: "dotted", label: "Dotted" }] },
      ] as PropDef[])
    : []),
];

const axis = (name: "categoryAxis" | "valueAxis", label: string): ObjectDef => ({
  name,
  label,
  toggle: "show",
  props: [
    { name: "show", label: "Show", type: "bool", default: true },
    { name: "title", label: "Show title", type: "bool", default: false },
    { name: "gridlines", label: "Gridlines", type: "bool", default: name === "valueAxis" },
    ...axisText(name === "valueAxis"),
  ],
});

/** The axis of a line or area chart, which numbers and dates make a scale. */
export const scaledAxis = (o: ObjectDef): ObjectDef => ({
  ...o,
  props: [...o.props.slice(0, 1), { name: "type", label: "Type", type: "select", default: "auto", options: [{ value: "auto", label: "Automatic" }, { value: "continuous", label: "Continuous" }, { value: "categorical", label: "Categorical" }] }, ...o.props.slice(1)],
});

const labelLook: PropDef[] = [
  { name: "fontSize", label: "Text size", type: "number", default: 11, min: 6, max: 96 },
  { name: "color", label: "Text color", type: "color", default: "" },
  { name: "fontFamily", label: "Font", type: "font", default: "" },
];
const labelProps: PropDef[] = [...labelLook, unitsProp, { name: "decimals", label: "Decimal places", type: "text", default: "", placeholder: msg("Automatic") }];
const dataLabels: ObjectDef = {
  name: "dataLabels",
  label: "Data labels",
  toggle: "show",
  props: [
    { name: "show", label: "Show", type: "bool", default: false },
    ...labelProps,
    {
      name: "position",
      label: "Position",
      type: "select",
      default: "auto",
      options: [
        { value: "auto", label: "Automatic" },
        { value: "insideEnd", label: "Inside end" },
        { value: "outsideEnd", label: "Outside end" },
        { value: "insideCenter", label: "Inside center" },
        { value: "insideBase", label: "Inside base" },
        { value: "above", label: "Above" },
        { value: "under", label: "Under" },
      ],
    },
  ],
};

const colors: ObjectDef = {
  name: "colors",
  label: "Colors",
  props: [{ name: "fill", label: "Default color", type: "color", default: "" }],
};

/** The color of one series, slice or point (`visuals/points.ts`). */
const pointColors: ObjectDef = { name: "pointColors", label: "Series and point colors", editor: "pointColors", props: [] };

/** Decimal places: as many as fit when empty. */
const decimals: PropDef = { name: "decimals", label: "Decimal places", type: "text", default: "", placeholder: msg("Automatic") };
/** The text of a card's label. */
const labelText: PropDef[] = [textColor, { name: "fontSize", label: "Text size", type: "number", default: 12, min: 6, max: 96 }, { name: "fontFamily", label: "Font", type: "font", default: "" }];

/** The look of a part of a table; a text size of 0 is that of the values. */
const partLook: PropDef[] = [textColor, { name: "background", label: "Background color", type: "color", default: "" }, { name: "fontSize", label: "Text size (0: as the values)", type: "number", default: 0, min: 0, max: 96 }];
const partFont: PropDef = { name: "fontFamily", label: "Font", type: "font", default: "" };
const partAlign: PropDef = { name: "align", label: "Alignment", type: "select", default: "auto", options: [{ value: "auto", label: "Automatic" }, { value: "left", label: "Left" }, { value: "center", label: "Center" }, { value: "right", label: "Right" }] };
const partWrap: PropDef = { name: "wrap", label: "Wrap text", type: "bool", default: false };
const tableLines: PropDef[] = [
  { name: "rowLines", label: "Row lines", type: "bool", default: true },
  { name: "rowLineColor", label: "Row line color", type: "color", default: "" },
  { name: "rowLineWidth", label: "Row line width", type: "number", default: 1, min: 0, max: 20 },
  { name: "columnLines", label: "Column lines", type: "bool", default: false },
  { name: "columnLineColor", label: "Column line color", type: "color", default: "" },
  { name: "columnLineWidth", label: "Column line width", type: "number", default: 1, min: 0, max: 20 },
  { name: "outlineColor", label: "Outline color", type: "color", default: "" },
  { name: "outlineWidth", label: "Outline width", type: "number", default: 1, min: 0, max: 20 },
  { name: "rowPadding", label: "Row padding (px)", type: "number", default: 4, min: 0, max: 60 },
  { name: "imageHeight", label: "Image height (px)", type: "number", default: 75, min: 8, max: 500 },
];
const tableHeaders: ObjectDef = { name: "headers", label: "Column headers", props: [...partLook, partFont, partAlign, partWrap] };
const tableCells: ObjectDef = {
  name: "cells",
  label: "Values",
  props: [
    textColor,
    { name: "background", label: "Background color", type: "color", default: "" },
    { name: "altColor", label: "Text color, every second row", type: "color", default: "" },
    { name: "altBackground", label: "Background color, every second row", type: "color", default: "" },
    partFont,
  ],
};
const tableColumns: ObjectDef = { name: "columnFormats", label: "Column widths and formats", editor: "tableColumns", props: [] };

const cartesianRoles = (axisLabel: string): RoleDef[] => [
  { name: "category", label: axisLabel, kind: "grouping", autoMax: 1 },
  { name: "series", label: "Legend", kind: "grouping", max: 1 },
  { name: "values", label: "Values", kind: "value" },
];

const pieRoles: RoleDef[] = [
  { name: "legend", label: "Legend", kind: "grouping" },
  { name: "values", label: "Values", kind: "value", max: 1 },
];

const pieLabels: ObjectDef = {
  name: "dataLabels",
  label: "Detail labels",
  toggle: "show",
  props: [
    { name: "show", label: "Show", type: "bool", default: true },
    {
      name: "content",
      label: "Label contents",
      type: "select",
      default: "category",
      options: [
        { value: "category", label: "Category, percent of total" },
        { value: "percent", label: "Percent of total" },
        { value: "value", label: "Data value" },
        { value: "name", label: "Category" },
        { value: "categoryValue", label: "Category, data value" },
        { value: "valuePercent", label: "Data value, percent of total" },
        { value: "all", label: "All" },
        { value: "none", label: "None" },
      ],
    },
    { name: "position", label: "Position", type: "select", default: "outside", options: [{ value: "outside", label: "Outside" }, { value: "inside", label: "Inside" }] },
    ...labelLook,
    { ...unitsProp, default: "none" } as PropDef,
    { name: "decimals", label: "Decimal places", type: "text", default: "", placeholder: msg("Automatic") },
  ],
};

export const VISUALS: VisualDef[] = [
  {
    type: "card",
    label: "Card",
    icon: CreditCard,
    roles: [
      { name: "values", label: "Fields", kind: "value", max: 1 },
      // A second measure shown under the value as a change: up or down, good or bad.
      { name: "delta", label: "Change", kind: "value", max: 1 },
    ],
    objects: [
      {
        name: "callout",
        label: "Callout value",
        props: [
          { name: "fontSize", label: "Text size", type: "number", default: 36, min: 12, max: 96 },
          { name: "fontFamily", label: "Font", type: "font", default: "" },
          { name: "displayUnits", label: "Display units", type: "select", default: "auto", options: [{ value: "auto", label: "Auto" }, { value: "none", label: "None" }, { value: "K", label: "Thousands" }, { value: "M", label: "Millions" }, { value: "B", label: "Billions" }] },
          decimals,
          textColor,
          { name: "align", label: "Alignment", type: "select", default: "center", options: [{ value: "left", label: "Left" }, { value: "center", label: "Center" }] },
        ],
      },
      {
        name: "label",
        label: "Category label",
        toggle: "show",
        props: [
          { name: "show", label: "Show", type: "bool", default: true },
          { name: "position", label: "Position", type: "select", default: "below", options: [{ value: "above", label: "Above the value" }, { value: "below", label: "Below the value" }] },
          ...labelText,
        ],
      },
      {
        name: "delta",
        label: "Change",
        props: [
          { name: "label", label: "Text after the change", type: "text", default: "", placeholder: msg("vs last year") },
          { name: "direction", label: "Direction", type: "select", default: "high", options: [{ value: "high", label: "High is good" }, { value: "low", label: "Low is good" }] },
        ],
      },
      { ...title, props: title.props.map((p) => (p.name === "show" ? { ...p, default: false } : p)) } as ObjectDef,
      background,
    ],
    size: { width: 240, height: 140 },
  },
  {
    type: "columnChart",
    label: "Clustered column chart",
    icon: ChartColumnBig,
    roles: cartesianRoles(msg("X-axis")),
    objects: [title, legend, axis("categoryAxis", msg("X-axis")), axis("valueAxis", msg("Y-axis")), dataLabels, colors, background],
    size: { width: 480, height: 300 },
  },
  {
    type: "barChart",
    label: "Clustered bar chart",
    icon: ChartBarBig,
    roles: cartesianRoles(msg("Y-axis")),
    objects: [title, legend, axis("categoryAxis", msg("Y-axis")), axis("valueAxis", msg("X-axis")), dataLabels, colors, background],
    size: { width: 480, height: 300 },
  },
  {
    type: "lineChart",
    label: "Line chart",
    icon: ChartLine,
    roles: cartesianRoles(msg("X-axis")),
    objects: [
      title,
      legend,
      scaledAxis(axis("categoryAxis", msg("X-axis"))),
      axis("valueAxis", msg("Y-axis")),
      {
        name: "lines",
        label: "Lines",
        props: [
          { name: "width", label: "Width", type: "number", default: 2, min: 1, max: 8 },
          { name: "markers", label: "Markers", type: "bool", default: false },
          { name: "smooth", label: "Smooth", type: "bool", default: false },
          { name: "style", label: "Style", type: "select", default: "solid", options: [{ value: "solid", label: "Solid" }, { value: "dashed", label: "Dashed" }, { value: "dotted", label: "Dotted" }] },
        ],
      },
      dataLabels,
      colors,
      background,
    ],
    size: { width: 560, height: 300 },
  },
  {
    type: "stackedColumnChart",
    label: "Stacked column chart",
    icon: ChartColumnStacked,
    roles: cartesianRoles(msg("X-axis")),
    objects: [title, legend, axis("categoryAxis", msg("X-axis")), axis("valueAxis", msg("Y-axis")), dataLabels, colors, background],
    size: { width: 480, height: 300 },
  },
  {
    type: "stackedBarChart",
    label: "Stacked bar chart",
    icon: ChartBarStacked,
    roles: cartesianRoles(msg("Y-axis")),
    objects: [title, legend, axis("categoryAxis", msg("Y-axis")), axis("valueAxis", msg("X-axis")), dataLabels, colors, background],
    size: { width: 480, height: 300 },
  },
  {
    type: "pieChart",
    label: "Pie chart",
    icon: ChartPie,
    roles: pieRoles,
    objects: [title, { ...legend, props: legend.props.map((p) => (p.name === "position" ? { ...p, default: "right" } : p)) } as ObjectDef, pieLabels, background],
    size: { width: 360, height: 280 },
  },
  {
    type: "donutChart",
    label: "Donut chart",
    icon: Disc,
    roles: pieRoles,
    objects: [title, { ...legend, props: legend.props.map((p) => (p.name === "position" ? { ...p, default: "right" } : p)) } as ObjectDef, pieLabels, background],
    size: { width: 360, height: 280 },
  },
  {
    type: "scatterChart",
    label: "Scatter chart",
    icon: ChartScatter,
    roles: [
      { name: "details", label: "Values", kind: "grouping", autoMax: 1 },
      { name: "legend", label: "Legend", kind: "grouping", max: 1 },
      { name: "x", label: "X-axis", kind: "value", max: 1 },
      { name: "y", label: "Y-axis", kind: "value", max: 1 },
      { name: "size", label: "Size", kind: "value", max: 1 },
    ],
    objects: [
      title,
      legend,
      {
        name: "axes",
        label: "Axes",
        props: [
          { name: "titles", label: "Show titles", type: "bool", default: true },
          { name: "gridlines", label: "Gridlines", type: "bool", default: true },
        ],
      },
      { name: "categoryAxis", label: "X-axis", props: axisText(true) },
      { name: "valueAxis", label: "Y-axis", props: axisText(true) },
      { name: "markers", label: "Markers", props: [{ name: "size", label: "Size", type: "number", default: 10, min: 4, max: 40 }] },
      background,
    ],
    size: { width: 480, height: 320 },
  },
  {
    type: "table",
    label: "Table",
    icon: Table2,
    roles: [{ name: "columns", label: "Columns", kind: "any" }],
    objects: [
      title,
      {
        name: "grid",
        label: "Grid",
        props: [
          { name: "fontSize", label: "Text size", type: "number", default: 12, min: 8, max: 24 },
          ...tableLines,
          { name: "banded", label: "Banded rows", type: "bool", default: false },
        ],
      },
      { name: "totals", label: "Totals", toggle: "show", props: [{ name: "show", label: "Show", type: "bool", default: true }, ...partLook] },
      tableHeaders,
      tableCells,
      tableColumns,
      background,
    ],
    size: { width: 480, height: 320 },
  },
];

VISUALS.push(
  {
    type: "matrix",
    label: "Matrix",
    icon: Grid3x3,
    roles: [
      { name: "rows", label: "Rows", kind: "grouping" },
      { name: "columns", label: "Columns", kind: "grouping" },
      { name: "values", label: "Values", kind: "value" },
    ],
    objects: [
      title,
      {
        name: "grid",
        label: "Grid",
        props: [
          { name: "fontSize", label: "Text size", type: "number", default: 12, min: 8, max: 24 },
          ...tableLines,
          { name: "banded", label: "Banded rows", type: "bool", default: false },
          { name: "columns", label: "Column widths", type: "select", default: "auto", options: [{ value: "auto", label: "Automatic" }, { value: "fixed", label: "Fixed" }] },
          { name: "columnWidth", label: "Column width (px)", type: "number", default: 100, min: 0, max: 2000 },
        ],
      },
      {
        name: "totals",
        label: "Totals",
        props: [
          { name: "rows", label: "Row totals", type: "bool", default: true },
          { name: "columns", label: "Column totals", type: "bool", default: true },
          { name: "subtotals", label: "Subtotals", type: "bool", default: true },
          ...partLook,
        ],
      },
      { name: "subtotals", label: "Subtotals", props: partLook },
      { name: "columnTotals", label: "Total column", props: partLook },
      tableHeaders,
      {
        name: "rowHeaders",
        label: "Row headers",
        props: [...partLook, partFont, partAlign, partWrap, { name: "indent", label: "Indent (px)", type: "number", default: 16, min: 0, max: 100 }, { name: "buttons", label: "Expand buttons", type: "bool", default: true }, { name: "buttonColor", label: "Button color", type: "color", default: "" }, { name: "buttonSize", label: "Button size", type: "number", default: 12, min: 6, max: 40 }],
      },
      tableCells,
      tableColumns,
      background,
    ],
    size: { width: 520, height: 340 },
  },
  {
    type: "slicer",
    label: "Slicer",
    icon: ListFilter,
    roles: [{ name: "field", label: "Field", kind: "grouping", max: 1 }],
    objects: [
      {
        name: "slicer",
        label: "Slicer settings",
        props: [
          {
            name: "style",
            label: "Style",
            type: "select",
            default: "list",
            options: [
              { value: "list", label: "Vertical list" },
              { value: "tiles", label: "Tiles" },
              { value: "dropdown", label: "Dropdown" },
              { value: "between", label: "Between" },
              { value: "relative", label: "Relative date" },
            ],
          },
        ],
      },
      {
        name: "selection",
        label: "Selection",
        props: [
          { name: "multi", label: "Multi-select without Ctrl", type: "bool", default: false },
          { name: "selectAll", label: "Show \"Select all\"", type: "bool", default: true },
          { name: "search", label: "Search", type: "bool", default: true },
        ],
      },
      {
        name: "header",
        label: "Slicer header",
        toggle: "show",
        props: [
          { name: "show", label: "Show", type: "bool", default: true },
          { name: "text", label: "Text", type: "text", default: "", placeholder: msg("Automatic") },
          { name: "fontSize", label: "Text size", type: "number", default: 12, min: 8, max: 40 },
          { name: "fontFamily", label: "Font", type: "font", default: "" },
          textColor,
          { name: "background", label: "Background color", type: "color", default: "" },
        ],
      },
      {
        name: "items",
        label: "Values",
        props: [{ name: "fontSize", label: "Text size", type: "number", default: 12, min: 6, max: 96 }, textColor, { name: "fontFamily", label: "Font", type: "font", default: "" }, { name: "background", label: "Background color", type: "color", default: "" }],
      },
      { ...title, props: title.props.map((p) => (p.name === "show" ? { ...p, default: false } : p)) } as ObjectDef,
      background,
    ],
    size: { width: 200, height: 240 },
  },
  {
    type: "textbox",
    label: "Text box",
    icon: Type,
    roles: [],
    decor: true,
    objects: [
      {
        name: "text",
        label: "Text",
        props: [
          { name: "content", label: "Text", type: "text", default: "", multiline: true },
          { name: "fontSize", label: "Text size", type: "number", default: 16, min: 8, max: 96 },
          { name: "fontFamily", label: "Font", type: "font", default: "" },
          { name: "bold", label: "Bold", type: "bool", default: false },
          { name: "align", label: "Alignment", type: "select", default: "left", options: [{ value: "left", label: "Left" }, { value: "center", label: "Center" }, { value: "right", label: "Right" }] },
          { name: "color", label: "Color", type: "color", default: "" },
          { name: "fit", label: "Shrink text that doesn't fit", type: "bool", default: false },
        ],
      },
      off(background),
    ],
    size: { width: 320, height: 64 },
  },
  {
    type: "image",
    label: "Image",
    icon: Image,
    // A measure that writes a picture, drawn in place of a chosen file. A ticked field only
    // goes here when it is one (`roleFor`): a tick isn't to replace a logo.
    roles: [{ name: "picture", label: msg("Picture from data"), kind: "value", max: 1, autoMax: 0 }],
    decor: true,
    objects: [
      {
        name: "image",
        label: "Image",
        props: [
          { name: "fit", label: "Scaling", type: "select", default: "contain", options: [{ value: "contain", label: "Fit" }, { value: "cover", label: "Fill" }, { value: "fill", label: "Stretch" }] },
          { name: "alt", label: "Alt text", type: "text", default: "" },
        ],
      },
      off(background),
    ],
    size: { width: 240, height: 160 },
  },
  {
    type: "shape",
    label: "Shape",
    icon: Shapes,
    roles: [],
    decor: true,
    objects: [
      {
        name: "shape",
        label: "Shape",
        props: [
          {
            name: "kind",
            label: "Shape",
            type: "select",
            default: "roundedRectangle",
            options: [
              { value: "rectangle", label: "Rectangle" },
              { value: "roundedRectangle", label: "Rounded rectangle" },
              { value: "ellipse", label: "Oval" },
              { value: "line", label: "Line" },
              { value: "arrow", label: "Arrow" },
            ],
          },
          { name: "fillShow", label: "Show fill", type: "bool", default: true },
          { name: "fill", label: "Fill", type: "color", default: "" },
          { name: "transparency", label: "Fill transparency (%)", type: "number", default: 0, min: 0, max: 100 },
          { name: "outlineShow", label: "Show outline", type: "bool", default: true },
          { name: "outline", label: "Outline", type: "color", default: "" },
          { name: "weight", label: "Outline width", type: "number", default: 2, min: 0, max: 20 },
          { name: "outlineTransparency", label: "Outline transparency (%)", type: "number", default: 0, min: 0, max: 100 },
          { name: "radius", label: "Rounded corners (px)", type: "number", default: 0, min: 0, max: 100 },
        ],
      },
    ],
    size: { width: 200, height: 120 },
  },
);

extendRegistry(VISUALS, VISUAL_KEYWORDS, { axisText, labelLook, title, background, legend, axis, scaledAxis, dataLabels, colors, cartesianRoles, pointColors, decimals, textColor, labelText });
// Buttons and page navigators (v1.3): they act when clicked in reading view, or
// Ctrl+clicked while editing, as in Power BI.
const buttonState = (name: string, label: string): ObjectDef => ({
  name,
  label,
  props: [
    { name: "fill", label: "Fill", type: "color", default: "" },
    { name: "transparency", label: "Fill transparency (%)", type: "number", default: 0, min: 0, max: 100 },
    { name: "color", label: "Text color", type: "color", default: "" },
  ],
});

VISUALS.push(
  {
    type: "actionButton",
    label: "Button",
    icon: RectangleHorizontal,
    roles: [],
    decor: true,
    objects: [
      {
        name: "button",
        label: "Button",
        props: [
          {
            name: "kind",
            label: "Icon",
            type: "select",
            default: "blank",
            options: [
              { value: "blank", label: "Blank" },
              { value: "back", label: "Back" },
              { value: "bookmark", label: "Bookmark" },
              { value: "pageNavigation", label: "Page navigation" },
              { value: "drillthrough", label: "Drill through" },
              { value: "information", label: "Information" },
              { value: "leftArrow", label: "Left arrow" },
              { value: "rightArrow", label: "Right arrow" },
              { value: "help", label: "Help" },
              { value: "reset", label: "Reset" },
              { value: "qna", label: "Questions" },
            ],
          },
          { name: "iconColor", label: "Icon color", type: "color", default: "" },
          { name: "text", label: "Text", type: "text", default: "" },
          { name: "fontSize", label: "Text size", type: "number", default: 14, min: 6, max: 96 },
          { name: "fontFamily", label: "Font", type: "font", default: "" },
          { name: "color", label: "Text color", type: "color", default: "" },
          { name: "bold", label: "Bold", type: "bool", default: true },
          { name: "align", label: "Alignment", type: "select", default: "center", options: [{ value: "left", label: "Left" }, { value: "center", label: "Center" }, { value: "right", label: "Right" }] },
          { name: "valign", label: "Vertical alignment", type: "select", default: "middle", options: [{ value: "top", label: "Top" }, { value: "middle", label: "Middle" }, { value: "bottom", label: "Bottom" }] },
          { name: "fillShow", label: "Show fill", type: "bool", default: true },
          { name: "fill", label: "Fill", type: "color", default: "" },
          { name: "image", label: "Image", type: "image", default: "" },
          { name: "fit", label: "Scaling", type: "select", default: "contain", options: [{ value: "contain", label: "Fit" }, { value: "cover", label: "Fill" }, { value: "none", label: "Actual size" }] },
          { name: "transparency", label: "Fill transparency (%)", type: "number", default: 0, min: 0, max: 100 },
          { name: "border", label: "Border", type: "bool", default: true },
          { name: "borderColor", label: "Border color", type: "color", default: "" },
          { name: "borderWidth", label: "Border width", type: "number", default: 1, min: 0, max: 20 },
          { name: "borderTransparency", label: "Border transparency (%)", type: "number", default: 0, min: 0, max: 100 },
          { name: "rounded", label: "Rounded corners", type: "bool", default: true },
          { name: "radius", label: "Rounded corners (px)", type: "number", default: 8, min: 0, max: 100 },
        ],
      },
      buttonState("hover", "On hover"),
      buttonState("pressed", "On press"),
      {
        name: "action",
        label: "Action",
        toggle: "show",
        props: [
          { name: "show", label: "Show", type: "bool", default: true },
          {
            name: "type",
            label: "Type",
            type: "select",
            default: "auto",
            options: [
              { value: "auto", label: "Same as the icon" },
              { value: "back", label: "Back" },
              { value: "bookmark", label: "Bookmark" },
              { value: "pageNavigation", label: "Page navigation" },
              { value: "drillthrough", label: "Drill through" },
              { value: "none", label: "None" },
            ],
          },
          { name: "bookmark", label: "Bookmark", type: "bookmark", default: "" },
          { name: "page", label: "Destination", type: "page", default: "" },
          { name: "tooltip", label: "Tooltip", type: "text", default: "" },
        ],
      },
    ],
    size: { width: 160, height: 48 },
  },
  {
    type: "pageNavigator",
    label: "Page navigator",
    icon: GalleryHorizontal,
    roles: [],
    decor: true,
    objects: [
      {
        name: "navigator",
        label: "Pages",
        props: [
          { name: "orientation", label: "Orientation", type: "select", default: "horizontal", options: [{ value: "horizontal", label: "Horizontal" }, { value: "vertical", label: "Vertical" }] },
          { name: "showHidden", label: "Show hidden pages", type: "bool", default: false },
          { name: "fontSize", label: "Text size", type: "number", default: 13, min: 8, max: 40 },
          { name: "fill", label: "Fill", type: "color", default: "" },
          { name: "selectedFill", label: "Selected fill", type: "color", default: "" },
          { name: "color", label: "Text color", type: "color", default: "" },
        ],
      },
    ],
    size: { width: 560, height: 44 },
  },
);
Object.assign(VISUAL_KEYWORDS, {
  actionButton: ["button", "back", "bookmark", "navigation", "link", "action"],
  pageNavigator: ["pages", "navigation", "tabs", "menu"],
});

// Every visual can have a title, a background and a border, as in Power BI: off for text
// boxes, images, shapes and buttons.
for (const v of VISUALS) {
  const has = (name: string) => v.objects.some((o) => o.name === name);
  if (!has("background")) v.objects.push(off(background));
  if (!has("title")) v.objects.splice(-1, 0, off(title));
}

export const visualDef = (type: string): VisualDef | undefined => VISUALS.find((v) => v.type === type);

/** A formatting property's value, falling back to the registry default. */
export function prop<T>(objects: Record<string, Record<string, unknown>> | undefined, def: VisualDef | undefined, object: string, name: string): T {
  const set = objects?.[object]?.[name];
  if (set !== undefined) return set as T;
  const p = def?.objects.find((o) => o.name === object)?.props.find((x) => x.name === name);
  // The report theme's visual styles come between the visual's own and the defaults.
  const themed = def && p ? themeDefault(def.type, object, name) : undefined;
  if (themed !== undefined && fits(p!, themed)) return themed as T;
  return p?.default as T;
}

/** Whether a theme's value can stand for a property (right type, a known option). */
function fits(p: PropDef, v: unknown): boolean {
  if (p.type === "select") return p.options.some((o) => o.value === v);
  if (p.type === "number") return typeof v === "number" && (p.min === undefined || v >= p.min) && (p.max === undefined || v <= p.max);
  return typeof v === typeof p.default;
}
