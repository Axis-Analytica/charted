// Show SQL: the query behind a visual or a measure, and what the measure and each of its
// variables come to at one point of the visual. Read only. The core computes it all
// (crates/core/src/explain.rs) from the visual's own query, so the values are those the
// visual shows under its filters, slicers, selections and roles.
import { Copy } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { errorMessage, isApiError, transport } from "../bridge";
import type { Explained } from "../bridge/generated/Explained";
import type { ExplainedVariable } from "../bridge/generated/ExplainedVariable";
import type { ExplainPoint } from "../bridge/generated/ExplainPoint";
import type { MeasureDraft } from "../bridge/generated/MeasureDraft";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { Projection } from "../bridge/generated/Projection";
import type { Visual } from "../bridge/generated/Visual";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { copyToClipboard } from "../kit/copy";
import { Dialog } from "../kit/Dialog";
import { Banner, Spinner } from "../kit/misc";
import { useApp } from "../state/app";
import { dataJson } from "../state/dataview";
import { drillFilters, useDrillThrough } from "../state/drillthrough";
import { visualTitle } from "../state/report";
import { isDataVisual } from "../state/selection";
import { toast } from "../state/toasts";
import { useViewedRoles, visualContext } from "./data";
import { formatSql } from "./formatSql";
import { visualDef } from "./registry";
import { cfKey } from "./visuals/conditional";

interface Asked {
  page: string;
  visual: string | null;
  point: ExplainPoint | null;
  value: Projection | null;
  /** A measure as it stands in the formula bar. */
  draft: MeasureDraft | null;
}

const useSql = create<{ asked: Asked | null }>()(() => ({ asked: null }));

export const askSql = (page: Page, visual: Visual, point?: { fields: Projection[]; tuple: (string | null)[]; value?: Projection } | null) =>
  useSql.setState({ asked: { page: page.id, visual: visual.id, point: point?.fields.length ? { fields: point.fields, keys: point.tuple } : null, value: point?.value ?? null, draft: null } });

/** For a measure being edited: in the context of `visual`, or of a card on the page. */
export const askMeasureSql = (page: Page, visual: Visual | null, draft: MeasureDraft) => useSql.setState({ asked: { page: page.id, visual: visual?.id ?? null, point: null, value: null, draft } });

export function SqlDialog() {
  const asked = useSql((s) => s.asked);
  const model = useApp((s) => s.state?.project?.model);
  const page = model?.report.pages.find((p) => p.id === asked?.page);
  // Its visual or page can go: with the project, or by an agent's hand.
  const there = !!page && (!asked?.visual || page.visuals.some((v) => v.id === asked.visual));
  useEffect(() => {
    if (asked && !there) useSql.setState({ asked: null });
  }, [asked, there]);
  return asked && model && page && there ? <Open asked={asked} model={model} page={page} /> : null;
}

const TAG = "explain";
const samePoint = (a: (string | null)[], b: (string | null)[]) => a.length === b.length && a.every((x, i) => x === b[i]);

