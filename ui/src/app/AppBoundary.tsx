// Keeps a render error anywhere outside a visual from leaving a blank window: it says
// what happened and offers to reload the window (the core keeps the open project) or to
// report it.
import { AlertTriangle } from "lucide-react";
import { Component, type ReactNode } from "react";
import { transport } from "../bridge";
import { t } from "../i18n";
import { Button } from "../kit/Button";
import { reportProblem } from "./FileMenu";

export class AppBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  // The app that answered a request to close the window is gone: quit (the autosaved
  // changes are offered again next time).
  // This screen cannot ask about unsaved changes: quit anyway (they stay in recovery).
  private quit = () => void transport.quit(true);

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error) {
    console.error("charted failed to render:", error);
    window.addEventListener("charted:close-requested", this.quit);
  }

  componentWillUnmount() {
    window.removeEventListener("charted:close-requested", this.quit);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="app-error" role="alert">
        <AlertTriangle size={28} />
        <h1>{t("Something went wrong")}</h1>
        <p>{t("charted couldn't display this. Reload the window to carry on.")}</p>
        <p className="app-error-detail">{this.state.error.message}</p>
        <div className="app-error-actions">
          <Button variant="ghost" onPress={reportProblem}>
            {t("Report a problem…")}
          </Button>
          <Button variant="primary" onPress={() => location.reload()} autoFocus>
            {t("Reload")}
          </Button>
        </div>
      </div>
    );
  }
}
