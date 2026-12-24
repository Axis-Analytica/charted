# Launch ideas: the owner's direction of 2026-12-25

Six ideas from the owner, what charted already has for each, and a proposal. The owner's
intent is under **Asked for**. Everything under **Proposed** is an agent's suggestion;
the owner has agreed only to what is logged under [Decisions](#decisions). The
[order of work](#order-of-work) follows from those decisions. Where it differs from
[LAUNCH-PLAN.md](LAUNCH-PLAN.md), this file is newer; the stages there still have the detail.

## 1. Build the report before the data

**Asked for.** Someone at a company may not put its data near an AI, but knows the shape of
it: tables, columns, relationships. They build the report's layout in charted with Claude
Code or Codex, ahead of the real model, then export it to a real Power BI file. Import
matters; **export matters more**. As much formatting as possible has to survive it.

**What is there.** The agent can add tables, columns, relationships, measures, pages and
visuals. By default it sees names and the totals that visuals show, not rows. *Enter data*
makes typed-in tables. The export writes a Power BI project (PBIP), not a `.pbix`. On
2026-12-25 one opened in Power BI Desktop for the first time, without file errors and
without data. How its formatting looks there was not compared.

**What is missing.**
- A way to give charted a schema: pasted DDL, a list of columns, a `.pbit`, a PBIP or TMDL.
- Made-up rows that fit the types and relationships, so that visuals draw. Without rows a
  page can't be judged.
- A swap from made-up to real data in Power BI that doesn't break the model.
- A single file to hand over. PBIP is a folder, and a preview feature in some companies.

**Proposed.**
- A *Start from a schema* path on the Welcome screen, for people and for agents.
- Rows made on this computer from the schema, always marked as made up. An export must
  never pass them off as real.
- Each table gets a source written in M without connecting to it: SQL Server, Fabric,
  Snowflake, SharePoint and so on, with server and database as parameters. The person who
  has access fills those in. This needs no connector in charted.
- Export a `.pbit` template as well. It holds the report and the model as text, with no
  data, so the engine's own format isn't needed. Not tried: a spike first, with Power BI
  Desktop as the judge.
- An export check like the import report: before a file is handed over, say what Power BI
  will show differently.
- Measure export as import is measured: build pages with every visual and setting, export,
  open in Power BI Desktop, compare by eye, and record the share that survives.

**Watch out.** Names can be sensitive too. A visual's totals reach the agent even with *Let
the agent see data* off, so this promise holds only while no real data is in the project.

## 2. Panes that go anywhere

**Asked for.** Too many panes stand on the right: with the agent, four or five. Drag any pane
to another place: selection and bookmarks to the left, fields on the right, the agent along
the bottom, the model beside the page. Only the canvas stays put.

**What is there.** Since v1.6.0 a pane docks left or right or floats, through a right-click on
its header (`ui/src/report/PaneHost.tsx`, `ui/src/app/layoutModel.ts`). The model can stand
beside the report (*Layout*), and layouts are saved as profiles that agents can change. The
owner did not find this, which says enough about the right-click.

**What is missing.** Dragging, with a preview of where the pane lands; the bottom edge; several
panes as tabs in one place; an order within a side; the views (model, data) as panes.

**Proposed.** Grow the present layout model rather than adding a docking library beside it. A
better default matters more than freedom, since most people never move a pane: fewer panes
open at first, and the agent out of the right-hand row.

## 3. Match my brand

**Asked for.** Give charted a PDF of style guidelines, or just a logo. It builds a theme to
match, adds colours that go with it where more are needed, and follows Power BI's standards.

**What is there.** Custom colours and fonts in a theme, a theme editor, `set_theme` for agents,
contrast tests for the built-in themes, and themes that go to Power BI with an export.

**Proposed.** Two paths:
- **A logo:** colours are read on this computer, without an AI. Works for everyone.
- **Guidelines as PDF:** the user's own agent reads it, after asking, since the file leaves the
  computer.

Both end in a preview with two or three choices, on a real page. Every palette passes
contrast and colour-blindness checks; a brand's colour that fails is kept for accents. Good and
bad keep colours of their own, so that a red brand doesn't make every bar look like a loss.

## 4. A gallery of samples

**Asked for.** Several samples instead of one, designed on the principles of respected writing on
business intelligence and report design. People learn from them and use them as bare
templates, in charted or exported.

**What is there.** One sample (Harbor & Pine) and its designed *Sales overview* page.

**Proposed.** Four to six reports by the question they answer (an executive summary, sales
against target, finance and variance, operations, a customer or retention view). Each has a
note on the principle behind it, with its source named. Principles are taken from the
writing, layouts are our own. Each sample:
- can be emptied to a template and filled from the user's own schema (idea 1);
- uses only what survives an export, which makes the gallery the export's test set.

To read first, and to check for what they really say: Stephen Few, Edward Tufte, Cole
Nussbaumer Knaflic, the IBCS standards, and Microsoft's own guidance on report design.

## 5. Power BI service, Fabric and other sources

**Asked for.** Load models from the Power BI service or Fabric, and data from AWS, Azure and
others. Reading from everywhere is what Power BI excels at.

**What is there.** CSV, Excel, Parquet, JSON, folders, web files, SQLite, and PostgreSQL (never
tried on a real server). [GAPS.md](GAPS.md) has the connectors in order, with difficulty.

**Proposed.** Split it in three, by what each gives:
1. **A published model's shape, without its data.** It feeds idea 1, and a report could be
   exported connected to that model. Needs a Microsoft sign-in, an app registration, and in
   many companies an administrator's consent. Check the APIs and licences first.
2. **Files in the cloud** (S3, Azure storage, Delta, Iceberg): DuckDB reads these.
3. **Databases**: SQL Server first, then MySQL and ODBC.

The M written without connecting (idea 1) covers much of the need for people who hand the
report over.

## 6. More testing before launch

**Asked for.** Some areas tested in depth before launch. The owner has not named them yet.

**Proposed**, from what the runs so far found:
- **Export into Power BI Desktop**: formatting, then values, then a refresh and a save there.
- **Import of real reports.** One real file showed a fault that every sample missed: all its
  data came in blank.
- **Windows by hand.** It has had no such run.
- **Agents building a report from a schema alone**, with Claude Code and Codex.

Still open from the Mac run of 2026-12-24:
- Which levels of a hierarchy are open isn't read, so a scatter chart shows more points than
  Power BI, and matrices open collapsed.
- An area chart sorted by value runs backwards.
- A table variable used inside CALCULATE or an iterator isn't evaluated. This is the commonest
  failure in the owner's own reports.
- A measure's data category is lost, so pictures made by a measure (SVG) don't draw. The
  import report doesn't say so.
- Text boxes lose all but one of their colours and sizes.
- `.pbix` isn't registered as a file type on macOS.

## Pace

The owner expects the pace so far to carry these, with agents from several providers working
side by side. Building has been fast. Three things don't get faster with more agents:
- **Checks in Power BI Desktop** need one signed-in person and one Windows machine. Checks of
  the look can perhaps run by themselves ([Axis BI](#what-axis-bi-already-knows)).
- **Signing** waits on other companies.
- **Beta testers** need weeks on their own reports.

Parallel work needs borders. Docking, the toolbar and the gallery's start screen share UI
files; the brand theme, export and formatting share `crates/tmdl/src/pbir/`. One agent per
area at a time, each on its own branch.

## What Axis BI already knows

The owner's Axis BI project has a Python engine, `axis_pbir`, that writes Power BI reports
in the PBIR format. Read on 2026-12-25; nothing from it was run.

- **It has no `.pbit` writer.** It writes the report's files and deploys them to the Power BI
  service. charted already writes the same format, so what a `.pbit` still needs is the
  package itself and the model as JSON (`DataModelSchema`; charted writes only TMDL).
- **A look-check without Windows.** Its scripts publish a report to the service with the
  Fabric CLI and get pictures of the pages back, all from a Mac. Where the service's PDF export isn't available, they
  use an embedded report in a headless browser instead. For charted, this could check formatting over and over with
  no one at the screen. It still needs the owner's sign-in and a workspace, and it can't
  judge how a `.pbit` opens: that needs Power BI Desktop.
- **Shapes captured from Power BI Desktop**, not guessed. Its notes warn that a wrong shape can
  import without complaint and break the visual, and that Microsoft's schemas don't check a
  visual's formatting settings. charted's export tests rely on those schemas.
- **Traps to test for in charted's export:** a measure named like a column of its table, in any
  case, makes the service refuse the whole model; `FORMAT` without a locale changes
  separators with the reader's language; text boxes need more height than their text.
- **Licence.** Axis BI is PolyForm Noncommercial and charted is Apache 2.0. Use it for
  knowledge, or have the owner relicense any code before it is copied.

## Decisions

| # | Question | Decision |
|---|---|---|
| 1 | What is the launch's headline: designing a Power BI report before the data, or Power BI on a Mac? | **Neither alone** (owner, 2026-12-25). An umbrella headline: charted is the AI-native (or "AI first") business intelligence tool. Designing before the data, Power BI on a Mac, and an agent that builds the report are all features on the launch page beneath it. charted shares many features with Power BI but gets a visual identity of its own, to a degree. Working line: **"The AI-native BI tool that runs on your computer."** It may still be polished. The page must say plainly what a cloud AI sees: names and visual totals by default |
| 1a | Which story does the main demo show, and so gets finished and tested first? | **Schema to Power BI** (owner, 2026-12-25). An agent gets table names and relationships, builds a polished report on made-up data, and it opens in Power BI Desktop. The other stories still appear on the page |
| 2 | Which file is handed over: PBIP, `.pbit`, or both? | **Both, `.pbit` first** (owner, 2026-12-25). The template is the main handover, the project folder is for teams using git. A spike comes first, with Power BI Desktop as the judge; if it fails, launch falls back to PBIP. Read the owner's Axis BI work before the spike ([below](#what-axis-bi-already-knows)) |
| 3 | Is made-up data part of it, and what does the export do with it? | **Yes, and the export offers a choice** (owner, 2026-12-25). When the template opens, Power BI asks for sample data or the real source, with its server and database. The report draws at once, and switching keeps the model intact. Sample rows stay few and are clearly marked as sample data. To prove in the `.pbit` spike |
| 4 | How much must survive an export before launch? | **All of charted's own settings** (owner, 2026-12-25). Every visual and setting charted offers either looks the same in Power BI, small rendering differences aside, or is named in a warning before the export. Needs a test report that covers them all |
| 4a | Who judges the export? | **Agents, then the owner** (owner, 2026-12-25). Agents compare pages through the Power BI service while building; this needs a test workspace and the owner's sign-in. The owner does two sessions in Power BI Desktop: one for the `.pbit` spike, one before launch |
| 5 | Which of ideas 2 to 5 hold up the launch? | **The sample gallery (4) and draggable panes (2)** (owner, 2026-12-25). Match my brand (3) and more data sources (5) follow after launch. The panes and #40's toolbar touch the same screens, so they aren't built at the same time |
| 6 | Which areas get the deep testing, besides the export (4)? | **Three** (owner, 2026-12-25): agents building reports from a schema alone, start to finish, with Claude Code and Codex; Windows by hand; real `.pbix` files. Large models and speed were offered and not chosen |
| 6a | What counts as passed? | **This bar** (owner, 2026-12-25). Agents: Claude Code and Codex each build 5 reports from 5 schemas they haven't seen, and the owner would show at least 4 of each 5 to a client after small edits. Windows: one full session by hand with no crash, no lost work and no blocked step. Real files: 10 `.pbix`, where every total matches Power BI or the import report says why not. Those files, their names and figures stay out of the repo |
| 7 | How are the Mac and Windows builds signed? | As in stage 6 of the launch plan. The owner handles the applications. A new Windows certificate doesn't stop SmartScreen warnings at once; trust builds with use |
| 8 | When is the launch, and does a date or the bar decide? | **The bar decides, with a target of late February 2027** (owner, 2026-12-25). Scope is reviewed at the end of January. If something is behind, scope is cut and the bar stays |
| 9 | What happens with #40 (toolbar, design tools, website)? | **Split it, app part first** (owner, 2026-12-25). The owner sees screenshots of the toolbar and says yes or no; its look isn't approved yet. The app part goes in after #38 and a check on a Mac, and before the draggable panes. The website waits, and is rewritten for the new headline |
| 10 | Which ways of giving charted a schema does the launch need? | **Pasted SQL or a column list** (owner, 2026-12-25). `CREATE TABLE` statements, or a simple list of tables and columns, with a check of the result before relationships are added. One screen for people and agents. Statements it can't read get a clear message. Diagrams, dbt and data dictionaries come after launch |
| 11 | Who are the beta testers, and how are they found? | **A public call** (owner, 2026-12-25): a LinkedIn post with a short form. Sought: 5 to 10 people who build Power BI reports, use Claude Code or Codex, can't show company data to an AI, and have Power BI Desktop to judge the exported file |

## Order of work

An agent's reading of the decisions above. The owner has said yes to step 1; the rest
starts when the owner says so.

**Now, the owner:** signing; a test workspace in Power BI; a yes or no to #40's toolbar, from
screenshots.

1. **The `.pbit` spike.** Write one small template: the report, the model as JSON, and queries
   that offer sample or real data. The owner opens it in Power BI Desktop (first session). If
   it fails, the handover falls back to PBIP, and decisions 2 and 3 are looked at again.
2. **Side by side, one agent each:**
   - *Export:* the test report with every visual and setting, page checks through the Power BI
     service, the warning before an export, then the `.pbit` writer.
   - *Schema and sample rows:* the paste screen, and made-up rows that fit types and
     relationships.
   - *App screens:* #40's app part, checked on a Mac; then draggable panes and a calmer default
     layout.
3. **The sample gallery**, once the export check runs, since its reports may use only what
   survives. Then the website, rewritten for the headline.
4. **End of January 2027: scope review.** What is behind is cut; the bar stays.
5. **Deep testing** to the bar in 6a. The public call for testers goes out early enough that
   they are found when signed builds are ready.
6. **Beta** for a week on signed builds, the owner's second Power BI Desktop session, then the
   launch: late February 2027.

**After launch:** match my brand, more data sources, schemas from diagrams, dbt and data
dictionaries. The agent with an API key (stage 13) stays as it was: if there is room, else
first after launch.
