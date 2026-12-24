// The multi-row card (Power BI's new card): several values, each a callout with its
// label, laid out in a row that wraps (or in a set number of columns).
import type { CSSProperties, ReactNode } from "react";
import type { Model } from "../../bridge/generated/Model";
import type { Visual } from "../../bridge/generated/Visual";
import { useLanguage, useT } from "../../i18n";
import { projectionName } from "../../state/report";
import type { VisualData } from "../data";
import { prop, visualDef } from "../registry";
import { textStyle } from "./textStyle";
import { useFit } from "./useFit";
import { fmt, projectionFormat, withUnits } from "./common";

export function MultiRowCard({ visual, model, data }: { visual: Visual; model: Model; data: VisualData }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const def = visualDef("multiRowCard");
  const o = visual.objects;
  const fields = visual.roles.values ?? [];
  const units = prop<string>(o, def, "callout", "displayUnits");
  const columns = prop<number>(o, def, "layout", "columns");
  const accent = prop<boolean>(o, def, "layout", "accent");
  const bar = accent ? ({ [prop<string>(o, def, "layout", "accentAt") === "right" ? "borderRight" : "borderLeft"]: `${prop<number>(o, def, "layout", "accentWidth")}px solid ${prop<string>(o, def, "layout", "accentColor") || "var(--chart-1, var(--accent))"}` } as CSSProperties) : undefined;
  // Reference labels are shared out evenly, in order; the last value has what is over.
  const labels = visual.roles.reference ?? [];
  const each = Math.max(1, Math.floor(labels.length / Math.max(1, fields.length)));
  const labelUnits = prop<string>(o, def, "reference", "displayUnits");
  const show = (role: string, i: number, p: (typeof fields)[number], units: string, decimals?: string) => {
    const raw = data.columns.get(`${role}:${i}`)?.get(0);
    const f = projectionFormat(model, p);
    return raw === null || raw === undefined ? t("(Blank)") : typeof raw === "number" && f.type !== "String" ? withUnits(raw, units, f, locale, decimals) : fmt(raw, f, locale);
  };
  const showLabel = prop<boolean>(o, def, "label", "show");
  return (
    <div className="multi-card" style={columns > 0 ? { gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` } : undefined}>
      {fields.map((p, i) => {
        const raw = data.columns.get(`values:${i}`)?.get(0);
        const f = projectionFormat(model, p);
        const text = show("values", i, p, units, prop<string>(o, def, "callout", "decimals"));
        const last = i === fields.length - 1;
        return (
          <div key={i} className="multi-card-item" data-callout={i} style={bar}>
            <Callout blank={raw == null} style={textStyle(o, def, "callout")} title={raw == null ? undefined : fmt(raw, f, locale)}>
              {text}
            </Callout>
            {showLabel && <div className="card-label" style={textStyle(o, def, "label")}>{projectionName(model, p, t)}</div>}
            {labels.length > i * each && (
              <dl className="multi-card-reference" style={textStyle(o, def, "reference")}>
                {labels.slice(i * each, last ? undefined : (i + 1) * each).map((r, k) => (
                  <div key={k}>
                    <dt>{projectionName(model, r, t)}</dt>
                    <dd className="tabular">{show("reference", i * each + k, r, labelUnits)}</dd>
                  </div>
                ))}
              </dl>
            )}
          </div>
        );
      })}
    </div>
  );
}

function Callout({ blank, style, title, children }: { blank: boolean; style: CSSProperties; title?: string; children: ReactNode }) {
  const size = Number(style.fontSize);
  const ref = useFit<HTMLDivElement>({ size, on: true, floor: 0.25, spare: size * 0.2 });
  return (
    <div ref={ref} className={`card-value tabular ${blank ? "is-blank" : ""}`} style={style} title={title}>
      {children}
    </div>
  );
}
