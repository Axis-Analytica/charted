// The Agent pane: ask the desktop's agent (Claude Code, Codex) to build or change the
// report and model, and watch it work. Its changes land live and each request undoes in
// one step; its steps are listed as it goes, and Stop ends it. What it may see is set
// here too (Let the agent see data), and asked once per agent (AgentConsent).
import { Check, ChevronDown, ChevronRight, Database, Eye, EyeOff, FileCog, MessageSquarePlus, NotebookPen, RotateCcw, Send, Settings2, Sparkles, Square, SquareTerminal, Undo2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button as AriaButton, Dialog as AriaDialog, DialogTrigger, Popover } from "react-aria-components";
import type { AgentInfo } from "../bridge/generated/AgentInfo";
import type { Item } from "../bridge/generated/Item";
import type { Looking } from "../bridge/generated/Looking";
import type { Model } from "../bridge/generated/Model";
import type { Page } from "../bridge/generated/Page";
import type { AgentStep as Step } from "../bridge/generated/AgentStep";
import type { TurnRecord } from "../bridge/generated/TurnRecord";
import { formatNumber, msg, useT } from "../i18n";
import { Button, IconButton } from "../kit/Button";
import { ConfirmDialog, Dialog } from "../kit/Dialog";
import { keyLabel } from "../kit/Kbd";
import { Menu } from "../kit/Menu";
import { Banner, EmptyState, Spinner } from "../kit/misc";
import { useAgent } from "../state/agent";
import { useApp, useProject } from "../state/app";
import { useDataView } from "../state/dataview";
import { lookingAtData, lookingAtQuery, lookingLabel, useOpenItems } from "../state/looking";
import { isDirty, useQueryDraft } from "../query/state";
import { showPage, useReport, type View, visualTitle } from "../state/report";
import { Markdown } from "../kit/Markdown";
import { AgentConsent } from "./AgentConsent";
import { blocker, modelLabel, signedOutAgent } from "./setup";
import "./agent.css";

const EXAMPLES: Record<View, string[]> = {
  report: [
    msg("Build a page with sales by month as a line, sales by category as a donut and a region slicer."),
    msg("Add a measure for year-on-year growth in sales and show it as a card on this page."),
    msg("Tidy up this page: consistent titles, and arrange the visuals."),
  ],
  data: [
    msg("Explain what this table holds and how it connects to the others."),
    msg("Add a column to this table with the month of its date."),
    msg("Give the columns of this table clear names and formats."),
  ],
  model: [
    msg("Explain this model in plain words."),
    msg("Look for relationships that are missing or wrong, and suggest what to change."),
    msg("Add the measures a sales report would need."),
  ],
  query: [
    msg("Explain what this query does, step by step."),
    msg("Remove the columns of this query that nothing in the project uses."),
    msg("Give the columns of this query clear names and the right types."),
  ],
};

/** `page`: the report page in view, or null without a report. `view`: the view open instead
 * of it or beside it ("report" for none). */
