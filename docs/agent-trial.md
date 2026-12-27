# The agent trial (stage 28)

2026-12-27. Claude Code and Codex each built five reports from five schemas neither had seen.
The bar: the owner would show at least four of each five to a client after small edits. The
verdicts here are an agent's, for the owner to check against the pictures.

**Result: Codex 5 of 5, Claude Code 3 of 5.** Both of Claude Code's failures come from faults in
charted that are fixed since. With the same calls made again on the fixed charted (no agent, no
cost), both pages fill and the wrong number is gone. That isn't a new trial: an agent might act
otherwise.

## Claude Code, a second time

2026-12-28, on charted with the faults below fixed and the agent able to see its pages while all
the data is made up. The same five schemas, briefs and score sheet, one run each.

**4 of the 4 that finished pass, so Claude Code meets the bar whatever the fifth would have
been.** The factory has no second result: a mistake in how the trial was run started another run
on top of it. It wasn't started again, as the owner allowed one run each.

| Report | First time | Second time | Time | Cost | What to change now |
| --- | --- | --- | --- | --- | --- |
| Hospital | **No** | Small edits | 1:44, then 2:21 | $1.02, then $0.85 | Shorten one line; say that it is a sample |
| Subscriptions | Small edits | Small edits | 4:45, then 3:57 | $1.32, then $1.22 | Say that it is a sample |
| Factory | **No** | No result | 2:19 | $0.72, then $0.45 at most | |
| University | Small edits | Small edits | 3:39, then 3:40 | $1.08, then $1.14 | Say that it is a sample; "Trm 34" was in the made-up rows, fixed since |
| Rented flats | Small edits | Small edits | 3:13, then 3:33 | $1.06, then $1.19 | Add the currency; say that it is a sample |

The second time cost about **$4.85** in all. What changed: no tool call failed (four had), no
visual was empty, and nothing was invented to fill the page. The agent looked at each of its
pages once or twice, and changed what it saw. Four reports are too few to say how much each fix
did.

It found four more faults in charted. *Fixed:* the tails of letters in a card were cut, made-up
names repeated a database's short words, and the agent's picture had the outline that shows the
user what it just changed. *Left:* text in a text box can wrap at one zoom and not at another,
which is why the hospital's line fits in the agent's picture and is cut on the page.

## How it was done

- Five made-up schemas, as people paste them: a hospital's appointments (SQL Server), software
  subscriptions (Snowflake), a factory's output and stops (a plain list without types or
  relationships), a university's enrolments (a data dictionary full of abbreviations) and rented
  flats (PostgreSQL, two dates to one calendar). Each has a brief of a few sentences by someone
  who isn't an expert. Schemas, briefs and score sheet were fixed before the first run.
- One request in the Agent pane of a new project: the brief, then the schema. Each agent's default
  model, data access off as charted starts, no second request. Anything it asked was allowed.
- `ui/demo/trial` does it: `run.mjs` (a run; `--fake` rehearses with the stand-in agent),
  `judge.mjs` (pictures and checks), `replay.mjs` (a run's calls again, without an agent) and
  `sheet.mjs`. **`run.mjs` without `--fake` costs a request on your own plan.**
- Costs: Claude Code reports its own. Codex reports tokens, priced here at list prices found on
  third-party pages, so its costs are estimates. Both ran on plans, not on these prices.

## Results

| Report | Agent | Verdict | Time | Cost | What to change, or why not |
| --- | --- | --- | --- | --- | --- |
| Hospital | Claude Code | **No** | 1:44 | $1.02 | 5 of 6 charts and 3 of 4 cards empty: the made-up statuses weren't the ones its measures look for. It said so |
| Hospital | Codex | Small edits | 3:06 | $0.63 | Take out the note that every visit was booked the same day; the wait reads 0.0 on the made-up rows |
| Subscriptions | Claude Code | Small edits | 4:45 | $1.32 | A cut label; 3 pages |
| Subscriptions | Codex | Small edits | 3:07 | $0.83 | Turn off the invented end dates, reasons and sizes *before real data*; "MRR" in full |
| Factory | Claude Code | **No** | 2:19 | $0.72 | The first card shows a date as "1,795.4B" |
| Factory | Codex | Small edits | 2:36 | $0.68 | Delete the empty first page |
| University | Claude Code | Small edits | 3:39 | $1.08 | Shorten a filter's title on 3 pages; rename a variable Power BI refuses |
| University | Codex | Small edits | 3:37 | $0.82 | Compare with a year ago, not the term before; take out a note |
| Rented flats | Claude Code | Small edits | 3:13 | $1.06 | Add the currency and that it is a sample |
| Rented flats | Codex | Small edits | 3:16 | $0.91 | Add the currency; add a month by month chart |

Twelve runs were allowed and eleven started: one was stopped by a fault in the harness after two
seconds, and is counted as $0.25 at most. In all about **$9.31**. No run was repeated: the limit
was $10.

Nothing overlapped, was off the page or had a visual with an error, and no relationship was
missing. Every number had a format. Reading the formulas, the measures compute what they are
called, on real rows too, but for Codex's subscriptions until its setting is off.

The nearest calls, for the owner: Codex's hospital (one question reads 0.0) and subscriptions (the
switch is on the page's footer in words, not in what the agent said). Counting both as "no"
makes Codex 3 of 5.

## charted's faults, by the reports they hurt

1. **Made-up rows that contradict the report** (10 of 10). *Fixed*, with tests in `charted-schema`:
   - values that a comment on the column lists were ignored (`-- Attended, Did not attend`);
   - a table took its days from what it refers to, even without a day (appointments from
     doctors), so months were empty;
   - bookings on the day of the visit, everyone withdrawn, subscriptions cancelled the day they
     began, leases of two weeks, all rent paid, as much scrap as good pieces, a stop because of
     "Changed mind", ninety machine lines and specialties, targets of 80,000 days.
2. **The agent can't see its page** (5 of 10: cut slicers, cards, titles, the date). Data access
   is off, so `screenshot_page` is refused, although every row is made up. *Fixed* (the owner's
   decision, 2026-12-28): it sees pages, rows and values while charted made up every row. The
   prompt also has the smallest sizes, and tells the agent to look at each page and query each
   visual.
3. **`VAR … RETURN` in front of a calculated table isn't read** (4 of 10, a try lost each time).
   *Fixed*, but for a variable that uses a measure or `CALCULATE`: the message says so.
4. **Agents invent data to get around the rows** (2 of 10, the subscriptions). *Fixed* at its cause
   (1), and the prompt forbids it.
5. **A slicer's title is cut at about 20 characters** (2 of 10). *Fixed:* it uses the
   width it has, and two lines where the slicer has the height.
6. **An axis of whole numbers reads "0 0 0 1 1 1"** (1 of 10). *Fixed.*
7. **A date in a card is written as a number** (1 of 10, and the worst of all to see). *Fixed.*
8. **An empty Page 1 stays in front** (1 of 10). *Fixed:* a new report's empty page is used first.
9. **The label above the highest column is cut** (1 of 10). *Fixed.*
10. **A variable name Power BI refuses** is only named at the export (1 of 10). *Fixed:* the
    agent is told when it saves the measure.

Smaller: `EXCEPT` and `DISTINCT` of a made table aren't supported; a category axis has no `type`,
which Codex tried six times; data columns can't be renamed, so agents add a calculated column to
get a readable name; and Codex runs with the user's own Codex instructions and MCP servers, where
Claude Code gets only charted's.
