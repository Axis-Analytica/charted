//! *Sales against target*: are we on track for the year, and who is behind?
//!
//! The principle: a number says little without something to compare it with, and what a
//! reader wants to know is the distance, so show the distance itself.

use serde_json::json;

use super::For;
use super::draft::*;

pub fn draft(purpose: For) -> Draft {
    let mut d = Draft::new(
        "sales-target",
        "Kestrel Row Supplies",
        "Kestrel Row Supplies, a made-up office supplier, up to the end of September 2025. Synthetic data (CC0).",
    );
    d.calendar();
    d.table(
        "Sales person",
        "sales_person",
        "Who sells, and in which region.",
        vec![text("Sales person").key(), text("Region")],
    );
    d.table(
        "Sales",
        "sales",
        "One row for each order.",
        vec![
            date("Date"),
            text("Sales person"),
            text("Product group"),
            dollars("Amount"),
        ],
    );
    d.table(
        "Targets",
        "targets",
        "What each sales person is to sell in each month of the year.",
        vec![
            date("Month").says("The first day of the month."),
            text("Sales person"),
            label("Target amount"),
        ],
    );
    d.relate(("Sales", "Date"), ("Date", "Date"), true);
    d.relate(
        ("Sales", "Sales person"),
        ("Sales person", "Sales person"),
        true,
    );
    d.relate(("Targets", "Month"), ("Date", "Date"), true);
    d.relate(
        ("Targets", "Sales person"),
        ("Sales person", "Sales person"),
        true,
    );
    #[rustfmt::skip]
    let measures = [
        ("Sales", "Total sales", "SUM ( Sales[Amount] )", DOLLARS, "Everything sold."),
        ("Targets", "Total target", "SUM ( Targets[Target amount] )", DOLLARS, "The targets added up."),
        ("Sales", "Last day of sales", "CALCULATE ( MAX ( Sales[Date] ), ALL ( Sales ) )", "yyyy-mm-dd", "The last day there are sales for, whatever is chosen on the page."),
        ("Sales", "Sales so far", "VAR LastDay = [Last day of sales]\nRETURN\n    IF (\n        MIN ( 'Date'[Date] ) <= LastDay,\n        TOTALYTD ( [Total sales], 'Date'[Date] )\n    )", DOLLARS, "Sales added up from January. Empty for the months still to come."),
        ("Targets", "Target so far", "VAR LastDay = [Last day of sales]\nRETURN\n    CALCULATE ( [Total target], KEEPFILTERS ( 'Date'[Date] <= LastDay ) )", DOLLARS, "The target up to the last day of sales."),
        ("Targets", "Target added up", "TOTALYTD ( [Total target], 'Date'[Date] )", DOLLARS, "The target added up from January, for the whole year."),
        ("Targets", "Distance so far", "IF (\n    NOT ISBLANK ( [Sales so far] ),\n    [Sales so far] - [Target added up]\n)", DOLLARS_CHANGE, "How far sales are from the target, both added up from January."),
        ("Targets", "Ahead so far", "IF ( [Distance so far] >= 0, [Distance so far] )", DOLLARS_CHANGE, "The distance in the months it was ahead. A chart can give it a color of its own."),
        ("Targets", "Behind so far", "IF ( [Distance so far] < 0, [Distance so far] )", DOLLARS_CHANGE, "The distance in the months it was behind."),
        ("Targets", "Ahead or behind", "[Total sales] - [Target so far]", DOLLARS_CHANGE, "Sales minus the target for the same time: above zero is ahead."),
        ("Targets", "Distance to target", "IF ( HASONEVALUE ( 'Sales person'[Sales person] ), [Ahead or behind] )", DOLLARS_CHANGE, "The same distance again, for the column of bars beside the numbers. Empty in the total."),
        ("Targets", "Ahead or behind %", "DIVIDE ( [Ahead or behind], [Target so far] )", CHANGE, "The distance to the target as a share of it."),
        ("Targets", "Ahead", "IF ( [Ahead or behind %] >= 0, [Ahead or behind %] )", CHANGE, "The distance where sales are ahead."),
        ("Targets", "Behind", "IF ( [Ahead or behind %] < 0, [Ahead or behind %] )", CHANGE, "The distance where sales are behind."),
        ("Targets", "Average month so far", "DIVIDE ( [Total sales], MONTH ( [Last day of sales] ) )", DOLLARS, "What was sold in an average month of this year."),
        ("Targets", "Needed a month", "VAR MonthsLeft = 12 - MONTH ( [Last day of sales] )\nRETURN\n    DIVIDE ( [Total target] - [Total sales], MonthsLeft )", DOLLARS, "What has to be sold in each month that is left to reach the target of the year."),
    ];
    for (table, name, dax, format, says) in measures {
        d.measure(table, name, dax, format, says);
    }

    let sample = purpose == For::Sample;
    let (left, width) = (24.0, 1232.0);
    let (wide, gap) = (640.0, 32.0);
    let narrow = width - wide - gap;
    let (ahead_far, behind_far) = (d.m("Ahead so far"), d.m("Behind so far"));
    let (ahead, behind) = (d.m("Ahead"), d.m("Behind"));
    let mut regions = visual(
        "stackedBarChart",
        (left, 486.0, wide, 214.0),
        json!({ "category": [d.col("Sales person", "Region")], "values": [ahead, behind] }),
        json!({
            "title": title("Ahead of or behind the target, by region", "As a share of the target so far"),
            "legend": { "show": false },
            "valueAxis": { "show": false, "gridlines": false },
            "dataLabels": { "show": true, "position": "insideBase" },
            "pointColors": { (Draft::key(&ahead)): GOOD, (Draft::key(&behind)): BAD },
        }),
    );
    regions["sort"] = json!({ "role": "category", "index": 0, "descending": false });
    let columns = [
        d.col("Sales person", "Sales person"),
        d.col("Sales person", "Region"),
        d.named("Total sales", "Sales"),
        d.named("Distance to target", "Behind or ahead"),
        d.named("Ahead or behind", "To target"),
        d.named("Ahead or behind %", "%"),
    ];
    let mut formats = serde_json::Map::new();
    for (c, w) in columns.iter().zip([114.0, 62.0, 82.0, 128.0, 90.0, 66.0]) {
        formats.insert(Draft::key(c), json!({ "width": w }));
    }
    let mut people = visual(
        "table",
        (left + wide + gap, 196.0, narrow, 504.0),
        json!({ "columns": columns }),
        json!({
            "title": title("Everybody's distance to their target", "Furthest behind first"),
            "grid": { "rowPadding": 5 },
            "columnFormats": formats,
            "conditionalFormatting": { (Draft::key(&columns[3])): bars(GOOD, BAD) },
        }),
    );
    people["sort"] = json!({ "role": "columns", "index": 4, "descending": false });
    let visuals = vec![
        heading(
            (left, 18.0, 900.0, 62.0),
            if sample {
                "Are we on track for the 2025 target?"
            } else {
                "Are we on track for the target?"
            },
            if sample {
                "Kestrel Row Supplies, sales up to 30 September 2025. Sample data."
            } else {
                "Sales against target, so far this year"
            },
        ),
        dropdown(
            &d,
            (left + width - 200.0, 18.0, 200.0, 62.0),
            "Sales person",
            "Region",
        ),
        headlines(
            (left, 92.0, width, 84.0),
            vec![
                headline(d.named("Total sales", "Sales so far")).units("M", "2"),
                headline(d.m("Target so far")).units("M", "2"),
                headline(d.m("Ahead or behind"))
                    .units("K", "0")
                    .good(Good::Up),
                headline(d.named("Ahead or behind %", "In percent")).good(Good::Up),
                headline(d.m("Average month so far")).units("K", "0"),
                headline(d.m("Needed a month")).units("K", "0"),
            ],
        ),
        visual(
            "stackedColumnChart",
            (left, 196.0, wide, 270.0),
            json!({ "category": [d.col("Date", "Month")], "values": [ahead_far, behind_far] }),
            json!({
                "title": title(
                    if sample { "Ahead until May, behind ever since" } else { "The distance to the target, month by month" },
                    "Sales minus target, both added up from January",
                ),
                "legend": { "show": false },
                "valueAxis": { "displayUnits": "K", "decimals": "0" },
                "pointColors": { (Draft::key(&ahead_far)): GOOD, (Draft::key(&behind_far)): BAD },
            }),
        ),
        regions,
        people,
    ];
    // The year that is still going on: the made-up rows are of three.
    let year = match purpose {
        For::Sample => vec![],
        For::Template => vec![(d.col("Date", "Year"), is(LATEST))],
    };
    d.page("Sales against target", year, visuals);
    d
}
