// Updates: the dialog of "Check for updates…", and the card in the corner that says a new
// version is out. Nothing is fetched or replaced before its button is pressed. A copy that
// a package manager installed is told where its update comes from instead.
import { ArrowUpRight, CircleArrowUp, TriangleAlert, X } from "lucide-react";
import { transport } from "../bridge";
import type { InstallKind } from "../bridge/generated/InstallKind";
import type { UpdateProblem } from "../bridge/generated/UpdateProblem";
import type { UpdateStatus } from "../bridge/generated/UpdateStatus";
import { formatNumber, msg, relativeTime, useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { Spinner } from "../kit/misc";
import { cancelDownload, checkForUpdates, closeUpdates, download, notNow, openUpdates, restartToUpdate, setAutomatic, useUpdates } from "../state/updates";
import "./updates.css";

/** Where the update comes from for a copy that doesn't update itself, and the command that
 * gets it where there is one. */
const ELSEWHERE: Partial<Record<InstallKind, { text: string; command?: string }>> = {
  homebrew: { text: msg("Homebrew installed this copy, so Homebrew updates it:"), command: "brew upgrade --cask charted" },
  winget: { text: msg("winget installed this copy, so winget updates it:"), command: "winget upgrade AxisAnalytica.charted" },
  pacman: { text: msg("pacman installed this copy, so it is updated with the rest of your system.") },
  msi: { text: msg("This copy was installed from the .msi. If your IT department looks after it, the update comes from them; otherwise install the new .msi from the download page.") },
  deb: { text: msg("This copy was installed as a package. Install the new package from the download page.") },
  rpm: { text: msg("This copy was installed as a package. Install the new package from the download page.") },
  diskImage: { text: msg("charted is running from its disk image and can't be replaced there. Move it to Applications, open it from there, and update again.") },
  other: { text: msg("This copy doesn't update itself. Get the new version the way you got this one.") },
};
/** Copies with a page to fetch the new version from. */
const BY_HAND: InstallKind[] = ["msi", "deb", "rpm", "other"];

const PROBLEMS: Record<UpdateProblem, string> = {
  offline: msg("There was no answer from GitHub. Check the internet connection and try again."),
  server: msg("GitHub answered, but not with a version charted can use. Try again later."),
  signature: msg("The download isn't signed by charted's makers, so it was thrown away and nothing has changed. Try again; if it happens again, please report it."),
  install: msg("The new version couldn't be put in place. The version you have is still here."),
  cancelled: "",
  unsaved: "",
};

const mb = (bytes: number) => formatNumber(Math.round(bytes / (1 << 20)));

export function UpdatesDialog() {
  const { status, open } = useUpdates();
  const { t } = useT();
  if (!status?.configured) return null;
  const { phase, found, kind, page } = status;
  const busy = phase.type === "checking" || phase.type === "downloading" || phase.type === "installing";
  const elsewhere = found && !status.updatesItself ? ELSEWHERE[kind] : undefined;
  const failed = phase.type === "failed" ? phase : null;
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && closeUpdates()}
      title={t("Updates")}
      width={500}
      footer={
        <>
          <Button variant="ghost" onPress={closeUpdates}>
            {phase.type === "ready" ? t("Later") : t("Close")}
          </Button>
          {phase.type === "downloading" ? (
            <Button onPress={cancelDownload}>{t("Cancel the download")}</Button>
          ) : phase.type === "ready" || phase.type === "installing" ? (
            <Button variant="primary" isDisabled={busy} onPress={restartToUpdate}>
              {t("Restart and update")}
            </Button>
          ) : found && status.updatesItself ? (
            <Button variant="primary" isDisabled={busy} onPress={download}>
              {t("Download %1", found)}
            </Button>
          ) : found && page && BY_HAND.includes(kind) ? (
            <Button variant="primary" icon={<ArrowUpRight size={14} />} onPress={() => void transport.openIssue(page)}>
              {t("Open the download page")}
            </Button>
          ) : (
            <Button variant={found ? "secondary" : "primary"} isDisabled={busy} onPress={checkForUpdates}>
              {t("Check now")}
            </Button>
          )}
        </>
      }
    >
      <div className="updates">
        <div className="updates-state" role="status">
          <State status={status} />
        </div>
        {failed && (
          <div className="updates-failed" role="alert">
            <TriangleAlert size={15} />
            <div>
              <p>{t(PROBLEMS[failed.problem])}</p>
              {failed.detail && (
                <p className="updates-detail" dir="ltr">
                  {failed.detail}
                </p>
              )}
            </div>
          </div>
        )}
        {elsewhere && (
          <div className="updates-elsewhere">
            <p>{t(elsewhere.text)}</p>
            {elsewhere.command && (
              <code className="updates-command" dir="ltr">
                {elsewhere.command}
              </code>
            )}
          </div>
        )}
        {found && page && !(elsewhere && BY_HAND.includes(kind)) && (
          <button type="button" className="welcome-link updates-new" onClick={() => void transport.openIssue(page)}>
            {t("What's new in %1", found)} <ArrowUpRight size={12} />
          </button>
        )}
        <AutomaticUpdates automatic={status.automatic} />
        <p className="field-hint">{t("At most once a day, charted asks GitHub for the number of the latest version. It sends nothing about you or your projects, and downloads nothing until you say so.")}</p>
      </div>
    </Dialog>
  );
}

