// Transform data (Power Query's editor): the queries, a step's preview with column
// profiles, the applied steps, transforms from the toolbar or a column's menu, and Close
// & Apply, which loads the changed queries and updates the model.
import { Archive, Check, ChevronDown, Copy, Database, FileSpreadsheet, FileText, FolderOpen, GripVertical, Link2, type LucideIcon, Pencil, Plus, RotateCcw, Settings2, Table2, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { errorMessage, transport } from "../bridge";
import type { DataType } from "../bridge/generated/DataType";
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import type { Query } from "../bridge/generated/Query";
import type { Step } from "../bridge/generated/Step";
import { cmd } from "../app/catalog";
import { useShortcut } from "../app/shortcuts";
import { activeView } from "../app/layout";
import { Toolbar } from "../app/Toolbar";
import type { Step as FitStep, ToolbarGroup } from "../app/toolbarModel";
import { AGENT_GROUP, AGENT_STEP } from "../app/toolbars";
import { msg, useT } from "../i18n";
import { Button, IconButton } from "../kit/Button";
import { ConfirmDialog } from "../kit/Dialog";
import { Menu, type MenuEntry } from "../kit/Menu";
import { Banner, Spinner } from "../kit/misc";
import { newId, useReport } from "../state/report";
import { toast } from "../state/toasts";
import { analyze, useProfile, usePreview, useQueryInfo } from "./data";
import { needsPassword, sourceMessage } from "./postgresGuide";
import { ConsentDialog, newQuery, PasswordDialog, pickSource, projectPath, SourceDialog, type SourceDialogState, type SourceKind } from "./NewSource";
import { PreviewTable } from "./PreviewTable";
import { applyDraft } from "./apply";
import { insertStep, isDirty, keptQuery, moveStep, removeStep, uniqueQueryName, uptoOf, useQueryDraft } from "./state";
import { CsvOptions } from "./CsvOptions";
import { EnterDataDialog } from "./EnterData";
import { StepDialog } from "./StepDialog";
import { type BuildContext, stepDisplayNames, type Transform, TRANSFORMS, transformById, transformFor } from "./transforms";
import "./query.css";

const STEP_MIME = "application/x-charted-step";

const GROUPS = ["Manage columns", "Reduce rows", "Transform", "Add column", "Combine"];

const groupId = (g: string) => `query-${g.toLowerCase().replace(/ /g, "-")}`;
/** The step menus go into More from the last. */
const QUERY_STEPS: FitStep[] = [...[...GROUPS].reverse().map((g) => ({ more: groupId(g) })), { icons: "source" }, { icons: "end" }];

const SOURCES: { kind: SourceKind; label: string; icon: LucideIcon }[] = [
  { kind: "csv", label: "Text/CSV", icon: FileText },
  { kind: "excel", label: "Excel workbook", icon: FileSpreadsheet },
  { kind: "json", label: "JSON", icon: FileText },
  { kind: "parquet", label: "Parquet", icon: FileText },
  { kind: "folder", label: "Folder", icon: FolderOpen },
  { kind: "sqlite", label: "SQLite database", icon: Database },
  { kind: "postgres", label: "PostgreSQL database", icon: Database },
];

/** A reference query's source: the query it starts from, opened by clicking. */
function ReferenceLink({ id, queries, onOpen }: { id: string; queries: Query[]; onOpen(id: string): void }) {
  const { t } = useT();
  const other = queries.find((q) => q.id === id);
  if (!other) return <span className="qe-hint qe-step-link">{t("missing query")}</span>;
  return (
    <button
      type="button"
      className="link-btn qe-step-link"
      title={t("Go to %1", other.name)}
      onClick={(e) => {
        e.stopPropagation();
        onOpen(id);
      }}
    >
      {other.name}
    </button>
  );
}

/** `agent`: its toolbar opens the Agent pane (no report is shown whose toolbar does). */
export function QueryEditor({ project, agent = false }: { project: ProjectSnapshot; agent?: boolean }) {
  const { t } = useT();
  const draft = useQueryDraft();
  const { queries, selected, upto: uptoMap } = draft;
  const defs = useMemo(() => project.queries.map((q) => q.definition), [project.queries]);
  const [dialog, setDialog] = useState<{ transform: Transform; step: Step | null; column: string | null; index: number | null } | null>(null);
  const [sourceDialog, setSourceDialog] = useState<SourceDialogState | null>(null);
  const [csvOptions, setCsvOptions] = useState(false);
  /** Enter data: a new table, or the query whose table is edited. */
  const [enterData, setEnterData] = useState<{ query: Query | null } | null>(null);
  const [consent, setConsent] = useState<string | null>(null);
  const [password, setPassword] = useState<string | null>(null);
  const [discard, setDiscard] = useState(false);
  const [renaming, setRenaming] = useState<number | null>(null);
  const [code, setCode] = useState<"sql" | "m" | null>("sql");
  const [full, setFull] = useState(false);
  const [drag, setDrag] = useState<number | null>(null);
  const dirty = isDirty(draft.base, queries);

  // The draft starts from the project's queries, and follows them while untouched.
  useEffect(() => {
    const s = useQueryDraft.getState();
    if (!isDirty(s.base, s.queries) && JSON.stringify(s.base) !== JSON.stringify(defs)) s.open(defs);
  }, [defs]);

  const query = queries.find((q) => q.id === selected) ?? queries[0] ?? null;
  const upto = query ? uptoOf(query, uptoMap) : 0;
  // Power Query charted can't run: shown and exported as it is.
  const kept = keptQuery(query);
  const canStep = !kept || kept.steps;
  // Without rows no SQL reads anything, so its M is what there is to see.
  const tab = kept && !kept.rows && code === "sql" ? "m" : code;
  const info = useQueryInfo(query, queries, upto);
  const preview = usePreview(query, queries, upto);
  const profile = useProfile(query, queries, upto, full);
  const error = preview.error ?? info.error;
  const columns = info.data?.columns.map((c) => c.name) ?? preview.data?.names ?? [];

  useEffect(() => {
    if (error?.code === "consent" && error.detail) setConsent(error.detail);
    const connection = needsPassword(error);
    if (connection) setPassword(connection);
  }, [error?.code, error?.detail]);

  const setQuery = (label: string, q: Query, select?: number) =>
    draft.change(
      label,
      queries.map((x) => (x.id === q.id ? q : x)),
      { query: q.id, upto: select },
    );
  /** For a new step after the selected one, or for editing the step at `index` (which
   * reads what the steps before it give). */
  const ctx = (index: number | null = null): BuildContext => ({
    columns,
    query: query!,
    queries,
    upto: index ?? upto,
    analyze: (a) => analyze(query!, queries, index ?? upto, a),
    newId,
  });
  /** Adds a step after the selected one (Power Query inserts there too). */
  const addStep = (s: Step, label = "Add step") => {
    if (!query || !canStep) return;
    const at = upto;
    setQuery(label, insertStep(query, at, s), at + 1 === query.steps.length + 1 ? undefined : at + 1);
  };
  const run = async (tr: Transform, column: string | null) => {
    if (!query) return;
    if (tr.direct) {
      try {
        addStep(await tr.build({}, ctx()), tr.label);
      } catch (e) {
        toast({ kind: "error", title: errorMessage(e) });
      }
      return;
    }
    setDialog({ transform: tr, step: null, column, index: null });
  };

  const columnMenu = (c: string): (MenuEntry | null)[] => {
    const direct = (id: string, label: string, s: Step) => ({ id, label: t(label), run: () => addStep(s, label) });
    const open = (id: string) => {
      const tr = transformById(id)!;
      return { id, label: `${t(tr.label)}…`, run: () => run(tr, c) };
    };
    // JSON is text (or, from a JSON file, a nested value charted shows as text).
    const type = info.data?.columns.find((x) => x.name === c)?.dataType;
    return [
      direct("remove", msg("Remove"), { op: "removeColumns", columns: [c] }),
      direct("removeOthers", msg("Remove other columns"), { op: "selectColumns", columns: [c] }),
      open("renameColumn"),
      null,
      direct("sortAsc", msg("Sort ascending"), { op: "sortRows", columns: [[c, false]] }),
      direct("sortDesc", msg("Sort descending"), { op: "sortRows", columns: [[c, true]] }),
      open("filterRows"),
      direct("removeDupes", msg("Remove duplicates"), { op: "removeDuplicates", columns: [c] }),
      null,
      open("replaceValues"),
      open("splitColumn"),
      { ...open("parseJson"), disabled: type !== undefined && type !== "String" && type !== "Unknown" },
      open("formatText"),
      open("extractText"),
      direct("fillDown", msg("Fill down"), { op: "fillDown", columns: [c] }),
      null,
      direct("unpivot", msg("Unpivot columns"), { op: "unpivot", columns: [c], attribute: "Attribute", value: "Value" }),
      direct("unpivotOthers", msg("Unpivot other columns"), { op: "unpivot", columns: columns.filter((x) => x !== c), attribute: "Attribute", value: "Value" }),
      open("pivot"),
      open("groupBy"),
    ];
  };

  const changeType = (column: string, type: DataType) => {
    if (!query) return;
    // Changing a type right after a type change folds into it, as Power Query does.
    const prev = upto > 0 ? query.steps[upto - 1] : undefined;
    if (prev?.op === "changeTypes") {
      const cols = prev.columns.filter((x) => x[0] !== column);
      cols.push([column, type]);
      const steps = [...query.steps];
      steps[upto - 1] = { ...prev, columns: cols };
      setQuery("Change type", { ...query, steps }, upto === query.steps.length ? undefined : upto);
    } else addStep({ op: "changeTypes", columns: [[column, type]] }, "Change type");
  };

  const getData = async (kind: SourceKind) => {
    const r = await pickSource(kind, project.path, queries, t);
    if (r?.query) draft.change("New source", [...queries, r.query], { query: r.query.id });
    if (r?.dialog) setSourceDialog(r.dialog);
  };

  const apply = async () => {
    if (await applyDraft()) useReport.getState().set({ view: "report" });
  };

  useShortcut(
    cmd("query-undo", { run: () => useQueryDraft.getState().undo(), enabled: () => activeView() === "query" && useQueryDraft.getState().past.length > 0, available: () => useQueryDraft.getState().past.length > 0 }),
    cmd("query-redo", { run: () => useQueryDraft.getState().redo(), enabled: () => activeView() === "query" && useQueryDraft.getState().future.length > 0, available: () => useQueryDraft.getState().future.length > 0 }),
    cmd("query-apply", { run: () => void apply(), enabled: () => dirty }),
    cmd("query-discard", { run: () => setDiscard(true), enabled: () => dirty }),
  );

  const names = query ? stepDisplayNames(query) : [];
  const toolbar: ToolbarGroup[] = [
    {
      id: "source",
      label: "Data",
      items: [
        {
          id: "query-new-source",
          text: true,
          menu: { label: msg("New source"), icon: Plus, entries: [...SOURCES.map((s) => ({ id: s.kind, label: t(s.label), icon: s.icon, run: () => void getData(s.kind) })), null, { id: "enterData", label: `${t("Enter data")}…`, icon: Table2, run: () => setEnterData({ query: null }) }] },
        },
      ],
    },
    {
      id: "steps",
      label: "Transform",
      items: GROUPS.map((g) => ({
        id: groupId(g),
        text: true,
        menu: {
          label: g,
          entries: TRANSFORMS.filter((x) => x.group === g && !x.hidden).map((x) => ({ id: x.id, label: x.direct ? t(x.label) : `${t(x.label)}…`, disabled: !query || !canStep || (!columns.length && x.id !== "promoteHeaders"), run: () => run(x, null) })),
        },
      })),
    },
  ];

  return (
    <div className="qe">
      <Toolbar
        label={t("Transform data")}
        groups={agent ? [...toolbar, AGENT_GROUP] : toolbar}
        steps={agent ? [AGENT_STEP, ...QUERY_STEPS] : QUERY_STEPS}
        end={(small) => small ? (
          <div className="toolbar-group" role="group" aria-label={t("Close & Apply")}>
            <IconButton label={t("Discard changes")} icon={<RotateCcw size={15} />} isDisabled={!dirty} onPress={() => setDiscard(true)} />
            <IconButton className="is-primary" label={t("Close & Apply")} icon={<Check size={15} />} isDisabled={!dirty} onPress={apply} />
          </div>
        ) : (
          <div className="toolbar-group" role="group" aria-label={t("Close & Apply")}>
            <Button variant="ghost" size="sm" isDisabled={!dirty} onPress={() => setDiscard(true)}>
              {t("Discard changes")}
            </Button>
            <Button variant="primary" size="sm" icon={<Check size={14} />} isDisabled={!dirty} onPress={apply}>
              {t("Close & Apply")}
            </Button>
          </div>
        )}
      />
      <div className="qe-body">
        <aside className="qe-queries" aria-label={t("Queries")}>
          <div className="pane-head">
            <span>{t("Queries [%1]", queries.length)}</span>
          </div>
          <ul role="listbox" aria-label={t("Queries")}>
            {queries.map((q) => (
              <li key={q.id} role="option" aria-selected={q.id === query?.id} className={`qe-query ${q.id === query?.id ? "is-on" : ""} ${q.noLoad ? "is-noload" : ""}`} onClick={() => draft.select(q.id)}>
                {q.source.kind === "reference" ? <Link2 size={13} /> : q.source.kind === "table" ? <Table2 size={13} /> : q.source.kind === "powerQuery" ? <Archive size={13} aria-label={t("Kept for Power BI")} /> : <FileText size={13} />}
                <span className="qe-query-name">{q.name}</span>
                <Menu
                  label={t("Options for %1", q.name)}
                  trigger={<ChevronDown size={12} />}
                  items={[
                    {
                      id: "duplicate",
                      label: t("Duplicate"),
                      icon: <Copy size={13} />,
                      disabled: keptQuery(q)?.rows === false,
                      run: () => {
                        const copy = newQuery(q.name, q.source, queries);
                        draft.change("Duplicate query", [...queries, { ...copy, steps: q.steps, stepNames: q.stepNames }], { query: copy.id });
                      },
                    },
                    {
                      id: "reference",
                      label: t("Reference"),
                      icon: <Link2 size={13} />,
                      disabled: keptQuery(q)?.rows === false,
                      run: () => {
                        // A new query starting from this one's result, as Power Query's Reference.
                        const ref = newQuery(q.name, { kind: "reference", query: q.id }, queries);
                        draft.change("Reference query", [...queries, ref], { query: ref.id });
                      },
                    },
                    {
                      id: "load",
                      label: q.noLoad ? t("Enable load") : t("Disable load (only feeds other queries)"),
                      disabled: keptQuery(q)?.rows === false,
                      run: () => draft.change("Change load", queries.map((x) => (x.id === q.id ? { ...x, noLoad: !x.noLoad } : x))),
                    },
                    {
                      id: "delete",
                      label: t("Delete"),
                      icon: <Trash2 size={13} />,
                      disabled: queries.some(
                        (o) =>
                          o.id !== q.id &&
                          ((o.source.kind === "reference" && o.source.query === q.id) || o.steps.some((s) => (s.op === "mergeQueries" && s.query === q.id) || (s.op === "appendQueries" && s.queries.includes(q.id)))),
                      ),
                      run: () => draft.change("Delete query", queries.filter((x) => x.id !== q.id), { query: queries.find((x) => x.id !== q.id)?.id ?? "" }),
                    },
                  ]}
                />
              </li>
            ))}
          </ul>
        </aside>
        <main className="qe-center">
          {!query ? (
            <div className="main-empty">{t("No queries yet. Get data with New source.")}</div>
          ) : (
            <>
              {kept && (
                <Banner tone="info">
                  {kept.partitions > 0
                    ? t("charted can't load this table's Power BI partitions. It keeps them as they are and gives them back when you export to Power BI.")
                    : t("charted can't run this Power Query. It keeps it as it is and gives it back when you export to Power BI.")}{" "}
                  {kept.steps
                    ? t("Its rows are those Power BI last loaded: Refresh keeps them, and steps you add work on them.")
                    : kept.rows
                      ? t("Its rows are those Power BI last loaded, and Refresh keeps them. Steps can't be added.")
                      : query.noLoad
                        ? t("Queries that use it by name need it to keep that name.")
                        : t("The table has no rows here, so steps can't be added.")}
                </Banner>
              )}
              {error && (
                <Banner
                  tone="danger"
                  actions={
                    error.code === "consent" && error.detail ? (
                      <Button size="sm" onPress={() => setConsent(error.detail!)}>
                        {t("Download…")}
                      </Button>
                    ) : needsPassword(error) ? (
                      <Button size="sm" onPress={() => setPassword(needsPassword(error))}>
                        {t("Enter password…")}
                      </Button>
                    ) : upto > 0 ? (
                      <Button size="sm" variant="ghost" onPress={() => draft.selectStep(query.id, upto - 1)}>
                        {t("Go to the previous step")}
                      </Button>
                    ) : null
                  }
                >
                  {sourceMessage(error)}
                </Banner>
              )}
              <div className="qe-code">
                <div className="qe-code-tabs" role="tablist">
                  <button type="button" role="tab" aria-selected={tab === "sql"} disabled={!!kept && !kept.rows} onClick={() => setCode(code === "sql" ? null : "sql")}>
                    SQL
                  </button>
                  <button type="button" role="tab" aria-selected={tab === "m"} onClick={() => setCode(tab === "m" ? null : "m")}>
                    M
                  </button>
                  <span className="qe-code-note">{tab === "sql" ? t("What DuckDB runs for this step (read only)") : tab === "m" ? kept && !query.steps.length ? t("Power BI's own Power Query, exported unchanged (read only)") : t("The query in Power Query's M, as exported to Power BI") : ""}</span>
                </div>
                {tab && info.data && (
                  <pre className="qe-code-text" aria-label={tab === "sql" ? t("SQL") : t("M")}>
                    {tab === "sql" ? info.data.sql : info.data.m}
                  </pre>
                )}
              </div>
              <div className="qe-grid">
                {kept && !kept.columns ? null : preview.data ? (
                  <PreviewTable preview={preview.data} columns={info.data?.columns} profile={kept && !kept.rows ? null : (profile.data?.columns ?? null)} menu={canStep ? columnMenu : undefined} onType={canStep ? changeType : undefined} />
                ) : preview.loading ? (
                  <div className="main-empty">
                    <Spinner />
                  </div>
                ) : null}
              </div>
              <div className="qe-status">
                <span>{kept && !kept.columns ? "" : t("%1 columns, %2 rows", columns.length, preview.data ? (preview.data.rows >= 1000 ? "1,000+" : preview.data.rows) : "…")}</span>
                <span className="status-fill" />
                <button type="button" className="link-btn" onClick={() => setFull((f) => !f)}>
                  {full ? t("Column profiling based on the entire data set") : t("Column profiling based on the first 1,000 rows")}
                </button>
                {(preview.loading || profile.loading) && <Spinner size={12} />}
              </div>
            </>
          )}
        </main>
        {query && (
          <aside className="qe-settings" aria-label={t("Query settings")}>
            <div className="pane-head">
              <span>{t("Query settings")}</span>
            </div>
            <div className="qe-settings-body">
              <label className="field">
                <span className="field-label">{t("Name")}</span>
                <input
                  className="input"
                  key={query.id + query.name}
                  defaultValue={query.name}
                  aria-label={t("Query name")}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                  }}
                  onBlur={(e) => {
                    const n = e.target.value.trim();
                    if (n && n !== query.name) setQuery("Rename query", { ...query, name: uniqueQueryName(n, queries.filter((x) => x.id !== query.id)) }, upto === query.steps.length ? undefined : upto);
                  }}
                />
              </label>
              <label className="check">
                <input type="checkbox" checked={!query.noLoad} disabled={kept?.rows === false} onChange={(e) => setQuery("Change load", { ...query, noLoad: !e.target.checked })} />
                {t("Load to report")}
              </label>
              <div className="field-label qe-steps-head">{t("Applied steps")}</div>
              <ol className="qe-steps" aria-label={t("Applied steps")}>
                {names.map((name, i) => {
                  const s = i > 0 ? query.steps[i - 1] : null;
                  const tr = s ? transformFor(s) : null;
                  return (
                    <li
                      key={i}
                      className={`qe-step ${i === upto ? "is-on" : ""} ${i > upto ? "is-after" : ""} ${drag !== null && drag !== i ? "is-droppable" : ""}`}
                      aria-current={i === upto ? "step" : undefined}
                      draggable={i > 0 && renaming !== i}
                      onDragStart={(e) => {
                        e.dataTransfer.setData(STEP_MIME, String(i));
                        e.dataTransfer.effectAllowed = "move";
                        setDrag(i);
                      }}
                      onDragEnd={() => setDrag(null)}
                      onDragOver={(e) => {
                        if (i > 0 && e.dataTransfer.types.includes(STEP_MIME)) e.preventDefault();
                      }}
                      onDrop={(e) => {
                        const from = Number(e.dataTransfer.getData(STEP_MIME));
                        if (from > 0 && i > 0 && from !== i) setQuery("Move step", moveStep(query, from - 1, i - 1), undefined);
                        setDrag(null);
                      }}
                      tabIndex={0}
                      onClick={() => draft.selectStep(query.id, i)}
                      onDoubleClick={() => i > 0 && setRenaming(i)}
                      onKeyDown={(e) => {
                        if (renaming === i) return;
                        if (e.key === "Enter") draft.selectStep(query.id, i);
                        if (e.key === "F2" && i > 0) setRenaming(i);
                        // Alt+↑/↓ moves the step (the source stays first).
                        if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && i > 0) {
                          e.preventDefault();
                          const to = e.key === "ArrowUp" ? i - 1 : i + 1;
                          if (to >= 1 && to <= query.steps.length) {
                            setQuery("Move step", moveStep(query, i - 1, to - 1), undefined);
                            requestAnimationFrame(() => (document.querySelectorAll<HTMLElement>(".qe-step")[to])?.focus());
                          }
                        }
                      }}
                    >
                      {i > 0 ? <GripVertical size={12} className="qe-grip" /> : <span className="qe-grip" />}
                      {renaming === i ? (
                        <input
                          className="input qe-step-input"
                          autoFocus
                          defaultValue={name}
                          aria-label={t("Step name")}
                          onClick={(e) => e.stopPropagation()}
                          onKeyDown={(e) => {
                            e.stopPropagation();
                            if (e.key === "Enter") (e.target as HTMLInputElement).blur();
                            if (e.key === "Escape") setRenaming(null);
                          }}
                          onBlur={(e) => {
                            setRenaming(null);
                            const n = e.target.value.trim();
                            if (n && n !== name) setQuery("Rename step", { ...query, stepNames: { ...(query.stepNames ?? {}), [i - 1]: n } }, upto === query.steps.length ? undefined : upto);
                          }}
                        />
                      ) : (
                        <span className="qe-step-name">{name}</span>
                      )}
                      {i === 0 && query.source.kind === "reference" && (
                        <ReferenceLink id={query.source.query} queries={queries} onOpen={(id) => draft.select(id)} />
                      )}
                      {i > 0 && renaming !== i && (
                        <span className="qe-step-tools">
                          <button type="button" aria-label={t("Rename %1", name)} title={t("Rename")} onClick={(e) => (e.stopPropagation(), setRenaming(i))}>
                            <Pencil size={12} />
                          </button>
                          {tr && tr.fields.length > 0 && (
                            <button type="button" aria-label={t("Edit %1", name)} title={t("Edit settings")} onClick={(e) => (e.stopPropagation(), setDialog({ transform: tr, step: s ?? null, column: null, index: i - 1 }))}>
                              <Settings2 size={12} />
                            </button>
                          )}
                          <button
                            type="button"
                            aria-label={t("Delete %1", name)}
                            title={t("Delete")}
                            onClick={(e) => {
                              e.stopPropagation();
                              setQuery("Delete step", removeStep(query, i - 1), upto >= i && upto < query.steps.length ? upto - 1 : undefined);
                            }}
                          >
                            <X size={12} />
                          </button>
                        </span>
                      )}
                      {i === 0 && query.source.kind !== "postgres" && query.source.kind !== "calendar" && query.source.kind !== "reference" && !kept && (
                        <span className="qe-step-tools">
                          <button
                            type="button"
                            aria-label={t("Change the source")}
                            title={t("Change the source")}
                            onClick={async (e) => {
                              e.stopPropagation();
                              if (query.source.kind === "csv") return setCsvOptions(true);
                              if (query.source.kind === "table") return setEnterData({ query });
                              const path = await transport.pick({ title: t("Locate the source"), directory: query.source.kind === "folder" });
                              if (path) setQuery("Change source", { ...query, source: { ...query.source, path: projectPath(project.path, path) } as Query["source"] });
                            }}
                          >
                            <Settings2 size={12} />
                          </button>
                        </span>
                      )}
                    </li>
                  );
                })}
              </ol>
              {upto < query.steps.length && <p className="qe-hint">{t("New steps go after the selected one.")}</p>}
            </div>
          </aside>
        )}
      </div>
      {dialog && query && (
        <StepDialog
          transform={dialog.transform}
          step={dialog.step}
          column={dialog.column}
          ctx={ctx(dialog.index)}
          onExtract={(x) => {
            setDialog(null);
            draft.change("Extract to new table", x.queries, { query: x.created.id });
          }}
          onDone={(s) => {
            const d = dialog;
            setDialog(null);
            if (!s) return;
            if (d.index !== null) {
              const steps = [...query.steps];
              steps[d.index] = s;
              setQuery("Edit step", { ...query, steps }, upto === query.steps.length ? undefined : upto);
            } else addStep(s, d.transform.label);
          }}
        />
      )}
      {csvOptions && query?.source.kind === "csv" && (
        <CsvOptions
          source={query.source}
          project={project.path}
          onDone={(s) => {
            setCsvOptions(false);
            if (s) setQuery("Change source", { ...query, source: s });
          }}
        />
      )}
      {sourceDialog && (
        <SourceDialog
          state={sourceDialog}
          queries={queries}
          onDone={(qs) => {
            setSourceDialog(null);
            if (qs?.length) draft.change("New source", [...queries, ...qs], { query: qs[0]!.id });
          }}
        />
      )}
      {enterData && (
        <EnterDataDialog
          name={enterData.query?.name ?? uniqueQueryName(t("Table"), queries)}
          source={enterData.query?.source.kind === "table" ? enterData.query.source : null}
          onDone={(r) => {
            const editing = enterData.query;
            setEnterData(null);
            if (!r) return;
            if (editing) {
              const others = queries.filter((x) => x.id !== editing.id);
              setQuery("Edit table", { ...editing, name: r.name === editing.name ? r.name : uniqueQueryName(r.name, others), source: r.source });
            } else {
              const q = newQuery(r.name, r.source, queries);
              draft.change("Enter data", [...queries, q], { query: q.id });
            }
          }}
        />
      )}
      {consent && <ConsentDialog name={consent} onDone={() => setConsent(null)} />}
      {password && <PasswordDialog connection={password} refused={error?.code === "passwordRefused"} onDone={() => setPassword(null)} />}
      <ConfirmDialog
        open={discard}
        title={t("Discard your changes to the queries?")}
        message={t("The queries go back to how they were when you last applied them.")}
        confirm={t("Discard")}
        cancel={t("Cancel")}
        danger
        onConfirm={() => {
          setDiscard(false);
          draft.open(defs);
        }}
        onCancel={() => setDiscard(false)}
      />
    </div>
  );
}