export function AgentPane({ model, page, view }: { model: Model; page: Page | null; view: View }) {
  const { t } = useT();
  const status = useAgent((s) => s.status);
  const consent = useAgent((s) => s.consent);
  const request = useAgent((s) => s.request);
  const end = useRef<HTMLDivElement>(null);
  const [editing, setEditing] = useState(false);

  // The status, and a check of which agents are installed and signed in (kept a while).
  useEffect(() => {
    void request({ type: "probe", fresh: false });
  }, [request]);
  const setup = () => useAgent.getState().set({ setup: true });
  const blocked = blocker(status);
  const notice = signedOutAgent(status);
  // Every row in the project is one charted made up: the agent sees it without the switch.
  const madeUp = useApp((s) => !!s.state?.project?.allMadeUp);
  const turns = status?.turns ?? [];
  const last = turns[turns.length - 1];
  useEffect(() => {
    if (turns.length) end.current?.scrollIntoView({ block: "end" });
  }, [turns.length, last?.items.length, last?.status]);

  const agent = status?.agents.find((a) => a.name === status.agent) ?? null;
  return (
    <section className="pane agent-pane" aria-label={t("Agent")}>
      <div className="pane-head">
        <span>{t("Agent")}</span>
        <span className="agent-head-tools">
          <IconButton
            label={status?.data ? t("The agent can see data (rows and values); click to stop it") : madeUp ? t("Let the agent see data, also when it isn't made up") : t("Let the agent see data")}
            icon={<Database size={14} />}
            pressed={!!status?.data}
            onPress={() => void request({ type: "setData", on: !status?.data })}
          />
          <IconButton
            label={status?.instructions.trim() ? t("Project instructions (the agent follows them)") : t("Project instructions")}
            icon={<NotebookPen size={14} />}
            pressed={!!status?.instructions.trim()}
            onPress={() => setEditing(true)}
          />
          <IconButton label={t("New chat")} icon={<MessageSquarePlus size={14} />} isDisabled={!turns.length || !!status?.running} onPress={() => void request({ type: "newChat" })} />
          <IconButton label={t("AI setup")} icon={<Settings2 size={14} />} onPress={setup} />
        </span>
      </div>
      {blocked ? (
        <div className="pane-body">
          <EmptyState
            icon={<Sparkles size={22} />}
            title={blocked === "none" ? t("No AI agent is set up yet") : t("%1 isn't signed in", blocked.label)}
            actions={
              <>
                <Button variant="ghost" isDisabled={!!status?.checking} onPress={() => void useAgent.getState().check(true)}>
                  {status?.checking ? t("Checking…") : t("Check again")}
                </Button>
                <Button variant="primary" icon={<Settings2 size={15} />} onPress={setup}>
                  {t("Set up AI…")}
                </Button>
              </>
            }
          >
            {blocked === "none"
              ? t("charted works with Claude Code, Codex and other agents that you install and sign in to yourself. AI setup shows what is installed and what to do next.")
              : t("%1 is installed, but it says you aren't signed in. AI setup opens its own sign-in.", blocked.label)}
          </EmptyState>
        </div>
      ) : (
        <>
          <AgentPicker agents={(status?.agents ?? []).filter((a) => a.installed)} agent={agent} model={status?.model ?? ""} disabled={!!status?.running} onSetup={setup} />
          {notice && (
            <Banner
              tone="warning"
              actions={
                <>
                  <Button size="sm" variant="ghost" onPress={setup}>
                    {t("Set up AI…")}
                  </Button>
                  <Button size="sm" variant="primary" isDisabled={!!status?.running} onPress={() => void request({ type: "setAgent", agent: notice.other.name, model: notice.other.headless ? (notice.other.models[0] ?? "") : "" })}>
                    {t("Use %1", notice.other.label)}
                  </Button>
                </>
              }
            >
              {t("%1 isn't signed in, so it can't answer requests.", notice.agent.label)}
            </Banner>
          )}
          {madeUp && !status?.data && (
            <div className="agent-madeup" role="note">
              {status?.madeUp ? <Eye size={14} aria-hidden /> : <EyeOff size={14} aria-hidden />}
              <span>
                {status?.madeUp
                  ? t("The agent can see this project's pages and values, because charted made up all of its data. That stops as soon as other data comes in.")
                  : t("The agent can't see this project's pages and values, though charted made up all of its data.")}
              </span>
              <Button size="sm" variant="ghost" onPress={() => void request({ type: "setMadeUp", on: !status?.madeUp })}>
                {status?.madeUp ? t("Don't show it") : t("Show it")}
              </Button>
            </div>
          )}
          <div className="pane-body agent-transcript" aria-live="polite">
            {turns.length === 0 && !!status?.instructions.trim() && (
              <Banner tone="info">
                {t("This project has agent instructions.")}{" "}
                <Button size="sm" variant="ghost" onPress={() => setEditing(true)}>
                  {t("Read them")}
                </Button>
              </Banner>
            )}
            {turns.length === 0 ? <Examples view={page ? "report" : view} /> : turns.map((turn) => <TurnView key={turn.id} turn={turn} model={model} />)}
            <div ref={end} />
          </div>
          {!!status?.draft.length && status.draftId && <DraftCard id={status.draftId} queries={status.draft} running={status.running} />}
          <Composer model={model} page={page} view={view} agent={agent} running={!!status?.running} />
        </>
      )}
      {editing && <InstructionsDialog text={status?.instructions ?? ""} onClose={() => setEditing(false)} />}
      {consent && agent && (
        <AgentConsent
          agent={agent.label}
          data={!!status?.data}
          madeUp={madeUp && !!status?.madeUp}
          instructions={!!status?.instructions.trim()}
          onCancel={() => useAgent.getState().set({ consent: null })}
          onAgree={async () => {
            useAgent.getState().set({ consent: null });
            if ((await request({ type: "consent" })) && (await useAgent.getState().send(consent.text, consent.page, consent.visuals, consent.looking))) useAgent.getState().set({ draft: "" });
          }}
        />
      )}
    </section>
  );
}

