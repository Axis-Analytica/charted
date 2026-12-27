// AI setup: one card for each agent charted can work with, saying whether it is
// installed and signed in, with the way to install it (the vendor's own page), sign in
// (the vendor's own sign-in, in a terminal) and try it. charted starts the agent's own
// app and never sees a sign-in; which agent and model requests go to is chosen here too.
import { Check, ExternalLink, FlaskConical, LogIn, RefreshCw, SquareTerminal } from "lucide-react";
import { useEffect } from "react";
import { transport } from "../bridge";
import type { AgentInfo } from "../bridge/generated/AgentInfo";
import type { AgentStatus } from "../bridge/generated/AgentStatus";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { Badge, Banner, Spinner } from "../kit/misc";
import { useAgent } from "../state/agent";
import { toast } from "../state/toasts";
import { canSignIn, canTest, chip, modelLabel } from "./setup";
import "./agent.css";

export function AgentSetup() {
  const { t } = useT();
  const open = useAgent((s) => s.setup);
  const status = useAgent((s) => s.status);
  const check = useAgent((s) => s.check);
  const close = () => useAgent.getState().set({ setup: false });

  useEffect(() => {
    if (!open) return;
    void check(false);
    // Back from the browser or the terminal: what was installed or signed in to shows.
    const onFocus = () => void check(true);
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [open, check]);

  if (!open) return null;
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("AI setup")}
      width={640}
      footer={
        <>
          <Button variant="ghost" icon={status?.checking ? <Spinner size={13} /> : <RefreshCw size={14} />} isDisabled={!!status?.checking} onPress={() => void check(true)}>
            {status?.checking ? t("Checking…") : t("Check again")}
          </Button>
          <span className="status-fill" />
          <Button variant="primary" onPress={close}>
            {t("Done")}
          </Button>
        </>
      }
    >
      <div className="agent-setup">
        <p className="agent-setup-intro">{t("charted works with an AI agent that you install and sign in to yourself. It runs the agent's own app on this computer. Your sign-in stays with that app: charted never sees it.")}</p>
        <p className="field-hint">{t("Install… opens the agent's own install page in your browser, and Sign in opens its own sign-in in a terminal. Come back here afterwards: charted checks again.")}</p>
        <ul className="agent-cards" aria-label={t("Agents")} aria-busy={!!status?.checking}>
          {(status?.agents ?? []).map((a) => (
            <AgentCard key={a.name} agent={a} status={status!} />
          ))}
        </ul>
      </div>
    </Dialog>
  );
}

function AgentCard({ agent, status }: { agent: AgentInfo; status: AgentStatus }) {
  const { t } = useT();
  const request = useAgent((s) => s.request);
  const state = chip(agent, status.checking);
  const used = status.agent === agent.name;
  const test = agent.test;
  const signIn = async () => {
    if (await request({ type: "signIn", agent: agent.name })) toast({ kind: "info", title: t("Finish signing in to %1 in the terminal, then come back.", agent.label) });
  };
  return (
    <li className={`agent-card ${used ? "is-used" : ""}`} aria-label={agent.label} data-agent={agent.name}>
      <div className="agent-card-head">
        <h3>{agent.label}</h3>
        <Badge tone={state.tone}>{t(state.text, ...state.args)}</Badge>
        {agent.version && (
          <span className="agent-card-version" title={agent.path ?? undefined}>
            {t("Version %1", agent.version)}
          </span>
        )}
        <span className="status-fill" />
        {used && <Badge tone="accent">{t("In use")}</Badge>}
      </div>
      <p className="agent-card-what">
        {agent.headless ? t("Runs the %1 app on this computer and uses your %1 sign-in.", agent.label) : t("Opens %1 in a terminal, with charted's tools added to its own.", agent.label)}
        {!agent.headless && (
          <span className="agent-card-terminal">
            <SquareTerminal size={12} /> {t("Opens in a terminal")}
          </span>
        )}
      </p>
      <p className="field-hint">
        {agent.headless
          ? t("It sees the names in your model, your report's pages and visuals, and the totals of the visuals it checks. Pages, rows and values only if Let the agent see data is on, or while charted made up all of the project's data. It can't read your files or run commands.")
          : t("It sees the same through charted's tools, and pages, rows and values only if Let the agent see data is on, or while charted made up all of the project's data. It keeps its own tools for files and commands, and asks before using them as usual.")}
      </p>
      {agent.error && <Banner tone="warning">{agent.error}</Banner>}
      <div className="agent-card-actions">
        {!agent.installed && (
          <Button size="sm" icon={<ExternalLink size={13} />} aria-description={t("Install… opens %1's own install page in your browser. Come back when it is installed.", agent.label)} onPress={() => void transport.openIssue(agent.installUrl)}>
            {t("Install…")}
          </Button>
        )}
        {canSignIn(agent) && (
          <Button size="sm" variant={agent.signIn.state === "signedOut" ? "primary" : "secondary"} icon={<LogIn size={13} />} onPress={signIn}>
            {t("Sign in")}
          </Button>
        )}
        {agent.headless && agent.installed && (
          <Button
            size="sm"
            icon={test?.state === "running" ? <Spinner size={12} /> : <FlaskConical size={13} />}
            isDisabled={!canTest(agent)}
            aria-description={t("Test sends one short request, with nothing from your project. It uses a little of your plan.")}
            onPress={() => void request({ type: "test", agent: agent.name })}
          >
            {test?.state === "running" ? t("Testing…") : t("Test")}
          </Button>
        )}
        {test?.state === "passed" && (
          <span className="agent-card-ok" role="status">
            <Check size={13} /> {t("It works")}
          </span>
        )}
        <span className="status-fill" />
        {agent.installed &&
          (used ? (
            agent.models.length > 1 && (
              <select
                className="select agent-card-model"
                aria-label={t("Model for %1", agent.label)}
                value={status.model}
                disabled={status.running}
                onChange={(e) => void request({ type: "setAgent", agent: agent.name, model: e.target.value })}
              >
                {agent.models.map((m) => (
                  <option key={m} value={m}>
                    {modelLabel(m, t)}
                  </option>
                ))}
              </select>
            )
          ) : (
            <Button size="sm" variant="ghost" isDisabled={status.running} onPress={() => void request({ type: "setAgent", agent: agent.name, model: "" })}>
              {t("Use this agent")}
            </Button>
          ))}
      </div>
      {canSignIn(agent) && (
        <p className="field-hint">
          {t("Sign in opens %1's own sign-in in a terminal:", agent.label)} <code>{agent.signInCommand}</code>
        </p>
      )}
      {agent.headless && agent.installed && agent.signIn.state !== "signedOut" && !test && <p className="field-hint">{t("Test sends one short request, with nothing from your project. It uses a little of your plan.")}</p>}
      {test?.state === "failed" && <Banner tone="danger">{t("The test didn't work: %1", test.message)}</Banner>}
    </li>
  );
}
