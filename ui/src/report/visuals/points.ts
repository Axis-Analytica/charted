// The colour of one series or point. Kept in `objects.pointColors` by key: a value field's
// (`cfKey`), or `=` and the value of the field that gives the series, slices or points.
import type { Projection } from "../../bridge/generated/Projection";
import type { Visual } from "../../bridge/generated/Visual";
import { cfKey } from "./conditional";

const HEX = /^#[0-9a-f]{6}$/i;

export const valueKey = (key: string | null | undefined) => `=${key ?? ""}`;

/** The colour set for a field or a value, if one is. */
export function pointColor(visual: Visual, key: Projection | string | null | undefined): string | undefined {
  const all = visual.objects?.pointColors as Record<string, unknown> | undefined;
  const c = all?.[key && typeof key === "object" ? cfKey(key) : valueKey(key)];
  return typeof c === "string" && HEX.test(c) ? c : undefined;
}

/** What has a colour each: the values of a field, or the value fields themselves. */
export function coloredBy(v: Visual): { field?: Projection; fields: Projection[] } {
  const r = v.roles;
  const fields = [...(r.values ?? []), ...(r.lineValues ?? [])];
  switch (v.visualType) {
    case "pieChart":
    case "donutChart":
      return { field: r.legend?.[0], fields: [] };
    case "scatterChart":
      return { field: r.legend?.[0], fields: [] };
    case "treemap":
      return { field: r.group?.[0], fields: [] };
    case "funnel":
      return { field: r.category?.[0], fields: [] };
    default: {
      if (r.series?.length) return { field: r.series[0], fields: r.lineValues ?? [] };
      // Lines have one colour from end to end.
      const bars = !/line|area/i.test(v.visualType);
      return { field: bars && fields.length === 1 ? r.category?.[0] : undefined, fields };
    }
  }
}
