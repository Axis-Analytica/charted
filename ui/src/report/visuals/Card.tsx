import { ArrowDownRight, ArrowUpRight } from "lucide-react";
import { fontStack } from "../../design/fontNames";
import type { Model } from "../../bridge/generated/Model";
import type { Visual } from "../../bridge/generated/Visual";
import { useLanguage, useT } from "../../i18n";
import { projectionName } from "../../state/report";
import type { VisualData } from "../data";
import { prop, visualDef } from "../registry";
import { textStyle } from "./textStyle";
import { useFit } from "./useFit";
import { projectionFormat, withUnits, fmt } from "./common";

export function Card({ visual, model, data }: { visual: Visual; model: Model; data: VisualData }) {
  const { t } = useT();
  const locale = useLanguage((s) => s.locale);
  const def = visualDef("card");
  const size = prop<number>(visual.objects, def, "callout", "fontSize");
  const callout = useFit<HTMLDivElement>({ size, on: true, floor: 0.25, spare: size * 0.2 });
  const p = visual.roles.values?.[0];
  if (!p) return null;
  const raw = data.columns.get("values:0")?.get(0);
  const f = projectionFormat(model, p);
  const units = prop<string>(visual.objects, def, "callout", "displayUnits");
  // A title that already names the value ("Total sales") makes the label a repeat.
  const own = visual.objects?.title?.text;
  const repeated = prop<boolean>(visual.objects, def, "title", "show") && typeof own === "string" && own.trim().toLowerCase() === projectionName(model, p).toLowerCase();
  const text = raw === null || raw === undefined ? "(Blank)" : typeof raw === "number" && f.type !== "String" ? withUnits(raw, units, f, locale, prop<string>(visual.objects, def, "callout", "decimals")) : fmt(raw, f, locale);
  const align = prop<string>(visual.objects, def, "callout", "align");
  const above = prop<string>(visual.objects, def, "label", "position") === "above";
  const label = prop<boolean>(visual.objects, def, "label", "show") && !repeated && <div className="card-label" style={textStyle(visual.objects, def, "label")}>{projectionName(model, p, t)}</div>;
  // The change: a second measure, read as good or bad by its sign.
  const d = visual.roles.delta?.[0];
  const change = d ? data.columns.get("delta:0")?.get(0) : undefined;
  const df = d ? projectionFormat(model, d) : f;
  // A change too small to show is no change (not a red "+0.0%").
  const sign = typeof change === "number" && fmt(change, df, locale) !== fmt(0, df, locale) && fmt(change, df, locale) !== fmt(-0, df, locale) ? Math.sign(change) : 0;
  const good = sign === 0 ? null : (sign > 0) === (prop<string>(visual.objects, def, "delta", "direction") !== "low");
  const after = prop<string>(visual.objects, def, "delta", "label");
  return (
    <div className={`card-visual ${align === "left" ? "is-start" : ""}`}>
      {above && label}
      <div ref={callout} className={`card-value tabular ${raw == null ? "is-blank" : ""}`} style={{ fontSize: size, color: prop<string>(visual.objects, def, "callout", "color") || undefined, fontFamily: fontStack(prop<string>(visual.objects, def, "callout", "fontFamily")) ?? "var(--report-callout-font, inherit)" }} title={raw == null ? undefined : fmt(raw, f, locale)}>
        {text}
      </div>
      {!above && label}
      {d && change != null && (
        <div className={`card-delta tabular ${good === null ? "" : good ? "is-good" : "is-bad"}`} data-testid="card-delta">
          <span className="card-delta-value">
            {sign > 0 ? <ArrowUpRight size={13} aria-hidden /> : sign < 0 ? <ArrowDownRight size={13} aria-hidden /> : null}
            {fmt(sign === 0 && typeof change === "number" ? 0 : change, df, locale)}
          </span>
          {after && <span className="card-delta-label">{after}</span>}
        </div>
      )}
    </div>
  );
}
