//! Creates the "Harbor & Pine Outfitters" sample project.

use charted_compiler::steps::{Query, Source};
use charted_engine::{Database, sql};
use charted_model::*;
use charted_samplegen::Scale;
use std::path::Path;

use crate::gallery::For;
use crate::gallery::draft::{Draft, GREY, Good, headline, headline_table};
use crate::ids::stable_id;
use crate::project::{Project, new_project};
use crate::session::{CoreError, load_query};
use crate::types::from_duckdb;

pub const SAMPLE_NAME: &str = "Harbor & Pine";

type Columns = &'static [(&'static str, DataType)];

/// The tables with their files and columns, in the order [`charted_samplegen::generate`] writes them.
/// The model is made from this alone, so that a template needs no data
/// (`crate::gallery::model`); a test holds it to the files.
#[rustfmt::skip]
const TABLES: &[(&str, &str, Columns)] = {
    use DataType::{Boolean, Date, Decimal, Int64, String};
    &[
        ("Sales", "sales.parquet", &[
            ("OrderNumber", String), ("LineNumber", Int64), ("OrderDateKey", Int64), ("ShipDateKey", Int64),
            ("ProductKey", Int64), ("CustomerKey", Int64), ("StoreKey", Int64), ("Channel", String),
            ("Quantity", Int64), ("UnitPrice", Decimal), ("Discount", Decimal), ("UnitCost", Decimal),
            ("Amount", Decimal), ("Cost", Decimal),
        ]),
        ("Date", "date.csv", &[
            ("DateKey", Int64), ("Date", Date), ("Year", Int64), ("Quarter", String), ("MonthNumber", Int64),
            ("MonthName", String), ("YearMonth", String), ("Weekday", String), ("WeekdayNumber", Int64),
            ("IsWeekend", Boolean), ("FiscalYear", String),
        ]),
        ("Product", "product.csv", &[
            ("ProductKey", Int64), ("Product", String), ("Category", String), ("Subcategory", String),
            ("Brand", String), ("Color", String), ("ListPrice", DataType::Double), ("UnitCost", DataType::Double),
            ("LaunchDate", Date),
        ]),
        ("Customer", "customer.csv", &[
            ("CustomerKey", Int64), ("Customer", String), ("Segment", String), ("City", String),
            ("Country", String), ("Region", String), ("JoinDate", Date), ("BirthYear", Int64),
        ]),
        ("Store", "store.csv", &[
            ("StoreKey", Int64), ("StoreCode", String), ("Store", String), ("City", String), ("Country", String),
            ("Region", String), ("Channel", String), ("OpenDate", Date), ("CloseDate", Date), ("SquareFeet", Int64),
        ]),
        ("Targets", "targets.csv", &[("DateKey", Int64), ("StoreKey", Int64), ("TargetAmount", Int64)]),
    ]
};

/// Generates data files and a ready-to-explore project in `dir`, which must be empty or
/// not exist yet. Returns the saved project.
pub fn create(dir: &Path, scale: Scale) -> Result<Project, CoreError> {
    empty_for(dir)?;
    charted_samplegen::generate(&dir.join("data"), scale)
        .map_err(|e| CoreError::Invalid(e.to_string()))?;
    let queries = (TABLES.iter())
        .map(|(name, file, _)| {
            let path = format!("data/{file}");
            let source = if file.ends_with(".parquet") {
                Source::Parquet { path }
            } else {
                Source::Csv {
                    path,
                    delimiter: None,
                    header: true,
                    encoding: None,
                    decimal: None,
                }
            };
            Query {
                id: stable_id(&format!("query/{name}")),
                name: name.to_string(),
                table: name.to_lowercase(),
                source,
                steps: vec![],
                step_names: Default::default(),
                no_load: false,
                power_bi: None,
            }
        })
        .collect();
    load(dir, SAMPLE_NAME, model(For::Sample), queries)
}

/// Refuses a folder that has something in it.
pub(crate) fn empty_for(dir: &Path) -> Result<(), CoreError> {
    if dir.exists()
        && std::fs::read_dir(dir)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
    {
        return Err(CoreError::Invalid(format!(
            "{} is not empty; choose a new folder for the sample",
            dir.display()
        )));
    }
    Ok(())
}

