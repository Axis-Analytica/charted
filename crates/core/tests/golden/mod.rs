//! The DAX golden fixture, its measures and visual shapes, shared by the golden
//! tests (dax_golden.rs) and the Power BI conformance harness (conformance.rs).
#![allow(dead_code)]

use arrow_ipc::reader::StreamReader;
use charted_compiler::interp::{Data, TableData, Value};
use charted_compiler::visual::{QueryFilter, VisualQuery};
use charted_engine::{Database, DbOptions, sql};
use charted_model::*;
use std::collections::HashMap;

/// (name, table, column type, values) for each column of each table.
pub struct Fixture {
    pub model: Model,
    pub db: Database,
    pub data: Data,
}

pub fn col(table: &str, name: &str, ty: DataType) -> Column {
    Column {
        id: format!("{table}.{name}"),
        name: name.into(),
        data_type: ty,
        kind: ColumnKind::Data {
            source_column: name.into(),
        },
        description: None,
        format_string: None,
        summarize_by: Summarize::Default,
        data_category: None,
        sort_by: None,
        display_folder: None,
        hidden: false,
        is_key: false,
        extras: Default::default(),
    }
}

pub fn rel(id: &str, from: (&str, &str), to: (&str, &str), active: bool) -> Relationship {
    Relationship {
        id: id.into(),
        from_table: from.0.into(),
        from_column: format!("{}.{}", from.0, from.1),
        to_table: to.0.into(),
        to_column: format!("{}.{}", to.0, to.1),
        from_cardinality: Cardinality::Many,
        to_cardinality: Cardinality::One,
        cross_filter: CrossFilter::Single,
        active,
        extras: Default::default(),
    }
}

/// A table's name, its columns (name, type) and its rows.
pub type FixtureTable = (String, Vec<(String, DataType)>, Vec<Vec<Value>>);

pub fn n(x: f64) -> Value {
    Value::Num(x)
}
pub fn t(s: &str) -> Value {
    Value::Text(s.into())
}

/// Loads tables into a database, with a model of them (without relationships) and the
/// rows the interpreter reads.
pub fn load(tables: &[FixtureTable]) -> (Model, Database, Data) {
    let db = Database::open(None, &DbOptions::default()).unwrap();
    let mut model = Model {
        name: "golden".into(),
        ..Default::default()
    };
    let mut data = Data {
        tables: HashMap::new(),
    };
    for (name, cols, rows) in tables {
        let ty = |d: &DataType| match d {
            DataType::Int64 => "BIGINT",
            DataType::Double => "DOUBLE",
            DataType::Date => "DATE",
            DataType::DateTime => "TIMESTAMP",
            _ => "VARCHAR",
        };
        let defs: Vec<String> = cols
            .iter()
            .map(|(c, d)| format!("{} {}", sql::ident(c), ty(d)))
            .collect();
        db.execute(&format!(
            "CREATE TABLE {} ({})",
            sql::ident(&name.to_lowercase()),
            defs.join(", ")
        ))
        .unwrap();
        for r in rows {
            let vals: Vec<String> = r
                .iter()
                .map(|v| match v {
                    Value::Blank => "NULL".into(),
                    Value::Num(x) => format!("{x}"),
                    Value::Int(n) => n.to_string(),
                    Value::Text(s) => sql::string(s),
                    Value::Bool(b) => b.to_string(),
                })
                .collect();
            db.execute(&format!(
                "INSERT INTO {} VALUES ({})",
                sql::ident(&name.to_lowercase()),
                vals.join(", ")
            ))
            .unwrap();
        }
        let columns: Vec<Column> = cols.iter().map(|(c, d)| col(name, c, *d)).collect();
        data.tables.insert(
            name.clone(),
            TableData {
                columns: columns.iter().map(|c| c.id.clone()).collect(),
                rows: rows.clone(),
            },
        );
        model.tables.push(Table {
            id: name.clone(),
            name: name.clone(),
            description: None,
            source: name.to_lowercase(),
            columns,
            measures: vec![],
            hidden: false,
            hierarchies: Vec::new(),
            is_date_table: name == "Date",
            calculation_group: None,
            calculated: None,
            extras: Default::default(),
        });
    }
    (model, db, data)
}

