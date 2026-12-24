//! *Executive summary*: how did the year go, and what needs attention?
//!
//! The principle: say the conclusion in words, and put what matters most at the top left.
//! Every title states what its chart shows; the subtitle says what is measured. There are
//! no slicers, as a title that states a fact is only true of the data it was written for.

use serde_json::json;

use super::For;
use super::draft::*;

pub fn draft(purpose: For) -> Draft {
    let mut d = Draft::new(
        "executive-summary",
        "Alder Lane Cycles",
        "Alder Lane Cycles, a made-up chain of bicycle shops, in 2024 and 2025. Synthetic data (CC0).",
    );
    d.calendar();
    d.table(
        "Product line",
        "product_line",
        "What the shops sell.",
        vec![text("Product line").key()],
    );
    d.table(
        "Shop",
        "shop",
        "The eight shops and their regions.",
        vec![text("Shop").key(), text("Region")],
    );
    d.table(
        "Sales",
        "sales",
        "What each shop sold of each product line, by day.",
        vec![
            date("Date"),
            text("Shop"),
            text("Product line"),
            whole("Orders"),
            dollars("Revenue"),
            dollars("Cost").says("What the shop paid for the goods, or the workshop's hours."),
        ],
    );
    d.relate(("Sales", "Date"), ("Date", "Date"), true);
    d.relate(("Sales", "Shop"), ("Shop", "Shop"), true);
    d.relate(
        ("Sales", "Product line"),
        ("Product line", "Product line"),
        true,
    );
    #[rustfmt::skip]
    let measures = [
        ("Total revenue", "SUM ( Sales[Revenue] )", DOLLARS, "Everything sold, before costs."),
        ("Total cost", "SUM ( Sales[Cost] )", DOLLARS, "What the goods and the workshop's hours cost."),
        ("Gross profit", "[Total revenue] - [Total cost]", DOLLARS, "What is left of revenue after the cost of what was sold."),
        ("Gross margin", "DIVIDE ( [Gross profit], [Total revenue] )", PERCENT, "Gross profit as a share of revenue."),
        ("Revenue last year", "CALCULATE ( [Total revenue], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )", DOLLARS, "Revenue in the same days a year earlier."),
        ("Gross profit last year", "CALCULATE ( [Gross profit], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )", DOLLARS, "Gross profit in the same days a year earlier."),
        ("Gross margin last year", "CALCULATE ( [Gross margin], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )", PERCENT, "Gross margin in the same days a year earlier."),
        ("Revenue change %", "DIVIDE ( [Total revenue] - [Revenue last year], [Revenue last year] )", CHANGE, "How much revenue grew or fell from last year."),
        ("Gross profit change", "[Gross profit] - [Gross profit last year]", DOLLARS_CHANGE, "Gross profit gained or lost from last year, in dollars."),
        ("Gross profit change %", "DIVIDE ( [Gross profit change], [Gross profit last year] )", CHANGE, "How much gross profit grew or fell from last year."),
        ("Gross margin change", "ROUND ( ( [Gross margin] - [Gross margin last year] ) * 100, 1 )", POINTS, "The change in gross margin, in percentage points."),
    ];
    for (name, dax, format, says) in measures {
        d.measure("Sales", name, dax, format, says);
    }

    let say = |sample: &'static str, template: &'static str| match purpose {
        For::Sample => sample,
        For::Template => template,
    };
    let (left, width) = (24.0, 1232.0);
    let line = d.col("Product line", "Product line");
    let (now, before) = (
        d.named("Gross profit", "2025"),
        d.named("Gross profit last year", "2024"),
    );
    let (now, before) = match purpose {
        For::Sample => (now, before),
        For::Template => (
            d.named("Gross profit", "This year"),
            d.named("Gross profit last year", "Last year"),
        ),
    };
    let change = |name: &str| {
        let shown = say("vs 2024", "vs last year");
        headline(d.named(name, shown)).good(Good::Up)
    };
    let mut lines = visual(
        "lineChart",
        (left, 196.0, 742.0, 248.0),
        json!({ "category": [d.col("Date", "Month")], "values": [now, before] }),
        json!({
            "title": title(
                say("Profit has been below last year since June", "Gross profit by month"),
                say("Gross profit by month", "This year and last year"),
            ),
            "legend": { "position": "topRight" },
            "lines": { "width": 3 },
            "valueAxis": { "min": "0", "displayUnits": "M", "decimals": "1" },
            "pointColors": { (Draft::key(&before)): GREY },
        }),
    );
    lines["sort"] = json!(null);
    let mut by_line = visual(
        "barChart",
        (left + 774.0, 196.0, width - 774.0, 248.0),
        json!({ "category": [line], "values": [d.m("Gross profit change")] }),
        json!({
            "title": title(
                say("Road bikes lost more than e-bikes gained", "Change in gross profit by product line"),
                say("Change in gross profit from 2024", "From last year"),
            ),
            "legend": { "show": false },
            "valueAxis": { "show": false, "gridlines": false },
            "dataLabels": { "show": true, "displayUnits": "K", "decimals": "0" },
            "pointColors": match purpose {
                For::Sample => json!({ "=E-bikes": GOOD, "=Parts and clothing": GOOD, "=City bikes": GOOD, "=Kids' bikes": GOOD, "=Road bikes": BAD, "=Workshop": BAD }),
                For::Template => json!({}),
            },
        }),
    );
    by_line["sort"] = json!({ "role": "values", "index": 0, "descending": true });
    let columns = [
        line.clone(),
        d.named("Total revenue", "Revenue"),
        d.named("Revenue change %", "Revenue vs last year"),
        d.m("Gross profit"),
        d.named("Gross profit change", "Profit vs last year"),
        d.m("Gross margin"),
        d.named("Gross margin change", "Margin vs last year"),
    ];
    let mut formats = serde_json::Map::new();
    for (c, w) in columns
        .iter()
        .zip([200.0, 150.0, 176.0, 150.0, 206.0, 150.0, 200.0])
    {
        formats.insert(Draft::key(c), json!({ "width": w }));
    }
    let mut table = visual(
        "table",
        (left, 456.0, width, 250.0),
        json!({ "columns": columns }),
        json!({
            "title": title(
                say("Road bikes sold as well as before, at a much lower margin", "Results by product line"),
                say("Every product line, 2025 against 2024", "This year against last year"),
            ),
            "grid": { "rowPadding": 3 },
            "totals": { "show": true },
            "columnFormats": formats,
        }),
    );
    table["sort"] = json!({ "role": "columns", "index": 1, "descending": true });
    let visuals = vec![
        heading(
            (left, 18.0, width, 62.0),
            say(
                "Revenue grew 6% in 2025, but gross profit fell 3%",
                "How did the year go, and what needs attention?",
            ),
            say(
                "Alder Lane Cycles, all shops, 2025 against 2024. Sample data.",
                "This year against last year",
            ),
        ),
        headlines(
            (left, 92.0, width, 84.0),
            vec![
                headline(d.named("Total revenue", "Revenue")).units("M", "1"),
                change("Revenue change %"),
                headline(d.m("Gross profit")).units("M", "1"),
                change("Gross profit change %"),
                headline(d.m("Gross margin")),
                change("Gross margin change"),
            ],
        ),
        lines,
        by_line,
        table,
    ];
    let year = d.col("Date", "Year");
    d.page("Executive summary", vec![(year, is("2025"))], visuals);
    d
}
