# AI setup demo

charted works with an AI agent that you install and sign in to yourself. *AI setup*
shows where each one stands and takes you to the vendor's own install page and sign-in.
charted starts the agent's own program; it never sees, stores or passes on a sign-in.

Open it from any of:

- the Welcome screen: *Set up AI…* (shown until an agent is ready);
- the command palette (Ctrl+K, ⌘K on a Mac): *AI setup…*;
- the Agent pane (Ctrl+I): the settings button in its header, *AI setup…* at the end of
  the agent picker, or *Set up AI…* when no agent is ready.

The scripted version, with stand-ins for the agents, is `ui/e2e/agentsetup.spec.ts`.

## A card per agent

| On the card | What it means |
|---|---|
| *Not installed* | The program isn't on PATH (or in the usual install folders). *Install…* opens the vendor's own page in the browser. |
| *Installed, not signed in* | The program says so. *Sign in* opens its own sign-in in a terminal, with the command shown on the card. |
| *Signed in · Claude account* | The program says so, and how. *Test* is on. |
| *Installed · sign-in unknown* | The program has no way to ask, or its answer wasn't understood. charted lets you try. |
| *Installed*, *Opens in a terminal* | OpenCode, Cursor CLI, GitHub Copilot and Gemini CLI run in a terminal of their own and sign in there. |

*Check again* (and coming back to the window while AI setup is open) runs the checks
anew. Nothing needs a restart.

*Test* sends one short request that reads charted's list of visual types. Nothing from
your project goes with it, and it works with no project open. It is a real request, so
it uses a little of your plan.

*Use this agent* picks the agent requests go to; the one in use also offers its models.

## Trying it with the real programs on a Mac

Nobody has yet. Each step says what should happen; note what does instead. Start
charted from the Finder (the installed app), not from a terminal, so it gets the short
PATH a real user's copy gets.

### Claude Code

1. **Not installed.** With no `claude` anywhere (`which claude` in Terminal prints
   nothing; move `~/.local/bin/claude` aside if need be), start charted.
   - The Welcome screen shows *Set up AI…* within a few seconds.
   - AI setup: the Claude Code card says *Not installed* and has *Install…* only.
   - *Install…* opens `https://code.claude.com/docs/en/setup` in the browser. No other
     page, and no terminal.
2. **Installed, signed out.** Install it as that page says, and do not sign in (or run
   `claude auth logout`). Come back to charted without restarting it.
   - On coming back to the window, or after *Check again*, the card says *Installed,
     not signed in* and *Version* with the version `claude --version` prints.
   - It shows the command `claude auth login`, a *Sign in* button, and *Test* greyed out.
   - The Agent pane (open the sample, Ctrl+I) says *Claude Code isn't signed in* and
     offers *Set up AI…* instead of the request box.
   - No browser page and no terminal opened by themselves: checking must not start a
     sign-in.
3. **Signing in.** Press *Sign in*.
   - Terminal.app opens and runs `claude auth login`: Claude Code's own sign-in, in its
     own browser page. charted shows a note to come back when it is done.
   - Finish there. Back in charted (or after *Check again*) the card says *Signed in ·
     Claude account* (or *API key*, *Anthropic Console*, as you signed in).
   - Nothing on the card or anywhere in charted shows an email address, an
     organisation or a token.
4. **Signed in.** Press *Test*.
   - *Testing…*, then *It works* within about half a minute.
   - The Welcome screen no longer shows *Set up AI…*.
   - In the Agent pane a request works as before (*Build a page with sales by month as
     a line…*).
5. **Signed out again.** Run `claude auth logout` in Terminal, then *Check again*: back
   to *Installed, not signed in*.

### Codex

1. **Not installed.** The Codex card says *Not installed*; *Install…* opens
   `https://developers.openai.com/codex/cli`.
2. **Installed, signed out.** Install it, do not sign in (`codex logout`). *Check again*.
   - Expected: *Installed, not signed in*, with the version, and the command
     `codex login`.
   - If it says *Installed · sign-in unknown* instead, note what `codex login status`
     prints and its exit code (`codex login status; echo $?`): charted reads the words
     "Not logged in" and "Logged in", and treats anything else as unknown.
3. **Signing in.** *Sign in* opens Terminal.app with `codex login`. Finish there, then
   *Check again*: *Signed in · ChatGPT account* (or *API key*).
4. **Signed in.** *Use this agent*, then *Test*: *It works*. A request in the Agent pane
   goes to Codex.

### Also worth a look

- With both installed, *Use this agent* on the other card moves *In use*, and the Agent
  pane's picker follows.
- An agent installed with a version manager (nvm, Volta, mise) into a folder only
  `~/.zshrc` adds to PATH: it should be found after *Check again*, which asks the login
  shell for its PATH again (up to three seconds).
- On Windows the same steps apply. *Sign in* opens a console window that closes when
  the sign-in ends.
