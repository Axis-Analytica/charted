// The format pane's settings for one column of a table or matrix.
import { useState } from "react";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { Visual } from "../bridge/generated/Visual";
import { msg, useT } from "../i18n";
import { useApp } from "../state/app";
import { editVisual, projectionName } from "../state/report";
import type { PropDef } from "./registry";
import { checkFor, type ColorCheck } from "./colorChoice";
import { pageColors } from "./ColorPicker";
import { Control } from "./VisualizationsPane";
import { cfKey } from "./visuals/conditional";

const AUTO = { value: "", label: msg("Automatic") };
const PROPS: PropDef[] = [
  { name: "width", label: msg("Width (px)"), type: "text", default: "", placeholder: msg("Automatic") },
  { name: "align", label: msg("Alignment"), type: "select", default: "", options: [AUTO, { value: "left", label: msg("Left") }, { value: "center", label: msg("Center") }, { value: "right", label: msg("Right") }] },
  { name: "displayUnits", label: msg("Display units"), type: "select", default: "", options: [AUTO, { value: "none", label: msg("None") }, { value: "K", label: msg("Thousands") }, { value: "M", label: msg("Millions") }, { value: "B", label: msg("Billions") }] },
  { name: "decimals", label: msg("Decimal places"), type: "text", default: "", placeholder: msg("Automatic") },
  { name: "color", label: msg("Text color"), type: "color", default: "" },
  { name: "background", label: msg("Background color"), type: "color", default: "" },
];

export function TableColumns({ model, page, visual }: { model: Model; page: Page; visual: Visual }) {
  const { t } = useT();
  const edit = useApp((s) => s.edit);
  const fields = visual.visualType === "matrix" ? [...(visual.roles.values ?? [])] : (visual.roles.columns ?? []);
  const [chosen, setChosen] = useState("");
  const p = fields.find((f) => cfKey(f) === chosen) ?? fields[0];
  if (!p) return <p className="pane-hint">{t("Add a field to format its column.")}</p>;
  const key = cfKey(p);
  const all = (visual.objects?.columnFormats ?? {}) as Record<string, Record<string, unknown>>;
  const change = (name: string, value: unknown) => {
    let v = value;
    if (name === "width") {
      const n = Number(value);
      v = value === "" || !Number.isFinite(n) ? "" : Math.min(2000, Math.max(0, n));
    }
    void edit(
      "Format visual",
      editVisual(page.id, visual.id, (x) => {
        const { columnFormats, ...objects } = x.objects ?? {};
        const { [key]: old, ...others } = (columnFormats ?? {}) as Record<string, Record<string, unknown>>;
        const { [name]: _, ...rest } = old ?? {};
        const own = v === "" ? rest : { ...rest, [name]: v };
        const next = Object.keys(own).length ? { ...others, [key]: own } : others;
        return { ...x, objects: Object.keys(next).length ? { ...objects, columnFormats: next } : objects };
      }),
    );
  };
  const own = (name: string) => String(all[key]?.[name] ?? "");
  // A column's own colours go before those of all values.
  const check = (name: string): ColorCheck | null => {
    if (name !== "color" && name !== "background") return null;
    const other = own(name === "color" ? "background" : "color");
    const rest = checkFor(page, visual, "cells", name, pageColors());
    return other ? { as: name === "color" ? "text" : "under", against: other } : rest;
  };
  return (
    <div className="format-body" data-testid="table-columns">
      <label className="field">
        <span className="field-label">{t("Column")}</span>
        <select className="select" value={key} onChange={(e) => setChosen(e.target.value)}>
          {fields.map((f, i) => (
            <option key={i} value={cfKey(f)}>
              {projectionName(model, f, t)}
            </option>
          ))}
        </select>
      </label>
      {PROPS.map((d) => (
        <Control key={`${key}${d.name}`} p={d} value={all[key]?.[d.name] ?? ""} onChange={(v) => change(d.name, v)} check={check(d.name)} />
      ))}
    </div>
  );
}