/** The project's instructions for the agent (agent.md in the project folder). */
function InstructionsDialog({ text, onClose }: { text: string; onClose(): void }) {
  const { t } = useT();
  const request = useAgent((s) => s.request);
  const [draft, setDraft] = useState(text);
  return (
    <Dialog
      open
      modal
      onOpenChange={(o) => !o && onClose()}
      title={t("Project instructions")}
      width={560}
      footer={
        <>
          <Button variant="ghost" onPress={onClose}>
            {t("Cancel")}
          </Button>
          <Button variant="primary" onPress={() => void request({ type: "setInstructions", text: draft }).then((ok) => ok && onClose())}>
            {t("Save")}
          </Button>
        </>
      }
    >
      <p className="field-hint">{t("The agent reads these with every request: naming rules, colours, which tables to use. They're kept in agent.md in the project folder.")}</p>
      <textarea
        className="input agent-instructions"
        aria-label={t("Project instructions")}
        value={draft}
        rows={12}
        placeholder={t("- Use the Date table for anything over time\n- Titles in sentence case\n- Money in thousands, no decimals")}
        onChange={(e) => setDraft(e.target.value)}
      />
    </Dialog>
  );
}

/** Which agent, and which of its models. */
function AgentPicker({ agents, agent, model, disabled, onSetup }: { agents: AgentInfo[]; agent: AgentInfo | null; model: string; disabled: boolean; onSetup(): void }) {
  const { t } = useT();
  const request = useAgent((s) => s.request);
  const items = agents.flatMap((a) =>
    a.headless
      ? a.models.map((m) => ({
          id: `${a.name}:${m}`,
          label: m ? `${a.label} · ${modelLabel(m, t)}` : a.label,
          icon: a.name === agent?.name && m === model ? <Check size={14} /> : undefined,
          disabled,
          run: () => void request({ type: "setAgent", agent: a.name, model: m }),
        }))
      : [
          {
            id: `${a.name}:`,
            label: t("%1 (in a terminal)", a.label),
            icon: a.name === agent?.name ? <Check size={14} /> : <SquareTerminal size={14} />,
            disabled,
            run: () => void request({ type: "setAgent", agent: a.name, model: "" }),
          },
        ],
  );
  return (
    <div className="agent-picker">
      <Menu
        label={t("Agent and model")}
        trigger={
          <>
            <Sparkles size={14} />
            <span>{agent ? (agent.headless && model ? `${agent.label} · ${modelLabel(model, t)}` : agent.label) : t("Choose an agent")}</span>
            <ChevronDown size={13} />
          </>
        }
        items={[...items, null, { id: "setup", label: t("AI setup…"), icon: <Settings2 size={14} />, run: onSetup }]}
      />
    </div>
  );
}