/// Loads a sample's queries into a new project with its model, and saves it.
pub(crate) fn load(
    dir: &Path,
    name: &str,
    model: Model,
    queries: Vec<Query>,
) -> Result<Project, CoreError> {
    let mut project = new_project(dir, name, model, queries);
    let db = Database::open(Some(&project.database_path()), &Default::default())?;
    for q in &project.queries {
        load_query(&db, q, &project.dir_str())?;
        // A sample whose files aren't what its model says would open with wrong columns.
        let found: Vec<(String, DataType)> = (db.describe(&sql::ident(&q.table))?.iter())
            .map(|c| (c.name.clone(), from_duckdb(&c.duckdb_type)))
            .collect();
        let table = project.model.tables.iter().find(|t| t.source == q.table);
        let said: Vec<(String, DataType)> = (table.iter().flat_map(|t| &t.columns))
            .map(|c| (c.name.clone(), c.data_type))
            .collect();
        if found != said {
            return Err(CoreError::Invalid(format!(
                "the sample's table \"{}\" has the columns {found:?}, not {said:?}",
                q.name
            )));
        }
    }
    crate::project::flush_data(dir)?;
    project.save()?;
    Ok(project)
}

/// The sample's model and report, without its data.
pub(crate) fn model(purpose: For) -> Model {
    let mut model = Model {
        name: SAMPLE_NAME.into(),
        ..Default::default()
    };
    for (name, _, columns) in TABLES {
        model.tables.push(Table {
            id: stable_id(&format!("table/{name}")),
            name: name.to_string(),
            description: None,
            source: name.to_lowercase(),
            columns: (columns.iter())
                .map(|(c, data_type)| Column {
                    id: stable_id(&format!("column/{name}/{c}")),
                    name: c.to_string(),
                    data_type: *data_type,
                    kind: ColumnKind::Data {
                        source_column: c.to_string(),
                    },
                    description: None,
                    format_string: None,
                    summarize_by: if c.ends_with("Key")
                        || c.ends_with("Number")
                        || matches!(*c, "BirthYear" | "Year")
                    {
                        Summarize::None
                    } else {
                        Summarize::Default
                    },
                    data_category: None,
                    sort_by: None,
                    display_folder: None,
                    hidden: false,
                    is_key: false,
                    extras: Default::default(),
                })
                .collect(),
            measures: vec![],
            hidden: false,
            hierarchies: Vec::new(),
            is_date_table: false,
            calculation_group: None,
            calculated: None,
            extras: Default::default(),
        });
    }
    decorate(&mut model);
    // The designed page, and an empty one to build on.
    model.report.pages = vec![
        overview_page(&model, purpose),
        Page {
            id: stable_id("page/Page 1"),
            settings: PageSettings::named("Page 1"),
            visuals: vec![],
        },
    ];
    model
}

fn col_id(model: &Model, table: &str, column: &str) -> (Id, Id) {
    let t = model
        .table_by_name(table)
        .unwrap_or_else(|| panic!("sample table {table}"));
    let c = t
        .column_by_name(column)
        .unwrap_or_else(|| panic!("sample column {table}.{column}"));
    (t.id.clone(), c.id.clone())
}

fn set(model: &mut Model, table: &str, column: &str, f: impl FnOnce(&mut Column)) {
    let (t, c) = col_id(model, table, column);
    f(model.table_mut(&t).unwrap().column_mut(&c).unwrap());
}

fn measure(name: &str, expression: &str, format: &str, folder: Option<&str>) -> Measure {
    Measure {
        id: stable_id(&format!("measure/{name}")),
        name: name.into(),
        expression: expression.into(),
        language: ExpressionLanguage::Dax,
        description: (SAYS.iter().find(|(n, _)| *n == name)).map(|(_, says)| says.to_string()),
        format_string: Some(format.into()),
        display_folder: folder.map(str::to_string),
        hidden: false,
        extras: Default::default(),
    }
}

/// What each measure is, for whoever meets it in the Fields pane.
#[rustfmt::skip]
const SAYS: &[(&str, &str)] = &[
    ("Total Sales", "Everything sold, after discounts and returns."),
    ("Total Cost", "What the goods sold cost the company."),
    ("Units", "How many items were sold, less those returned."),
    ("Orders", "How many orders there were, however many lines each has."),
    ("Gross Margin %", "What is left of sales after the cost of the goods, as a share of sales."),
    ("Average Order Value", "Sales for each order."),
    ("Sales Last Year", "Sales in the same days a year earlier."),
    ("Sales Growth %", "How much sales grew or fell from last year."),
    ("Orders Growth %", "How much the number of orders grew or fell from last year."),
    ("Gross Margin Change", "The change in gross margin from last year, in percentage points."),
    ("Order Value Growth %", "How much the average order grew or shrank from last year."),
    ("Target", "What the stores are to sell. Set by month."),
];