/** The switch for the daily look, here and in Settings. */
export function AutomaticUpdates({ automatic }: { automatic: boolean }) {
  const { t } = useT();
  return (
    <label className="check-row updates-auto">
      <input type="checkbox" checked={automatic} onChange={(e) => setAutomatic(e.target.checked)} />
      <span>{t("Check for updates automatically")}</span>
    </label>
  );
}

function State({ status }: { status: UpdateStatus }) {
  const { t } = useT();
  const { phase, found, checked, current } = status;
  const have = <p className="dialog-message">{t("You have version %1.", current)}</p>;
  switch (phase.type) {
    case "checking":
      return (
        <>
          <h3>
            <Spinner size={14} /> {t("Checking for updates…")}
          </h3>
          {have}
        </>
      );
    case "downloading": {
      const { done, total } = phase;
      return (
        <>
          <h3>{t("Downloading version %1…", found ?? "")}</h3>
          <progress className="updates-bar" aria-label={t("Download")} max={total ?? undefined} value={total ? done : undefined} />
          <p className="dialog-message">{total ? t("%1 of %2 MB", mb(done), mb(total)) : t("%1 MB", mb(done))}</p>
        </>
      );
    }
    case "installing":
      return (
        <h3>
          <Spinner size={14} /> {t("Updating…")}
        </h3>
      );
    case "ready":
      return (
        <>
          <h3>{t("Version %1 is ready", found ?? "")}</h3>
          <p className="dialog-message">{t("charted restarts to put it in place. If your project has unsaved changes, you are asked about them first.")}</p>
        </>
      );
  }
  if (found)
    return (
      <>
        <h3>{t("Version %1 is available", found)}</h3>
        {have}
      </>
    );
  return (
    <>
      <h3>{checked && phase.type === "idle" ? t("charted is up to date") : t("Version %1", current)}</h3>
      {checked && <p className="dialog-message">{phase.type === "idle" ? t("Version %1. Last checked %2.", current, relativeTime(checked)) : t("Last checked %1.", relativeTime(checked))}</p>}
    </>
  );
}

/** The card in the corner, among the notifications: a new version, or one that finished
 * downloading (or failed to) after the dialog was closed. */
export function UpdateNotice() {
  const { status, open, closed } = useUpdates();
  const { t } = useT();
  if (!status?.configured || open || closed) return null;
  const { phase, found } = status;
  const ready = phase.type === "ready";
  if (!ready && phase.type !== "failed" && !status.notice) return null;
  const title = ready ? t("charted %1 is ready", found ?? "") : phase.type === "failed" ? t("The update didn't work") : t("charted %1 is available", found ?? "");
  return (
    <div className="toast update-notice" role="status">
      <CircleArrowUp size={16} />
      <div className="toast-text">
        <div className="toast-title">{title}</div>
        <div className="update-notice-actions">
          <Button size="sm" onPress={ready ? restartToUpdate : openUpdates}>
            {ready ? t("Restart and update") : t("Details…")}
          </Button>
          <Button size="sm" variant="ghost" onPress={notNow}>
            {t("Not now")}
          </Button>
        </div>
      </div>
      <button type="button" className="toast-close" aria-label={t("Dismiss")} onClick={notNow}>
        <X size={14} />
      </button>
    </div>
  );
}