function Examples({ view }: { view: View }) {
  const { t } = useT();
  return (
    <div className="agent-examples">
      <p className="pane-hint">{t("Ask for a page, a measure or a change. The agent works in this window: you see each change as it lands, and Undo takes back a whole request.")}</p>
      {EXAMPLES[view].map((e) => (
        <button key={e} type="button" className="agent-example" onClick={() => useAgent.getState().set({ draft: t(e) })}>
          {t(e)}
        </button>
      ))}
    </div>
  );
}

function TurnView({ turn, model }: { turn: TurnRecord; model: Model }) {
  const { t } = useT();
  const project = useProject();
  const running = turn.status === "running";
  const changed = turn.items.some((i) => i.kind === "step" && i.step.ok);
  const latest = project?.undoGroup === turn.group;
  return (
    <article className="agent-turn" aria-label={t("Request")}>
      <div className="agent-request">
        <p>{turn.request}</p>
        {turn.context && <span className="agent-chip">{t(turn.context)}</span>}
      </div>
      <ol className="agent-items">
        {turn.items.map((item, i) => (
          <ItemView key={i} item={item} running={running} model={model} retried={retried(turn.items, i)} />
        ))}
      </ol>
      <div className="agent-turn-foot">
        {running ? (
          <span className="agent-working">
            <Spinner size={13} />
            {t("Working…")}
          </span>
        ) : turn.status === "stopped" ? (
          <span>{t("Stopped")}</span>
        ) : turn.status === "failed" ? (
          <span className="agent-failed">{t("Didn't finish")}</span>
        ) : null}
        {turn.costUsd != null && <Cost usd={turn.costUsd} />}
        <span className="status-fill" />
        {changed && !running && (
          <Button
            size="sm"
            variant="ghost"
            icon={<Undo2 size={13} />}
            isDisabled={!latest}
            aria-description={latest ? undefined : t("Things have changed since; undo step by step instead (%1).", keyLabel("Ctrl+Z"))}
            onPress={() => void useApp.getState().rpc({ type: "undoGroup", group: turn.group })}
          >
            {t("Undo this request")}
          </Button>
        )}
      </div>
      {changed && !running && !latest && <p className="agent-note">{t("Things have changed since; undo step by step instead (%1).", keyLabel("Ctrl+Z"))}</p>}
    </article>
  );
}

/** What a request would cost at API prices, and, when pressed, why the user may not pay it.
 * Only Claude Code says what a request cost. */
function Cost({ usd }: { usd: number }) {
  const { t } = useT();
  const amount = formatNumber(usd, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: usd < 0.01 ? 3 : 2 });
  return (
    <DialogTrigger>
      <AriaButton className="agent-cost">{t("about %1 at API prices", amount)}</AriaButton>
      <Popover className="menu-popover agent-cost-why" placement="top start">
        <AriaDialog aria-label={t("About this cost")}>
          <p>{t("Claude Code worked this out from the prices of Anthropic's API.")}</p>
          <p>{t("If you use Claude Code with a Claude plan, such as Pro or Max, your plan can cover the request: it then counts towards the plan's limits, and this amount isn't charged. With an API key, it is about what you pay.")}</p>
        </AriaDialog>
      </Popover>
    </DialogTrigger>
  );
}

/** A failed step the agent got right later in the turn (the same tool, then working). */
function retried(items: Item[], i: number): boolean {
  const item = items[i]!;
  return item.kind === "step" && !item.step.ok && items.slice(i + 1).some((x) => x.kind === "step" && x.step.ok && x.step.tool === item.step.tool);
}

