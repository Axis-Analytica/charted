// Start from an idea: some words about a business, and two ways on from them. An agent builds
// it from the words themselves (it asks first: crates/agent/src/prompt.md), or a ready-made
// model that fits them is opened in Start from a schema, to be changed there. Both end in a
// project whose rows are made up and say so.
import { ChevronRight, FlaskConical, Sparkles } from "lucide-react";
import { useEffect, useState } from "react";
import { errorMessage } from "../bridge";
import { useT } from "../i18n";
import { Button } from "../kit/Button";
import { Dialog } from "../kit/Dialog";
import { useSchemaStart } from "../schema/state";
import { useAgent } from "../state/agent";
import { type Idea, IDEAS, matches } from "./ideas";
import { askAgent, useIdeaStart } from "./state";
import "../query/query.css";
import "./ideas.css";

/** The most that are named as close: more would be no help. */
const CLOSE = 3;

export function IdeaStartDialog() {
  const open = useIdeaStart((s) => s.open);
  return open ? <IdeaStart /> : null;
}

function IdeaStart() {
  const { t } = useT();
  const { text, say, close } = useIdeaStart();
  const status = useAgent((s) => s.status);
  const check = useAgent((s) => s.check);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => void check(false), [check]);

  const idea = text.trim();
  const near = matches(idea, t).slice(0, CLOSE);
  const others = IDEAS.filter((i) => !near.includes(i));
  // The chosen agent if it is ready, or else one that is: the pane offers the rest.
  const ready = status?.agents.filter((a) => a.ready) ?? [];
  const agent = ready.find((a) => a.name === status?.agent) ?? ready[0] ?? null;

  const ask = async () => {
    if (!agent || !idea || busy) return;
    setBusy(true);
    setError(null);
    try {
      if (agent.name !== status?.agent && !(await useAgent.getState().request({ type: "setAgent", agent: agent.name, model: agent.headless ? (agent.models[0] ?? "") : "" }))) return;
      await askAgent(agent, near[0] ? t(near[0].title) : t("My idea"), t("Start from this idea: %1", idea));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const use = (i: Idea) => {
    close();
    useSchemaStart.getState().show(i.id, true);
  };

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && close()}
      title={t("Start from an idea")}
      width={880}
      footer={
        <>
          <span className="ideas-foot">
            <FlaskConical size={13} />
            {t("charted makes up rows that fit. They stay marked as made up.")}
          </span>
          <Button variant="ghost" onPress={close}>
            {t("Cancel")}
          </Button>
        </>
      }
    >
      <div className="ideas">
        <label className="field">
          <span className="field-label">{t("What is it about, and what would you like to know?")}</span>
          <textarea
            className="input"
            // biome-ignore lint/a11y/noAutofocus: the dialog opens to write the idea
            autoFocus
            rows={3}
            dir="auto"
            value={text}
            placeholder={t("e.g. A café with two shops. I want to see what sells, and when we are busy.")}
            aria-label={t("Your idea")}
            onChange={(e) => say(e.target.value)}
            onKeyDown={(e) => e.key !== "Escape" && e.stopPropagation()}
          />
        </label>

        <section className="ideas-ai" aria-labelledby="ideas-ai-title">
          <Sparkles size={18} aria-hidden />
          <div>
            <h3 id="ideas-ai-title">{t("Have an agent build it from your words")}</h3>
            <p>
              {agent
                ? t("%1 asks a question or two and suggests the tables. When you agree, it makes them, with rows, measures and a first page.", agent.label)
                : t("An agent asks a question or two, suggests the tables, and makes them with rows, measures and a first page. It needs an AI plan you already have.")}
            </p>
          </div>
          {agent ? (
            <Button variant="primary" isDisabled={!idea || busy} onPress={ask}>
              {busy ? t("Starting…") : t("Ask %1", agent.label)}
            </Button>
          ) : (
            <Button isDisabled={!status || status.checking} onPress={() => useAgent.getState().set({ setup: true })}>
              {!status || status.checking ? t("Checking…") : t("Set up AI…")}
            </Button>
          )}
        </section>
        {error && (
          <p className="qe-error" role="alert">
            {error}
          </p>
        )}

        <section aria-labelledby="ideas-ready-title">
          <h3 id="ideas-ready-title">{t("Or start with a ready-made model")}</h3>
          <p className="field-hint">{t("No AI needed. You see its tables first, and can change them.")}</p>
          <div role="status" className="ideas-said">
            {idea && (near.length ? t("Closest to your words:") : t("None of these matches your words. Take the nearest and change its tables."))}
          </div>
          {near.length > 0 && <Models of={near} near onUse={use} label={t("Closest to your words:")} />}
          <Models of={others} onUse={use} label={t("Ready-made models")} />
        </section>
      </div>
    </Dialog>
  );
}

function Models({ of, near, label, onUse }: { of: Idea[]; near?: boolean; label: string; onUse(idea: Idea): void }) {
  const { t } = useT();
  return (
    <ul className={`ideas-models ${near ? "is-near" : ""}`} aria-label={label}>
      {of.map((i) => (
        <li key={i.id}>
          <button type="button" data-idea={i.id} onClick={() => onUse(i)}>
            <span>
              <strong>{t(i.title)}</strong>
              {t(i.about)}
            </span>
            <ChevronRight size={14} aria-hidden />
          </button>
        </li>
      ))}
    </ul>
  );
}
