// The first screen: a line for those who have only an idea, three ways in that weigh the
// same (a schema and no data, a file, a Power BI project), the sample reports to look at,
// and recent projects.
import { ArrowUpRight, BookOpen, ChevronRight, Clock, FileArchive, FileInput, FilePlus2, FolderOpen, LayoutTemplate, Lightbulb, Sparkles, TableProperties, TriangleAlert, Upload } from "lucide-react";
import { useEffect } from "react";
import { setupNeeded } from "../agent/setup";
import { openDocs } from "../app/FileMenu";
import { useFileDrop } from "../app/dropFiles";
import { importPowerBi, newProject, openFile, openPath, openProject, openSample, showSamples, startFromIdea, startFromSchema } from "../app/projects";
import type { AppState } from "../bridge/generated/AppState";
import { relativeTime, useT } from "../i18n";
import { useIdeaStart } from "../ideas/state";
import { Button } from "../kit/Button";
import { Kbd } from "../kit/Kbd";
import { Mark } from "../kit/Mark";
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
            <Mark size={30} />
            <h1>charted</h1>
          </div>
          <p className="welcome-lead">{t("AI-native BI that runs on your computer")}</p>
          <p className="welcome-sub">{t("Start with what you have. Build by hand, or ask an agent to.")}</p>
        </header>

        <IdeaLine />

        {/* The three ways in weigh the same: none of them is the main one. */}
        <div className="welcome-starts">
          <section className="welcome-card welcome-schema" aria-labelledby="welcome-schema-title">
            <TableProperties size={22} />
            <h2 id="welcome-schema-title">{t("Start without data")}</h2>
            <p>{t("Paste your tables and columns, and design the report on made-up rows.")}</p>
            <Button onPress={startFromSchema}>{t("Start from a schema…")}</Button>
          </section>
          <section className={`welcome-card welcome-file ${over ? "is-over" : ""}`} aria-labelledby="welcome-file-title">
            <Upload size={22} />
            <h2 id="welcome-file-title">{t("Start from a file")}</h2>
            <p>{t("Drop a CSV, Excel, JSON or Parquet file on this window, or choose a source.")}</p>
            <Button onPress={() => useGetData.getState().show()}>{t("Get data…")}</Button>
          </section>
          <section className="welcome-card welcome-powerbi" aria-labelledby="welcome-powerbi-title">
            <FileInput size={22} />
            <h2 id="welcome-powerbi-title">{t("Start from Power BI")}</h2>
            <p>{t("Open a .pbix, .pbit or .pbip, and see what came across and what didn't.")}</p>
            <Button onPress={importPowerBi}>{t("Open a Power BI project…")}</Button>
          </section>
        </div>

        <section className="welcome-sample" aria-labelledby="welcome-sample-title">
          <div className="welcome-sample-shot">
            <SamplePreview />
          </div>
          <div className="welcome-sample-text">
            <h2 id="welcome-sample-title">{t("Sample reports")}</h2>
            <p>{t("Finished reports, each designed around one question. Take one apart, or put its design on your own tables.")}</p>
          </div>
          <Button variant="ghost" className="welcome-explore" onPress={openSample}>
            {t("Explore the sample")}
          </Button>
          <Button icon={<LayoutTemplate size={15} />} className="welcome-gallery" onPress={showSamples}>
            {t("See the samples…")}
          </Button>
        </section>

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
          <div className="welcome-recent-head">
            <h2 id="recent-title">
              <Clock size={14} /> {t("Recent")}
            </h2>
            <Button size="sm" variant="ghost" icon={<FilePlus2 size={14} />} onPress={newProject}>
              {t("New project…")}
            </Button>
            <Button size="sm" variant="ghost" icon={<FolderOpen size={14} />} onPress={openProject}>
              {t("Open project…")}
            </Button>
            <Button size="sm" variant="ghost" icon={<FileArchive size={14} />} onPress={openFile}>
              {t("Open a bundle or Power BI project…")}
            </Button>
          </div>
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

/** Some words about what the report is for; Start goes on from them (ideas/IdeaStart.tsx). */
function IdeaLine() {
  const { t } = useT();
  const { text, say } = useIdeaStart();
  return (
    <form
      className="welcome-idea"
      onSubmit={(e) => {
        e.preventDefault();
        startFromIdea();
      }}
    >
      <Lightbulb size={18} aria-hidden />
      <input className="input" dir="auto" value={text} aria-label={t("Your idea")} placeholder={t("Only an idea? Say what it is about: a café with two shops…")} onChange={(e) => say(e.target.value)} />
      <Button type="submit">{t("Start from an idea…")}</Button>
    </form>
  );
}