function ItemView({ item, running, model, retried }: { item: Item; running: boolean; model: Model; retried: boolean }) {
  const { t } = useT();
  const request = useAgent((s) => s.request);
  switch (item.kind) {
    case "text":
      return (
        <li className="agent-text">
          <Markdown text={item.text} />
        </li>
      );
    case "step":
      return <StepLine step={item.step} model={model} retried={retried} />;
    case "error":
      return (
        <li>
          <Banner tone="danger">{item.message}</Banner>
        </li>
      );
    case "confirm":
      return (
        <li className="agent-confirm">
          <p>{t("The agent asks: %1?", item.what)}</p>
          {item.answer == null ? (
            running && (
              <div className="agent-confirm-actions">
                <Button size="sm" variant="ghost" onPress={() => void request({ type: "answer", id: item.id, allow: false })}>
                  {t("Skip")}
                </Button>
                <Button size="sm" variant="danger" onPress={() => void request({ type: "answer", id: item.id, allow: true })}>
                  {t("Allow")}
                </Button>
              </div>
            )
          ) : (
            <span className="agent-answer">{item.answer ? t("Allowed") : t("Skipped")}</span>
          )}
        </li>
      );
  }
}

function StepLine({ step, model, retried }: { step: Step; model: Model; retried: boolean }) {
  const { t } = useT();
  const [open, setOpen] = useState(false);
  const text = t(step.op, ...step.args.map((a) => t(a)));
  const exists = step.visuals.filter((id) => model.report.pages.some((p) => p.visuals.some((v) => v.id === id)));
  const go = () => {
    const pageId = step.page && model.report.pages.some((p) => p.id === step.page) ? step.page : null;
    if (!pageId) return;
    showPage(pageId, { selected: exists, view: "report" });
  };
  return (
    <li className={`agent-step ${step.ok ? "" : retried ? "is-retried" : "is-failed"}`} title={retried ? t("Retried: it worked on a later try") : undefined}>
      <span className="agent-step-row">
        {step.ok ? <Check size={13} className="agent-step-icon" /> : retried ? <RotateCcw size={13} className="agent-step-icon" /> : <X size={13} className="agent-step-icon" />}
        <button type="button" className="agent-step-text" onClick={go} disabled={!step.page}>
          {text}
        </button>
        {step.detail && (
          <IconButton label={open ? t("Hide details") : t("Show details")} icon={open ? <ChevronDown size={13} /> : <ChevronRight size={13} />} onPress={() => setOpen(!open)} className="agent-step-more" />
        )}
      </span>
      {open && step.detail && <pre className="agent-step-detail">{step.detail}</pre>}
    </li>
  );
}

/** Query changes the agent drafted: applying them reloads the data, so it's the user's call. */
function DraftCard({ id, queries, running }: { id: string; queries: string[]; running: boolean }) {
  const { t, tn } = useT();
  // The draft that is asked about: an agent in a terminal can go on with it meanwhile, and
  // the answer is about what the question said.
  const [ask, setAsk] = useState<{ id: string; queries: string[] } | null>(null);
  const request = useAgent((s) => s.request);
  // Loading the agent's queries under changes the user has in the editor would leave the
  // editor on the old ones, and its Close & Apply would bring those back.
  const project = useProject();
  const editing = useReport((s) => s.view === "query");
  const { base, queries: mine } = useQueryDraft();
  const own = isDirty(base, mine) && (editing || JSON.stringify(base) === JSON.stringify(project?.queries.map((q) => q.definition)));
  return (
    <div className="agent-draft" role="region" aria-label={t("Query changes")}>
      <FileCog size={15} />
      <span className="agent-draft-text">
        {tn("Changes to %n queries (%1) are ready to apply.", queries.length, "Changes to the query %1 are ready to apply.", queries.join(", "))}
        {own && <span className="agent-draft-note">{t("Transform data has changes of yours. Apply or discard those first.")}</span>}
      </span>
      <Button size="sm" variant="ghost" onPress={() => void request({ type: "discardDraft", id })}>
        {t("Discard")}
      </Button>
      <Button size="sm" variant="primary" isDisabled={running || own} onPress={() => setAsk({ id, queries })}>
        {t("Apply")}
      </Button>
      <ConfirmDialog
        open={!!ask}
        title={t("Apply the agent's query changes?")}
        message={`${t("Queries: %1.", ask?.queries.join(", ") ?? "")} ${t("The changed queries reload their data. Undo can't go back past this point (as with Close & Apply).")}`}
        confirm={t("Apply")}
        cancel={t("Cancel")}
        onCancel={() => setAsk(null)}
        onConfirm={async () => {
          if (!ask) return;
          setAsk(null);
          useApp.setState({ busy: t("Loading…") });
          await request({ type: "applyDraft", id: ask.id });
          useApp.setState({ busy: null });
        }}
      />
    </div>
  );
}

