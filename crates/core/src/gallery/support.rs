//! *Support desk*: are customers answered in time, and where is the queue growing?
//!
//! The principle: colour only what has a meaning, grey for the rest, and the same scale
//! for everything that is to be compared. The teams are drawn alike and side by side, so
//! that the one that is different is seen at once.

use serde_json::json;

use super::For;
use super::draft::*;

pub fn draft(purpose: For) -> Draft {
    let mut d = Draft::new(
        "support-desk",
        "Wrenfield Software",
        "The helpdesk of Wrenfield Software, a made-up company, in the second half of 2025. Synthetic data (CC0).",
    );
    d.calendar();
    d.table("Team", "team", "Who answers.", vec![text("Team").key()]);
    d.table(
        "Tickets",
        "tickets",
        "One row for each question a customer asked.",
        vec![
            label("Ticket").key(),
            date("Opened"),
            date("Solved").says("Empty while the ticket is open."),
            text("Team"),
            text("Channel"),
            text("Priority"),
            number("First reply hours").says("From the question to the first answer by a person."),
            whole("Reply due hours").says("How soon the first reply is due, by priority."),
        ],
    );
    d.relate(("Tickets", "Opened"), ("Date", "Date"), true);
    d.relate(("Tickets", "Solved"), ("Date", "Date"), false);
    d.relate(("Tickets", "Team"), ("Team", "Team"), true);
    #[rustfmt::skip]
    let measures = [
        ("Tickets opened", "COUNTROWS ( Tickets )", "#,0", "The tickets that came in."),
        ("Tickets solved", "CALCULATE ( [Tickets opened], USERELATIONSHIP ( Tickets[Solved], 'Date'[Date] ) )", "#,0", "The tickets solved in the time shown, whenever they were opened."),
        ("Answered in time", "VAR InTime =\n    CALCULATE (\n        [Tickets opened],\n        FILTER ( Tickets, Tickets[First reply hours] <= Tickets[Reply due hours] )\n    )\nRETURN\n    DIVIDE ( InTime, [Tickets opened] )", "0%", "The share of tickets with a first reply before it was due."),
        ("Goal", "0.9", "0%", "The share the helpdesk promises to answer in time."),
        ("In time, last 4 weeks", "VAR LastDay = MAX ( 'Date'[Date] )\nRETURN\n    CALCULATE (\n        [Answered in time],\n        DATESINPERIOD ( 'Date'[Date], LastDay, -28, DAY )\n    )", "0%", "The share answered in time in the last four weeks of the time shown."),
        ("Typical first reply", "MEDIAN ( Tickets[First reply hours] )", "0.0 \"h\"", "Half of the tickets were answered sooner than this."),
        ("Open tickets", "VAR LastDay = MAX ( 'Date'[Date] )\nRETURN\n    CALCULATE (\n        COUNTROWS ( Tickets ),\n        ALL ( 'Date' ),\n        Tickets[Opened] <= LastDay,\n        ISBLANK ( Tickets[Solved] ) || Tickets[Solved] > LastDay\n    )", "#,0", "The tickets still open at the end of the time shown."),
        ("Open over 14 days", "VAR LastDay = MAX ( 'Date'[Date] )\nRETURN\n    CALCULATE (\n        COUNTROWS ( Tickets ),\n        ALL ( 'Date' ),\n        Tickets[Opened] <= LastDay - 14,\n        ISBLANK ( Tickets[Solved] ) || Tickets[Solved] > LastDay\n    )", "#,0", "The open tickets that have waited for more than two weeks."),
    ];
    for (name, dax, format, says) in measures {
        d.measure("Tickets", name, dax, format, says);
    }

    let sample = purpose == For::Sample;
    let (left, width) = (24.0, 1232.0);
    let (team, week) = (d.col("Team", "Team"), d.col("Date", "Week start"));
    let (in_time, goal) = (d.m("Answered in time"), d.m("Goal"));
    // One colour for the team the page is about, grey for the others.
    let colors = if sample {
        json!({ "=Billing": BAD, "=Accounts": GREY, "=Setup": GREY, "=Integrations": GREY, "=Bugs": GREY })
    } else {
        json!({})
    };
    let columns = [
        team.clone(),
        d.named("Answered in time", "In time"),
        d.named("Typical first reply", "Typical reply"),
        d.named("Tickets opened", "Opened"),
        d.named("Open tickets", "Still open"),
        d.named("Open over 14 days", "Over 14 days"),
    ];
    let mut formats = serde_json::Map::new();
    for (c, w) in columns.iter().zip([104.0, 80.0, 112.0, 82.0, 94.0, 110.0]) {
        formats.insert(Draft::key(c), json!({ "width": w }));
    }
    let mut table = visual(
        "table",
        (left + 640.0, 462.0, width - 640.0, 238.0),
        json!({ "columns": columns }),
        json!({
            "title": title("Every team in numbers", "Most open tickets first"),
            "grid": { "rowPadding": 5 },
            "totals": { "show": false },
            "columnFormats": formats,
        }),
    );
    table["sort"] = json!({ "role": "columns", "index": 4, "descending": true });
    let visuals = vec![
        heading(
            (left, 18.0, 900.0, 62.0),
            "Are customers answered in time?",
            if sample {
                "Wrenfield Software's helpdesk, July to December 2025. Sample data."
            } else {
                "First replies and open tickets, by team"
            },
        ),
        dropdown(
            &d,
            (left + width - 200.0, 18.0, 200.0, 62.0),
            "Tickets",
            "Priority",
        ),
        headlines(
            (left, 92.0, width, 84.0),
            vec![
                headline(d.m("In time, last 4 weeks")).least(0.9),
                headline(d.m("Goal")),
                headline(d.m("Open tickets")),
                headline(d.m("Open over 14 days")),
                headline(d.m("Tickets opened")),
                headline(d.m("Typical first reply")),
            ],
        ),
        visual(
            "lineChart",
            (left, 196.0, width, 250.0),
            json!({ "category": [week], "values": [in_time, goal], "smallMultiples": [team] }),
            json!({
                "title": title(
                    if sample { "Billing stopped answering in time in October" } else { "Tickets answered in time, by team" },
                    "Share of tickets with a first reply before it was due, by week, and the goal",
                ),
                "legend": { "show": false },
                "smallMultiples": { "columns": 5 },
                "lines": { "width": 2 },
                "valueAxis": { "min": "0", "max": "1" },
                "pointColors": { (Draft::key(&goal)): GREY },
            }),
        ),
        visual(
            "lineChart",
            (left, 462.0, 608.0, 238.0),
            json!({ "category": [week], "series": [team], "values": [d.m("Open tickets")] }),
            json!({
                "title": title(
                    if sample { "Billing's queue has grown since; the others' have not" } else { "Open tickets by team" },
                    if sample { "Open tickets at the end of each week. Red is Billing, gray the other teams." } else { "At the end of each week" },
                ),
                "lines": { "width": 2 },
                "legend": { "show": !sample, "position": "topRight" },
                "valueAxis": { "min": "0" },
                "pointColors": colors,
            }),
        ),
        table,
    ];
    // One year, as the sample has: the made-up rows are of three.
    let year = match purpose {
        For::Sample => vec![],
        For::Template => vec![(d.col("Date", "Year"), is("2025"))],
    };
    d.page("Support desk", year, visuals);
    d
}
