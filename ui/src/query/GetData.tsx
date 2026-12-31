// Get data, in one dialog: drop a file or browse for one, pick up a recent file, or
// search the sources charted reads; see the first rows with the types charted detected;
// then Load (straight to the report) or Transform first (the query editor, on that
// query). With no project open, the first file names a new one.
//
// It builds queries the way the query editor's New source does (NewSource.tsx) and
// loads them through the same request (`applyQueries`), which, as Close & Apply always
// has, clears the project's undo history.
import { Clock, Database, FileSpreadsheet, FileText, FolderOpen, Keyboard, Search, Upload, X } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { copyIntoProject, discardCopy, dropKind, useFileDrop } from "../app/dropFiles";
import { errorMessage, transport } from "../bridge";
import type { ProjectSnapshot } from "../bridge/generated/ProjectSnapshot";
import type { Query } from "../bridge/generated/Query";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { SearchInput, Spinner } from "../kit/misc";
import { useApp } from "../state/app";
import { useReport } from "../state/report";
import { toast } from "../state/toasts";
import { sendQueries, unapplied } from "./apply";
import { usePreview, useQueryInfo } from "./data";
import { EnterDataDialog } from "./EnterData";
import { copyHolder, forgetFile, projectNameFor, recentFiles, rememberFile, searchSources, type SourceChoice, useGetData } from "./getDataState";
import { ANY_FILE, ConsentDialog, fileFilters, kindOfFile, newQuery, PasswordDialog, projectDir, SourceDialog, type SourceDialogState, type SourceKind, sourceAt } from "./NewSource";
import { needsPassword, sourceMessage } from "./postgresGuide";
import { PreviewTable } from "./PreviewTable";
import { isDirty, uniqueQueryName, useQueryDraft } from "./state";
import "./query.css";

/** Rows of the preview: enough to judge the file, few enough to draw at once. */
const PREVIEW_ROWS = 50;

const ICONS: Record<SourceChoice, ReactNode> = {
  csv: <FileText size={15} />,
  excel: <FileSpreadsheet size={15} />,
  json: <FileText size={15} />,
  parquet: <FileText size={15} />,
  folder: <FolderOpen size={15} />,
  sqlite: <Database size={15} />,
  postgres: <Database size={15} />,
  enter: <Keyboard size={15} />,
};

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** What the dialog has ready to load. */
interface Staged {
  /** Shown above the preview: the file's name, or the query's. */
  title: string;
  /** Where it is read from, as the user would recognise it. */
  where: string;
  /** The queries Load adds. */
  queries: Query[];
  /** The query previewed. */
  shown: Query;
  /** A workbook's sheets or a database's tables, each with the query that reads it. */
  sheets?: Query[];
  /** The absolute path of a file picked from disk (remembered among the recent ones). */
  origin?: string;
  /** The file was dropped and copied into the project. */
  copied?: boolean;
}

export function GetDataDialog() {
  const open = useGetData((s) => s.open);
  // Mounted per opening, so each starts clean.
  return open ? <GetData /> : null;
}