const VIEW_NAMES = { data: msg("Data view"), model: msg("Model view"), query: msg("Transform data") };

/** What is open in `view`, for the agent (null in a report, whose page and visuals say it). */
function useLooking(view: View): Looking | null {
  const { table, relationship } = useOpenItems();
  const columns = useDataView((s) => s.selected);
  const draft = useQueryDraft();
  if (view === "data") return lookingAtData(table, columns);
  if (view === "model") return { view, relationship };
  return view === "query" ? lookingAtQuery(draft) : null;
}

/** The request box, with what the user is looking at as context they can drop. */
function Composer({ model, page, view, agent, running }: { model: Model; page: Page | null; view: View; agent: AgentInfo | null; running: boolean }) {
  const { t } = useT();
  const draft = useAgent((s) => s.draft);
  const selected = useReport((s) => s.selected);
  const [context, setContext] = useState(true);
  const [busy, setBusy] = useState(false);
  const looking = useLooking(view);
  const queries = useQueryDraft((s) => s.queries);
  const visuals = page?.visuals.filter((v) => selected.includes(v.id)) ?? [];
  const open = looking && (lookingLabel(looking, model, queries) ?? t(VIEW_NAMES[looking.view]));
  const shown = !page ? null : visuals.length === 1 ? `${page.name} · ${visualTitle(model, visuals[0]!, t)}` : visuals.length ? t("%1 · %2 visuals", page.name, visuals.length) : page.name;
  const chip = [shown, open].filter(Boolean).join(" · ");
  const terminal = agent && !agent.headless;

  const send = async () => {
    const text = draft.trim();
    if (busy || running || !agent) return;
    setBusy(true);
    const ok = terminal
      ? await useAgent.getState().request({ type: "openTerminal", text })
      : text && (await useAgent.getState().send(text, context && page ? page.id : null, context ? visuals.map((v) => v.id) : [], context ? looking : null));
    setBusy(false);
    if (ok) {
      useAgent.getState().set({ draft: "" });
      setContext(true);
    }
  };

  return (
    <div className="agent-composer">
      {context && !terminal && chip && (
        <span className="agent-chip">
          {chip}
          <button type="button" aria-label={page ? t("Leave out the page and selection") : t("Leave out what is open")} onClick={() => setContext(false)}>
            <X size={11} />
          </button>
        </span>
      )}
      <textarea
        className="input agent-input"
        aria-label={t("Ask the agent")}
        placeholder={terminal ? t("What should it do? (optional)") : t("Ask the agent to build or change something…")}
        value={draft}
        rows={3}
        onChange={(e) => useAgent.getState().set({ draft: e.target.value })}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            void send();
          }
        }}
      />
      <div className="agent-composer-actions">
        {terminal && <span className="field-hint">{t("%1 opens in a terminal with charted's tools.", agent.label)}</span>}
        <span className="status-fill" />
        {running ? (
          <Button size="sm" variant="secondary" icon={<Square size={13} />} onPress={() => void useAgent.getState().request({ type: "stop" })}>
            {t("Stop")}
          </Button>
        ) : terminal ? (
          <Button size="sm" variant="primary" icon={<SquareTerminal size={13} />} isDisabled={busy} onPress={send}>
            {t("Open in terminal")}
          </Button>
        ) : (
          <Button size="sm" variant="primary" icon={<Send size={13} />} isDisabled={busy || !draft.trim() || !agent} onPress={send}>
            {t("Send")}
          </Button>
        )}
      </div>
    </div>
  );
}