/// The display folder of the measures that compare with the year before.
const COMPARE: &str = "Compared with last year";
/// A change as a signed percentage; one that rounds to nothing has no sign.
const GROWTH: &str = "+0.0%;-0.0%;0.0%";

/// Keys, formats, sort orders, relationships and starter measures.
fn decorate(m: &mut Model) {
    for (t, c) in [
        ("Date", "DateKey"),
        ("Product", "ProductKey"),
        ("Customer", "CustomerKey"),
        ("Store", "StoreKey"),
    ] {
        set(m, t, c, |c| c.is_key = true);
    }
    let money = "\\$#,0.00;(\\$#,0.00)";
    for c in ["UnitPrice", "UnitCost", "Amount", "Cost"] {
        set(m, "Sales", c, |col| col.format_string = Some(money.into()));
    }
    set(m, "Sales", "Discount", |c| {
        c.format_string = Some("0%".into());
        c.summarize_by = Summarize::Average;
    });
    for c in ["ListPrice", "UnitCost"] {
        set(m, "Product", c, |col| {
            col.format_string = Some(money.into())
        });
    }
    set(m, "Targets", "TargetAmount", |c| {
        c.format_string = Some("\\$#,0".into())
    });
    set(m, "Date", "Date", |c| {
        c.format_string = Some("yyyy-mm-dd".into())
    });
    let (_, month_number) = col_id(m, "Date", "MonthNumber");
    set(m, "Date", "MonthName", |c| c.sort_by = Some(month_number));
    let (_, weekday_number) = col_id(m, "Date", "WeekdayNumber");
    set(m, "Date", "Weekday", |c| c.sort_by = Some(weekday_number));
    for (t, c, cat) in [
        ("Customer", "City", "City"),
        ("Customer", "Country", "Country"),
        ("Store", "City", "City"),
        ("Store", "Country", "Country"),
    ] {
        set(m, t, c, |col| col.data_category = Some(cat.into()));
    }
    let date_id = m.table_by_name("Date").unwrap().id.clone();
    m.table_mut(&date_id).unwrap().is_date_table = true;

    let rel = |from: (&str, &str), to: (&str, &str), active: bool| {
        let (ft, fc) = col_id(m, from.0, from.1);
        let (tt, tc) = col_id(m, to.0, to.1);
        Relationship {
            id: stable_id(&format!(
                "relationship/{}/{}/{}/{}",
                from.0, from.1, to.0, to.1
            )),
            from_table: ft,
            from_column: fc,
            to_table: tt,
            to_column: tc,
            from_cardinality: Cardinality::Many,
            to_cardinality: Cardinality::One,
            cross_filter: CrossFilter::Single,
            active,
            extras: Default::default(),
        }
    };
    let rels = vec![
        rel(("Sales", "OrderDateKey"), ("Date", "DateKey"), true),
        rel(("Sales", "ShipDateKey"), ("Date", "DateKey"), false),
        rel(("Sales", "ProductKey"), ("Product", "ProductKey"), true),
        rel(("Sales", "CustomerKey"), ("Customer", "CustomerKey"), true),
        rel(("Sales", "StoreKey"), ("Store", "StoreKey"), true),
        rel(("Targets", "DateKey"), ("Date", "DateKey"), true),
    ];
    m.relationships = rels;

    let sales_id = m.table_by_name("Sales").unwrap().id.clone();
    m.table_mut(&sales_id).unwrap().measures = vec![
        measure(
            "Total Sales",
            "SUM ( Sales[Amount] )",
            "\\$#,0",
            Some("Sales"),
        ),
        measure("Total Cost", "SUM ( Sales[Cost] )", "\\$#,0", Some("Sales")),
        measure("Units", "SUM ( Sales[Quantity] )", "#,0", Some("Sales")),
        measure(
            "Orders",
            "DISTINCTCOUNT ( Sales[OrderNumber] )",
            "#,0",
            Some("Sales"),
        ),
        measure(
            "Gross Margin %",
            "DIVIDE ( [Total Sales] - [Total Cost], [Total Sales] )",
            "0.0%",
            Some("Sales"),
        ),
        measure(
            "Average Order Value",
            "DIVIDE ( [Total Sales], [Orders] )",
            "\\$#,0.00",
            Some("Sales"),
        ),
        measure(
            "Sales Last Year",
            "CALCULATE ( [Total Sales], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )",
            "\\$#,0",
            Some(COMPARE),
        ),
        measure(
            "Sales Growth %",
            "DIVIDE ( [Total Sales] - [Sales Last Year], [Sales Last Year] )",
            GROWTH,
            Some(COMPARE),
        ),
        measure(
            "Orders Growth %",
            "VAR LastYear = CALCULATE ( [Orders], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )\nRETURN DIVIDE ( [Orders] - LastYear, LastYear )",
            GROWTH,
            Some(COMPARE),
        ),
        measure(
            "Gross Margin Change",
            "VAR LastYear = CALCULATE ( [Gross Margin %], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )\nRETURN IF ( NOT ISBLANK ( LastYear ), ( [Gross Margin %] - LastYear ) * 100 )",
            "+0.0 \"pts\";-0.0 \"pts\";0.0 \"pts\"",
            Some(COMPARE),
        ),
        measure(
            "Order Value Growth %",
            "VAR LastYear = CALCULATE ( [Average Order Value], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )\nRETURN DIVIDE ( [Average Order Value] - LastYear, LastYear )",
            GROWTH,
            Some(COMPARE),
        ),
    ];
    let targets_id = m.table_by_name("Targets").unwrap().id.clone();
    m.table_mut(&targets_id).unwrap().measures = vec![measure(
        "Target",
        "SUM ( Targets[TargetAmount] )",
        "\\$#,0",
        None,
    )];
    m.description = Some(
        "Harbor & Pine Outfitters, a fictional outdoor retailer. Synthetic sample data (CC0)."
            .into(),
    );
}