function GetData() {
  const { t } = useT();
  const close = useGetData((s) => s.close);
  const incoming = useGetData((s) => s.incoming);
  const project = useApp((s) => s.state?.project ?? null);
  const view = useReport((s) => s.view);
  const draft = useQueryDraft();
  const over = useFileDrop((s) => s.over);
  const [search, setSearch] = useState("");
  const [staged, setStaged] = useState<Staged | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState<SourceDialogState | null>(null);
  const [enter, setEnter] = useState(false);
  const [consent, setConsent] = useState<string | null>(null);
  const [password, setPassword] = useState<string | null>(null);
  const [recent, setRecent] = useState(recentFiles);
  /** The project this dialog made, to say so. */
  const [made, setMade] = useState<string | null>(null);
  const copy = useRef(copyHolder(discardCopy)).current;
  // Closed by Cancel, Escape or the X, or replaced with nothing loaded: the copy goes.
  // (Not on a development double-mount's first unmount: nothing is held by then.)
  useEffect(() => (copy.open(), copy.release), [copy]);

  // The query editor may hold changes that aren't applied yet. Loading from here would
  // apply the project's queries without them, and the next Close & Apply would then drop
  // the new table, so with such changes (or from inside the editor) new queries join the
  // editor's draft instead.
  const editing = !!project && (view === "query" || isDirty(draft.base, draft.queries));
  const existing = () => {
    const p = useApp.getState().state?.project;
    const d = useQueryDraft.getState();
    const now = p?.queries.map((q) => q.definition) ?? [];
    if (!p || !isDirty(d.base, d.queries)) return now;
    // With what the project got since the editor's changes were begun: its names are taken.
    return [...d.queries, ...now.filter((q) => ![...d.base, ...d.queries].some((x) => x.id === q.id))];
  };

  /** The open project, or a new one named after what is being loaded. */
  const ensureProject = async (name: string): Promise<ProjectSnapshot | null> => {
    const open = useApp.getState().state?.project;
    if (open) return open;
    const state = await transport.rpc({ type: "startProject", name: name || t("Untitled") });
    useApp.setState({ state });
    useReport.getState().set({ view: "report", page: null, selected: [] });
    useQueryDraft.getState().open([]);
    setMade(state.project?.name ?? null);
    return state.project;
  };

  /** Runs one step of getting a source ready, showing what goes wrong in the dialog. */
  const attempt = async (label: string, run: () => Promise<void>) => {
    setBusy(label);
    setError(null);
    try {
      await run();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  /** Readies the source at `path` (absolute, or relative to the project). */
  const stage = async (kind: Exclude<SourceKind, "postgres">, path: string, p: ProjectSnapshot, copied: boolean) => {
    const made = await sourceAt(kind, path, p.path, existing());
    const origin = copied ? undefined : path;
    const where = copied ? t("Copied into the project as %1", path) : path;
    if (made.query) return setStaged({ title: fileName(path), where, queries: [made.query], shown: made.query, origin, copied });
    if (made.dialog?.kind === "excel") {
      const file = made.dialog.path;
      const names = JSON.parse(new TextDecoder().decode(await transport.data({ type: "excelSheets", path: file }))) as string[];
      if (!names.length) throw new Error(t("%1 has no sheets.", fileName(path)));
      const sheets: Query[] = [];
      for (const s of names) sheets.push(newQuery(s, { kind: "excel", path: file, sheet: s, header: true }, [...existing(), ...sheets]));
      return setStaged({ title: fileName(path), where, queries: [sheets[0]!], shown: sheets[0]!, sheets, origin, copied });
    }
    setStaged(null);
    setForm(made.dialog ?? null);
  };

  const fromPath = (path: string, kind: Exclude<SourceKind, "postgres"> | null = kindOfFile(path) as Exclude<SourceKind, "postgres"> | null) => {
    if (!kind) return setError(t("charted doesn't read %1 as data.", fileName(path)));
    return attempt(t("Reading %1…", fileName(path)), async () => {
      const p = await ensureProject(projectNameFor(path));
      if (!p) return;
      await stage(kind, path, p, false);
      // Readied in place of a dropped file's copy, which is then not wanted.
      copy.hold(null);
    });
  };

  const fromFile = (file: File) => {
    if (dropKind(file.name) !== "data") return setError(t("charted doesn't read %1 as data.", file.name));
    return attempt(t("Copying %1 into the project…", file.name), async () => {
      const p = await ensureProject(projectNameFor(file.name));
      if (!p) return;
      const { path, upload } = await copyIntoProject(file);
      copy.hold(upload);
      try {
        await stage(kindOfFile(path) as Exclude<SourceKind, "postgres">, path, p, true);
      } catch (e) {
        // A copy nothing can be read from (a workbook without sheets) is not kept.
        copy.hold(null);
        throw e;
      }
    });
  };

  // A file the dialog was opened with, or one dropped while it is open. The ref keeps a
  // development double-mount from reading it twice.
  const taken = useRef<unknown>(null);
  useEffect(() => {
    if (!incoming || taken.current === incoming) return;
    taken.current = incoming;
    if ("file" in incoming) void fromFile(incoming.file);
    else void fromPath(incoming.path);
    // Only a new file starts this.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [incoming]);

  const browse = async () => {
    const path = await transport.pick({ title: t("Get data"), filters: ANY_FILE });
    if (path) await fromPath(path);
  };

  const choose = async (kind: SourceChoice) => {
    if (kind === "enter" || kind === "postgres") {
      return attempt(t("Starting…"), async () => {
        if (!(await ensureProject(""))) return;
        if (kind === "enter") setEnter(true);
        else setForm({ kind: "postgres" });
      });
    }
    const path = await transport.pick({ title: t("Get data"), directory: kind === "folder", filters: fileFilters(kind) });
    if (path) await fromPath(path, kind);
  };

  const shown = staged?.shown ?? null;
  const preview = usePreview(shown, [], shown?.steps.length ?? 0);
  const info = useQueryInfo(shown, [], shown?.steps.length ?? 0);
  const failed = preview.error ?? info.error;
  useEffect(() => {
    if (failed?.code === "consent" && failed.detail) setConsent(failed.detail);
    const connection = needsPassword(failed);
    if (connection) setPassword(connection);
  }, [failed?.code, failed?.detail]);

  /** Asks for the preview again, once a connector or a password is there. */
  const again = () => {
    const s = staged;
    setStaged(null);
    setTimeout(() => setStaged(s), 0);
  };

  /** Load or Transform first took what was readied: its file is remembered among the
   * recent ones (a file only previewed is not), and a dropped file's copy stays. */
  const done = (s: Staged) => {
    if (s.origin) rememberFile(s.origin);
    copy.keep();
    close();
  };

  const load = async () => {
    const s = staged;
    const p = useApp.getState().state?.project;
    if (!s || !p) return;
    const names = s.queries.map((q) => q.name);
    const base = p.queries.map((q) => q.definition);
    const queries = [...base, ...s.queries];
    if (!(await sendQueries(base, queries, s.queries))) return;
    // Changes in the query editor stay there, still to be applied.
    if (!unapplied()) useQueryDraft.getState().open(useApp.getState().state?.project?.queries.map((q) => q.definition) ?? queries);
    useReport.getState().set({ view: "report" });
    toast({ kind: "success", title: t("Loaded %1", names.join(", ")), detail: t("Tick its fields in the Fields pane to build a visual.") });
    done(s);
  };

  const transform = () => {
    const s = staged;
    const p = useApp.getState().state?.project;
    if (!s || !p) return;
    const d = useQueryDraft.getState();
    const now = p.queries.map((q) => q.definition);
    // The editor's draft starts from the project's queries unless it holds changes, which
    // then stay: the core brings them together with what the project got since.
    if (!isDirty(d.base, d.queries)) d.open(now);
    useQueryDraft.getState().change("New source", [...useQueryDraft.getState().queries, ...s.queries], { query: s.shown.id });
    useReport.getState().set({ view: "query" });
    done(s);
  };

  const sources = searchSources(search, t);
  const files = recent.filter((r) => !search.trim() || r.path.toLowerCase().includes(search.trim().toLowerCase()));
  const columns = info.data?.columns;
  const rows = preview.data?.rows ?? 0;
  const ready = !!staged && staged.queries.length > 0 && !busy;

  return (
    <>
      <Dialog
        open
        onOpenChange={(o) => !o && close()}
        title={t("Get data")}
        width={1040}
        modal
        footer={
          <>
            <span className="gd-foot-note">
              {made ? t("New project: %1", made) : ""}
              {editing ? ` ${t("The query editor has changes that aren't applied, so this joins them there.")}` : ""}
            </span>
            <Button variant="ghost" onPress={close}>
              {t("Cancel")}
            </Button>
            <Button variant={editing ? "primary" : "secondary"} isDisabled={!ready} onPress={transform}>
              {t("Transform first")}
            </Button>
            {!editing && (
              <Button variant="primary" isDisabled={!ready} onPress={load}>
                {t("Load")}
              </Button>
            )}
          </>
        }
      >
        <div className="gd">
          <div className="gd-side">
            <button type="button" className={`gd-drop ${over ? "is-over" : ""}`} onClick={browse}>
              <Upload size={20} />
              <strong>{t("Drop a file here")}</strong>
              <span>{t("CSV, Excel, JSON or Parquet. Or click to browse.")}</span>
            </button>
            <label className="pane-search gd-search">
              <Search size={13} />
              <SearchInput value={search} placeholder={t("Search sources")} aria-label={t("Search sources")} onChange={(e) => setSearch(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />
            </label>
            <div className="gd-lists">
              {files.length > 0 && (
                <section aria-labelledby="gd-recent">
                  <h3 id="gd-recent">
                    <Clock size={12} /> {t("Recent files")}
                  </h3>
                  <ul>
                    {files.map((r) => (
                      <li key={r.path} className="gd-recent">
                        <button type="button" className="gd-item" title={r.path} onClick={() => void fromPath(r.path)}>
                          {ICONS[kindOfFile(r.path) ?? "csv"]}
                          <span className="gd-item-text">
                            <strong>{fileName(r.path)}</strong>
                            <span className="gd-item-path">{r.path}</span>
                          </span>
                        </button>
                        <button
                          type="button"
                          className="gd-forget"
                          aria-label={t("Forget %1", fileName(r.path))}
                          title={t("Forget")}
                          onClick={() => {
                            forgetFile(r.path);
                            setRecent(recentFiles());
                          }}
                        >
                          <X size={12} />
                        </button>
                      </li>
                    ))}
                  </ul>
                </section>
              )}
              <section aria-labelledby="gd-sources">
                <h3 id="gd-sources">{t("Sources")}</h3>
                <ul>
                  {sources.map((s) => (
                    <li key={s.kind}>
                      <button type="button" className="gd-item" onClick={() => void choose(s.kind)}>
                        {ICONS[s.kind]}
                        <span className="gd-item-text">
                          <strong>{t(s.label)}</strong>
                          <span>{t(s.hint)}</span>
                        </span>
                      </button>
                    </li>
                  ))}
                  {sources.length === 0 && files.length === 0 && <li className="gd-none">{t("No source matches \"%1\".", search.trim())}</li>}
                </ul>
              </section>
            </div>
          </div>
          <div className="gd-main" aria-label={t("Preview")}>
            {busy ? (
              <div className="gd-empty" role="status">
                <Spinner size={18} />
                <p>{busy}</p>
              </div>
            ) : !staged ? (
              <div className="gd-empty">
                {error ? (
                  <p className="qe-error" role="alert">
                    {error}
                  </p>
                ) : (
                  <>
                    <strong>{t("See your data before you load it")}</strong>
                    <p>{t("Drop a file, pick a recent one or choose a source. Its first rows appear here with the types charted detected.")}</p>
                  </>
                )}
              </div>
            ) : (
              <>
                <div className="gd-head">
                  <strong>{staged.title}</strong>
                  <span className="gd-where" title={staged.where}>
                    {staged.where}
                  </span>
                </div>
                {staged.sheets && (
                  <div className="gd-sheets" role="group" aria-label={staged.shown.source.kind === "excel" ? t("Sheets") : t("Tables")}>
                    {staged.sheets.map((q) => {
                      const on = staged.queries.includes(q);
                      return (
                        <label key={q.id} className={`gd-sheet ${staged.shown === q ? "is-on" : ""}`}>
                          <input type="checkbox" checked={on} onChange={(e) => setStaged({ ...staged, shown: q, queries: staged.sheets!.filter((x) => (x === q ? e.target.checked : staged.queries.includes(x))) })} />
                          <button type="button" onClick={() => setStaged({ ...staged, shown: q })}>
                            {q.source.kind === "excel" ? q.source.sheet : q.name}
                          </button>
                        </label>
                      );
                    })}
                  </div>
                )}
                {error && (
                  <p className="qe-error" role="alert">
                    {error}
                  </p>
                )}
                <div className="gd-preview">
                  {failed ? (
                    <div className="gd-empty">
                      <p className="qe-error" role="alert">
                        {sourceMessage(failed)}
                      </p>
                      {failed.code === "consent" && failed.detail && (
                        <Button size="sm" onPress={() => setConsent(failed.detail!)}>
                          {t("Download…")}
                        </Button>
                      )}
                      {needsPassword(failed) && (
                        <Button size="sm" onPress={() => setPassword(needsPassword(failed))}>
                          {t("Enter password…")}
                        </Button>
                      )}
                    </div>
                  ) : preview.data ? (
                    <PreviewTable preview={preview.data} columns={columns} limit={PREVIEW_ROWS} typeNames />
                  ) : (
                    <div className="gd-empty">
                      <Spinner />
                    </div>
                  )}
                </div>
                <div className="gd-status">
                  {preview.data && !failed && <span>{rows > PREVIEW_ROWS ? t("%1 columns, the first %2 rows", preview.data.names.length, PREVIEW_ROWS) : t("%1 columns, %2 rows", preview.data.names.length, rows)}</span>}
                  <span className="status-fill" />
                  <span>{staged.copied ? t("Refresh reads the copy in the project, not the file you dropped.") : staged.shown.source.kind === "postgres" ? t("Types come from the database. Change them with Transform first.") : t("Types are detected from the file. Change them with Transform first.")}</span>
                </div>
              </>
            )}
          </div>
        </div>
      </Dialog>
      {form && (
        <SourceDialog
          state={form}
          queries={existing()}
          onDone={(qs) => {
            const f = form;
            setForm(null);
            if (!qs?.length) return;
            const from = qs[0]!.source;
            const where = from.kind === "postgres" ? (qs.length > 1 ? from.host : `${from.host}/${from.database}`) : f.kind === "postgres" ? "" : f.path;
            const title = from.kind === "postgres" && qs.length > 1 ? from.database : qs[0]!.name;
            setError(null);
            copy.hold(null);
            setStaged({ title, where, queries: qs, shown: qs[0]!, sheets: qs.length > 1 ? qs : undefined, origin: f.kind === "sqlite" && project ? absolute(project.path, f.path) : undefined });
          }}
        />
      )}
      {enter && (
        <EnterDataDialog
          name={uniqueQueryName(t("Table"), existing())}
          source={null}
          onDone={(r) => {
            setEnter(false);
            if (!r) return;
            const q = newQuery(r.name, r.source, existing());
            setError(null);
            copy.hold(null);
            setStaged({ title: q.name, where: t("Typed in"), queries: [q], shown: q });
          }}
        />
      )}
      {consent && <ConsentDialog name={consent} onDone={(given) => (setConsent(null), given && again())} />}
      {password && <PasswordDialog connection={password} refused={failed?.code === "passwordRefused"} onDone={(given) => (setPassword(null), given && again())} />}
    </>
  );
}

/** A source path as it was picked: paths inside the project are stored relative to it. */
function absolute(project: string, path: string): string {
  return /^([A-Za-z]:[\\/]|[\\/])/.test(path) ? path : `${projectDir(project)}/${path}`;
}