function Open({ asked, model, page }: { asked: Asked; model: Model; page: Page }) {
  const { t } = useT();
  const { draft, visual, value, point } = asked;
  const set = (patch: Partial<Asked>) => useSql.setState({ asked: { ...asked, ...patch } });
  const close = () => useSql.setState({ asked: null });
  const [found, setFound] = useState<Explained | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  // (A visual's own query doesn't have the measure being typed.)
  const [whole, setWhole] = useState(!draft);
  const roles = useViewedRoles();
  // Where the point came from, kept in the list although it is a subtotal or past its end.
  const [clicked] = useState(point);

  const key = JSON.stringify(asked);
  useEffect(() => {
    let live = true;
    const v = page.visuals.find((x) => x.id === visual);
    const context = v ? visualContext(v, page) : { filters: drillFilters(useDrillThrough.getState().current, page.id), highlight: [], roles };
    setLoading(true);
    dataJson<Explained>({ type: "explain", visual, page: page.id, value, draft, point, tag: TAG, ...context }).then(
      (x) => {
        if (!live) return;
        setFound(x);
        setError(null);
        setLoading(false);
      },
      (e) => {
        if (!live || (isApiError(e) && e.code === "cancelled")) return;
        setError(errorMessage(e));
        setLoading(false);
      },
    );
    return () => {
      live = false;
      void transport.data({ type: "cancel", tags: [TAG] }).catch(() => {});
    };
    // The dialog is about the moment it was opened, and what is chosen in it since.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const name = (v: Visual) => visualTitle(model, v, t) || t(visualDef(v.visualType)?.label ?? "Visual");
  const contexts = page.visuals.filter((v) => isDataVisual(v.visualType) && v.visualType !== "slicer" && Object.values(v.roles).some((r) => r?.length));
  const text = (keys: (string | null)[]) => keys.map((k) => (k === null ? t("(Blank)") : k === "" ? "\"\"" : k)).join(" / ");
  const points = found?.points ?? [];
  const at = point ? points.findIndex((p) => samePoint(p, point.keys) && point.fields.length === found?.fields.length) : -1;
  const isClicked = !!point && !!clicked && point.fields.length === clicked.fields.length && samePoint(point.keys, clicked.keys);
  const values = found?.values ?? [];
  const chosen = found?.value?.value;
  const sql = useMemo(() => {
    const s = found && ((whole ? found.visualSql : null) ?? found.valueSql ?? found.visualSql);
    return s ? formatSql(s) : "";
  }, [found, whole]);
  const viewed = roles.map((r) => model.roles?.find((x) => x.id === r)?.name ?? r);
  const subject = found?.value?.name ?? "";

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={draft ? t("SQL and variables of the measure") : t("SQL behind \"%1\"", name(page.visuals.find((v) => v.id === visual)!))}
      width={860}
      footer={
        <>
          <Button
            variant="secondary"
            icon={<Copy size={14} />}
            isDisabled={!sql}
            onPress={() =>
              void copyToClipboard(Promise.resolve(sql)).then(
                () => toast({ kind: "success", title: t("Copied the SQL") }),
                (e) => toast({ kind: "error", title: errorMessage(e) }),
              )
            }
          >
            {t("Copy SQL")}
          </Button>
          <Button variant="primary" onPress={close}>
            {t("Close")}
          </Button>
        </>
      }
    >
      <div className="sql-choices">
        {draft ? (
          <label className="field">
            <span className="field-label">{t("In the context of")}</span>
            <select className="select" value={visual ?? ""} onChange={(e) => set({ visual: e.target.value || null, point: null })}>
              <option value="">{t("The page: its filters and slicers")}</option>
              {contexts.map((v) => (
                <option key={v.id} value={v.id}>
                  {name(v)}
                </option>
              ))}
            </select>
          </label>
        ) : (
          values.length > 0 && (
            <label className="field">
              <span className="field-label">{t("Value")}</span>
              <select className="select" value={chosen ? cfKey(chosen) : ""} onChange={(e) => set({ value: values.find((v) => cfKey(v.value) === e.target.value)?.value ?? null })}>
                {values.map((v) => (
                  <option key={cfKey(v.value)} value={cfKey(v.value)}>
                    {"\u2003".repeat(v.depth)}
                    {v.hidden ? t("%1 (hidden)", v.name) : v.name}
                  </option>
                ))}
              </select>
            </label>
          )
        )}
        {visual && (points.length > 0 || point) && (found?.value || draft) && (
          <label className="field">
            <span className="field-label">{t("At")}</span>
            <select
              className="select"
              value={point ? (at >= 0 ? String(at) : "clicked") : ""}
              onChange={(e) => {
                const v = e.target.value;
                set({ point: v === "" ? null : v === "clicked" ? clicked : { fields: found!.fields, keys: points[Number(v)]! } });
              }}
            >
              <option value="">{t("The whole visual (its total)")}</option>
              {clicked && !(isClicked && at >= 0) && !points.some((p) => clicked.fields.length === found?.fields.length && samePoint(p, clicked.keys)) && <option value="clicked">{text(clicked.keys)}</option>}
              {points.map((p, i) => (
                <option key={i} value={i}>
                  {text(p)}
                </option>
              ))}
            </select>
          </label>
        )}
        {loading && <Spinner size={14} label={t("Loading…")} />}
      </div>
      {found?.morePoints && <p className="sql-note">{t("The list has the first 200 points. Right-click any other in the visual to see it here.")}</p>}
      {viewed.length > 0 && <Banner tone="info">{t("As seen by %1: the queries hold the roles' filters.", viewed.join(", "))}</Banner>}
      {error && <Banner tone="danger">{error}</Banner>}
      {found?.value && !error && (
        <div className={`sql-values ${loading ? "is-stale" : ""}`}>
          <table aria-label={t("Values")}>
            <thead>
              <tr>
                <th scope="col">{t("Name")}</th>
                <th scope="col">{t("Value")}</th>
                <th scope="col">{t("Definition")}</th>
              </tr>
            </thead>
            <tbody>
              <tr className="sql-result">
                <th scope="row">{draft ? t("Result") : subject}</th>
                <td className="tabular">{found.error ? <span className="sql-bad">{found.error}</span> : <Shown value={found.result} />}</td>
                <td>{found.expression === null && t("Summed or counted from a column: it has no formula.")}</td>
              </tr>
              {found.variables.map((v, i) => (
                <tr key={i}>
                  <th scope="row">{v.name}</th>
                  <td className="tabular">
                    <VariableValue v={v} />
                  </td>
                  <td>
                    <code>{v.definition}</code>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {found.expression !== null && !found.variables.length && <p className="sql-note">{t("The formula has no variables (VAR).")}</p>}
          {found.calculationItem && <p className="sql-note">{t("A calculation item changes this value. The variables are shown as they are without it.")}</p>}
        </div>
      )}
      {found && !error && (
        <>
          {found.visualSql && found.valueSql && (
            <div className="segmented sql-which" role="radiogroup" aria-label={t("Which query")}>
              {[true, false].map((w) => (
                <button key={String(w)} type="button" role="radio" aria-checked={whole === w} className={whole === w ? "is-on" : ""} onClick={() => setWhole(w)}>
                  {w ? t("The visual's query") : t("This value alone")}
                </button>
              ))}
            </div>
          )}
          <pre className="sql-text" tabIndex={0} aria-label={t("SQL")} dir="ltr">
            {sql}
          </pre>
        </>
      )}
    </Dialog>
  );
}

function Shown({ value }: { value: string | null }) {
  const { t } = useT();
  if (value === null) return <span className="sql-faint">{t("(Blank)")}</span>;
  // DAX writes 0.07 as 7E-02; small numbers read better in full.
  const small = /^-?[\d.]+E-0\d$/.test(value) ? Number(value) : null;
  return <>{small !== null ? small.toLocaleString("en", { maximumSignificantDigits: 15, useGrouping: false }) : value === "" ? "\"\"" : value}</>;
}

function VariableValue({ v }: { v: ExplainedVariable }) {
  const { t, tn } = useT();
  switch (v.kind) {
    case "value":
      return <Shown value={v.value} />;
    case "table":
      return <span className="sql-faint">{tn("Table of %n rows", Number(v.value ?? 0), "Table of %n row")}</span>;
    case "inside":
      return <span className="sql-faint">{t("No single value: it is worked out inside %1", v.detail ?? "")}</span>;
    case "error":
      return <span className="sql-bad">{v.detail}</span>;
  }
}
