// The format pane's colours by series or point.
import { useEffect, useState } from "react";
import { dataJson } from "../state/dataview";
import type { DistinctValues } from "../bridge/generated/DistinctValues";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { Visual } from "../bridge/generated/Visual";
import { formatValue } from "../format";
import { useLanguage, useT } from "../i18n";
import { useApp } from "../state/app";
import { columnOf, editVisual, projectionName } from "../state/report";
import { visualSurface } from "./colorChoice";
import { pageColors } from "./ColorPicker";
import { Control } from "./VisualizationsPane";
import { useViewedRoles } from "./data";
import { cfKey } from "./visuals/conditional";
import { coloredBy, valueKey } from "./visuals/points";

/** Most values offered. */
const MAX = 50;

export function PointColors({ model, page, visual }: { model: Model; page: Page; visual: Visual }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const edit = useApp((s) => s.edit);
  const roles = useViewedRoles();
  const [list, setList] = useState<DistinctValues | null>(null);
  const { field, fields } = coloredBy(visual);
  const id = field ? cfKey(field) : "";
  useEffect(() => {
    let live = true;
    setList(null);
    if (field)
      dataJson<DistinctValues>({ type: "fieldValues", field: { ...field, aggregation: null }, filters: [], search: null, limit: MAX, roles })
        .then((d) => live && setList(d))
        .catch(() => {});
    return () => {
      live = false;
    };
    // `id` stands for the field.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, roles]);
  const set = (visual.objects?.pointColors ?? {}) as Record<string, string>;
  const col = field && columnOf(model, field.field);
  const items = fields.map((p) => ({ key: cfKey(p), name: projectionName(model, p, t) }));
  for (const v of list?.values ?? []) if (v.key !== null) items.push({ key: valueKey(v.key), name: formatValue(v.value, col?.dataType ?? "String", col?.formatString, locale) || v.key });
  // Those with a colour that aren't among the first values.
  for (const k of Object.keys(set)) if (k.startsWith("=") && field && !items.some((i) => i.key === k)) items.push({ key: k, name: k.slice(1) });
  const change = (key: string, value: unknown) =>
    edit(
      "Format visual",
      editVisual(page.id, visual.id, (v) => {
        const { [key]: _, ...rest } = (v.objects?.pointColors ?? {}) as Record<string, string>;
        const next = value ? { ...rest, [key]: value as string } : rest;
        const { pointColors: _old, ...objects } = v.objects ?? {};
        return { ...v, objects: Object.keys(next).length ? { ...objects, pointColors: next } : objects };
      }),
    );
  const surface = visualSurface(page, visual, pageColors());
  if (!items.length) return <p className="pane-hint">{t("Nothing here has colors of its own.")}</p>;
  return (
    <div className="format-body" data-testid="point-colors">
      {items.map((i) => (
        <Control key={i.key} p={{ name: i.key, label: i.name, type: "color", default: "" }} value={set[i.key] ?? ""} onChange={(v) => void change(i.key, v)} check={surface ? { as: "mark", against: surface } : null} />
      ))}
    </div>
  );
}
