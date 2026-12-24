// The first screen: open a Power BI project (the main action), start from a file, look
// at the sample, and pick up a recent project.
import { ArrowUpRight, BookOpen, ChartColumnBig, ChevronRight, Clock, Database, FileInput, FilePlus2, FolderOpen, Sparkles, TableProperties, TriangleAlert, Upload } from "lucide-react";
import { useEffect } from "react";
import { setupNeeded } from "../agent/setup";
import { openDocs } from "../app/FileMenu";
import { useFileDrop } from "../app/dropFiles";
import { importPowerBi, newProject, openFile, openPath, openProject, openSample, startFromSchema } from "../app/projects";
import type { AppState } from "../bridge/generated/AppState";
import { relativeTime, useT } from "../i18n";
import { Button } from "../kit/Button";
import { Kbd } from "../kit/Kbd";
import { useGetData } from "../query/getDataState";
import { useAgent } from "../state/agent";
import { SamplePreview } from "./SamplePreview";

export function Welcome({ state }: { state: AppState }) {
  const { t } = useT();
  // Offered until an agent is ready, then not again.
  const aiSetup = useAgent((s) => setupNeeded(s.status));
  const check = useAgent((s) => s.check);
  const over = useFileDrop((s) => s.over);
  useEffect(() => void check(false), [check]);

  return (
    <div className="welcome">
      <div className="welcome-inner">
        <header className="welcome-hero">
          <div className="welcome-brand">
            <ChartColumnBig size={30} strokeWidth={1.75} className="welcome-mark" />
            <h1>charted</h1>
          </div>
          <p className="welcome-lead">{t("Open a Power BI project and keep working on it here.")}</p>
          <p className="welcome-sub">{t("Reports, the model and DAX, running on your own computer.")}</p>
          <div className="welcome-actions">
            <Button variant="primary" size="lg" icon={<FileInput size={17} />} onPress={importPowerBi}>
              {t("Open a Power BI project…")}
            </Button>
            <Button size="lg" icon={<FolderOpen size={17} />} onPress={openProject}>
              {t("Open project…")}
            </Button>
            <Button size="lg" icon={<FilePlus2 size={17} />} onPress={newProject}>
              {t("New project…")}
            </Button>
          </div>
          <button type="button" className="welcome-link welcome-more" onClick={openFile}>
            {t("Open a bundle or Power BI project…")}
          </button>
        </header>

        <div className="welcome-starts">
          <section className={`welcome-card welcome-file ${over ? "is-over" : ""}`} aria-labelledby="welcome-file-title">
            <div className="welcome-file-zone">
              <Upload size={22} />
              <h2 id="welcome-file-title">{t("Start from a file")}</h2>
              <p>{t("Drop a CSV, Excel, JSON or Parquet file anywhere on this window. You see its first rows before anything loads.")}</p>
              <Button icon={<Database size={15} />} onPress={() => useGetData.getState().show()}>
                {t("Get data…")}
              </Button>
            </div>
          </section>
          <section className="welcome-card welcome-sample" aria-labelledby="welcome-sample-title">
            <div className="welcome-sample-shot">
              <SamplePreview />
            </div>
            <div className="welcome-sample-text">
              <div>
                <h2 id="welcome-sample-title">Harbor &amp; Pine</h2>
                <p>{t("A finished report to take apart: six tables, measures and a designed sales page.")}</p>
              </div>
              <Button icon={<Sparkles size={15} />} onPress={openSample}>
                {t("Explore the sample")}
              </Button>
            </div>
          </section>
        </div>

        <button type="button" className="welcome-ai welcome-schema" onClick={startFromSchema}>
          <TableProperties size={16} />
          <span>
            <strong>{t("Start from a schema…")}</strong>
            {t("No data yet, or none you may show? Paste your tables and columns, and design the report on made-up rows.")}
          </span>
          <ChevronRight size={15} className="welcome-ai-go" />
        </button>

        {aiSetup && (
          <button type="button" className="welcome-ai" onClick={() => useAgent.getState().set({ setup: true })}>
            <Sparkles size={16} />
            <span>
              <strong>{t("Set up AI…")}</strong>
              {t("Ask for pages, measures and changes in plain words, with the AI plan you already have.")}
            </span>
            <ChevronRight size={15} className="welcome-ai-go" />
          </button>
        )}

        <section className="welcome-recent" aria-labelledby="recent-title">
          <h2 id="recent-title">
            <Clock size={14} /> {t("Recent")}
          </h2>
          {state.recent.length === 0 ? (
            <p className="welcome-none">{t("Projects you open will appear here.")}</p>
          ) : (
            <ul>
              {state.recent.map((r) => (
                <li key={r.path}>
                  <button type="button" className="recent-item" disabled={!r.exists} onClick={() => openPath(r.path)}>
                    <span className="recent-name">{r.name}</span>
                    <span className="recent-path" title={r.path}>
                      {r.exists ? r.path : (
                        <>
                          <TriangleAlert size={12} /> {t("Moved or deleted")}
                        </>
                      )}
                    </span>
                    <span className="recent-time">{relativeTime(r.openedAt)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>

        <footer className="welcome-foot">
          <button type="button" className="welcome-link welcome-docs" onClick={openDocs}>
            <BookOpen size={13} /> {t("Documentation")} <ArrowUpRight size={12} className="welcome-out" />
          </button>
          <span>
            <Kbd keys="Ctrl+O" /> {t("Open")}
          </span>
          <span>
            <Kbd keys="Ctrl+K" /> {t("Commands")}
          </span>
          <span>
            <Kbd keys="?" /> {t("Shortcuts")}
          </span>
          <span className="welcome-version">v{state.version}</span>
        </footer>
      </div>
    </div>
  );
}