/// A small, irregular star: blanks, a sale of an unknown product, months without sales,
/// an inactive ship-date relationship and a second fact table (targets).
pub fn fixture() -> Fixture {
    // NOW and TODAY read a fixed moment (after the data), the same in both engines.
    charted_compiler::clock::fix("2026-01-15 10:30:00");
    let mut tables: Vec<FixtureTable> = Vec::new();
    let products = [
        (1, "Tent", "Camping", "Green", 300.0),
        (2, "Stove", "Camping", "Black", 120.0),
        (3, "Lamp", "Camping", "Green", 40.0),
        (4, "Boots", "Footwear", "Brown", 150.0),
        (5, "Sandals", "Footwear", "Black", 60.0),
        (6, "Jacket", "Apparel", "Red", 200.0),
        (7, "Cap", "Apparel", "", 25.0),
        (8, "Scarf", "Apparel", "Red", 30.0),
    ];
    tables.push((
        "Product".into(),
        vec![
            ("ProductKey".into(), DataType::Int64),
            ("Product".into(), DataType::String),
            ("Category".into(), DataType::String),
            ("Color".into(), DataType::String),
            ("ListPrice".into(), DataType::Double),
        ],
        products
            .iter()
            .map(|p| {
                vec![
                    n(p.0 as f64),
                    t(p.1),
                    t(p.2),
                    if p.3.is_empty() { Value::Blank } else { t(p.3) },
                    n(p.4),
                ]
            })
            .collect(),
    ));
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut dates = Vec::new();
    // Each month's last day: time intelligence keeps whole months whole.
    let last_day = |y: i32, m: i32| match m {
        2 if y % 4 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    for y in [2024, 2025] {
        for m in 1..=12 {
            dates.push(vec![
                t(&format!("{y}-{m:02}-{:02}", last_day(y, m))),
                n((y * 100 + m) as f64),
                n(y as f64),
                n(m as f64),
                t(months[(m - 1) as usize]),
                n(((m - 1) / 3 + 1) as f64),
            ]);
        }
    }
    tables.push((
        "Date".into(),
        vec![
            ("Date".into(), DataType::Date),
            ("DateKey".into(), DataType::Int64),
            ("Year".into(), DataType::Int64),
            ("MonthNumber".into(), DataType::Int64),
            ("MonthName".into(), DataType::String),
            ("Quarter".into(), DataType::Int64),
        ],
        dates,
    ));
    tables.push((
        "Store".into(),
        vec![
            ("StoreKey".into(), DataType::Int64),
            ("Region".into(), DataType::String),
            ("Channel".into(), DataType::String),
        ],
        vec![
            vec![n(1.0), t("North"), t("Store")],
            vec![n(2.0), t("South"), t("Store")],
            vec![n(3.0), t("Online"), t("Web")],
        ],
    ));
    // Deterministic, irregular sales.
    let mut sales = Vec::new();
    let mut x: u64 = 7;
    let mut next = |m: u64| {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (x >> 33) % m
    };
    for i in 0..90 {
        let y = if i % 3 == 0 { 2024 } else { 2025 };
        let m = 1 + next(10); // no sales in November and December
        let pk = if i == 17 { 99 } else { 1 + next(8) };
        let qty = 1 + next(5);
        let price = [300.0, 120.0, 40.0, 150.0, 60.0, 200.0, 25.0, 30.0][(pk as usize - 1).min(7)]
            * (0.8 + 0.1 * next(3) as f64);
        let amount = if i % 11 == 5 {
            Value::Blank
        } else {
            n((qty as f64 * price * 100.0).round() / 100.0)
        };
        let ship_m = (m + next(2)).min(12);
        // When the order was placed: a time of day, some blank.
        let at = if i % 13 == 4 {
            Value::Blank
        } else {
            t(&format!(
                "{y}-{m:02}-{:02} {:02}:{:02}:00",
                1 + (i * 7) % 28,
                (i * 5) % 24,
                (i * 13) % 60
            ))
        };
        sales.push(vec![
            n(i as f64 + 1.0),
            n(pk as f64),
            n((y * 100 + m) as f64),
            n((y * 100 + ship_m) as f64),
            n(1.0 + next(3) as f64),
            n(qty as f64),
            n(price),
            amount,
            at,
        ]);
    }
    tables.push((
        "Sales".into(),
        vec![
            ("OrderId".into(), DataType::Int64),
            ("ProductKey".into(), DataType::Int64),
            ("OrderDateKey".into(), DataType::Int64),
            ("ShipDateKey".into(), DataType::Int64),
            ("StoreKey".into(), DataType::Int64),
            ("Qty".into(), DataType::Int64),
            ("Price".into(), DataType::Double),
            ("Amount".into(), DataType::Double),
            ("OrderedAt".into(), DataType::DateTime),
        ],
        sales,
    ));
    let mut targets = Vec::new();
    for y in [2024, 2025] {
        for m in 1..=12 {
            for s in 1..=3 {
                if (m + s) % 4 != 0 {
                    targets.push(vec![
                        n((y * 100 + m) as f64),
                        n(s as f64),
                        n((1000 + 100 * s + 10 * m) as f64),
                    ]);
                }
                // A duplicate row (Targets has no key): iterators must keep both.
                if y == 2025 && m == 2 && s == 1 {
                    targets.push(vec![n(202502.0), n(1.0), n(1210.0)]);
                }
            }
        }
    }
    tables.push((
        "Targets".into(),
        vec![
            ("DateKey".into(), DataType::Int64),
            ("StoreKey".into(), DataType::Int64),
            ("Target".into(), DataType::Double),
        ],
        targets,
    ));

    // A parent-child hierarchy (PATH): two trees, and a row whose parent isn't a row.
    tables.push((
        "Account".into(),
        vec![
            ("AccountKey".into(), DataType::Int64),
            ("ParentKey".into(), DataType::Int64),
            ("Name".into(), DataType::String),
        ],
        vec![
            vec![n(1.0), Value::Blank, t("Revenue")],
            vec![n(2.0), n(1.0), t("Sales")],
            vec![n(3.0), n(2.0), t("Retail")],
            vec![n(4.0), n(2.0), t("Online")],
            vec![n(5.0), Value::Blank, t("Costs")],
            vec![n(6.0), n(5.0), t("Staff")],
            vec![n(7.0), n(9.0), t("Orphan")],
        ],
    ));

    let (mut model, db, data) = load(&tables);
    let t = model.table_mut("Date").unwrap();
    t.column_mut("Date.MonthName").unwrap().sort_by = Some("Date.MonthNumber".into());
    model
        .table_mut("Product")
        .unwrap()
        .column_mut("Product.ProductKey")
        .unwrap()
        .is_key = true;
    model.relationships = vec![
        rel(
            "r-product",
            ("Sales", "ProductKey"),
            ("Product", "ProductKey"),
            true,
        ),
        rel(
            "r-order",
            ("Sales", "OrderDateKey"),
            ("Date", "DateKey"),
            true,
        ),
        rel(
            "r-ship",
            ("Sales", "ShipDateKey"),
            ("Date", "DateKey"),
            false,
        ),
        rel(
            "r-store",
            ("Sales", "StoreKey"),
            ("Store", "StoreKey"),
            true,
        ),
        rel("r-tdate", ("Targets", "DateKey"), ("Date", "DateKey"), true),
        rel(
            "r-tstore",
            ("Targets", "StoreKey"),
            ("Store", "StoreKey"),
            true,
        ),
    ];
    let sales = model.table_mut("Sales").unwrap();
    for (name, expr) in MEASURES {
        sales.measures.push(Measure {
            id: format!("m:{name}"),
            name: name.to_string(),
            expression: expr.to_string(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    Fixture { model, db, data }
}

/// The golden measures. Earlier ones are referenced by later ones.
pub const MEASURES: &[(&str, &str)] = &[
    // Aggregates
    ("Sales Amount", "SUM ( Sales[Amount] )"),
    ("Quantity", "SUM ( Sales[Qty] )"),
    ("Orders", "COUNTROWS ( Sales )"),
    ("Avg Price", "AVERAGE ( Sales[Price] )"),
    ("Min Price", "MIN ( Sales[Price] )"),
    ("Max Price", "MAX ( Sales[Price] )"),
    ("Products Sold", "DISTINCTCOUNT ( Sales[ProductKey] )"),
    ("Amounts", "COUNT ( Sales[Amount] )"),
    ("Missing Amounts", "COUNTBLANK ( Sales[Amount] )"),
    ("Target", "SUM ( Targets[Target] )"),
    ("Product Count", "COUNTROWS ( Product )"),
    ("Colors", "DISTINCTCOUNT ( Product[Color] )"),
    ("Max List Price", "MAX ( Product[ListPrice] )"),
    // Arithmetic and blanks
    ("Gap", "[Sales Amount] - [Target]"),
    ("Price Per Unit", "DIVIDE ( [Sales Amount], [Quantity] )"),
    ("Vs Target", "DIVIDE ( [Sales Amount], [Target], 0 )"),
    ("Double Qty", "[Quantity] * 2"),
    ("Neg Qty", "-[Quantity]"),
    ("Qty Squared", "[Quantity] ^ 2"),
    ("Rounded PPU", "ROUND ( [Price Per Unit], 1 )"),
    ("Abs Gap", "ABS ( [Gap] )"),
    ("Sales Or Target", "COALESCE ( [Sales Amount], [Target] )"),
    ("Plus Blank", "[Sales Amount] + BLANK ()"),
    ("Big", "IF ( [Quantity] > 10, \"High\", \"Low\" )"),
    ("Big Or Blank", "IF ( [Quantity] > 10, [Quantity] )"),
    (
        "Tier",
        "SWITCH ( TRUE (), [Quantity] >= 20, \"A\", [Quantity] >= 8, \"B\", \"C\" )",
    ),
    ("Has Missing", "IF ( ISBLANK ( [Missing Amounts] ), 0, 1 )"),
    (
        "And Or",
        "IF ( [Quantity] > 5 && NOT ( [Orders] < 2 ) || [Quantity] = 1, 1, 0 )",
    ),
    (
        "In List",
        "IF ( [Orders] IN { 1, 2, 3 }, \"few\", \"many\" )",
    ),
    (
        "Var Ratio",
        "VAR s = [Sales Amount] VAR q = [Quantity] RETURN DIVIDE ( s, q ) * 100",
    ),
    // Row iterators
    ("Line Total", "SUMX ( Sales, Sales[Qty] * Sales[Price] )"),
    ("Avg Line", "AVERAGEX ( Sales, Sales[Qty] * Sales[Price] )"),
    ("Max Line", "MAXX ( Sales, Sales[Qty] * Sales[Price] )"),
    (
        "List Value",
        "SUMX ( Sales, Sales[Qty] * RELATED ( Product[ListPrice] ) )",
    ),
    ("Discount", "[List Value] - [Line Total]"),
    (
        "Big Lines",
        "COUNTROWS ( FILTER ( Sales, Sales[Qty] >= 4 ) )",
    ),
    (
        "Green Qty",
        "SUMX ( FILTER ( Sales, RELATED ( Product[Color] ) = \"Green\" ), Sales[Qty] )",
    ),
    ("Counted Lines", "COUNTX ( Sales, Sales[Amount] )"),
    // Context transition
    (
        "Avg Per Category",
        "AVERAGEX ( VALUES ( Product[Category] ), [Sales Amount] )",
    ),
    (
        "Best Product",
        "MAXX ( VALUES ( Product[Product] ), [Quantity] )",
    ),
    (
        "Months With Sales",
        "COUNTROWS ( FILTER ( VALUES ( Date[MonthNumber] ), [Orders] > 0 ) )",
    ),
    (
        "Sum Of Max",
        "SUMX ( VALUES ( Store[Region] ), [Max Price] )",
    ),
    ("Per Product", "SUMX ( Product, [Quantity] )"),
    // Iterated rows: every column readable, duplicate rows kept, the whole row
    // transitioned, outer rows referenced from inner iterators.
    (
        "Listed Qty Value",
        "SUMX ( Product, Product[ListPrice] * [Quantity] )",
    ),
    ("Per Target Row", "SUMX ( Targets, [Orders] )"),
    // Division by zero is IEEE in Power BI: Infinity, NaN; blank only over a blank.
    ("Qty Over Zero", "[Quantity] / 0"),
    ("Zero Over Zero", "( [Quantity] - [Quantity] ) / 0"),
    ("Over Blank", "-[Quantity] / BLANK ()"),
    (
        "Infinite Texts",
        "\"\" & [Quantity] / 0 & \"|\" & -[Quantity] / 0 & \"|\" & ( [Quantity] - [Quantity] ) / 0",
    ),
    // TREATAS as a filter: values found in a table, a list, two columns at once.
    (
        "Targets On Order Months",
        "CALCULATE ( SUM ( Targets[Target] ), TREATAS ( VALUES ( Sales[OrderDateKey] ), Targets[DateKey] ) )",
    ),
    (
        "Qty Red Green",
        "CALCULATE ( [Quantity], TREATAS ( { \"Red\", \"Green\", \"Purple\" }, Product[Color] ) )",
    ),
    (
        "Targets On Order Stores",
        "CALCULATE ( SUM ( Targets[Target] ), TREATAS ( ALL ( Sales[OrderDateKey], Sales[StoreKey] ), Targets[DateKey], Targets[StoreKey] ) )",
    ),
    // Text to number and parent-child path text.
    (
        "Value Of Text",
        "VALUE ( \" 1,234 \" ) + VALUE ( \"$5\" ) + VALUE ( \"2024-01-02\" ) + [Quantity]",
    ),
    (
        "Path Pieces",
        "PATHITEM ( \"4|5|6\", MAX ( Store[StoreKey] ) ) & \"/\" & PATHITEMREVERSE ( \"4|5|6\", MIN ( Store[StoreKey] ), INTEGER ) & \"/\" & PATHLENGTH ( \"4|5|6\" ) & \"/\" & PATHCONTAINS ( \"4|5|6\", MAX ( Store[StoreKey] ) + 3 )",
    ),
    ("Target Rows", "SUMX ( Targets, [Orders] * 0 + 1 )"),
    // Date/time arithmetic: a number of days added to a date gives a date/time.
    ("Last Order Plus", "MAX ( Sales[OrderedAt] ) + 180.25"),
    ("Month End Minus", "MAX ( 'Date'[Date] ) - 1.5"),
    (
        "Orders Late In Month",
        "COUNTROWS ( FILTER ( Sales, Sales[OrderedAt] >= RELATED ( 'Date'[Date] ) - 10.5 ) )",
    ),
    (
        "Days Spanned",
        "INT ( MAX ( Sales[OrderedAt] ) - MIN ( Sales[OrderedAt] ) )",
    ),
    ("Date Serial", "MAX ( 'Date'[Date] ) * 1"),
    (
        "Before Serial",
        "COUNTROWS ( FILTER ( Sales, Sales[OrderedAt] < 45500 ) )",
    ),
    (
        "Hours Since Order",
        "( NOW () - MAX ( Sales[OrderedAt] ) ) * 24",
    ),
    ("Days To Today", "UTCTODAY () - MAX ( 'Date'[Date] )"),
    ("A Week From Now", "UTCNOW () + 7"),
    // Statistical aggregates (M11.5)
    ("Median Qty", "MEDIAN ( Sales[Qty] )"),
    (
        "Median Line",
        "MEDIANX ( Sales, Sales[Qty] * Sales[Price] )",
    ),
    ("P90 Price", "PERCENTILE.INC ( Sales[Price], 0.9 )"),
    ("P50 Exc Qty", "PERCENTILE.EXC ( Sales[Qty], 0.5 )"),
    (
        "P75 Product Qty",
        "PERCENTILEX.INC ( VALUES ( Product[Product] ), [Quantity], 0.75 )",
    ),
    (
        "P Var K",
        "VAR k = 0.3 RETURN PERCENTILEX.EXC ( Sales, Sales[Qty] * 2, k + 0.2 )",
    ),
    ("Stdev Qty", "STDEV.S ( Sales[Qty] )"),
    ("Stdev P Price", "STDEV.P ( Sales[Price] )"),
    ("Var Qty", "VAR.S ( Sales[Qty] )"),
    ("Var P Line", "VARX.P ( Sales, Sales[Qty] * Sales[Price] )"),
    (
        "Stdev Product Qty",
        "STDEVX.S ( VALUES ( Product[Product] ), [Quantity] )",
    ),
    (
        "Product Of Orders",
        "PRODUCTX ( VALUES ( Product[Category] ), [Orders] )",
    ),
    ("Geomean Price", "GEOMEAN ( Product[ListPrice] )"),
    ("Geomean Qty", "GEOMEANX ( Sales, Sales[Qty] )"),
    ("Order Times", "DISTINCTCOUNTNOBLANK ( Sales[OrderedAt] )"),
    ("Order Times All", "DISTINCTCOUNT ( Sales[OrderedAt] )"),
    (
        "Approx Products",
        "APPROXIMATEDISTINCTCOUNT ( Sales[ProductKey] )",
    ),
    ("Avg A Qty", "AVERAGEA ( Sales[Qty] )"),
    ("Min A Price", "MINA ( Sales[Price] )"),
    ("Max A Price", "MAXA ( Sales[Price] )"),
    ("Timed Orders", "COUNTAX ( Sales, Sales[OrderedAt] )"),
    // Math (M11.6 batch 1)
    ("Ceiling Amount", "CEILING ( [Sales Amount] / 7, 5 )"),
    ("Floor Neg", "FLOOR ( -[Quantity] / 3, -2 )"),
    (
        "Iso Ceiling",
        "ISO.CEILING ( -[Quantity] / 4, 3 ) + ISO.CEILING ( [Quantity] / 4, -3 )",
    ),
    ("Round Up Avg", "ROUNDUP ( [Avg Line], 1 )"),
    ("Round Down Avg", "ROUNDDOWN ( [Avg Line], -1 )"),
    (
        "Trunc Avg",
        "TRUNC ( [Avg Line] ) + TRUNC ( -[Avg Line], 2 )",
    ),
    ("MRound Qty", "MROUND ( [Quantity], 4 )"),
    (
        "Even Odd",
        "EVEN ( [Quantity] / 3 ) + ODD ( -[Quantity] / 3 )",
    ),
    ("Sqrt Qty", "SQRT ( [Quantity] ) + SQRTPI ( [Orders] )"),
    (
        "Power Qty",
        "POWER ( [Quantity], 0.5 ) + POWER ( 2, [Orders] / 10 )",
    ),
    ("Exp Ln", "LN ( [Sales Amount] ) + EXP ( [Quantity] / 100 )"),
    (
        "Logs",
        "LOG ( [Sales Amount], 2 ) + LOG ( [Sales Amount] ) + LOG10 ( [Quantity] )",
    ),
    ("Sign Qty", "SIGN ( [Quantity] - 30 )"),
    ("Quotient Amount", "QUOTIENT ( [Sales Amount], 7 )"),
    ("Fact Orders", "FACT ( MOD ( [Orders], 12 ) )"),
    ("Gcd Lcm", "GCD ( [Quantity], 12 ) + LCM ( [Orders], 4 )"),
    ("Angles", "DEGREES ( [Quantity] ) + RADIANS ( [Orders] )"),
    (
        "Trig",
        "SIN ( [Quantity] ) + COS ( [Orders] ) + TAN ( [Quantity] / 100 ) + COT ( [Orders] )",
    ),
    (
        "Arcs",
        "ASIN ( DIVIDE ( [Orders], [Orders] + 1 ) ) + ACOS ( DIVIDE ( 1, [Orders] ) ) + ATAN ( [Quantity] ) + ACOT ( [Orders] )",
    ),
    (
        "Hyperbolic",
        "SINH ( [Quantity] / 50 ) + COSH ( [Orders] / 50 ) + TANH ( [Quantity] / 50 ) + COTH ( [Orders] / 50 )",
    ),
    (
        "Inverse Hyperbolic",
        "ASINH ( [Quantity] ) + ACOSH ( [Orders] ) + ATANH ( DIVIDE ( [Orders], [Orders] + 1 ) ) + ACOTH ( [Orders] + 1 )",
    ),
    ("Currency Avg", "CURRENCY ( [Avg Line] / 7 )"),
    ("Rand Check", "IF ( RAND () < 1, 1 ) + RANDBETWEEN ( 3, 3 )"),
    // MINX and MAXX over a NaN.
    (
        "Min With NaN",
        "MINX ( VALUES ( Store[Region] ), IF ( Store[Region] = \"North\", 0 / 0, 5 ) )",
    ),
    (
        "Max With NaN",
        "MAXX ( VALUES ( Store[Region] ), IF ( Store[Region] = \"North\", 0 / 0, 5 ) )",
    ),
    (
        "Math Of Blank",
        "\"ceil:\" & ROUND ( CEILING ( BLANK (), 2 ), 6 ) & \" \" & \"floor:\" & ROUND ( FLOOR ( BLANK (), 2 ), 6 ) & \" \" & \"iso:\" & ROUND ( ISO.CEILING ( BLANK () ), 6 ) & \" \" & \"up:\" & ROUND ( ROUNDUP ( BLANK (), 1 ), 6 ) & \" \" & \"down:\" & ROUND ( ROUNDDOWN ( BLANK (), 1 ), 6 ) & \" \" & \"trunc:\" & ROUND ( TRUNC ( BLANK () ), 6 ) & \" \" & \"mround:\" & ROUND ( MROUND ( BLANK (), 3 ), 6 ) & \" \" & \"even:\" & ROUND ( EVEN ( BLANK () ), 6 ) & \" \" & \"odd:\" & ROUND ( ODD ( BLANK () ), 6 ) & \" \" & \"sqrt:\" & ROUND ( SQRT ( BLANK () ), 6 ) & \" \" & \"sqrtpi:\" & ROUND ( SQRTPI ( BLANK () ), 6 ) & \" \" & \"pow:\" & ROUND ( POWER ( BLANK (), 2 ), 6 ) & \" \" & \"exp:\" & ROUND ( EXP ( BLANK () ), 6 ) & \" \" & \"sign:\" & ROUND ( SIGN ( BLANK () ), 6 ) & \" \" & \"quot:\" & ROUND ( QUOTIENT ( BLANK (), 2 ), 6 ) & \" \" & \"fact:\" & ROUND ( FACT ( BLANK () ), 6 ) & \" \" & \"gcd:\" & ROUND ( GCD ( BLANK (), 4 ), 6 ) & \" \" & \"lcm:\" & ROUND ( LCM ( BLANK (), 4 ), 6 ) & \" \" & \"deg:\" & ROUND ( DEGREES ( BLANK () ), 6 ) & \" \" & \"rad:\" & ROUND ( RADIANS ( BLANK () ), 6 ) & \" \" & \"sin:\" & ROUND ( SIN ( BLANK () ), 6 ) & \" \" & \"cos:\" & ROUND ( COS ( BLANK () ), 6 ) & \" \" & \"tan:\" & ROUND ( TAN ( BLANK () ), 6 ) & \" \" & \"asin:\" & ROUND ( ASIN ( BLANK () ), 6 ) & \" \" & \"acos:\" & ROUND ( ACOS ( BLANK () ), 6 ) & \" \" & \"atan:\" & ROUND ( ATAN ( BLANK () ), 6 ) & \" \" & \"acot:\" & ROUND ( ACOT ( BLANK () ), 6 ) & \" \" & \"sinh:\" & ROUND ( SINH ( BLANK () ), 6 ) & \" \" & \"cosh:\" & ROUND ( COSH ( BLANK () ), 6 ) & \" \" & \"tanh:\" & ROUND ( TANH ( BLANK () ), 6 ) & \" \" & \"asinh:\" & ROUND ( ASINH ( BLANK () ), 6 ) & \" \" & \"atanh:\" & ROUND ( ATANH ( BLANK () ), 6 ) & \" \" & \"cur:\" & ROUND ( CURRENCY ( BLANK () ), 6 ) & \" \"",
    ),
    (
        "Math Blank Second",
        "\"ceil:\" & ROUND ( CEILING ( 2.5, BLANK () ), 6 ) & \" \" & \"floor0:\" & ROUND ( ROUNDUP ( 2.15, BLANK () ), 6 ) & \" \" & \"pow:\" & ROUND ( POWER ( 2, BLANK () ), 6 ) & \" \" & \"mround:\" & ROUND ( MROUND ( 7, BLANK () ), 6 ) & \" \" & \"gcd:\" & ROUND ( GCD ( 12, BLANK () ), 6 ) & \" \" & \"lcm:\" & ROUND ( LCM ( 12, BLANK () ), 6 ) & \" \" & \"iso:\" & ROUND ( ISO.CEILING ( 2.5, BLANK () ), 6 ) & \" \" & \"trunc:\" & ROUND ( TRUNC ( 2.567, BLANK () ), 6 ) & \" \"",
    ),
    (
        "Math Signs",
        "\"c1:\" & ROUND ( CEILING ( -5, 2 ), 6 ) & \" \" & \"f1:\" & ROUND ( FLOOR ( -5, 2 ), 6 ) & \" \" & \"c2:\" & ROUND ( CEILING ( -5, -2 ), 6 ) & \" \" & \"f2:\" & ROUND ( FLOOR ( -5, -2 ), 6 ) & \" \" & \"c3:\" & ROUND ( CEILING ( 4.2, 0.1 ), 6 ) & \" \" & \"f3:\" & ROUND ( FLOOR ( 4.2, 0.1 ), 6 ) & \" \" & \"iso:\" & ROUND ( ISO.CEILING ( -4.5, -2 ), 6 ) & \" \" & \"odd0:\" & ROUND ( ODD ( 0 ), 6 ) & \" \" & \"even:\" & ROUND ( EVEN ( -0.5 ), 6 ) & \" \" & \"odd:\" & ROUND ( ODD ( -1.5 ), 6 ) & \" \" & \"mr:\" & ROUND ( MROUND ( 1.3, 0.2 ), 6 ) & \" \" & \"mr2:\" & ROUND ( MROUND ( -7, -3 ), 6 ) & \" \" & \"ru:\" & ROUND ( ROUNDUP ( 3.2, 1 ), 6 ) & \" \" & \"rd:\" & ROUND ( ROUNDDOWN ( -3.14159, 3 ), 6 ) & \" \" & \"ru2:\" & ROUND ( ROUNDUP ( 1234.5, -2 ), 6 ) & \" \" & \"tr:\" & ROUND ( TRUNC ( -8.9 ), 6 ) & \" \" & \"q:\" & ROUND ( QUOTIENT ( -7, 2 ), 6 ) & \" \" & \"fact:\" & ROUND ( FACT ( 5.9 ), 6 ) & \" \" & \"gcd:\" & ROUND ( GCD ( 24.9, 36 ), 6 ) & \" \" & \"lcm:\" & ROUND ( LCM ( 0, 5 ), 6 ) & \" \" & \"cur:\" & ROUND ( CURRENCY ( 1.23456 ), 6 ) & \" \" & \"pow:\" & ROUND ( POWER ( -8, 1 / 3 ), 6 ) & \" \" & \"log:\" & ROUND ( LOG ( 8, 2 ), 6 ) & \" \" & \"true:\" & ROUND ( SQRT ( TRUE () ), 6 ) & \" \" & \"sinhbig:\" & ROUND ( TANH ( 30 ), 6 ) & \" \"",
    ),
    ("Math Edge 1", "SQRT ( -1 )"),
    ("Math Edge 2", "LN ( 0 )"),
    ("Math Edge 3", "LN ( BLANK () )"),
    ("Math Edge 4", "LOG ( BLANK () )"),
    ("Math Edge 5", "LOG ( 100, BLANK () )"),
    ("Math Edge 6", "LOG ( 10, 1 )"),
    ("Math Edge 7", "LOG10 ( BLANK () )"),
    ("Math Edge 8", "FACT ( -1 )"),
    ("Math Edge 9", "FACT ( 171 )"),
    ("Math Edge 10", "ASIN ( 2 )"),
    ("Math Edge 11", "MROUND ( 5, -2 )"),
    ("Math Edge 12", "CEILING ( 5, -1 )"),
    ("Math Edge 13", "FLOOR ( 5, 0 )"),
    ("Math Edge 14", "FLOOR ( 2.5, BLANK () )"),
    ("Math Edge 15", "QUOTIENT ( 1, 0 )"),
    ("Math Edge 16", "QUOTIENT ( 7, BLANK () )"),
    ("Math Edge 17", "COT ( 0 )"),
    ("Math Edge 18", "COT ( BLANK () )"),
    ("Math Edge 19", "COTH ( BLANK () )"),
    ("Math Edge 20", "GCD ( -1, 2 )"),
    ("Math Edge 21", "ACOSH ( 0.5 )"),
    ("Math Edge 22", "ACOSH ( BLANK () )"),
    ("Math Edge 23", "ATANH ( 1 )"),
    ("Math Edge 24", "ACOTH ( BLANK () )"),
    ("Math Edge 25", "POWER ( 0, -1 )"),
    ("Math Edge 26", "SQRTPI ( -1 )"),
    // Text (M11.6 batch 2)
    (
        "Find Category",
        "FIND ( \"p\", SELECTEDVALUE ( Product[Category] ) & \"\", 1, 0 )",
    ),
    (
        "Search Product",
        "SEARCH ( \"t*n\", SELECTEDVALUE ( Product[Product] ) & \"\", 1, -1 )",
    ),
    (
        "Search Dynamic",
        "SEARCH ( LEFT ( SELECTEDVALUE ( Product[Color] ), 2 ), \"the red, green or black\", 1, BLANK () )",
    ),
    ("Fixed Amount", "FIXED ( [Sales Amount] / 3, 1 )"),
    ("Rept Bar", "REPT ( \"|\", [Orders] / 5 )"),
    (
        "Combined",
        "COMBINEVALUES ( \" / \", SELECTEDVALUE ( Product[Category] ), [Orders] )",
    ),
    (
        "Text Probes",
        "\"f1:\" & FIND ( \"b\", \"abcb\" ) & \" \" & \"f2:\" & FIND ( \"b\", \"abcb\", 3 ) & \" \" & \"f3:\" & FIND ( \"B\", \"abc\", 1, -1 ) & \" \" & \"f4:\" & FIND ( \"x\", \"abc\", 1, BLANK () ) & \" \" & \"f5:\" & FIND ( \"\", \"abc\" ) & \" \" & \"f6:\" & FIND ( \"c\", \"abc\", 4, 0 ) & \" \" & \"s1:\" & SEARCH ( \"B\", \"abc\" ) & \" \" & \"s2:\" & SEARCH ( \"b?d\", \"xabcd\" ) & \" \" & \"s3:\" & SEARCH ( \"a*c\", \"xxabbbc\" ) & \" \" & \"s4:\" & SEARCH ( \"~*\", \"a*b\" ) & \" \" & \"s5:\" & SEARCH ( \"~?\", \"a?b\" ) & \" \" & \"s6:\" & SEARCH ( \".\", \"a.b\" ) & \" \" & \"s7:\" & SEARCH ( \"*\", \"abc\" ) & \" \" & \"s8:\" & SEARCH ( \"(\", \"a(b\" ) & \" \" & \"c1:\" & CONTAINSSTRING ( \"Hello\", \"ELL\" ) & \" \" & \"c2:\" & CONTAINSSTRING ( \"Hello\", \"h*o\" ) & \" \" & \"c3:\" & CONTAINSSTRING ( BLANK (), \"\" ) & \" \" & \"x1:\" & CONTAINSSTRINGEXACT ( \"Hello\", \"ell\" ) & \" \" & \"x2:\" & CONTAINSSTRINGEXACT ( \"Hello\", \"ELL\" ) & \" \" & \"e1:\" & EXACT ( \"a\", \"A\" ) & \" \" & \"e2:\" & EXACT ( BLANK (), \"\" ) & \" \" & \"e3:\" & EXACT ( 1, \"1\" ) & \" \" & \"r1:\" & REPLACE ( \"abcdef\", 2, 3, \"X\" ) & \" \" & \"r2:\" & REPLACE ( BLANK (), 1, 0, \"x\" ) & \" \" & \"r3:\" & REPLACE ( \"abc\", 5, 2, \"Z\" ) & \" \" & \"p1:\" & REPT ( \"ab\", 2.7 ) & \" \" & \"p2:\" & REPT ( BLANK (), 2 ) & \" \" & \"p3:\" & REPT ( \"x\", BLANK () ) & \" \"",
    ),
    (
        "Text Probes 2",
        "\"x1:\" & FIXED ( 1234.567 ) & \" \" & \"x2:\" & FIXED ( 1234.567, 1, TRUE () ) & \" \" & \"x3:\" & FIXED ( -0.001, 2 ) & \" \" & \"x4:\" & FIXED ( 1234.5, -2 ) & \" \" & \"x5:\" & FIXED ( 2.5, 0 ) & \" \" & \"x6:\" & FIXED ( -1234567.891, 2 ) & \" \" & \"x7:\" & FIXED ( 0.125, 2 ) & \" \" & \"u1:\" & UNICHAR ( 65 ) & \" \" & \"u2:\" & UNICODE ( \"abc\" ) & \" \" & \"u3:\" & UNICHAR ( 8364 ) & \" \" & \"cv:\" & COMBINEVALUES ( \"-\", \"a\", BLANK (), 3 ) & \" \" & \"cv2:\" & COMBINEVALUES ( \",\", 1.5, TRUE () ) & \" \"",
    ),
    ("Text Edge 1", "UNICODE ( BLANK () )"),
    ("Text Edge 2", "UNICHAR ( BLANK () )"),
    ("Text Edge 3", "FIND ( BLANK (), \"abc\" )"),
    ("Text Edge 4", "FIXED ( BLANK () )"),
    ("Text Edge 5", "SEARCH ( BLANK (), \"abc\" )"),
    ("Text Edge 6", "FIND ( \"x\", \"abc\" )"),
    ("Text Edge 7", "FIND ( \"a\", \"abc\", 5 )"),
    ("Text Edge 8", "FIND ( \"a\", \"abc\", 0 )"),
    ("Text Edge 9", "SEARCH ( \"x\", \"abc\" )"),
    ("Text Edge 10", "REPLACE ( \"abc\", 0, 1, \"x\" )"),
    ("Text Edge 11", "REPT ( \"a\", -1 )"),
    ("Text Edge 12", "UNICHAR ( 0 )"),
    ("Text Edge 13", "UNICODE ( \"\" )"),
    ("Text Edge 14", "FIND ( \"a\", BLANK () )"),
    ("Text Edge 15", "REPLACE ( \"abc\", 1, -1, \"x\" )"),
    // Date and time (M11.6 batch 3)
    ("Order Hour", "HOUR ( MAX ( Sales[OrderedAt] ) )"),
    (
        "Order Minute Second",
        "MINUTE ( MIN ( Sales[OrderedAt] ) ) * 100 + SECOND ( MIN ( Sales[OrderedAt] ) )",
    ),
    ("Time Made", "TIME ( [Orders], 30, 15 )"),
    (
        "Week Of Last Date",
        "WEEKNUM ( MAX ( 'Date'[Date] ) ) * 100 + WEEKNUM ( MAX ( 'Date'[Date] ), 21 )",
    ),
    (
        "Year Fraction",
        "YEARFRAC ( MIN ( 'Date'[Date] ), MAX ( 'Date'[Date] ) ) + YEARFRAC ( MIN ( 'Date'[Date] ), MAX ( 'Date'[Date] ), 3 )",
    ),
    (
        "Work Days",
        "NETWORKDAYS ( MIN ( 'Date'[Date] ), MAX ( 'Date'[Date] ) )",
    ),
    (
        "Work Days Fri Sat",
        "NETWORKDAYS ( MAX ( 'Date'[Date] ), MIN ( 'Date'[Date] ), 7 )",
    ),
    (
        "Time Probes",
        "\"h:\" & ROUND ( HOUR ( DATE ( 2024, 1, 2 ) + TIME ( 12, 59, 59 ) + 0.6 / 86400 ), 6 ) & \" \" & \"m:\" & ROUND ( MINUTE ( DATE ( 2024, 1, 2 ) + TIME ( 12, 59, 59 ) + 0.6 / 86400 ), 6 ) & \" \" & \"s:\" & ROUND ( SECOND ( DATE ( 2024, 1, 2 ) + TIME ( 12, 59, 59 ) + 0.6 / 86400 ), 6 ) & \" \" & \"h2:\" & ROUND ( HOUR ( 0.75 ), 6 ) & \" \" & \"h3:\" & ROUND ( HOUR ( \"2024-01-02 06:07:08\" ), 6 ) & \" \" & \"m2:\" & ROUND ( MINUTE ( 1.5 / 24 ), 6 ) & \" \" & \"t1:\" & ROUND ( TIME ( 25, 0, 0 ) * 1, 6 ) & \" \" & \"t2:\" & ROUND ( TIME ( 1.9, 0, 0 ) * 1, 6 ) & \" \" & \"t3:\" & ROUND ( TIME ( 1, -30, 0 ) * 1, 6 ) & \" \" & \"t4:\" & ROUND ( TIME ( 0, 90, 30 ) * 1, 6 ) & \" \" & \"tv1:\" & ROUND ( TIMEVALUE ( \"15:45\" ) * 1, 6 ) & \" \" & \"tv2:\" & ROUND ( TIMEVALUE ( \"3:45 PM\" ) * 1, 6 ) & \" \" & \"tv3:\" & ROUND ( TIMEVALUE ( \"2024-01-02 06:07:08\" ) * 1, 6 ) & \" \" & \"tv4:\" & ROUND ( TIMEVALUE ( \"12:30 AM\" ) * 1, 6 ) & \" \" & \"dv1:\" & ROUND ( DATEVALUE ( \"2024-01-15\" ) * 1, 6 ) & \" \" & \"dv2:\" & ROUND ( DATEVALUE ( \"1/15/2024\" ) * 1, 6 ) & \" \" & \"dv3:\" & ROUND ( DATEVALUE ( \"2024-01-15 10:00\" ) * 1, 6 )",
    ),
    (
        "Date Probes",
        "\"w1:\" & ROUND ( WEEKNUM ( DATE ( 2024, 1, 1 ) ), 6 ) & \" \" & \"w2:\" & ROUND ( WEEKNUM ( DATE ( 2024, 1, 7 ) ), 6 ) & \" \" & \"w3:\" & ROUND ( WEEKNUM ( DATE ( 2024, 1, 7 ), 2 ), 6 ) & \" \" & \"w4:\" & ROUND ( WEEKNUM ( DATE ( 2021, 1, 1 ), 21 ), 6 ) & \" \" & \"w5:\" & ROUND ( WEEKNUM ( DATE ( 2024, 12, 31 ), 21 ), 6 ) & \" \" & \"w6:\" & ROUND ( WEEKNUM ( DATE ( 2024, 3, 15 ), 15 ), 6 ) & \" \" & \"w7:\" & ROUND ( WEEKNUM ( DATE ( 2023, 1, 1 ), 11 ), 6 ) & \" \" & \"w8:\" & ROUND ( WEEKNUM ( DATE ( 2024, 6, 30 ), 17 ), 6 ) & \" \" & \"y1:\" & ROUND ( YEARFRAC ( DATE ( 2024, 1, 31 ), DATE ( 2024, 3, 31 ) ), 6 ) & \" \" & \"y2:\" & ROUND ( YEARFRAC ( DATE ( 2024, 2, 29 ), DATE ( 2025, 2, 28 ) ), 6 ) & \" \" & \"y3:\" & ROUND ( YEARFRAC ( DATE ( 2025, 3, 31 ), DATE ( 2024, 1, 30 ) ), 6 ) & \" \" & \"y4:\" & ROUND ( YEARFRAC ( DATE ( 2024, 1, 1 ), DATE ( 2024, 7, 1 ), 2 ), 6 ) & \" \" & \"y5:\" & ROUND ( YEARFRAC ( DATE ( 2024, 1, 1 ), DATE ( 2024, 7, 1 ), 3 ), 6 ) & \" \" & \"y6:\" & ROUND ( YEARFRAC ( DATE ( 2024, 1, 31 ), DATE ( 2024, 2, 29 ), 4 ), 6 ) & \" \" & \"y7:\" & ROUND ( YEARFRAC ( DATE ( 2023, 2, 28 ), DATE ( 2023, 3, 31 ) ), 6 ) & \" \" & \"n1:\" & ROUND ( NETWORKDAYS ( DATE ( 2024, 1, 1 ), DATE ( 2024, 1, 31 ) ), 6 ) & \" \" & \"n2:\" & ROUND ( NETWORKDAYS ( DATE ( 2024, 1, 31 ), DATE ( 2024, 1, 1 ) ), 6 ) & \" \" & \"n3:\" & ROUND ( NETWORKDAYS ( DATE ( 2024, 1, 1 ), DATE ( 2024, 1, 31 ), 11 ), 6 ) & \" \" & \"n4:\" & ROUND ( NETWORKDAYS ( DATE ( 2024, 1, 1 ), DATE ( 2024, 1, 31 ), 7 ), 6 ) & \" \" & \"n5:\" & ROUND ( NETWORKDAYS ( DATE ( 2024, 1, 6 ), DATE ( 2024, 1, 7 ) ), 6 ) & \" \" & \"n6:\" & ROUND ( NETWORKDAYS ( DATE ( 2024, 1, 1 ) + 0.9, DATE ( 2024, 1, 2 ) ), 6 )",
    ),
    ("Date Edge 1", "HOUR ( BLANK () )"),
    ("Date Edge 2", "WEEKNUM ( BLANK () )"),
    ("Date Edge 3", "YEARFRAC ( BLANK (), DATE ( 1900, 6, 30 ) )"),
    (
        "Date Edge 4",
        "NETWORKDAYS ( BLANK (), DATE ( 1900, 1, 10 ) )",
    ),
    ("Date Edge 5", "DATEVALUE ( BLANK () )"),
    ("Date Edge 6", "TIMEVALUE ( BLANK () )"),
    ("Date Edge 7", "SECOND ( BLANK () )"),
    ("Date Edge 8", "WEEKNUM ( DATE ( 2024, 1, 1 ), 3 )"),
    ("Date Edge 9", "TIME ( -1, 0, 0 )"),
    ("Date Edge 10", "DATEVALUE ( \"abc\" )"),
    ("Date Edge 11", "TIMEVALUE ( \"abc\" )"),
    (
        "Date Edge 12",
        "NETWORKDAYS ( DATE ( 2024, 1, 1 ), DATE ( 2024, 1, 5 ), 9 )",
    ),
    (
        "Date Edge 13",
        "YEARFRAC ( DATE ( 2024, 1, 1 ), DATE ( 2024, 2, 1 ), 5 )",
    ),
    (
        "Date Edge 14",
        "YEARFRAC ( DATE ( 2024, 1, 1 ), DATE ( 2024, 2, 1 ), 1 )",
    ),
    ("Date Edge 15", "HOUR ( \"abc\" )"),
    // Information (M11.6 batch 4)
    (
        "Selected Is Text",
        "ISTEXT ( SELECTEDVALUE ( Product[Category] ) ) & ISNUMBER ( [Orders] ) & ISODD ( [Orders] )",
    ),
    (
        "No Big Sales",
        "ISEMPTY ( FILTER ( Sales, Sales[Qty] > 4 ) )",
    ),
    (
        "Orders Bits",
        "BITAND ( [Orders], 6 ) + BITXOR ( [Orders], 1 ) + BITLSHIFT ( [Orders], 1 )",
    ),
    (
        "Info Probes",
        "\"n1:\" & ISNUMBER ( 1 ) & \" \" & \"n2:\" & ISNUMBER ( \"1\" ) & \" \" & \"n3:\" & ISNUMBER ( BLANK () ) & \" \" & \"n4:\" & ISNUMBER ( TODAY () ) & \" \" & \"n5:\" & ISNUMBER ( TRUE () ) & \" \" & \"t1:\" & ISTEXT ( \"a\" ) & \" \" & \"t2:\" & ISTEXT ( BLANK () ) & \" \" & \"t3:\" & ISTEXT ( 1 ) & \" \" & \"t4:\" & ISTEXT ( TODAY () ) & \" \" & \"nt1:\" & ISNONTEXT ( BLANK () ) & \" \" & \"nt2:\" & ISNONTEXT ( \"\" ) & \" \" & \"nt3:\" & ISNONTEXT ( 3 ) & \" \" & \"l1:\" & ISLOGICAL ( TRUE () ) & \" \" & \"l2:\" & ISLOGICAL ( 1 ) & \" \" & \"l3:\" & ISLOGICAL ( BLANK () ) & \" \" & \"e1:\" & ISEVEN ( 4 ) & \" \" & \"e2:\" & ISEVEN ( 3.9 ) & \" \" & \"e3:\" & ISEVEN ( -3 ) & \" \" & \"e4:\" & ISEVEN ( BLANK () ) & \" \" & \"o1:\" & ISODD ( 3.9 ) & \" \" & \"o2:\" & ISODD ( -3 ) & \" \" & \"b1:\" & BITAND ( 13, 25 ) & \" \" & \"b2:\" & BITOR ( 13, 25 ) & \" \" & \"b3:\" & BITXOR ( 13, 25 ) & \" \" & \"b4:\" & BITLSHIFT ( 3, 4 ) & \" \" & \"b5:\" & BITRSHIFT ( 100, 2 ) & \" \" & \"b6:\" & BITAND ( 13.7, 25 ) & \" \" & \"b7:\" & BITLSHIFT ( 64, -2 ) & \" \" & \"b8:\" & BITAND ( -1, 6 ) & \" \" & \"b9:\" & BITOR ( BLANK (), 5 ) & \" \" & \"em1:\" & ISEMPTY ( FILTER ( Product, Product[ListPrice] > 1000000 ) ) & \" \" & \"em2:\" & ISEMPTY ( Product )",
    ),
    ("Info Edge 1", "ISEVEN ( \"a\" )"),
    ("Info Edge 2", "BITAND ( 2 ^ 50, 1 )"),
    ("Info Edge 3", "BITLSHIFT ( 1, 60 )"),
    // How blanks count: Account[ParentKey] has one, and products without sales in
    // the context have a blank [Quantity].
    ("Median Parent", "MEDIAN ( Account[ParentKey] )"),
    ("P50 Parent", "PERCENTILE.INC ( Account[ParentKey], 0.5 )"),
    (
        "P50X Parent",
        "PERCENTILEX.INC ( Account, Account[ParentKey], 0.5 )",
    ),
    ("Stdev Parent", "STDEV.S ( Account[ParentKey] )"),
    ("Avg A Parent", "AVERAGEA ( Account[ParentKey] )"),
    ("Geomean Parent", "GEOMEAN ( Account[ParentKey] )"),
    (
        "Median Product Qty",
        "MEDIANX ( VALUES ( Product[Product] ), [Quantity] )",
    ),
    (
        "Geomean Product Qty",
        "GEOMEANX ( VALUES ( Product[Product] ), [Quantity] )",
    ),
    (
        "Product Product Qty",
        "PRODUCTX ( VALUES ( Product[Product] ), [Quantity] )",
    ),
    (
        "Var Product Qty",
        "VARX.P ( VALUES ( Product[Product] ), [Quantity] )",
    ),
    ("All Products Qty", "SUMX ( ALL ( Product ), [Quantity] )"),
    (
        "Lines Per Product",
        "SUMX ( Product, COUNTROWS ( FILTER ( Sales, Sales[ProductKey] = Product[ProductKey] ) ) )",
    ),
    // ALLSELECTED as a table
    (
        "Selected Months",
        "COUNTROWS ( ALLSELECTED ( Date[MonthNumber] ) )",
    ),
    (
        "Selected Color Qty",
        "SUMX ( ALLSELECTED ( Product[Color] ), [Quantity] )",
    ),
    ("Selected Products", "COUNTROWS ( ALLSELECTED ( Product ) )"),
    (
        "Share Of Selected",
        "DIVIDE ( [Quantity], SUMX ( ALLSELECTED ( Product[Product] ), [Quantity] ) )",
    ),
    // FILTER over measures and outer values as CALCULATE filters
    (
        "Running Qty",
        "CALCULATE ( [Quantity], FILTER ( ALLSELECTED ( Date[Date] ), Date[Date] <= MAX ( Date[Date] ) ) )",
    ),
    (
        "Running Qty In Year",
        "CALCULATE ( [Quantity], FILTER ( ALLSELECTED ( Date[MonthNumber] ), Date[MonthNumber] <= MAX ( Date[MonthNumber] ) ) )",
    ),
    (
        "Running Qty All Time",
        "CALCULATE ( [Quantity], FILTER ( ALL ( Date[Date] ), Date[Date] <= MAX ( Date[Date] ) ) )",
    ),
    (
        "Busy Products Sales",
        "CALCULATE ( [Sales Amount], FILTER ( VALUES ( Product[Product] ), [Quantity] > 10 ) )",
    ),
    (
        "Busy Colors Kept",
        "CALCULATE ( [Sales Amount], KEEPFILTERS ( FILTER ( ALL ( Product[Color] ), [Quantity] > 5 ) ) )",
    ),
    (
        "Cheaper Or Equal",
        "CALCULATE ( [Quantity], FILTER ( ALL ( Product ), Product[ListPrice] <= MAX ( Product[ListPrice] ) ) )",
    ),
    // Date sets iterated, and ends computed from expressions.
    (
        "Avg Qty Last 3 Months",
        "AVERAGEX ( DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -3, MONTH ), [Quantity] )",
    ),
    (
        "Best Month YTD",
        "MAXX ( DATESYTD ( Date[Date] ), [Quantity] )",
    ),
    (
        "Months In Half Year",
        "COUNTROWS ( DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -6, MONTH ) )",
    ),
    (
        "Qty 3 Months To Last Month",
        "CALCULATE ( [Quantity], DATESINPERIOD ( Date[Date], EOMONTH ( MAX ( Date[Date] ), -1 ), -3, MONTH ) )",
    ),
    (
        "Qty Since Today",
        "CALCULATE ( [Quantity], DATESBETWEEN ( Date[Date], TODAY (), BLANK () ) )",
    ),
    (
        "Qty Until Today",
        "CALCULATE ( [Quantity], DATESBETWEEN ( Date[Date], BLANK (), TODAY () ) )",
    ),
    (
        "Qty From Mid 2024",
        "VAR mid2024 = DATE ( 2024, 6, 30 ) RETURN SUMX ( VALUES ( Store[Region] ), CALCULATE ( [Quantity], DATESBETWEEN ( Date[Date], mid2024, MAX ( Date[Date] ) ) ) )",
    ),
    // RANKX
    ("Qty Rank", "RANKX ( ALL ( Product[Product] ), [Quantity] )"),
    (
        "Qty Rank Asc Dense",
        "RANKX ( ALL ( Product[Product] ), [Quantity], , ASC, DENSE )",
    ),
    (
        "Selected Qty Rank",
        "RANKX ( ALLSELECTED ( Product[Product] ), [Quantity] )",
    ),
    (
        "Tens Rank Skip",
        "RANKX ( ALL ( Product[Product] ), ROUND ( [Quantity] / 10, 0 ) )",
    ),
    (
        "Tens Rank Dense",
        "RANKX ( ALL ( Product[Product] ), ROUND ( [Quantity] / 10, 0 ), , DESC, DENSE )",
    ),
    (
        "List Price Rank",
        "RANKX ( ALL ( Product ), Product[ListPrice], MAX ( Product[ListPrice] ) )",
    ),
    (
        "Category Rank",
        "RANKX ( ALL ( Product[Category] ), [Sales Amount] )",
    ),
    // TOPN and CONCATENATEX
    (
        "Top 3 Products Sales",
        "CALCULATE ( [Sales Amount], TOPN ( 3, ALL ( Product[Product] ), [Sales Amount] ) )",
    ),
    (
        "Top 2 Products Qty",
        "SUMX ( TOPN ( 2, VALUES ( Product[Product] ), [Quantity] ), [Quantity] )",
    ),
    (
        "Top Tens Count",
        "COUNTROWS ( TOPN ( 1, VALUES ( Product[Product] ), ROUND ( [Quantity] / 10, 0 ), DESC ) )",
    ),
    (
        "Cheapest Two",
        "SUMX ( TOPN ( 2, Product, Product[ListPrice], ASC ), Product[ListPrice] )",
    ),
    (
        "Colors List",
        "CONCATENATEX ( VALUES ( Product[Color] ), Product[Color], \", \" )",
    ),
    (
        "Products By Qty",
        "CONCATENATEX ( VALUES ( Product[Product] ), Product[Product], \", \", [Quantity], DESC )",
    ),
    (
        "Region Quantities",
        "CONCATENATEX ( VALUES ( Store[Region] ), [Quantity], \"|\" )",
    ),
    // FIRSTNONBLANK and LASTNONBLANK, whose expression has no context transition of its own
    (
        "First Category Sold",
        "FIRSTNONBLANK ( Product[Category], [Quantity] )",
    ),
    (
        "Last Product Over Ten",
        "LASTNONBLANK ( Product[Product], IF ( [Quantity] > 10, 1 ) )",
    ),
    (
        "Is First Color Red",
        "IF ( FIRSTNONBLANK ( Product[Color], 0 ) = \"Red\", 1, 0 )",
    ),
    (
        "First Product Sales",
        "CALCULATE ( [Sales Amount], FIRSTNONBLANK ( Product[Product], [Quantity] ) )",
    ),
    // KEEPFILTERS around an iterated table
    (
        "Average Per Category Kept",
        "AVERAGEX ( KEEPFILTERS ( VALUES ( Product[Category] ) ), CALCULATE ( [Sales Amount] ) )",
    ),
    (
        "All Categories Kept",
        "SUMX ( KEEPFILTERS ( ALL ( Product[Category] ) ), [Sales Amount] )",
    ),
    (
        "Big Categories Kept",
        "COUNTROWS ( FILTER ( KEEPFILTERS ( ALL ( Product[Category] ) ), [Quantity] > 10 ) )",
    ),
    // CALCULATETABLE, RELATEDTABLE, LOOKUPVALUE
    (
        "Red Sales Rows",
        "COUNTROWS ( CALCULATETABLE ( Sales, Product[Color] = \"Red\" ) )",
    ),
    (
        "Lines Via Related Table",
        "SUMX ( Product, COUNTROWS ( RELATEDTABLE ( Sales ) ) )",
    ),
    (
        "Qty Of North Products",
        "SUMX ( CALCULATETABLE ( VALUES ( Product[Product] ), Store[Region] = \"North\" ), [Quantity] )",
    ),
    (
        "Qty For North Products",
        "CALCULATE ( [Quantity], CALCULATETABLE ( VALUES ( Product[Product] ), Store[Region] = \"North\" ) )",
    ),
    (
        "Tent List Price",
        "LOOKUPVALUE ( Product[ListPrice], Product[Product], \"Tent\" )",
    ),
    (
        "Price Of Top Key",
        "LOOKUPVALUE ( Product[ListPrice], Product[ProductKey], MAX ( Sales[ProductKey] ), -1 )",
    ),
    (
        "Looked Up Value",
        "SUMX ( Sales, Sales[Qty] * LOOKUPVALUE ( Product[ListPrice], Product[ProductKey], Sales[ProductKey] ) )",
    ),
    (
        "Green Category",
        "LOOKUPVALUE ( Product[Category], Product[Color], \"Green\" )",
    ),
    // Tables with added columns
    (
        "Best Category Sales",
        "MAXX ( ADDCOLUMNS ( VALUES ( Product[Category] ), \"s\", [Sales Amount] ), [s] )",
    ),
    (
        "Busy Categories",
        "COUNTROWS ( FILTER ( ADDCOLUMNS ( VALUES ( Product[Category] ), \"q\", [Quantity] ), [q] > 50 ) )",
    ),
    (
        "Sold Colors",
        "COUNTROWS ( SUMMARIZE ( Sales, Product[Color] ) )",
    ),
    (
        "Qty Over Category Regions",
        "SUMX ( SUMMARIZE ( Sales, Product[Category], Store[Region] ), [Quantity] )",
    ),
    (
        "Selected Prices",
        "SUMX ( SELECTCOLUMNS ( Product, \"p\", Product[ListPrice] ), [p] )",
    ),
    (
        "Best Category Qty",
        "MAXX ( SUMMARIZECOLUMNS ( Product[Category], \"q\", [Quantity] ), [q] )",
    ),
    (
        "Days In Q1 2024",
        "COUNTROWS ( CALENDAR ( DATE ( 2024, 1, 1 ), DATE ( 2024, 3, 31 ) ) )",
    ),
    ("Odd Sum", "SUMX ( GENERATESERIES ( 1, 10, 2 ), [Value] )"),
    (
        "Best Category Units",
        "MAXX ( SUMMARIZE ( Sales, Product[Category], \"q\", SUM ( Sales[Qty] ) ), [q] )",
    ),
    // Table variables, MOD, WEEKDAY
    (
        "Last 3 Months Via Var",
        "VAR p = DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -3, MONTH ) RETURN CALCULATE ( [Quantity], p )",
    ),
    (
        "Var Table Twice",
        "VAR t = ADDCOLUMNS ( VALUES ( Product[Category] ), \"q\", [Quantity] ) RETURN MAXX ( t, [q] ) + COUNTROWS ( t )",
    ),
    (
        "Average 12M Via Vars",
        "VAR d = MAX ( Date[Date] ) VAR p = DATESINPERIOD ( Date[Date], d, -12, MONTH ) RETURN CALCULATE ( AVERAGEX ( VALUES ( Date[Date] ), [Quantity] ), p )",
    ),
    ("Qty Mod 7", "MOD ( [Quantity], 7 )"),
    ("Negative Mod", "MOD ( -[Quantity], 4 )"),
    // Nested, so MOD's twice-used arguments go through the bind-once lambda.
    (
        "Nested Mod",
        "MOD ( MOD ( [Quantity] * 3, 17 ), -5 ) + ABS ( MOD ( BLANK (), 3 ) )",
    ),
    (
        "Latest Weekday",
        "MAXX ( VALUES ( Date[Date] ), WEEKDAY ( Date[Date], 2 ) )",
    ),
    (
        "Weekday Sum",
        "SUMX ( VALUES ( Date[Date] ), WEEKDAY ( Date[Date] ) + WEEKDAY ( Date[Date], 3 ) )",
    ),
    // Table constructors and NAMEOF (field parameters' tables).
    ("List Sum", "SUMX ( { 1, 2, [Quantity] }, [Value] )"),
    (
        "Rows Count",
        "COUNTROWS ( { ( \"a\", 1 ), ( \"b\", 2 ), ( \"c\", [Orders] ) } )",
    ),
    (
        "Rows Max",
        "MAXX ( { ( \"a\", 1 ), ( \"b\", [Quantity] ) }, [Value2] )",
    ),
    (
        "Rows Filtered",
        "SUMX ( FILTER ( { ( \"a\", 1 ), ( \"b\", 2 ), ( \"c\", 3 ) }, [Value1] <> \"b\" ), [Value2] )",
    ),
    (
        "Field Names",
        "CONCATENATEX ( { ( \"Q\", NAMEOF ( [Quantity] ), 0 ), ( \"C\", NAMEOF ( Product[Category] ), 1 ) }, [Value2], \", \", [Value3] )",
    ),
    // Calculation items as charted applies them (calcgroups.rs): a SWITCH on the item
    // picked, each branch the item with SELECTEDMEASURE () replaced by the measure.
    (
        "Calc Item Switch",
        "SWITCH ( SELECTEDVALUE ( Product[Category] ), \"Apparel\", CALCULATE ( ( 'Sales'[Quantity] ), SAMEPERIODLASTYEAR ( Date[Date] ) ), \"Camping\", ( 'Sales'[Quantity] ) * 2, 'Sales'[Quantity] )",
    ),
    (
        "Calc Items Nested",
        "SWITCH ( SELECTEDVALUE ( Date[Year] ), 2025, ( SWITCH ( SELECTEDVALUE ( Product[Category] ), \"Apparel\", DIVIDE ( ( 'Sales'[Sales Amount] ), CALCULATE ( ( 'Sales'[Sales Amount] ), ALL ( Product ) ) ), 'Sales'[Sales Amount] ) ) + 1, SWITCH ( SELECTEDVALUE ( Product[Category] ), \"Apparel\", DIVIDE ( ( 'Sales'[Sales Amount] ), CALCULATE ( ( 'Sales'[Sales Amount] ), ALL ( Product ) ) ), 'Sales'[Sales Amount] ) )",
    ),
    // Several filters on one column are ANDed.
    (
        "Neither Apparel Nor Camping",
        "CALCULATE ( [Quantity], Product[Category] <> \"Apparel\", Product[Category] <> \"Camping\" )",
    ),
    (
        "Camping If Busy",
        "CALCULATE ( [Sales Amount], Product[Category] = \"Camping\", FILTER ( VALUES ( Product[Category] ), [Orders] > 10 ) )",
    ),
    (
        "Since March 2025",
        "CALCULATE ( [Quantity], Date[Date] >= DATE ( 2025, 3, 1 ) )",
    ),
    // CALCULATE
    (
        "Camping Sales",
        "CALCULATE ( [Sales Amount], Product[Category] = \"Camping\" )",
    ),
    (
        "Not Camping",
        "CALCULATE ( [Sales Amount], Product[Category] <> \"Camping\" )",
    ),
    (
        "All Products",
        "CALCULATE ( [Sales Amount], ALL ( Product ) )",
    ),
    (
        "Share Of Category",
        "DIVIDE ( [Sales Amount], CALCULATE ( [Sales Amount], ALL ( Product[Category] ) ) )",
    ),
    (
        "All Sales",
        "CALCULATE ( [Sales Amount], REMOVEFILTERS ( Sales ) )",
    ),
    ("All Years", "CALCULATE ( [Quantity], ALL ( Date[Year] ) )"),
    ("Year 2024", "CALCULATE ( [Quantity], Date[Year] = 2024 )"),
    (
        "Keep 2024",
        "CALCULATE ( [Quantity], KEEPFILTERS ( Date[Year] = 2024 ) )",
    ),
    (
        "Green Or Red",
        "CALCULATE ( [Quantity], Product[Color] IN { \"Green\", \"Red\" } )",
    ),
    (
        "Two Filters",
        "CALCULATE ( [Quantity], Product[Category] = \"Apparel\", Store[Region] = \"Online\" )",
    ),
    (
        "Big Orders Sales",
        "CALCULATE ( [Sales Amount], Sales[Qty] >= 3 )",
    ),
    (
        "Filter Table",
        "CALCULATE ( [Quantity], FILTER ( ALL ( Product[ListPrice] ), Product[ListPrice] > 100 ) )",
    ),
    (
        "Filter Rows",
        "CALCULATE ( [Quantity], FILTER ( Sales, Sales[Price] > 100 ) )",
    ),
    (
        "Except Category",
        "CALCULATE ( [Quantity], ALLEXCEPT ( Product, Product[Category] ) )",
    ),
    (
        "By Ship Date",
        "CALCULATE ( [Quantity], USERELATIONSHIP ( Sales[ShipDateKey], Date[DateKey] ) )",
    ),
    (
        "Ship Orders",
        "CALCULATE ( [Orders], USERELATIONSHIP ( Sales[ShipDateKey], Date[DateKey] ) )",
    ),
    (
        "Restore Values",
        "CALCULATE ( [Quantity], ALL ( Product ), VALUES ( Product[Category] ) )",
    ),
    (
        "All Selected",
        "CALCULATE ( [Quantity], ALLSELECTED ( Product[Category] ) )",
    ),
    (
        "Nested Calc",
        "CALCULATE ( CALCULATE ( [Quantity], ALL ( Product ) ), Product[Category] = \"Footwear\" )",
    ),
    ("Target All Stores", "CALCULATE ( [Target], ALL ( Store ) )"),
    (
        "Calc Var",
        "VAR everything = CALCULATE ( [Quantity], ALL ( Product ) ) RETURN DIVIDE ( [Quantity], everything )",
    ),
    (
        "Transition Sum",
        "SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity] ) )",
    ),
    (
        "Iterate Calc",
        "SUMX ( VALUES ( Date[Year] ), CALCULATE ( [Sales Amount], ALL ( Product ) ) )",
    ),
    // Context facts
    (
        "Selected Category",
        "SELECTEDVALUE ( Product[Category], \"Many\" )",
    ),
    (
        "One Year",
        "IF ( HASONEVALUE ( Date[Year] ), \"one\", \"many\" )",
    ),
    (
        "Category In Scope",
        "IF ( ISINSCOPE ( Product[Category] ), 1, 0 )",
    ),
    ("Year Filtered", "IF ( ISFILTERED ( Date[Year] ), 1, 0 )"),
    // Time intelligence
    (
        "Sales LY",
        "CALCULATE ( [Sales Amount], SAMEPERIODLASTYEAR ( Date[Date] ) )",
    ),
    (
        "YoY %",
        "DIVIDE ( [Sales Amount] - [Sales LY], [Sales LY] )",
    ),
    (
        "Qty Prev Month",
        "CALCULATE ( [Quantity], DATEADD ( Date[Date], -1, MONTH ) )",
    ),
    (
        "Qty Next Quarter",
        "CALCULATE ( [Quantity], DATEADD ( Date[Date], 1, QUARTER ) )",
    ),
    ("Sales YTD", "TOTALYTD ( [Sales Amount], Date[Date] )"),
    ("Qty FYTD", "TOTALYTD ( [Quantity], Date[Date], \"6/30\" )"),
    ("Qty QTD", "TOTALQTD ( [Quantity], Date[Date] )"),
    (
        "Qty MTD",
        "CALCULATE ( [Quantity], DATESMTD ( Date[Date] ) )",
    ),
    (
        "Camping YTD",
        "TOTALYTD ( [Quantity], Date[Date], Product[Category] = \"Camping\" )",
    ),
    (
        "Qty Parallel",
        "CALCULATE ( [Quantity], PARALLELPERIOD ( Date[Date], -1, YEAR ) )",
    ),
    (
        "Qty Prev Year",
        "CALCULATE ( [Quantity], PREVIOUSYEAR ( Date[Date] ) )",
    ),
    (
        "Qty Prev Quarter",
        "CALCULATE ( [Quantity], PREVIOUSQUARTER ( Date[Date] ) )",
    ),
    (
        "Qty Next Month",
        "CALCULATE ( [Quantity], NEXTMONTH ( Date[Date] ) )",
    ),
    (
        "Keep LY",
        "CALCULATE ( [Quantity], KEEPFILTERS ( SAMEPERIODLASTYEAR ( Date[Date] ) ) )",
    ),
    ("Latest Year", "MAXX ( 'Date', YEAR ( 'Date'[Date] ) )"),
    (
        "Quarter Days",
        "SUMX ( VALUES ( 'Date'[Date] ), QUARTER ( 'Date'[Date] ) * 100 + MONTH ( 'Date'[Date] ) + DAY ( 'Date'[Date] ) )",
    ),
    (
        "Target LY",
        "CALCULATE ( [Target], SAMEPERIODLASTYEAR ( Date[Date] ) )",
    ),
    (
        "Scoped Share",
        "IF ( ISINSCOPE ( Product[Category] ), [Share Of Category], BLANK () )",
    ),
    // Rolling periods and date ranges
    (
        "Rolling 12M",
        "CALCULATE ( [Sales Amount], DATESINPERIOD ( 'Date'[Date], MAX ( 'Date'[Date] ), -12, MONTH ) )",
    ),
    (
        "Rolling 3M Var",
        "VAR last = LASTDATE ( 'Date'[Date] ) RETURN CALCULATE ( [Quantity], DATESINPERIOD ( 'Date'[Date], last, -3, MONTH ) )",
    ),
    (
        "Next 2 Quarters",
        "CALCULATE ( [Quantity], DATESINPERIOD ( 'Date'[Date], MIN ( 'Date'[Date] ), 2, QUARTER ) )",
    ),
    (
        "Last 45 Days",
        "CALCULATE ( [Quantity], DATESINPERIOD ( 'Date'[Date], LASTDATE ( 'Date'[Date] ), -45, DAY ) )",
    ),
    (
        "Year Back",
        "CALCULATE ( [Quantity], DATESINPERIOD ( 'Date'[Date], MAX ( 'Date'[Date] ), -1, YEAR ) )",
    ),
    (
        "H1 2025",
        "CALCULATE ( [Quantity], DATESBETWEEN ( 'Date'[Date], DATE ( 2025, 1, 1 ), DATE ( 2025, 6, 30 ) ) )",
    ),
    (
        "Running Qty To Date",
        "CALCULATE ( [Quantity], DATESBETWEEN ( 'Date'[Date], BLANK (), MAX ( 'Date'[Date] ) ) )",
    ),
    (
        "From First",
        "CALCULATE ( [Quantity], DATESBETWEEN ( 'Date'[Date], FIRSTDATE ( 'Date'[Date] ), BLANK () ) )",
    ),
    ("No Filters", "CALCULATE ( [Quantity], REMOVEFILTERS () )"),
    (
        "Share Of All",
        "DIVIDE ( [Quantity], CALCULATE ( [Quantity], ALL () ) )",
    ),
    // Math, text and date functions
    ("Int Price", "INT ( [Avg Price] )"),
    ("Int Negative", "INT ( -[Price Per Unit] )"),
    ("Int Flag", "INT ( [Avg Price] > 10 )"),
    ("Pi Qty", "ROUND ( PI () * [Quantity], 2 )"),
    ("Smaller", "MIN ( [Sales Amount], [Target] )"),
    ("At Least 10", "MAX ( [Quantity], 10 )"),
    ("Max With Blank", "MAX ( [Missing Amounts], -1 )"),
    (
        "Later Date",
        "MAX ( LASTDATE ( 'Date'[Date] ), DATE ( 2025, 6, 30 ) )",
    ),
    (
        "Upper Category",
        "IF ( [Quantity] > 0, UPPER ( SELECTEDVALUE ( Product[Category] ) ) )",
    ),
    (
        "Category Code",
        "IF ( [Quantity] > 0, LEFT ( SELECTEDVALUE ( Product[Category] ) & \"all\", 3 ) & \"-\" & RIGHT ( SELECTEDVALUE ( Product[Category] ), 2 ) & LEFT ( \"xyz\" ) )",
    ),
    (
        "Category Length",
        "IF ( [Quantity] > 0, LEN ( SELECTEDVALUE ( Product[Color] ) ) )",
    ),
    (
        "Mid Lower",
        "IF ( [Quantity] > 0, LOWER ( MID ( SELECTEDVALUE ( Product[Category] ) & \" Products\", 2, 4 ) ) )",
    ),
    (
        "Trimmed",
        "IF ( [Quantity] > 0, TRIM ( \"  big   \" & SELECTEDVALUE ( Product[Category] ) & \"  \" ) )",
    ),
    (
        "Substituted",
        "IF ( [Quantity] > 0, SUBSTITUTE ( SELECTEDVALUE ( Product[Category] ) & \" aaa\", \"a\", \"o\" ) )",
    ),
    (
        "Second A",
        "IF ( [Quantity] > 0, SUBSTITUTE ( \"banana \" & SELECTEDVALUE ( Product[Category] ), \"a\", \"_\", 2 ) )",
    ),
    (
        "Joined",
        "IF ( [Quantity] > 0, CONCATENATE ( SELECTEDVALUE ( Product[Category] ) & \"-\", FORMAT ( [Quantity], \"0\" ) ) )",
    ),
    (
        "Blank Arguments",
        "IF ( [Quantity] > 0, LEN ( BLANK () ) + LEN ( UPPER ( BLANK () ) & LEFT ( BLANK (), 2 ) ) + LEN ( FORMAT ( BLANK (), \"0\" ) ) + MIN ( BLANK (), 3 ) + LEN ( SUBSTITUTE ( BLANK (), BLANK (), \"x\" ) ) )",
    ),
    ("Amount Text", "FORMAT ( [Sales Amount], \"#,0.00\" )"),
    ("Share Text", "FORMAT ( [Share Of Category], \"0.0%\" )"),
    ("Price Text", "FORMAT ( [Avg Price], \"$#,##0.00\" )"),
    ("Gap Text", "FORMAT ( [Gap], \"#,0\" )"),
    (
        "General Text",
        "FORMAT ( [Price Per Unit], \"General Number\" )",
    ),
    (
        "Number Texts",
        "1 / 3 & \"|\" & 1 / 30000 & \"|\" & 1 / 3000 & \"|\" & 0.0000333333 & \"|\" & 1000000 * 1000000 * 1000 & \"|\" & 10 / 3 * 1000000000000000000 & \"|\" & -2 / 3 & \"|\" & 123456.5 & \"|\" & [Quantity] / 7",
    ),
    (
        "Last Month Name",
        "FORMAT ( LASTDATE ( 'Date'[Date] ), \"mmm yyyy\" )",
    ),
    (
        "Last Date Text",
        "FORMAT ( MAX ( 'Date'[Date] ), \"dddd dd/mm/yy\" )",
    ),
    (
        "First Month",
        "FORMAT ( MIN ( 'Date'[Date] ), \"yyyy-MM\" ) & \" \" & FORMAT ( MIN ( 'Date'[Date] ), \"MMMM d\" )",
    ),
    ("Month End", "EOMONTH ( MIN ( 'Date'[Date] ), 1 )"),
    ("Quarter Back", "EOMONTH ( MAX ( 'Date'[Date] ), -3 )"),
    ("Month Later", "EDATE ( MAX ( 'Date'[Date] ), 1 )"),
    ("Date Overflow", "DATE ( 2024, 14, 0 )"),
    (
        "Next Month Start",
        "DATE ( MAX ( 'Date'[Year] ), MAX ( 'Date'[MonthNumber] ) + 1, 1 )",
    ),
    (
        "Date Span",
        "DATEDIFF ( FIRSTDATE ( 'Date'[Date] ), LASTDATE ( 'Date'[Date] ), MONTH ) * 100 + DATEDIFF ( MIN ( 'Date'[Date] ), MAX ( 'Date'[Date] ), QUARTER ) * 10 + DATEDIFF ( MIN ( 'Date'[Date] ), MAX ( 'Date'[Date] ), YEAR )",
    ),
    (
        "Days Before",
        "DATEDIFF ( MAX ( 'Date'[Date] ), DATE ( 2024, 1, 1 ), DAY )",
    ),
    // FORMAT, one engine (M11.8): each probe is `letter:text`.
    (
        "Format Named",
        "\"a:\" & FORMAT ( 12345.678, \"General Number\" ) & \" \" & \"b:\" & FORMAT ( 12345.678, \"Currency\" ) & \" \" & \"c:\" & FORMAT ( 12345.678, \"Fixed\" ) & \" \" & \"d:\" & FORMAT ( 12345.678, \"Standard\" ) & \" \" & \"e:\" & FORMAT ( 0.12345, \"Percent\" ) & \" \" & \"f:\" & FORMAT ( 12345.678, \"Scientific\" ) & \" \" & \"g:\" & FORMAT ( 3, \"Yes/No\" ) & \" \" & \"h:\" & FORMAT ( 0, \"Yes/No\" ) & \" \" & \"i:\" & FORMAT ( 3, \"True/False\" ) & \" \" & \"j:\" & FORMAT ( 0, \"On/Off\" ) & \" \" & \"k:\" & FORMAT ( -12345.678, \"Currency\" ) & \" \" & \"l:\" & FORMAT ( -12345.678, \"Standard\" ) & \" \" & \"m:\" & FORMAT ( 0.00012345, \"Scientific\" ) & \" \" & \"n:\" & FORMAT ( 12345.678, \"\" ) & \" \" & \"o:\" & FORMAT ( 0.5, \"fixed\" )",
    ),
    (
        "Format Digits",
        "\"a:\" & FORMAT ( 5, \"000\" ) & \" \" & \"b:\" & FORMAT ( 1234, \"000\" ) & \" \" & \"c:\" & FORMAT ( 0, \"#\" ) & \" \" & \"d:\" & FORMAT ( 0.5, \"#.00\" ) & \" \" & \"e:\" & FORMAT ( 0.125, \"0.##\" ) & \" \" & \"f:\" & FORMAT ( 5, \"0.0#\" ) & \" \" & \"g:\" & FORMAT ( 1.005, \"0.00\" ) & \" \" & \"h:\" & FORMAT ( 0.285, \"0.00\" ) & \" \" & \"i:\" & FORMAT ( 2.5, \"0\" ) & \" \" & \"j:\" & FORMAT ( -5.5, \"0\" ) & \" \" & \"k:\" & FORMAT ( 99.995, \"0.00\" ) & \" \" & \"l:\" & FORMAT ( 1234567.891, \"#,##0.00\" ) & \" \" & \"m:\" & FORMAT ( 12, \"#,000\" ) & \" \" & \"n:\" & FORMAT ( 12, \"0,000\" ) & \" \" & \"o:\" & FORMAT ( 1234567, \"#,0,\" ) & \" \" & \"p:\" & FORMAT ( 1234567, \"0.0,,\" ) & \" \" & \"q:\" & FORMAT ( 1500, \"0,K\" ) & \" \" & \"r:\" & FORMAT ( 0.256, \"0.00 %\" ) & \" \" & \"s:\" & FORMAT ( 12, \"#,0%\" ) & \" \" & \"t:\" & FORMAT ( 5551234, \"000-0000\" ) & \" \" & \"u:\" & FORMAT ( 5, \"#.##\" ) & \" \" & \"v:\" & FORMAT ( 5, \"0.\" )",
    ),
    (
        "Format Scientific",
        "\"a:\" & FORMAT ( 12345, \"0.00E+00\" ) & \" \" & \"b:\" & FORMAT ( 12345, \"0.00E-00\" ) & \" \" & \"c:\" & FORMAT ( 0.00012345, \"0.00E-00\" ) & \" \" & \"d:\" & FORMAT ( 12345, \"0.00e+0\" ) & \" \" & \"e:\" & FORMAT ( 12345, \"0.###E+0\" ) & \" \" & \"f:\" & FORMAT ( 9.999, \"0.00E+00\" ) & \" \" & \"g:\" & FORMAT ( 12345, \"00.0E+00\" ) & \" \" & \"h:\" & FORMAT ( -12345, \"0.0E+00\" ) & \" \" & \"i:\" & FORMAT ( 0, \"0.00E+00\" )",
    ),
    (
        "Format Literals",
        "\"a:\" & FORMAT ( 5, \"0 \"\"units\"\"\" ) & \" \" & \"b:\" & FORMAT ( 5, \"\"\"Total: \"\"0\" ) & \" \" & \"c:\" & FORMAT ( 5, \"\\#0\" ) & \" \" & \"d:\" & FORMAT ( 5, \"0\\%\" ) & \" \" & \"e:\" & FORMAT ( 5, \"(0)\" ) & \" \" & \"f:\" & FORMAT ( 5, \"+0\" ) & \" \" & \"g:\" & FORMAT ( 5, \"0 kg\" ) & \" \" & \"h:\" & FORMAT ( -1234.5, \"$#,0.00\" ) & \" \" & \"i:\" & FORMAT ( 5, \"0 \"\"%\"\"\" )",
    ),
    (
        "Format Sections",
        "\"a:\" & FORMAT ( 5, \"0.0;(0.0)\" ) & \" \" & \"b:\" & FORMAT ( -5, \"0.0;(0.0)\" ) & \" \" & \"c:\" & FORMAT ( 0, \"0.0;(0.0)\" ) & \" \" & \"d:\" & FORMAT ( 0, \"0;-0;\"\"zero\"\"\" ) & \" \" & \"e:\" & FORMAT ( -5, \"0;;\"\"zero\"\"\" ) & \" \" & \"f:\" & FORMAT ( 0, \"0;-0;\" ) & \" \" & \"g:\" & FORMAT ( -5, \"\"\"up\"\";\"\"down\"\";\"\"flat\"\"\" ) & \" \" & \"h:\" & FORMAT ( -0.001, \"0.00\" ) & \" \" & \"i:\" & FORMAT ( -0.001, \"0.00;(0.00)\" ) & \" \" & \"j:\" & FORMAT ( 0.001, \"0.0;-0.0;\"\"zero\"\"\" ) & \" \" & \"k:\" & FORMAT ( BLANK (), \"0;-0;0;\"\"none\"\"\" ) & \" \" & \"l:\" & FORMAT ( 0, \"0;-0;\"\"z\"\";\"\"none\"\"\" ) & \" \" & \"m:\" & FORMAT ( -5, \"$#,0.00;($#,0.00)\" )",
    ),
    (
        "Format Dates Named",
        "\"a:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"General Date\" ) & \" \" & \"b:\" & FORMAT ( DATE ( 2008, 3, 12 ), \"General Date\" ) & \" \" & \"c:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Long Date\" ) & \" \" & \"d:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Medium Date\" ) & \" \" & \"e:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Short Date\" ) & \" \" & \"f:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Long Time\" ) & \" \" & \"g:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Medium Time\" ) & \" \" & \"h:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Short Time\" ) & \" \" & \"i:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"\" ) & \" \" & \"j:\" & FORMAT ( TIME ( 6, 0, 0 ), \"General Date\" )",
    ),
    (
        "Format Dates Custom",
        "\"a:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"d dd ddd dddd\" ) & \" \" & \"b:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"m mm mmm mmmm\" ) & \" \" & \"c:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"yy yyyy\" ) & \" \" & \"d:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"q\" ) & \" \" & \"e:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"w\" ) & \" \" & \"f:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"ww\" ) & \" \" & \"g:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"y\" ) & \" \" & \"h:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"ddddd\" ) & \" \" & \"i:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"dddddd\" ) & \" \" & \"j:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"c\" ) & \" \" & \"k:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"yyyy-MM-dd\" ) & \" \" & \"l:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"MMM yyyy\" ) & \" \" & \"m:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"dd/mm/yyyy\" ) & \" \" & \"n:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"\\Qq yyyy\" ) & \" \" & \"o:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"\"\"Week\"\" ww\" ) & \" \" & \"p:\" & FORMAT ( DATE ( 2024, 12, 31 ), \"y ww w\" )",
    ),
    (
        "Format Times",
        "\"a:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"h hh\" ) & \" \" & \"b:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"n nn\" ) & \" \" & \"c:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"s ss\" ) & \" \" & \"d:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"ttttt\" ) & \" \" & \"e:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"h AM/PM\" ) & \" \" & \"f:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"hh am/pm\" ) & \" \" & \"g:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"h A/P\" ) & \" \" & \"h:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"h a/p\" ) & \" \" & \"i:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"h AMPM\" ) & \" \" & \"j:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"hh:mm:ss\" ) & \" \" & \"k:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"h:m\" ) & \" \" & \"l:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"mm:ss\" ) & \" \" & \"m:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"mm/dd hh:mm\" ) & \" \" & \"n:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"HH:mm\" ) & \" \" & \"o:\" & FORMAT ( ( DATE ( 2025, 1, 5 ) + TIME ( 15, 4, 9 ) ), \"hh:mm tt\" ) & \" \" & \"p:\" & FORMAT ( DATE ( 2025, 6, 1 ), \"h:nn AM/PM\" ) & \" \" & \"q:\" & FORMAT ( DATE ( 2025, 6, 1 ) + TIME ( 12, 30, 0 ), \"h:nn AM/PM\" )",
    ),
    (
        "Format Crossover",
        "\"a:\" & FORMAT ( 45000, \"yyyy-mm-dd\" ) & \" \" & \"b:\" & FORMAT ( 45000.75, \"yyyy-mm-dd hh:nn\" ) & \" \" & \"c:\" & FORMAT ( 1, \"Short Date\" ) & \" \" & \"d:\" & FORMAT ( 0.5, \"Long Time\" ) & \" \" & \"e:\" & FORMAT ( DATE ( 2023, 3, 15 ), \"0\" ) & \" \" & \"f:\" & FORMAT ( DATE ( 2023, 3, 15 ) + TIME ( 18, 0, 0 ), \"0.00\" ) & \" \" & \"g:\" & FORMAT ( DATE ( 2023, 3, 15 ), \"General Number\" ) & \" \" & \"h:\" & FORMAT ( TRUE (), \"\" ) & \" \" & \"i:\" & FORMAT ( FALSE (), \"General Number\" ) & \" \" & \"j:\" & FORMAT ( TRUE (), \"Yes/No\" ) & \" \" & \"k:\" & FORMAT ( TRUE (), \"0.0\" ) & \" \" & \"l:\" & FORMAT ( \"abc\", \"0.00\" ) & \" \" & \"m:\" & FORMAT ( \"12\", \"000\" ) & \" \" & \"n:\" & FORMAT ( \"2024-01-31\", \"yyyy\" ) & \" \" & \"o:\" & FORMAT ( BLANK (), \"0.00\" ) & \" \" & \"p:\" & FORMAT ( BLANK (), \"Short Date\" ) & \" \" & \"q:\" & FORMAT ( BLANK (), \"\" )",
    ),
    (
        "Format Locale",
        "\"a:\" & FORMAT ( 1234567.891, \"#,0.00\", \"en-US\" ) & \" \" & \"b:\" & FORMAT ( 1234567.891, \"#,0.00\", \"de-DE\" ) & \" \" & \"c:\" & FORMAT ( 1234567.891, \"Currency\", \"en-GB\" ) & \" \" & \"d:\" & FORMAT ( 1234567.891, \"Currency\", \"de-DE\" ) & \" \" & \"e:\" & FORMAT ( 1234567.891, \"General Number\", \"de-DE\" ) & \" \" & \"f:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Short Date\", \"en-GB\" ) & \" \" & \"g:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Short Date\", \"de-DE\" ) & \" \" & \"h:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Long Date\", \"de-DE\" ) & \" \" & \"i:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Long Date\", \"fr-FR\" ) & \" \" & \"j:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Long Time\", \"de-DE\" ) & \" \" & \"k:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"General Date\", \"en-GB\" ) & \" \" & \"l:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"mmmm\", \"it-IT\" ) & \" \" & \"m:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"dd/mm/yyyy\", \"de-DE\" ) & \" \" & \"n:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"Long Date\", \"en-AU\" ) & \" \" & \"o:\" & FORMAT ( ( DATE ( 2008, 3, 12 ) + TIME ( 17, 7, 31 ) ), \"ddd d mmm\", \"es-ES\" )",
    ),
    (
        "Format Of Measures",
        "\"a:\" & FORMAT ( [Sales Amount], \"Currency\" ) & \" \" & \"b:\" & FORMAT ( [Share Of Category], \"Percent\" ) & \" \" & \"c:\" & FORMAT ( [Gap], \"#,0;(#,0)\" ) & \" \" & \"d:\" & FORMAT ( [Sales Amount], \"#,0.0,K\" ) & \" \" & \"e:\" & FORMAT ( [Avg Price], \"Scientific\" ) & \" \" & \"f:\" & FORMAT ( MAX ( Sales[OrderedAt] ), \"yyyy-mm-dd hh:nn:ss\" ) & \" \" & \"g:\" & FORMAT ( MAX ( Sales[OrderedAt] ), \"General Date\" ) & \" \" & \"h:\" & FORMAT ( MIN ( 'Date'[Date] ), \"Long Date\" ) & \" \" & \"i:\" & FORMAT ( MAX ( 'Date'[Date] ), \"General Date\" ) & \" \" & \"j:\" & FORMAT ( [Quantity] > 20, \"Yes/No\" ) & \" \" & \"k:\" & FORMAT ( [Quantity], \"Yes/No\" )",
    ),
    (
        "Format Computed",
        "FORMAT ( [Sales Amount], IF ( [Quantity] > 60, \"#,0\", \"0.00\" ) ) & \" \" & FORMAT ( MAX ( 'Date'[Date] ), IF ( [Quantity] > 60, \"mmm yyyy\", \"Short Date\" ), IF ( [Quantity] > 60, \"de-DE\", \"en-GB\" ) ) & \" \" & FORMAT ( [Sales Amount], BLANK () )",
    ),
    // IFERROR, ISERROR and ERROR (M11.7).
    (
        "Error Probes",
        "\"a:\" & IFERROR ( VALUE ( \"abc\" ), -1 ) & \" \" & \"b:\" & IFERROR ( VALUE ( \"12\" ), -1 ) & \" \" & \"c:\" & ISERROR ( VALUE ( \"abc\" ) ) & \" \" & \"d:\" & ISERROR ( VALUE ( \"12\" ) ) & \" \" & \"e:\" & IFERROR ( ERROR ( \"stop\" ), \"caught\" ) & \" \" & \"f:\" & ISERROR ( ERROR ( \"stop\" ) ) & \" \" & \"g:\" & IFERROR ( FIND ( \"x\", \"abc\" ), 0 ) & \" \" & \"h:\" & IFERROR ( FIND ( \"b\", \"abc\" ), 0 ) & \" \" & \"i:\" & IFERROR ( MOD ( 7, 0 ), -1 ) & \" \" & \"j:\" & IFERROR ( 1 / 0, 9999 ) & \" \" & \"k:\" & ISERROR ( 1 / 0 ) & \" \" & \"l:\" & IFERROR ( BLANK (), 5 ) & \" \" & \"m:\" & ISERROR ( BLANK () ) & \" \" & \"n:\" & FORMAT ( IFERROR ( DATE ( 2024, 1, 0 ), DATE ( 2000, 1, 1 ) ), \"yyyy-mm-dd\" ) & \" \" & \"o:\" & IFERROR ( IFERROR ( VALUE ( \"x\" ), VALUE ( \"y\" ) ), -2 ) & \" \" & \"p:\" & IFERROR ( VALUE ( \"x\" ), IFERROR ( VALUE ( \"7\" ), -3 ) ) & \" \" & \"q:\" & IFERROR ( SQRT ( -1 ), -4 ) & \" \" & \"r:\" & IFERROR ( LEFT ( \"abc\", -1 ), \"bad\" ) & \" \" & \"s:\" & IFERROR ( FORMAT ( 1e300 * 1e300, \"yyyy\" ), \"no date\" )",
    ),
    (
        "Error In Measures",
        "\"a:\" & IFERROR ( [Text Edge 6], -1 ) & \" \" & \"b:\" & IFERROR ( [Sales Amount], -1 ) & \" \" & \"c:\" & ISERROR ( [Text Edge 10] ) & \" \" & \"d:\" & ISERROR ( [Quantity] ) & \" \" & \"e:\" & IFERROR ( [Quantity] / VALUE ( SELECTEDVALUE ( Product[Category], \"none\" ) ), -1 ) & \" \" & \"f:\" & IF ( ISERROR ( VALUE ( SELECTEDVALUE ( Product[Category] ) ) ), \"text\", \"number\" )",
    ),
    (
        "Error In Rows",
        "SUMX ( Product, IFERROR ( VALUE ( Product[Color] ), 1 ) ) & \" \" & COUNTROWS ( FILTER ( Product, ISERROR ( VALUE ( Product[Product] ) ) ) ) & \" \" & SUMX ( Product, IFERROR ( Product[ListPrice] / VALUE ( \"2\" ), 0 ) )",
    ),
    (
        "Error Around A Shift",
        "IFERROR ( [Sales LY], -1 ) & \" \" & ISERROR ( [Qty Prev Month] ) & \" \" & IFERROR ( DIVIDE ( [Sales Amount] - [Sales LY], [Sales LY] ), 0 )",
    ),
    (
        "Error Around A Percentile",
        "IFERROR ( MEDIAN ( Sales[Amount] ), -1 ) & \" \" & IFERROR ( PERCENTILE.INC ( Sales[Amount], 0.9 ), -1 ) & \" \" & ISERROR ( PERCENTILE.EXC ( Sales[Qty], 0.5 ) )",
    ),
    ("Error Raised", "ERROR ( \"stop here\" )"),
    (
        "Error In A Branch",
        "IF ( [Quantity] > 1000000, ERROR ( \"too many\" ), [Quantity] ) + IF ( [Quantity] < 0, ERROR ( \"negative\" ), 0 )",
    ),
    (
        "Error Uncaught In Alternate",
        "IFERROR ( VALUE ( \"x\" ), ERROR ( \"alternate failed\" ) )",
    ),
    // Table variables, read in the context that defines them wherever they are used, and
    // GENERATE.
    (
        "Var Filter",
        "VAR big = FILTER ( ALL ( Product[Category] ), [Quantity] > 80 ) RETURN CALCULATE ( [Quantity], big )",
    ),
    (
        "Var Filter Per Region",
        "VAR big = FILTER ( ALL ( Product[Category] ), [Quantity] > 30 ) RETURN SUMX ( VALUES ( Store[Region] ), CALCULATE ( [Quantity], big ) )",
    ),
    (
        "Var Filter Replaces",
        "VAR here = VALUES ( Product[Category] ) RETURN CALCULATE ( CALCULATE ( [Quantity], here ), Product[Category] = \"Camping\" )",
    ),
    (
        "Var Filter Narrows",
        "VAR here = VALUES ( Product[Category] ) RETURN CALCULATE ( CALCULATE ( [Quantity], KEEPFILTERS ( here ) ), Product[Category] = \"Camping\" )",
    ),
    (
        "Var Top",
        "VAR _top = TOPN ( 3, VALUES ( Product[Product] ), [Quantity] ) RETURN SUMX ( _top, [Quantity] )",
    ),
    (
        "Var Top Per Region",
        "VAR _top = TOPN ( 3, VALUES ( Product[Product] ), [Quantity] ) RETURN SUMX ( VALUES ( Store[Region] ), CALCULATE ( [Quantity], _top ) )",
    ),
    (
        "Var Kept Rows",
        "VAR here = VALUES ( Product[Product] ) RETURN CALCULATE ( COUNTROWS ( here ), ALL ( Product ), Date[Year] = 2025 )",
    ),
    (
        "Var In Calculatetable",
        "VAR here = VALUES ( Product[Product] ) RETURN COUNTROWS ( CALCULATETABLE ( here, ALL ( Product ) ) )",
    ),
    (
        "Var Filtered Later",
        "VAR here = VALUES ( Product[Product] ) RETURN CALCULATE ( COUNTROWS ( FILTER ( here, [Quantity] > 10 ) ), Date[Year] = 2025 )",
    ),
    (
        "Var Added Column",
        "VAR q = ADDCOLUMNS ( VALUES ( Product[Product] ), \"q\", [Quantity] ) RETURN SUMX ( q, VAR own = [q] RETURN COUNTROWS ( FILTER ( q, [q] >= own ) ) )",
    ),
    (
        "Var Of A Var",
        "VAR q = ADDCOLUMNS ( VALUES ( Product[Product] ), \"q\", [Quantity] ) VAR big = FILTER ( q, [q] > 20 ) RETURN SUMX ( VALUES ( Store[Region] ), CALCULATE ( [Quantity], big ) )",
    ),
    (
        "Var Of Sales Rows",
        "VAR big = FILTER ( Sales, Sales[Qty] > 3 ) RETURN SUMX ( VALUES ( Product[Category] ), COUNTROWS ( FILTER ( big, RELATED ( Product[Category] ) = Product[Category] ) ) )",
    ),
    (
        "Var Alike Rows",
        "VAR here = Targets RETURN SUMX ( here, COUNTROWS ( FILTER ( here, Targets[Target] > 1200 ) ) )",
    ),
    (
        "Var Dates",
        "VAR period = DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -3, MONTH ) RETURN SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity], period ) )",
    ),
    (
        "Var In",
        "VAR big = FILTER ( ALL ( Product[Category] ), [Quantity] > 80 ) RETURN CALCULATE ( [Quantity], Product[Category] IN big )",
    ),
    (
        "Var Treatas",
        "VAR big = FILTER ( ALL ( Product[Category] ), [Quantity] > 80 ) RETURN CALCULATE ( [Quantity], TREATAS ( big, Product[Category] ) )",
    ),
    (
        "Generate Top",
        "SUMX ( GENERATE ( VALUES ( Product[Category] ), TOPN ( 1, VALUES ( Store[Region] ), [Quantity] ) ), [Quantity] )",
    ),
    (
        "Generate Rows",
        "COUNTROWS ( GENERATE ( VALUES ( Product[Category] ), CALCULATETABLE ( VALUES ( Product[Product] ) ) ) )",
    ),
    // CALCULATE in a row: its filters replace the row's, for a measure inside it too.
    (
        "Row Then All",
        "SUMX ( VALUES ( Product[Category] ), DIVIDE ( [Quantity], CALCULATE ( [Quantity], ALL ( Product[Category] ) ) ) )",
    ),
    (
        "Row Then Values",
        "SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity], FILTER ( VALUES ( Product[Category] ), [Quantity] > 80 ) ) )",
    ),
    (
        "Row Then Sales Rows",
        "SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity], FILTER ( Sales, Sales[Qty] > 3 ) ) )",
    ),
    // ISCROSSFILTERED, filters over several columns of which one is replaced, CROSSJOIN,
    // ROW and DATATABLE.
    (
        "Is Cross Filtered",
        "IF ( ISCROSSFILTERED ( Product[Color] ), 1, 0 ) + 2 * IF ( ISCROSSFILTERED ( Sales ), 1, 0 ) + 4 * IF ( ISCROSSFILTERED ( Date ), 1, 0 )",
    ),
    (
        "Is Filtered",
        "IF ( ISFILTERED ( Product[Color] ), 1, 0 ) + 2 * IF ( ISFILTERED ( Product ), 1, 0 ) + 4 * IF ( ISFILTERED ( Sales ), 1, 0 )",
    ),
    (
        "Filtered By Rows",
        "CALCULATE ( IF ( ISFILTERED ( Product[Color] ), 1, 0 ) + 2 * IF ( ISCROSSFILTERED ( Product[Color] ), 1, 0 ) + 4 * IF ( ISCROSSFILTERED ( Sales[Qty] ), 1, 0 ), FILTER ( Product, Product[ListPrice] > 50 ) )",
    ),
    (
        "Filtered By A Row",
        "SUMX ( TOPN ( 1, Sales, Sales[OrderId] ), CALCULATE ( IF ( ISFILTERED ( Product[Color] ), 1, 0 ) + 2 * IF ( ISCROSSFILTERED ( Product[Color] ), 1, 0 ) ) )",
    ),
    (
        "Filter Rows Then Row",
        "CALCULATE ( SUMX ( VALUES ( Product[Category] ), [Quantity] ), FILTER ( Product, Product[ListPrice] > 50 ) )",
    ),
    (
        "Filter All Rows",
        "CALCULATE ( [Quantity], FILTER ( ALL ( Product ), Product[ListPrice] > 50 ) )",
    ),
    (
        "Filter Values Then All",
        "CALCULATE ( CALCULATE ( [Quantity], ALL ( Product[Category] ) ), FILTER ( VALUES ( Product[Category] ), Product[Category] <> \"Camping\" ) )",
    ),
    (
        "Filter Months Then Row",
        "CALCULATE ( SUMX ( VALUES ( Date[MonthNumber] ), [Quantity] ), FILTER ( ALL ( Date[Year], Date[MonthNumber] ), Date[Year] * 100 + Date[MonthNumber] >= 202503 ) )",
    ),
    (
        "Crossjoin Squares",
        "SUMX ( CROSSJOIN ( VALUES ( Product[Category] ), VALUES ( Store[Region] ) ), [Quantity] ^ 2 )",
    ),
    (
        "Crossjoin Filter",
        "CALCULATE ( [Quantity], CROSSJOIN ( TOPN ( 1, ALL ( Product[Category] ), [Quantity] ), FILTER ( ALL ( Store[Region] ), Store[Region] <> \"North\" ) ) )",
    ),
    (
        "Filter By Two Tables",
        "CALCULATE ( [Quantity], FILTER ( SUMMARIZE ( Sales, Product[Category], Store[Region] ), [Quantity] > 25 ) )",
    ),
    (
        "Var By Two Tables",
        "VAR big = FILTER ( CROSSJOIN ( ALL ( Product[Category] ), ALL ( Date[Year] ) ), [Quantity] > 40 ) RETURN SUMX ( VALUES ( Store[Region] ), CALCULATE ( [Quantity], big ) )",
    ),
    (
        "Two Tables Then All",
        "CALCULATE ( CALCULATE ( [Quantity], ALL ( Product ) ), SUMMARIZE ( FILTER ( Sales, Sales[Qty] > 4 ), Product[Category], Date[MonthNumber] ) )",
    ),
    (
        "Row Table",
        "SUMX ( ROW ( \"a\", [Quantity], \"b\", 2 ), [a] * [b] )",
    ),
    (
        "Data Table Bands",
        "VAR bands = DATATABLE ( \"Band\", STRING, \"From\", INTEGER, \"To\", INTEGER, { { \"small\", 0, 30 }, { \"big\", 31, 1000 } } ) RETURN CONCATENATEX ( VALUES ( Product[Category] ), VAR q = [Quantity] RETURN MAXX ( FILTER ( bands, [From] <= q && q <= [To] ), [Band] ), \",\", Product[Category] )",
    ),
    (
        "Data Table Types",
        "CONCATENATEX ( DATATABLE ( \"D\", DATETIME, \"B\", BOOLEAN, \"N\", DOUBLE, { { \"2025-01-31\", TRUE, 1.5 }, { \"2024-02-29 10:30:00\", FALSE, BLANK () } } ), FORMAT ( [D], \"yyyy-mm-dd hh:nn\" ) & IF ( [B], \"y\", \"n\" ) & [N], \";\", [D] )",
    ),
    (
        "Untaken Shift In Rows",
        "IF ( [Quantity] > 1000000, SUMX ( VALUES ( Store[Region] ), CALCULATE ( [Quantity], SAMEPERIODLASTYEAR ( Date[Date] ) ) ), [Quantity] )",
    ),
    // A table of one cell as a value, CONTAINS, ISONORAFTER, SELECTCOLUMNS without names,
    // and VAR inside a table expression.
    (
        "One Value",
        "IF ( HASONEVALUE ( Product[Category] ), VALUES ( Product[Category] ), \"all\" )",
    ),
    (
        "One Value Or Error",
        "IFERROR ( \"only \" & VALUES ( Product[Category] ), \"several\" )",
    ),
    (
        "One Value Of Variable",
        "VAR best = SELECTCOLUMNS ( TOPN ( 1, VALUES ( Product[Product] ), [Quantity], DESC, Product[Product] ), \"p\", Product[Product] ) RETURN \"best: \" & best",
    ),
    (
        "No Value",
        "VAR none = FILTER ( VALUES ( Product[Category] ), FALSE () ) RETURN IF ( ISBLANK ( none ), [Quantity] )",
    ),
    (
        "Contains",
        "IF ( CONTAINS ( VALUES ( Product[Color] ), Product[Color], \"Red\" ), 1, 0 )",
    ),
    (
        "Contains Two",
        "COUNTROWS ( FILTER ( ALL ( Date[MonthNumber] ), CONTAINS ( SUMMARIZE ( Sales, Date[Year], Date[MonthNumber] ), Date[MonthNumber], Date[MonthNumber], Date[Year], 2025 ) ) )",
    ),
    (
        "Running On Or After",
        "CALCULATE ( [Quantity], FILTER ( ALLSELECTED ( Date[Date] ), ISONORAFTER ( Date[Date], MAX ( Date[Date] ), DESC ) ) )",
    ),
    (
        "On Or After Two Keys",
        "VAR m = MAX ( Date[MonthNumber] ) VAR y = MAX ( Date[Year] ) RETURN CALCULATE ( [Quantity], FILTER ( ALL ( Date[Year], Date[MonthNumber] ), ISONORAFTER ( Date[Year], y, DESC, Date[MonthNumber], m, DESC ) ) )",
    ),
    (
        "After",
        "CALCULATE ( [Quantity], FILTER ( ALL ( Date[Year], Date[MonthNumber] ), ISAFTER ( Date[Year], 2024, ASC, Date[MonthNumber], 6, ASC ) ) )",
    ),
    (
        "Select Without Names",
        "SUMX ( SELECTCOLUMNS ( VALUES ( Product[Category] ), Product[Category] ), [Quantity] ^ 2 )",
    ),
    (
        "Var In Generate",
        "SUMX ( GENERATE ( VALUES ( Product[Category] ), VAR n = LEN ( Product[Category] ) - 6 RETURN FILTER ( ALL ( Date[MonthNumber] ), Date[MonthNumber] <= n ) ), [Quantity] )",
    ),
    (
        "Var In Filter Argument",
        "CALCULATE ( [Quantity], VAR big = FILTER ( ALL ( Product[Category] ), [Quantity] > 80 ) RETURN big )",
    ),
    ("Divide Text", "DIVIDE ( [Quantity], \"4\" )"),
    (
        "Day Before Last",
        "CALCULATE ( [Quantity], DATEADD ( LASTDATE ( Date[Date] ), -1, DAY ) )",
    ),
    (
        "Last Day A Year Ago",
        "VAR n = 1 VAR d = DATEADD ( LASTDATE ( Date[Date] ), - n, YEAR ) RETURN CALCULATE ( [Quantity], DATESBETWEEN ( Date[Date], DATEADD ( d, -2, MONTH ), d ) )",
    ),
    (
        "Days Average",
        "AVERAGEX ( VALUES ( Date[Date] ), DATE ( 2026, 1, 1 ) - Date[Date] )",
    ),
    (
        "Days Average Negative",
        "- AVERAGEX ( VALUES ( Date[Date] ), Date[Date] - DATE ( 2026, 1, 1 ) )",
    ),
];

/// The visual shapes every measure is evaluated in.
pub fn shapes(m: &Model) -> Vec<(&'static str, VisualQuery)> {
    let c = |t: &str, col: &str| Projection {
        field: FieldRef::Column {
            table: t.into(),
            column: format!("{t}.{col}"),
        },
        aggregation: None,
        display_name: None,
    };
    let _ = m;
    let year_2025 = QueryFilter {
        field: c("Date", "Year"),
        filter: FilterKind::Basic {
            values: vec![Some("2025".into())],
            exclude: false,
        },
    };
    let camping = QueryFilter {
        field: c("Product", "Category"),
        filter: FilterKind::Basic {
            values: vec![Some("Camping".into())],
            exclude: false,
        },
    };
    vec![
        ("card", VisualQuery::default()),
        (
            "by category",
            VisualQuery {
                groups: vec![c("Product", "Category")],
                ..Default::default()
            },
        ),
        (
            "by year",
            VisualQuery {
                groups: vec![c("Date", "Year")],
                ..Default::default()
            },
        ),
        (
            "by category and year",
            VisualQuery {
                groups: vec![c("Product", "Category"), c("Date", "Year")],
                ..Default::default()
            },
        ),
        (
            "by region in 2025",
            VisualQuery {
                groups: vec![c("Store", "Region")],
                filters: vec![year_2025.clone()],
                ..Default::default()
            },
        ),
        (
            "by year and month",
            VisualQuery {
                groups: vec![c("Date", "Year"), c("Date", "MonthNumber")],
                ..Default::default()
            },
        ),
        (
            "by month name",
            VisualQuery {
                groups: vec![c("Date", "MonthName")],
                ..Default::default()
            },
        ),
        (
            "by color, apparel and camping",
            VisualQuery {
                groups: vec![c("Product", "Color")],
                filters: vec![QueryFilter {
                    field: c("Product", "Category"),
                    filter: FilterKind::Basic {
                        values: vec![Some("Apparel".into()), Some("Camping".into())],
                        exclude: false,
                    },
                }],
                ..Default::default()
            },
        ),
        // Slicers: filters from outside the visual, which ALLSELECTED keeps.
        (
            "by month in 2025, camping",
            VisualQuery {
                groups: vec![c("Date", "MonthNumber")],
                filters: vec![year_2025.clone(), camping.clone()],
                ..Default::default()
            },
        ),
        (
            "by product, camping",
            VisualQuery {
                groups: vec![c("Product", "Product")],
                filters: vec![camping],
                ..Default::default()
            },
        ),
    ]
}

pub fn arrow_values(bytes: Vec<u8>) -> Vec<Vec<Value>> {
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut out = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        for r in 0..batch.num_rows() {
            let mut row = Vec::new();
            for c in batch.columns() {
                if c.is_null(r) {
                    row.push(Value::Blank);
                    continue;
                }
                let s = arrow_cast::display::ArrayFormatter::try_new(c, &Default::default())
                    .unwrap()
                    .value(r)
                    .to_string();
                let ty = c.data_type().to_string();
                row.push(if ty.contains("Utf8") {
                    Value::Text(s)
                } else if ty.starts_with("Timestamp") {
                    // As DuckDB writes a TIMESTAMP as text (what the interpreter has).
                    Value::Text(s.replacen('T', " ", 1))
                } else if ty == "Boolean" {
                    Value::Bool(s == "true")
                } else {
                    s.parse::<f64>().map(Value::Num).unwrap_or(Value::Text(s))
                });
            }
            out.push(row);
        }
    }
    out
}

/// Rows in a fixed order (ordering is tested elsewhere; sort-by columns differ here).
pub fn canonical(mut rows: Vec<Vec<Value>>) -> Vec<Vec<Value>> {
    rows.sort_by_key(|r| r.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>());
    rows
}

pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => {
            x == y
                || (x.is_nan() && y.is_nan())
                || (x - y).abs() <= 1e-6 * (1.0 + x.abs().max(y.abs()))
        }
        (Value::Bool(x), Value::Num(y)) | (Value::Num(y), Value::Bool(x)) => {
            (*x as i32 as f64 - y).abs() < 1e-9
        }
        (Value::Int(n), Value::Num(y)) | (Value::Num(y), Value::Int(n)) => {
            (*n as f64 - y).abs() <= 1e-6 * (1.0 + y.abs())
        }
        _ => a == b,
    }
}

pub fn show(rows: &[Vec<Value>]) -> String {
    rows.iter()
        .map(|r| {
            r.iter()
                .map(|v| match v {
                    Value::Blank => "∅".to_string(),
                    Value::Num(x) => {
                        let s = format!("{:.4}", x);
                        s.trim_end_matches('0').trim_end_matches('.').to_string()
                    }
                    Value::Int(n) => n.to_string(),
                    Value::Text(s) => format!("{s:?}"),
                    Value::Bool(b) => b.to_string(),
                })
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
