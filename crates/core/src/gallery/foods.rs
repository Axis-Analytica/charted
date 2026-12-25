//! *Budget variance*: where are we over budget, and what makes it so?
//!
//! The principle: work the variance out and draw it, with its sign, and keep red and
//! green for bad and good. Costs above budget are bad, so more is red here.

use serde_json::json;

use super::For;
use super::draft::*;

pub fn draft(purpose: For) -> Draft {
    let mut d = Draft::new(
        "budget-variance",
        "Quillmere Foods",
        "Quillmere Foods, a made-up food maker: operating costs and their budget in 2025. Synthetic data (CC0).",
    );
    d.calendar();
    d.table(
        "Department",
        "department",
        "Who spends.",
        vec![text("Department").key()],
    );
    d.table(
        "Cost type",
        "cost_type",
        "What the money is spent on.",
        vec![text("Cost type").key()],
    );
    for (name, file, says) in [
        (
            "Costs",
            "costs",
            "What was spent, by month, department and type.",
        ),
        (
            "Budget",
            "budget",
            "What was planned, by month, department and type.",
        ),
    ] {
        d.table(
            name,
            file,
            says,
            vec![
                date("Month").says("The first day of the month."),
                text("Department"),
                text("Cost type"),
                if name == "Costs" {
                    dollars("Amount")
                } else {
                    label("Amount")
                },
            ],
        );
        d.relate((name, "Month"), ("Date", "Date"), true);
        d.relate((name, "Department"), ("Department", "Department"), true);
        d.relate((name, "Cost type"), ("Cost type", "Cost type"), true);
    }
    #[rustfmt::skip]
    let measures = [
        ("Actual", "SUM ( Costs[Amount] )", DOLLARS, "What was spent."),
        ("Planned", "SUM ( Budget[Amount] )", DOLLARS, "What was planned."),
        ("Over budget", "[Actual] - [Planned]", DOLLARS_CHANGE, "Spent minus planned: above zero is over budget."),
        ("Variance", "IF ( HASONEVALUE ( Department[Department] ), [Over budget] )", DOLLARS_CHANGE, "The same variance again, for the column of bars beside the numbers. Empty in the total."),
        ("Over budget %", "DIVIDE ( [Over budget], [Planned] )", CHANGE, "The variance as a share of the budget."),
        ("Over", "IF ( [Over budget] > 0, [Over budget] )", DOLLARS_CHANGE, "The variance where more was spent than planned. A chart can give it a color of its own."),
        ("Under", "IF ( [Over budget] <= 0, [Over budget] )", DOLLARS_CHANGE, "The variance where less was spent than planned."),
    ];
    for (name, dax, format, says) in measures {
        d.measure("Costs", name, dax, format, says);
    }

    let sample = purpose == For::Sample;
    let (left, width) = (24.0, 1232.0);
    let (wide, gap) = (700.0, 32.0);
    let narrow = width - wide - gap;
    let (over, under) = (d.m("Over"), d.m("Under"));
    let mut bridge = visual(
        "waterfallChart",
        (left, 190.0, wide, 222.0),
        json!({ "category": [d.col("Department", "Department")], "values": [d.m("Over budget")] }),
        json!({
            "title": title("How the departments add up to the total", "Over or under budget, largest first"),
            "legend": { "show": false },
            "valueAxis": { "show": false, "gridlines": false },
            "dataLabels": { "show": true, "displayUnits": "K", "decimals": "0" },
            "sentimentColors": { "increase": BAD, "decrease": GOOD, "total": GREY },
        }),
    );
    bridge["sort"] = json!({ "role": "values", "index": 0, "descending": true });
    let months = visual(
        "stackedColumnChart",
        (left + wide + gap, 190.0, narrow, 222.0),
        json!({ "category": [d.col("Date", "Month")], "values": [over, under] }),
        json!({
            "title": title("When it happened", "Over or under budget, by month"),
            "legend": { "show": false },
            "valueAxis": { "displayUnits": "K", "decimals": "0" },
            "pointColors": { (Draft::key(&over)): BAD, (Draft::key(&under)): GOOD },
        }),
    );
    let values = [
        d.m("Actual"),
        d.named("Planned", "Budget"),
        d.m("Variance"),
        d.m("Over budget"),
        d.named("Over budget %", "%"),
    ];
    let mut matrix = visual(
        "matrix",
        (left, 424.0, width, 284.0),
        json!({
            "rows": [d.col("Department", "Department"), d.col("Cost type", "Cost type")],
            "values": values,
        }),
        json!({
            "title": title("Every department against its budget", "Open one to see what it spent the money on"),
            "grid": { "rowPadding": 2 },
            "conditionalFormatting": { (Draft::key(&values[2])): bars(BAD, GOOD) },
        }),
    );
    matrix["sort"] = json!({ "role": "values", "index": 3, "descending": true });
    let visuals = vec![
        heading(
            (left, 18.0, 900.0, 62.0),
            "Where are we over budget?",
            if sample {
                "Quillmere Foods, operating costs in 2025. Red is over budget, green is under. Sample data."
            } else {
                "Costs against budget. Red is over budget, green is under."
            },
        ),
        dropdown(
            &d,
            (left + width - 200.0, 18.0, 200.0, 62.0),
            "Date",
            "Quarter",
        ),
        headlines(
            (left, 92.0, width, 84.0),
            vec![
                headline(d.m("Over budget"))
                    .units("K", "0")
                    .good(Good::Down),
                headline(d.named("Over budget %", "In percent")).good(Good::Down),
                headline(d.m("Actual")).units("M", "2"),
                headline(d.named("Planned", "Budget")).units("M", "2"),
            ],
        ),
        bridge,
        months,
        matrix,
    ];
    // One year, as the sample has: the made-up rows are of three.
    let year = match purpose {
        For::Sample => vec![],
        For::Template => vec![(d.col("Date", "Year"), is("2025"))],
    };
    d.page("Costs against budget", year, visuals);
    d
}