/// The page's name; the sample opens on it.
pub const OVERVIEW: &str = "Sales overview";

/// The sample's opening page, laid out on a 12 px grid inside 24 px margins (1280 by
/// 720): a header with three slicers, four headline cards with the change on last year,
/// sales by month against last year, by category and by region, and the top products.
/// The Year slicer starts on the latest year so that "last year" means one thing.
fn overview_page(m: &Model, purpose: For) -> Page {
    use serde_json::{Value, json};
    let column = |table: &str, column: &str| {
        let (t, c) = col_id(m, table, column);
        json!({ "field": { "kind": "column", "table": t, "column": c } })
    };
    let measure = |name: &str, shown: Option<&str>| {
        let t = m.table_by_name("Sales").expect("sample table Sales");
        let id = &t
            .measures
            .iter()
            .find(|x| x.name == name)
            .unwrap_or_else(|| panic!("sample measure {name}"))
            .id;
        let mut p = json!({ "field": { "kind": "measure", "table": t.id, "measure": id } });
        if let Some(s) = shown {
            p["displayName"] = json!(s);
        }
        p
    };
    let latest_year = "2025";
    let mut z = 0;
    let mut visual = |name: &str,
                      kind: &str,
                      at: (f64, f64, f64, f64),
                      roles: Value,
                      objects: Value,
                      extra: Value| {
        z += 1000;
        let mut v = json!({
            "id": stable_id(&format!("visual/{OVERVIEW}/{name}")),
            "visualType": kind,
            "position": { "x": at.0, "y": at.1, "width": at.2, "height": at.3, "z": z },
            "roles": roles,
            "filters": [],
            "objects": objects,
        });
        if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(extra.clone());
        }
        serde_json::from_value::<Visual>(v).unwrap_or_else(|e| panic!("sample visual {name}: {e}"))
    };
    // The grid: 24 px margins, 12 px gaps.
    let (left, width, gap) = (24.0, 1232.0, 12.0);
    let quarter = (width - 3.0 * gap) / 4.0;
    let wide = 742.0;
    let narrow = width - gap - wide;
    let slicer = 172.0;
    let slicer_x = |i: f64| left + width - (3.0 - i) * slicer - (2.0 - i) * gap;
    let flat = json!({ "show": false, "border": false });
    let outlined = json!({ "show": false, "border": true });
    let of = match purpose {
        For::Sample => {
            "Harbor & Pine Outfitters: the selected year against the year before. Sample data."
        }
        For::Template => "The selected year against the year before",
    };
    let mut visuals = vec![visual(
        "Header",
        "textbox",
        (left, 20.0, 600.0, 64.0),
        json!({}),
        json!({ "text": { "content": format!("# {OVERVIEW}\n{of}"), "fontSize": 13 }, "background": flat }),
        json!({}),
    )];
    for (i, (name, table, col, selection)) in [
        (
            "Year",
            "Date",
            "Year",
            json!({ "kind": "basic", "values": [latest_year] }),
        ),
        ("Region", "Store", "Region", Value::Null),
        ("Channel", "Store", "Channel", Value::Null),
    ]
    .into_iter()
    .enumerate()
    {
        visuals.push(visual(
            &format!("Slicer {name}"),
            "slicer",
            (slicer_x(i as f64), 20.0, slicer, 64.0),
            json!({ "field": [column(table, col)] }),
            json!({ "slicer": { "style": "dropdown" }, "selection": { "search": false }, "background": flat }),
            json!({ "selection": selection }),
        ));
    }
    // The value and its change are two columns of a table: Power BI's card has no change
    // beside its value, and puts the value in the middle.
    for (i, (name, value, change, units)) in [
        (
            "Total sales",
            "Total Sales",
            "Sales Growth %",
            Some(("M", "1")),
        ),
        ("Orders", "Orders", "Orders Growth %", Some(("K", "1"))),
        (
            "Gross margin",
            "Gross Margin %",
            "Gross Margin Change",
            None,
        ),
        (
            "Average order value",
            "Average Order Value",
            "Order Value Growth %",
            None,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut value = headline(measure(value, Some(name)));
        if let Some((units, decimals)) = units {
            value = value.units(units, decimals);
        }
        let change = headline(measure(change, Some("vs last year"))).good(Good::Up);
        let at = (left + i as f64 * (quarter + gap), 96.0, quarter, 92.0);
        let mut card = headline_table(
            at,
            vec![value, change],
            &[154.0, 126.0],
            json!({ "background": { "border": true }, "grid": { "fontSize": 26, "rowLines": false } }),
        );
        visuals.push(visual(
            &format!("Card {name}"),
            "table",
            at,
            card["roles"].take(),
            card["objects"].take(),
            json!({}),
        ));
    }
    let (top, mid) = (200.0, 252.0);
    let before = measure("Sales Last Year", Some("Year before"));
    visuals.push(visual(
        "Sales by month",
        "lineChart",
        (left, top, wide, mid),
        json!({
            "category": [column("Date", "MonthName")],
            "values": [measure("Total Sales", Some("Selected year")), before.clone()],
        }),
        json!({ "title": { "text": "Sales by month" }, "lines": { "width": 2 }, "background": outlined, "pointColors": { (Draft::key(&before)): GREY } }),
        json!({}),
    ));
    visuals.push(visual(
        "Sales by category",
        "barChart",
        (left + wide + gap, top, narrow, mid),
        json!({ "category": [column("Product", "Category")], "values": [measure("Total Sales", None)] }),
        json!({
            "title": { "text": "Sales by category" },
            "legend": { "show": false },
            "dataLabels": { "show": true },
            "valueAxis": { "show": false, "gridlines": false },
            "background": outlined,
        }),
        json!({ "sort": { "role": "values", "index": 0, "descending": true } }),
    ));
    let (bottom, low) = (top + mid + gap, 232.0);
    visuals.push(visual(
        "Sales by region",
        "donutChart",
        (left, bottom, narrow, low),
        json!({ "legend": [column("Store", "Region")], "values": [measure("Total Sales", None)] }),
        json!({ "title": { "text": "Sales by region" }, "dataLabels": { "content": "percent" }, "background": outlined }),
        json!({}),
    ));
    let product = column("Product", "Product");
    visuals.push(visual(
        "Top products",
        "table",
        (left + narrow + gap, bottom, wide, low),
        json!({ "columns": [
            product.clone(),
            column("Product", "Category"),
            measure("Total Sales", Some("Sales")),
            measure("Units", None),
            measure("Sales Growth %", Some("vs last year")),
        ] }),
        json!({ "title": { "text": "Top products" }, "totals": { "show": false }, "background": outlined }),
        json!({
            "sort": { "role": "columns", "index": 2, "descending": true },
            "filters": [{
                "id": stable_id(&format!("filter/{OVERVIEW}/top products")),
                "field": product,
                "filter": { "kind": "topN", "count": 6, "by": measure("Total Sales", None) },
            }],
        }),
    ));
    Page {
        id: stable_id(&format!("page/{OVERVIEW}")),
        settings: PageSettings::named(OVERVIEW),
        visuals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use charted_dax::format::{FormatValue, format_value};

    #[test]
    fn a_change_that_rounds_to_nothing_has_no_sign() {
        let mut signed = 0;
        for table in model(For::Sample).tables {
            for m in table.measures {
                let Some(format) = m.format_string.filter(|f| f.starts_with('+')) else {
                    continue;
                };
                signed += 1;
                for x in [0.0, 0.0004, -0.0004] {
                    let text = format_value(FormatValue::Number(x), &format, "").unwrap();
                    let unit = if format.contains("pts") { " pts" } else { "%" };
                    assert_eq!(text, format!("0.0{unit}"), "{}: {x}", m.name);
                }
            }
        }
        assert_eq!(signed, 4);
    }
}
