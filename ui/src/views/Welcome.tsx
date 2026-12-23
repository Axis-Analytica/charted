import { ChartColumnBig, ChevronRight, Clock, FileInput, FilePlus2, FolderOpen, Sparkles, TriangleAlert } from "lucide-react";
import { useEffect } from "react";
import { setupNeeded } from "../agent/setup";
import { newProject, openFile, openPath, openProject, openSample } from "../app/projects";
import type { AppState } from "../bridge/generated/AppState";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Kbd } from "../kit/Kbd";
import { useAgent } from "../state/agent";
import { useApp } from "../state/app";

function relativeTime(unixSeconds: number, locale: string): string {
  const diff = unixSeconds - Date.now() / 1000;
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const abs = Math.abs(diff);
  if (abs < 60) return rtf.format(Math.round(diff), "second");
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  return rtf.format(Math.round(diff / 86400), "day");
}

export function Welcome({ state }: { state: AppState }) {
  const { t } = useT();
  const locale = useApp((s) => s.env?.language.formatLocale ?? "en-US");
  // Offered until an agent is ready, then not again.
  const aiSetup = useAgent((s) => setupNeeded(s.status));
  const check = useAgent((s) => s.check);
  useEffect(() => void check(false), [check]);

  return (
    <div className="welcome">
      <div className="welcome-inner">
        <div className="welcome-brand">
          <ChartColumnBig size={34} strokeWidth={1.75} className="welcome-mark" />
          <div>
            <h1>charted</h1>
            <p>{t("Load data, model it, and build interactive reports. Locally.")}</p>
          </div>
        </div>
        <div className="welcome-actions">
          <Button variant="primary" size="lg" icon={<FilePlus2 size={17} />} onPress={newProject}>
            {t("New project…")}
          </Button>
          <Button size="lg" icon={<FolderOpen size={17} />} onPress={openProject}>
            {t("Open project…")}
          </Button>
          <Button size="lg" icon={<FileInput size={17} />} onPress={openFile}>
            {t("Open a bundle or Power BI project…")}
          </Button>
          <Button size="lg" icon={<Sparkles size={17} />} onPress={openSample}>
            {t("Explore the sample")}
          </Button>
        </div>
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
                  <button
                    type="button"
                    className="recent-item"
                    disabled={!r.exists}
                    onClick={() => openPath(r.path)}
                  >
                    <span className="recent-name">{r.name}</span>
                    <span className="recent-path" title={r.path}>
                      {r.exists ? r.path : (
                        <>
                          <TriangleAlert size={12} /> {t("Moved or deleted")}
                        </>
                      )}
                    </span>
                    <span className="recent-time">{relativeTime(r.openedAt, locale)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
        <footer className="welcome-foot">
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
