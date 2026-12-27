//! DAX golden cases: every measure below is evaluated in several visual shapes by the
//! SQL compiler (on DuckDB) and by the reference interpreter, and the results must
//! agree. A snapshot of the interpreter's answers (tests/snapshots) records them so
//! changes in semantics show up in review.

mod golden;

use charted_compiler::interp::{self, Data, TableData, Value};
use charted_compiler::visual::{self, OrderBy, OrderTarget, QueryFilter, VisualQuery};
use charted_engine::{Database, DbOptions, sql};
use charted_model::*;
use golden::*;
use std::collections::HashMap;

#[test]
fn compiler_agrees_with_the_reference_interpreter() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let mut failures = Vec::new();
    let mut golden = String::new();
    let mut cases = 0;
    for (name, _) in MEASURES {
        let value = Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: format!("m:{name}"),
            },
            aggregation: None,
            display_name: None,
        };
        for (shape, base) in shapes(&f.model) {
            cases += 1;
            let q = VisualQuery {
                values: vec![value.clone()],
                order: (0..base.groups.len())
                    .map(|i| OrderBy {
                        target: OrderTarget::Group(i),
                        descending: false,
                    })
                    .collect(),
                ..base
            };
            let expected = match interp::run(&f.model, &f.data, &q) {
                Ok(r) => canonical(r),
                // A measure that errors (as in Power BI) must fail the SQL too.
                Err(e) => {
                    if shape == "card" || shape == "by category" {
                        golden.push_str(&format!("## {name} — {shape}\nerror: {e}\n\n"));
                    }
                    let sql = visual::compile(&f.model, &schema, &q)
                        .map_err(|e| e.to_string())
                        .and_then(|c| f.db.arrow(&c.sql).map_err(|e| e.to_string()));
                    if sql.is_ok() {
                        failures.push(format!(
                            "{name} / {shape}: the interpreter failed ({e}) but the SQL didn't"
                        ));
                    }
                    continue;
                }
            };
            if shape == "card" || shape == "by category" {
                golden.push_str(&format!("## {name} — {shape}\n{}\n\n", show(&expected)));
            }
            let compiled = match visual::compile(&f.model, &schema, &q) {
                Ok(c) => c,
                Err(e) => {
                    failures.push(format!("{name} / {shape}: compile error: {e}"));
                    continue;
                }
            };
            let got = match f.db.arrow(&compiled.sql) {
                Ok(b) => canonical(arrow_values(b)),
                Err(e) => {
                    failures.push(format!(
                        "{name} / {shape}: SQL error: {e}\n{}",
                        compiled.sql
                    ));
                    continue;
                }
            };
            let ok = got.len() == expected.len()
                && got
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y)));
            if !ok {
                failures.push(format!(
                    "{name} / {shape}:\n  expected:\n{}\n  got:\n{}",
                    show(&expected).replace('\n', "\n    "),
                    show(&got).replace('\n', "\n    ")
                ));
            }
        }
    }
    insta::assert_snapshot!("golden", golden);
    assert!(
        failures.is_empty(),
        "{} of {cases} cases differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// DATEADD and SAMEPERIODLASTYEAR error when the visible dates are not one contiguous
/// block of the date column (a month name across years). A branch that does not use
/// the shift does not error. A single year is one block, so the shift is defined.
#[test]
fn dateadd_errors_on_a_gapped_selection_only_when_it_is_used() {
    let mut f = fixture();
    // Iterating the shift is not the filter, so a gap is an empty set, not an error.
    f.model.table_mut("Sales").unwrap().measures.push(Measure {
        id: "m:Shift Rows".into(),
        name: "Shift Rows".into(),
        expression: "SUMX ( DATEADD ( Date[Date], -1, YEAR ), 1 )".into(),
        language: ExpressionLanguage::Dax,
        description: None,
        format_string: None,
        display_folder: None,
        hidden: false,
        extras: Default::default(),
    });
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| {
                matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)
            })
            .map(|c| c.data_type)
    };
    let shape = |name: &str| {
        shapes(&f.model)
            .into_iter()
            .find(|(n, _)| *n == name)
            .unwrap()
            .1
    };
    let run = |measure: &str, base: &VisualQuery| {
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: format!("m:{measure}"),
                },
                aggregation: None,
                display_name: None,
            }],
            ..base.clone()
        };
        let interpreted = interp::run(&f.model, &f.data, &q).map_err(|e| e.to_string());
        let sql = visual::compile(&f.model, &schema, &q)
            .map_err(|e| e.to_string())
            .and_then(|c| f.db.arrow(&c.sql).map(|_| ()).map_err(|e| e.to_string()));
        (interpreted, sql)
    };
    let month = shape("by month name");
    for measure in [
        "Sales LY",
        "YoY %",
        "Qty Prev Month",
        "Qty Next Quarter",
        "Keep LY",
        "Target LY",
        // IFERROR doesn't catch it: Power BI shows the error whatever is around it.
        "Error Around A Shift",
    ] {
        let (interpreted, sql) = run(measure, &month);
        assert!(
            interpreted
                .as_ref()
                .is_err_and(|e| e.contains("contiguous")),
            "{measure} interpreter: {interpreted:?}"
        );
        assert!(
            sql.as_ref().is_err_and(|e| e.contains("contiguous")),
            "{measure} SQL should raise the contiguous-selection error: {sql:?}"
        );
    }
    let (interpreted, sql) = run("Sales LY", &shape("by year"));
    assert!(
        interpreted.is_ok() && sql.is_ok(),
        "a year is contiguous: {interpreted:?} {sql:?}"
    );
    let (interpreted, sql) = run("Calc Item Switch", &month);
    assert!(
        interpreted.is_ok() && sql.is_ok(),
        "the shift is in a branch this shape does not take: {interpreted:?} {sql:?}"
    );
    // The taken result is the default branch, the quantity, not an error and not blank.
    let got = interpreted.unwrap();
    assert!(
        got.iter()
            .any(|r| matches!(r.last(), Some(Value::Num(n)) if *n != 0.0)),
        "Calc Item Switch by month name returned no quantities:\n{}",
        show(&got)
    );
    // The shift as a table is empty where it has gaps, and defined for one year.
    for (shape, name) in [(&month, "by month name"), (&shape("by year"), "by year")] {
        let (interpreted, sql) = run("Shift Rows", shape);
        assert!(
            interpreted.is_ok() && sql.is_ok(),
            "iterating the shift on {name} is not an error: {interpreted:?} {sql:?}"
        );
    }
}

/// IFERROR and ISERROR catch what fails in the value's own expression. An error raised
/// while an iterator reads its rows isn't caught, nor that of a percentile out of range: Power
/// BI Desktop gave the errors of the first two cases on 27 December 2026.
#[test]
fn iferror_lets_an_iterators_error_through() {
    let mut f = fixture();
    let cases = [
        (
            "Caught Rows",
            "IFERROR ( SUMX ( Product, VALUE ( Product[Product] ) ), -1 )",
            "Cannot convert value",
        ),
        (
            "Caught Percentile",
            "IFERROR ( PERCENTILE.INC ( Sales[Amount], 2 ), -1 )",
            "PERCENTILE.INC",
        ),
        (
            "Is Error Rows",
            "ISERROR ( MAXX ( Product, FIND ( \"zz\", Product[Product] ) ) )",
            "FIND",
        ),
    ];
    for (name, expression, _) in cases {
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: format!("m:{name}"),
            name: name.into(),
            expression: expression.into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| {
                matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)
            })
            .map(|c| c.data_type)
    };
    for (name, _, message) in cases {
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: format!("m:{name}"),
                },
                aggregation: None,
                display_name: None,
            }],
            ..Default::default()
        };
        let interpreted = interp::run(&f.model, &f.data, &q).map_err(|e| e.to_string());
        assert!(
            interpreted.as_ref().is_err_and(|e| e.contains(message)),
            "{name}: the interpreter: {interpreted:?}"
        );
        let sql = visual::compile(&f.model, &schema, &q)
            .map_err(|e| e.to_string())
            .and_then(|c| f.db.arrow(&c.sql).map(|_| ()).map_err(|e| e.to_string()));
        assert!(
            sql.as_ref().is_err_and(|e| e.contains(message)),
            "{name}: the SQL should fail with the error it can't catch: {sql:?}"
        );
    }
}

/// FORMAT and the error functions in a calculated column, which is compiled row by
/// row rather than as a visual.
#[test]
fn format_and_iferror_in_a_calculated_column() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| {
                matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)
            })
            .map(|c| c.data_type)
    };
    let (sql, _) = visual::calculated_column(
        &f.model,
        &schema,
        "Product",
        "FORMAT ( Product[ListPrice], \"$#,0.00\" ) & \"|\" & IFERROR ( VALUE ( Product[Color] ), LEN ( Product[Product] ) ) & \"|\" & ISERROR ( VALUE ( Product[Product] ) ) & \"|\" & FORMAT ( Product[ListPrice] / 1000, \"Percent\", \"de-DE\" )",
    )
    .unwrap();
    let got = arrow_values(
        f.db.arrow(&format!("SELECT v FROM ({sql}) ORDER BY rid"))
            .unwrap(),
    );
    let got: Vec<String> = got
        .into_iter()
        .map(|r| match &r[0] {
            Value::Text(t) => t.clone(),
            other => panic!("not text: {other:?}"),
        })
        .collect();
    assert_eq!(
        got,
        [
            "$300.00|4|TRUE|30,00%",
            "$120.00|5|TRUE|12,00%",
            "$40.00|4|TRUE|4,00%",
            "$150.00|5|TRUE|15,00%",
            "$60.00|7|TRUE|6,00%",
            "$200.00|6|TRUE|20,00%",
            // A blank colour is a blank number, not an error.
            "$25.00||TRUE|2,50%",
            "$30.00|5|TRUE|3,00%",
        ]
    );
}

/// CONCATENATEX with no order expression follows the column dictionary: a blank
/// stored in the column is first, then first appearance, and the relationship's
/// blank row is last when the column itself has no blank. Ordered lists: see
/// `concatenatex_ties_follow_column_storage_order`.
#[test]
fn concatenatex_without_order_follows_column_dictionary() {
    let mut f = fixture();
    // One text column, loaded out of alphabetical order. VALUES of the table must
    // stay with ALL of the table; VALUES of the column keeps storage order.
    let tags = ["zeta", "alpha", "mu"];
    f.db.execute("CREATE TABLE \"tag\" (\"Tag\" VARCHAR)")
        .unwrap();
    for name in tags {
        f.db.execute(&format!(
            "INSERT INTO \"tag\" VALUES ({})",
            charted_engine::sql::string(name)
        ))
        .unwrap();
    }
    f.model.tables.push(Table {
        id: "Tag".into(),
        name: "Tag".into(),
        description: None,
        source: "tag".into(),
        columns: vec![col("Tag", "Tag", DataType::String)],
        measures: vec![],
        hidden: false,
        hierarchies: Vec::new(),
        is_date_table: false,
        calculation_group: None,
        calculated: None,
        extras: Default::default(),
    });
    f.data.tables.insert(
        "Tag".into(),
        charted_compiler::interp::TableData {
            columns: vec!["Tag.Tag".into()],
            rows: tags.iter().map(|s| vec![t(s)]).collect(),
        },
    );
    for (name, expr) in [
        (
            "Categories List",
            "CONCATENATEX ( VALUES ( Product[Category] ), Product[Category], \"|\" )",
        ),
        (
            "Filtered Colors",
            "CONCATENATEX ( FILTER ( VALUES ( Product[Color] ), Product[Color] <> \"Black\" ), Product[Color], \", \" )",
        ),
        (
            "All Colors",
            "CONCATENATEX ( ALL ( Product[Color] ), Product[Color], \", \" )",
        ),
        (
            "Product Names",
            "CONCATENATEX ( VALUES ( Product ), Product[Product], \", \" )",
        ),
        (
            "All Product Names",
            "CONCATENATEX ( ALL ( Product ), Product[Product], \", \" )",
        ),
        (
            "Prices List",
            "CONCATENATEX ( VALUES ( Product[ListPrice] ), Product[ListPrice], \", \" )",
        ),
        (
            "Tag Values",
            "CONCATENATEX ( VALUES ( Tag ), Tag[Tag], \", \" )",
        ),
        ("Tag All", "CONCATENATEX ( ALL ( Tag ), Tag[Tag], \", \" )"),
        (
            "Tag AllSelected",
            "CONCATENATEX ( ALLSELECTED ( Tag ), Tag[Tag], \", \" )",
        ),
        (
            "Tag Column",
            "CONCATENATEX ( VALUES ( Tag[Tag] ), Tag[Tag], \", \" )",
        ),
        (
            "Products Ascending",
            "CONCATENATEX ( VALUES ( Product[Product] ), Product[Product], \", \", [Quantity], ASC )",
        ),
        (
            "Products By Text",
            "CONCATENATEX ( ALL ( Product[Product] ), Product[Product], \", \", LEFT ( Product[Product], 1 ), DESC )",
        ),
    ] {
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: format!("m:{name}"),
            name: name.into(),
            expression: expr.into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| {
                matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)
            })
            .map(|c| c.data_type)
    };
    let both = |measure: &str, shape: &str| -> Vec<Vec<Value>> {
        let value = Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: format!("m:{measure}"),
            },
            aggregation: None,
            display_name: None,
        };
        let (_, base) = shapes(&f.model)
            .into_iter()
            .find(|(s, _)| *s == shape)
            .unwrap_or_else(|| panic!("no shape {shape}"));
        let q = VisualQuery {
            values: vec![value],
            order: (0..base.groups.len())
                .map(|i| OrderBy {
                    target: OrderTarget::Group(i),
                    descending: false,
                })
                .collect(),
            ..base
        };
        let expected = canonical(interp::run(&f.model, &f.data, &q).unwrap());
        let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
        let got = canonical(arrow_values(f.db.arrow(&sql).unwrap()));
        assert_eq!(
            show(&got),
            show(&expected),
            "{measure} / {shape}\nSQL:\n{sql}"
        );
        expected
    };
    let text = |rows: &[Vec<Value>], groups: &str| -> String {
        let row = rows
            .iter()
            .find(|r| {
                let g = r[..r.len() - 1]
                    .iter()
                    .map(|v| match v {
                        Value::Blank => "∅".into(),
                        Value::Num(x) => format!("{x}"),
                        Value::Int(x) => x.to_string(),
                        Value::Text(s) => s.clone(),
                        Value::Bool(b) => b.to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join("|");
                g == groups
            })
            .unwrap_or_else(|| panic!("no row {groups:?}\n{}", show(rows)));
        match row.last().unwrap() {
            Value::Text(s) => s.clone(),
            other => panic!("measure was {other:?}"),
        }
    };

    let colors = both("Colors List", "card");
    assert_eq!(text(&colors, ""), ", Green, Black, Brown, Red");
    let colors = both("Colors List", "by category");
    assert_eq!(text(&colors, "Apparel"), ", Red");
    assert_eq!(text(&colors, "Camping"), "Green, Black");
    assert_eq!(text(&colors, "Footwear"), "Black, Brown");
    assert_eq!(text(&colors, "∅"), "");

    let regions = both("Region Quantities", "card");
    assert_eq!(text(&regions, ""), "71|86|112");
    let regions = both("Region Quantities", "by category");
    assert_eq!(text(&regions, "Camping"), "24|37|21");
    assert_eq!(text(&regions, "Footwear"), "17|23|33");
    assert_eq!(text(&regions, "Apparel"), "27|26|58");
    assert_eq!(text(&regions, "∅"), "3||");
    let regions = both("Region Quantities", "by year");
    assert_eq!(text(&regions, "2024"), "23|35|24");
    assert_eq!(text(&regions, "2025"), "48|51|88");

    // No blank stored in Category: the relationship blank row is last, not first.
    let categories = both("Categories List", "card");
    assert_eq!(text(&categories, ""), "Camping|Footwear|Apparel|");

    // FILTER keeps the dictionary order of the values that remain.
    let filtered = both("Filtered Colors", "card");
    assert_eq!(text(&filtered, ""), ", Green, Brown, Red");

    // ALL ( column ) ignores the category filter and still uses dictionary order.
    let all = both("All Colors", "by category");
    assert_eq!(text(&all, "Camping"), ", Green, Black, Brown, Red");
    assert_eq!(text(&all, "Footwear"), ", Green, Black, Brown, Red");

    // Ties in an explicit order break by the dictionary too (Stove is stored before
    // Jacket), not by the text.
    let products = both("Products By Qty", "card");
    assert_eq!(
        text(&products, ""),
        "Cap, Scarf, Boots, Sandals, Stove, Jacket, Lamp, Tent, "
    );

    // A whole table is not a column dictionary, so VALUES and ALL stay on text order.
    let names = both("Product Names", "card");
    assert_eq!(
        text(&names, ""),
        ", Boots, Cap, Jacket, Lamp, Sandals, Scarf, Stove, Tent"
    );
    let names = both("All Product Names", "card");
    assert_eq!(
        text(&names, ""),
        ", Boots, Cap, Jacket, Lamp, Sandals, Scarf, Stove, Tent"
    );

    // A number column stays on text order. First appearance would be 300, 120, 40, …
    let prices = both("Prices List", "card");
    assert_eq!(text(&prices, ""), ", 120, 150, 200, 25, 30, 300, 40, 60");

    // Hiding the first row of a still-visible value does not move its data id.
    // SQL and the interpreter both rank the whole column, role filters included.
    let role = |expr: &str| {
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: "m:Colors List".into(),
                },
                aggregation: None,
                display_name: None,
            }],
            security: vec![visual::RowFilter {
                table: "Product".into(),
                expression: expr.into(),
            }],
            ..VisualQuery::default()
        };
        let expected = canonical(interp::run(&f.model, &f.data, &q).unwrap());
        let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
        let got = canonical(arrow_values(f.db.arrow(&sql).unwrap()));
        assert_eq!(show(&got), show(&expected), "role {expr}\nSQL:\n{sql}");
        text(&expected, "")
    };
    // Tent is the first Green. Hiding it leaves Green visible; its data id stays.
    assert_eq!(
        role("Product[Product] <> \"Tent\""),
        ", Green, Black, Brown, Red"
    );

    // A one-column text table: the whole table stays on text order, the column does not.
    for measure in ["Tag Values", "Tag All", "Tag AllSelected"] {
        let rows = both(measure, "card");
        assert_eq!(text(&rows, ""), "alpha, mu, zeta");
    }
    let rows = both("Tag Column", "card");
    assert_eq!(text(&rows, ""), "zeta, alpha, mu");

    // Orders Power BI hasn't been asked about: the SQL and the interpreter still agree.
    for measure in ["Products Ascending", "Products By Text"] {
        for shape in ["card", "by year and month", "by region in 2025"] {
            both(measure, shape);
        }
    }
}

/// Power BI sorts an ordered CONCATENATEX of one text column from that column's storage
/// order (first appearance; the relationship blank row last), not by the text. Up to
/// seven rows keep it where they tie; more go through `charted_dax::ties`.
/// Stove and Jacket both sell 30 on the card; Stove is listed first.
#[test]
fn concatenatex_ties_follow_column_storage_order() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column))
            .map(|c| c.data_type)
    };
    let value = Projection {
        field: FieldRef::Measure {
            table: "Sales".into(),
            measure: "m:Products By Qty".into(),
        },
        aggregation: None,
        display_name: None,
    };
    let check = |shape: &str, key: &[Value], want: &str| {
        let (_, base) = shapes(&f.model)
            .into_iter()
            .find(|(n, _)| *n == shape)
            .unwrap_or_else(|| panic!("no shape {shape}"));
        let q = VisualQuery {
            values: vec![value.clone()],
            order: (0..base.groups.len())
                .map(|i| OrderBy {
                    target: OrderTarget::Group(i),
                    descending: false,
                })
                .collect(),
            ..base
        };
        let interp_rows = canonical(interp::run(&f.model, &f.data, &q).unwrap());
        let compiled = visual::compile(&f.model, &schema, &q).unwrap();
        let sql_rows = canonical(arrow_values(f.db.arrow(&compiled.sql).unwrap()));
        assert_eq!(
            interp_rows, sql_rows,
            "{shape}: SQL and the interpreter differ\n{}",
            compiled.sql
        );
        let got = interp_rows
            .iter()
            .find(|r| {
                r.len() == key.len() + 1 && r[..key.len()].iter().zip(key).all(|(a, b)| same(a, b))
            })
            .unwrap_or_else(|| panic!("{shape} has no row {key:?}\n{}", show(&interp_rows)));
        let text = match got.last().unwrap() {
            Value::Text(s) => s.as_str(),
            Value::Blank => "",
            other => panic!("{shape} measure is {other:?}"),
        };
        assert_eq!(text, want, "{shape} {key:?}");
    };

    check(
        "card",
        &[],
        "Cap, Scarf, Boots, Sandals, Stove, Jacket, Lamp, Tent, ",
    );
    // Month 6 ties Stove and Lamp at 5. Text order would list Lamp first.
    for (month, want) in [
        (1.0, "Stove, Tent, Lamp"),
        (2.0, "Tent, Stove, Lamp"),
        (3.0, "Tent, Stove, Lamp"),
        (4.0, "Stove, Tent, Lamp"),
        (5.0, "Tent, Stove, Lamp"),
        (6.0, "Stove, Lamp, Tent"),
        (7.0, "Lamp, Stove, Tent"),
        (8.0, "Tent, Stove, Lamp"),
        (9.0, "Lamp, Stove, Tent"),
        (10.0, "Stove, Tent, Lamp"),
        (11.0, "Tent, Stove, Lamp"),
        (12.0, "Tent, Stove, Lamp"),
    ] {
        check("by month in 2025, camping", &[Value::Num(month)], want);
    }
    // Nine rows with ties that Power BI moves out of storage order.
    for (year, month, want) in [
        (
            2024.0,
            1.0,
            "Tent, Boots, Sandals, Lamp, Stove, Jacket, Cap, Scarf, ",
        ),
        (
            2024.0,
            2.0,
            "Cap, Tent, Lamp, Boots, Jacket, Scarf, , Sandals, Stove",
        ),
        (
            2025.0,
            6.0,
            "Stove, Lamp, , Sandals, Tent, Jacket, Cap, Scarf, Boots",
        ),
        (
            2025.0,
            12.0,
            "Sandals, Stove, Lamp, Boots, Tent, Jacket, Cap, Scarf, ",
        ),
    ] {
        check(
            "by year and month",
            &[Value::Num(year), Value::Num(month)],
            want,
        );
    }
    check(
        "by year",
        &[Value::Num(2024.0)],
        "Cap, Tent, Scarf, Boots, Lamp, Jacket, Stove, Sandals, ",
    );
    check(
        "by year",
        &[Value::Num(2025.0)],
        "Sandals, Scarf, Boots, Stove, Cap, Jacket, Lamp, Tent, ",
    );
    check(
        "by category",
        &[Value::Text("Camping".into())],
        "Stove, Lamp, Tent",
    );
    check(
        "by category",
        &[Value::Text("Apparel".into())],
        "Cap, Scarf, Jacket",
    );
    check(
        "by category",
        &[Value::Text("Footwear".into())],
        "Boots, Sandals",
    );
}

/// Hiding the earliest stored row of a text value must not change its tie-break.
/// The rank is that row's place in the stored table. The SQL compiler reads it
/// with `rowid`; the interpreter must use the same rows, not the role's view.
#[test]
fn concatenatex_tie_break_keeps_stored_order_under_a_role() {
    let db = Database::open(None, &DbOptions::default()).unwrap();
    let mut model = Model {
        name: "ties".into(),
        ..Default::default()
    };
    let mut data = Data {
        tables: HashMap::new(),
    };
    // Stored order is A, B, A. The first A is hidden by the role; the later A is not.
    // Both visible names sell 5, so only the tie-break decides the text.
    let tables = [
        (
            "Product",
            vec![
                ("ProductKey", DataType::Int64),
                ("Name", DataType::String),
                ("Category", DataType::String),
            ],
            vec![
                vec![n(1.0), t("A"), t("Hide")],
                vec![n(2.0), t("B"), t("Keep")],
                vec![n(3.0), t("A"), t("Keep")],
            ],
        ),
        (
            "Sales",
            vec![("ProductKey", DataType::Int64), ("Qty", DataType::Int64)],
            vec![vec![n(2.0), n(5.0)], vec![n(3.0), n(5.0)]],
        ),
    ];
    for (name, cols, rows) in tables {
        let defs: Vec<String> = cols
            .iter()
            .map(|(c, d)| {
                let ty = match d {
                    DataType::Int64 => "BIGINT",
                    _ => "VARCHAR",
                };
                format!("{} {ty}", sql::ident(c))
            })
            .collect();
        db.execute(&format!(
            "CREATE TABLE {} ({})",
            sql::ident(&name.to_lowercase()),
            defs.join(", ")
        ))
        .unwrap();
        for r in &rows {
            let vals: Vec<String> = r
                .iter()
                .map(|v| match v {
                    Value::Num(x) => format!("{x}"),
                    Value::Text(s) => sql::string(s),
                    _ => "NULL".into(),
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
            name.into(),
            TableData {
                columns: columns.iter().map(|c| c.id.clone()).collect(),
                rows,
            },
        );
        model.tables.push(Table {
            id: name.into(),
            name: name.into(),
            description: None,
            source: name.to_lowercase(),
            columns,
            measures: vec![],
            hidden: false,
            hierarchies: Vec::new(),
            is_date_table: false,
            calculation_group: None,
            calculated: None,
            extras: Default::default(),
        });
    }
    model
        .table_mut("Product")
        .unwrap()
        .column_mut("Product.ProductKey")
        .unwrap()
        .is_key = true;
    model.relationships = vec![rel(
        "r-product",
        ("Sales", "ProductKey"),
        ("Product", "ProductKey"),
        true,
    )];
    model.table_mut("Sales").unwrap().measures.push(Measure {
        id: "m:Ties".into(),
        name: "Ties".into(),
        expression: "CONCATENATEX ( VALUES ( Product[Name] ), Product[Name], \", \", SUM ( Sales[Qty] ), DESC )".into(),
        language: ExpressionLanguage::Dax,
        description: None,
        format_string: None,
        display_folder: None,
        hidden: false,
        extras: Default::default(),
    });
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column))
            .map(|c| c.data_type)
    };
    let query = |security: Vec<visual::RowFilter>| VisualQuery {
        values: vec![Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: "m:Ties".into(),
            },
            aggregation: None,
            display_name: None,
        }],
        security,
        ..Default::default()
    };
    let text_of = |rows: Vec<Vec<Value>>| match rows[0][0] {
        Value::Text(ref s) => s.clone(),
        ref other => panic!("measure is {other:?}"),
    };
    for security in [
        Vec::new(),
        vec![visual::RowFilter {
            table: "Product".into(),
            expression: "Product[Category] <> \"Hide\"".into(),
        }],
    ] {
        let q = query(security);
        let interp_text = text_of(interp::run(&model, &data, &q).unwrap());
        let compiled = visual::compile(&model, &schema, &q).unwrap();
        let sql_text = text_of(arrow_values(db.arrow(&compiled.sql).unwrap()));
        assert_eq!(interp_text, sql_text, "{}", compiled.sql);
        // First stored A is row 0, B is row 1, even when the role hides row 0.
        assert_eq!(interp_text, "A, B");
    }
}

/// A small deterministic generator (no external crates needed).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Tables for a random table variable, and whether they can filter (they have columns of
/// the model).
const VAR_TABLES: &[(&str, bool)] = &[
    ("VALUES ( Product[Category] )", true),
    ("VALUES ( Date[Year] )", true),
    ("ALLSELECTED ( Store[Region] )", true),
    ("ALL ( Product[Category], Product[Color] )", true),
    (
        "FILTER ( ALL ( Product[Category] ), [Quantity] > 60 )",
        true,
    ),
    (
        "FILTER ( ALL ( Product[ListPrice] ), Product[ListPrice] >= 100 )",
        true,
    ),
    ("FILTER ( VALUES ( Product[Product] ), [Orders] > 4 )", true),
    ("FILTER ( Product, Product[ListPrice] > 50 )", true),
    ("TOPN ( 2, VALUES ( Product[Product] ), [Quantity] )", true),
    ("TOPN ( 1, ALL ( Store[Region] ), [Sales Amount] )", true),
    (
        "ADDCOLUMNS ( VALUES ( Product[Color] ), \"q\", [Quantity] )",
        true,
    ),
    ("SUMMARIZE ( Sales, Store[Region] )", true),
    (
        "CALCULATETABLE ( VALUES ( Product[Category] ), Store[Region] = \"North\" )",
        true,
    ),
    ("DATESYTD ( Date[Date] )", true),
    (
        "DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -3, MONTH )",
        true,
    ),
    ("FILTER ( Sales, Sales[Qty] > 3 )", true),
    ("FILTER ( ALL ( Sales ), Sales[Qty] > 4 )", true),
    ("TOPN ( 9, Sales, Sales[Price] )", true),
    ("Targets", true),
    (
        "SUMMARIZE ( Sales, Product[Category], Store[Region] )",
        true,
    ),
    (
        "SELECTCOLUMNS ( VALUES ( Product[Product] ), \"q\", [Quantity] )",
        false,
    ),
    (
        "GENERATE ( VALUES ( Product[Category] ), TOPN ( 1, VALUES ( Store[Region] ), [Quantity] ) )",
        true,
    ),
    (
        "GENERATE ( VALUES ( Date[Year] ), CALCULATETABLE ( VALUES ( Product[Color] ) ) )",
        true,
    ),
    (
        "CROSSJOIN ( VALUES ( Product[Category] ), FILTER ( ALL ( Store[Region] ), [Orders] > 25 ) )",
        true,
    ),
];

/// A random measure expression built from the constructs the compiler supports.
fn random_expr(r: &mut Rng, depth: usize) -> String {
    random_in(r, depth, &mut Vec::new())
}

/// `random_expr` where the table variables in `vars` can be used: each one's name, and
/// whether it can filter.
fn random_in(r: &mut Rng, depth: usize, vars: &mut Vec<(String, bool)>) -> String {
    const AGGS: &[&str] = &[
        "SUM ( Sales[Amount] )",
        "SUM ( Sales[Qty] )",
        "COUNTROWS ( Sales )",
        "MAX ( Sales[Price] )",
        "DISTINCTCOUNT ( Sales[ProductKey] )",
        "SUM ( Targets[Target] )",
        "COUNTROWS ( Product )",
        "[Sales Amount]",
        "[Quantity]",
        "[Orders]",
        "[Target]",
        "INT ( [Sales Amount] / 7 )",
        "IF ( [Orders] > 0, LEN ( SELECTEDVALUE ( Product[Category] ) ) )",
        "DATEDIFF ( MIN ( Date[Date] ), MAX ( Date[Date] ), MONTH )",
        "MIN ( [Quantity], 20 )",
        "MAX ( [Orders], [Target] / 100 )",
        "YEAR ( EOMONTH ( MAX ( Date[Date] ), 2 ) )",
        "MONTH ( EDATE ( MIN ( Date[Date] ), 5 ) )",
        "LEN ( FORMAT ( [Sales Amount], \"#,0\" ) )",
        "RANKX ( ALL ( Product[Category] ), [Quantity] )",
        "LEN ( CONCATENATEX ( VALUES ( Store[Region] ), Store[Region], \",\" ) )",
        "RANKX ( ALLSELECTED ( Store[Region] ), [Orders], , ASC, DENSE )",
        "MEDIAN ( Sales[Qty] )",
        "MEDIAN ( Sales[Amount] )",
        "PERCENTILEX.INC ( Sales, Sales[Amount], 0.7 )",
        "COUNTROWS ( Store )",
        "IFERROR ( 10 / ( [Orders] - 4 ), 99 )",
        "IF ( ISERROR ( [Quantity] / [Target] ), 1, 2 )",
        "CALCULATE ( [Quantity], FIRSTNONBLANK ( Product[Color], [Quantity] ) )",
        "CALCULATE ( [Quantity], LASTNONBLANK ( Product[Category], [Orders] ) )",
        "PERCENTILEX.INC ( VALUES ( Product[Product] ), [Quantity], 0.25 )",
        "STDEV.P ( Sales[Price] )",
        "VARX.S ( VALUES ( Store[Region] ), [Orders] )",
        "GEOMEAN ( Sales[Price] )",
        "DISTINCTCOUNTNOBLANK ( Sales[OrderedAt] )",
        "ROUNDUP ( [Sales Amount] / 13, 1 )",
        "SQRT ( [Quantity] )",
        "MROUND ( [Orders], 3 )",
        "IF ( ISCROSSFILTERED ( Sales ), 1, 0 ) + 2 * IF ( ISCROSSFILTERED ( Product[Color] ), 1, 0 )",
        "IF ( ISFILTERED ( Product[Color] ), 1, 0 ) + 2 * IF ( ISFILTERED ( Date ), 1, 0 )",
        "LOG ( [Sales Amount] + 1, 2 )",
        "LEN ( FIXED ( [Sales Amount], 1 ) )",
        "WEEKNUM ( MAX ( Date[Date] ) )",
        "NETWORKDAYS ( MIN ( Date[Date] ), MAX ( Date[Date] ) )",
        "SEARCH ( \"e\", SELECTEDVALUE ( Product[Category] ) & \"x\", 1, 0 )",
    ];
    const FILTERS: &[&str] = &[
        "Product[Category] = \"Camping\"",
        "Product[Category] <> \"Apparel\"",
        "Date[Year] = 2024",
        "Date[MonthNumber] <= 6",
        "ALL ( Product )",
        "ALL ( Date[Year] )",
        "ALL ( Product[Category] )",
        "REMOVEFILTERS ( Store )",
        "KEEPFILTERS ( Product[Color] = \"Red\" )",
        "Store[Region] <> \"North\"",
        "USERELATIONSHIP ( Sales[ShipDateKey], Date[DateKey] )",
        "VALUES ( Product[Category] )",
        "ALLEXCEPT ( Product, Product[Category] )",
        "Sales[Qty] > 2",
        "FILTER ( ALL ( Product[ListPrice] ), Product[ListPrice] >= 100 )",
        "ALLSELECTED ( Date[Year] )",
        "SAMEPERIODLASTYEAR ( Date[Date] )",
        "DATESYTD ( Date[Date] )",
        "DATEADD ( Date[Date], -1, QUARTER )",
        "PREVIOUSMONTH ( Date[Date] )",
        "DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -3, MONTH )",
        "DATESBETWEEN ( Date[Date], DATE ( 2024, 6, 1 ), LASTDATE ( Date[Date] ) )",
        "REMOVEFILTERS ()",
        "FILTER ( ALLSELECTED ( Date[Date] ), Date[Date] <= MAX ( Date[Date] ) )",
        "FILTER ( VALUES ( Product[Category] ), [Orders] > 10 )",
        "FILTER ( VALUES ( Product[Category] ), Product[Category] <> \"Camping\" )",
        "FILTER ( Product, Product[ListPrice] > 50 )",
        "FILTER ( ALL ( Product ), Product[ListPrice] > 50 )",
        "FILTER ( Product, [Quantity] > 30 )",
        "SUMMARIZE ( Sales, Product[Category], Date[Year] )",
        "FILTER ( SUMMARIZE ( Sales, Product[Category], Store[Region] ), [Orders] > 5 )",
        "FILTER ( CROSSJOIN ( ALL ( Product[Category] ), ALL ( Date[Year] ) ), [Quantity] > 40 )",
        "FILTER ( Sales, Sales[Qty] > 3 )",
        "Sales",
        "KEEPFILTERS ( Sales )",
        "FILTER ( ALL ( Sales ), Sales[Qty] > 3 )",
        "FILTER ( Sales, [Quantity] > 3 )",
        "FILTER ( Targets, [Target] > 1200 )",
        "TOPN ( 5, Sales, Sales[Price] )",
        "FILTER ( ALL ( Date[Year], Date[MonthNumber] ), Date[Year] * 100 + Date[MonthNumber] >= 202501 )",
        "FILTER ( ALL ( Product[Category], Product[Color] ), [Quantity] > 20 )",
        "FILTER ( ALL ( Store[Region] ), [Quantity] > 30 )",
        "DATESINPERIOD ( Date[Date], EOMONTH ( MAX ( Date[Date] ), -1 ), -2, MONTH )",
        "TOPN ( 3, ALL ( Product[Product] ), [Sales Amount] )",
        "CALCULATETABLE ( VALUES ( Product[Category] ), Store[Region] <> \"South\" )",
        "CROSSJOIN ( TOPN ( 1, ALL ( Product[Category] ), [Quantity] ), VALUES ( Store[Region] ) )",
    ];
    const ITERS: &[&str] = &[
        "SUMX ( VALUES ( Product[Category] ), {} )",
        "AVERAGEX ( VALUES ( Date[Year] ), {} )",
        "MAXX ( VALUES ( Store[Region] ), {} )",
        "SUMX ( FILTER ( VALUES ( Product[Color] ), [Quantity] > 5 ), {} )",
        "MINX ( VALUES ( Date[Quarter] ), {} )",
        "SUMX ( ALLSELECTED ( Product[Color] ), {} )",
        "MAXX ( ALLSELECTED ( Date[MonthNumber] ), {} )",
        "AVERAGEX ( DATESINPERIOD ( Date[Date], MAX ( Date[Date] ), -3, MONTH ), {} )",
        "SUMX ( TOPN ( 2, VALUES ( Product[Product] ), [Quantity] ), {} )",
        "MAXX ( SUMMARIZE ( Sales, Product[Category], Store[Region] ), {} )",
        "MAXX ( CROSSJOIN ( VALUES ( Product[Category] ), VALUES ( Date[Year] ) ), {} )",
        "MAXX ( ROW ( \"x\", {} ), [x] )",
        "SUMX ( DATATABLE ( \"n\", INTEGER, { { 1 }, { 3 } } ), [n] * ( {} ) )",
        "SUMX ( CALCULATETABLE ( VALUES ( Store[Region] ), Product[Category] = \"Camping\" ), {} )",
    ];
    const VAR_LEAVES: &[&str] = &[
        "COUNTROWS ( {t} )",
        "COUNTROWS ( FILTER ( {t}, [Quantity] > 20 ) )",
        "SUMX ( {t}, [Quantity] )",
        "IF ( ISEMPTY ( {t} ), 1, 2 )",
    ];
    const VAR_FILTERS: &[&str] = &[
        "{t}",
        "{t}",
        "KEEPFILTERS ( {t} )",
        "FILTER ( {t}, [Orders] > 5 )",
        "TOPN ( 1, {t}, [Orders] + 0 )",
    ];
    const VAR_ITERS: &[&str] = &[
        "SUMX ( {t}, {} )",
        "MAXX ( FILTER ( {t}, [Orders] > 5 ), {} )",
        "AVERAGEX ( TOPN ( 2, {t}, [Quantity] + 0 ), {} )",
        "SUMX ( CALCULATETABLE ( {t}, Product[Category] = \"Camping\" ), {} )",
    ];
    // Any variable in scope, and any that can filter.
    let any = (!vars.is_empty()).then(|| r.below(vars.len()));
    let filter = vars.iter().rposition(|(_, can)| *can);
    if depth == 0 {
        return match any {
            Some(i) if r.below(3) == 0 => r.pick(VAR_LEAVES).replace("{t}", &vars[i].0),
            _ => r.pick(AGGS).to_string(),
        };
    }
    match r.below(9) {
        0 => r.pick(AGGS).to_string(),
        1 => match any {
            Some(i) => r.pick(VAR_LEAVES).replace("{t}", &vars[i].0),
            None => r.pick(AGGS).to_string(),
        },
        2 => {
            let mut args = vec![random_in(r, depth - 1, vars)];
            for _ in 0..=r.below(2) {
                args.push(match filter {
                    Some(i) if r.below(2) == 0 => r.pick(VAR_FILTERS).replace("{t}", &vars[i].0),
                    _ => r.pick(FILTERS).to_string(),
                });
            }
            format!("CALCULATE ( {} )", args.join(", "))
        }
        3 => match any {
            Some(i) if r.below(2) == 0 => {
                let iter = r.pick(VAR_ITERS).replace("{t}", &vars[i].0);
                iter.replace("{}", &random_in(r, depth - 1, vars))
            }
            _ => r.pick(ITERS).replace("{}", &random_in(r, depth - 1, vars)),
        },
        6 | 7 => {
            let (table, can) = VAR_TABLES[r.below(VAR_TABLES.len())];
            let name = format!("tab{}", vars.len());
            vars.push((name.clone(), can));
            let body = random_in(r, depth - 1, vars);
            vars.pop();
            format!("( VAR {name} = {table} RETURN {body} )")
        }
        4 => {
            let op = r.pick(&["+", "-", "*"]);
            format!(
                "( {} {op} {} )",
                random_in(r, depth - 1, vars),
                random_in(r, depth - 1, vars)
            )
        }
        5 => format!(
            "DIVIDE ( {}, {} )",
            random_in(r, depth - 1, vars),
            random_in(r, depth - 1, vars)
        ),
        _ => format!(
            "IF ( {} > {}, {}, {} )",
            random_in(r, depth - 1, vars),
            r.below(500),
            random_in(r, depth - 1, vars),
            random_in(r, depth - 1, vars)
        ),
    }
}

#[test]
fn random_measures_agree_with_the_reference_interpreter() {
    let cases: usize = std::env::var("CHARTED_DAX_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(256);
    let mut f = fixture();
    let schema_types: HashMap<(String, String), DataType> = f
        .model
        .tables
        .iter()
        .flat_map(|t| {
            t.columns.iter().filter_map(move |c| match &c.kind {
                ColumnKind::Data { source_column } => {
                    Some(((t.source.clone(), source_column.clone()), c.data_type))
                }
                _ => None,
            })
        })
        .collect();
    let schema = |source: &str, column: &str| {
        schema_types
            .get(&(source.to_string(), column.to_string()))
            .copied()
    };
    let seed = std::env::var("CHARTED_DAX_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(42);
    let mut r = Rng(seed);
    let mut failures = Vec::new();
    for i in 0..cases {
        let expr = random_expr(&mut r, 3);
        let id = format!("m:random{i}");
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: id.clone(),
            name: format!("Random {i}"),
            expression: expr.clone(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
        let all = shapes(&f.model);
        let (shape, base) = all[r.below(all.len())].clone();
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: id,
                },
                aggregation: None,
                display_name: None,
            }],
            ..base
        };
        let expected = match interp::run(&f.model, &f.data, &q) {
            Ok(rows) => canonical(rows),
            // A gapped DATEADD errors on both sides. Any other interpreter error is a
            // failure, including one the SQL happens to reject for a different reason.
            Err(e) => {
                let sql = visual::compile(&f.model, &schema, &q)
                    .map_err(|err| err.to_string())
                    .and_then(|c| {
                        f.db.arrow(&c.sql)
                            .map(|_| ())
                            .map_err(|err| err.to_string())
                    });
                let gap = e.contains("contiguous");
                let sql_gap = sql.as_ref().is_err_and(|err| err.contains("contiguous"));
                if !gap || !sql_gap {
                    failures.push(format!(
                        "{expr} / {shape}: the interpreter failed ({e}) but the SQL didn't ({sql:?})"
                    ));
                }
                continue;
            }
        };
        let got = visual::compile(&f.model, &schema, &q)
            .map_err(|e| e.to_string())
            .and_then(|c| f.db.arrow(&c.sql).map_err(|e| format!("{e}\n{}", c.sql)))
            .map(|b| canonical(arrow_values(b)));
        match got {
            Err(e) => failures.push(format!("{expr} / {shape}: {e}")),
            Ok(got) => {
                let ok = got.len() == expected.len()
                    && got
                        .iter()
                        .zip(&expected)
                        .all(|(a, b)| a.iter().zip(b).all(|(x, y)| same(x, y)));
                if !ok {
                    failures.push(format!(
                        "{expr} / {shape}:\n  expected:\n    {}\n  got:\n    {}",
                        show(&expected).replace('\n', "\n    "),
                        show(&got).replace('\n', "\n    ")
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {cases} random cases differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn both_directions_agree_with_the_reference_interpreter() {
    let mut f = fixture();
    // Sales filters Product too: products follow the sales a visual shows.
    f.model
        .relationships
        .iter_mut()
        .find(|r| r.id == "r-product")
        .unwrap()
        .cross_filter = CrossFilter::Both;
    assert!(charted_compiler::graph::ambiguities(&f.model).is_empty());
    let schema_types: HashMap<(String, String), DataType> = f
        .model
        .tables
        .iter()
        .flat_map(|t| {
            t.columns.iter().filter_map(move |c| match &c.kind {
                ColumnKind::Data { source_column } => {
                    Some(((t.source.clone(), source_column.clone()), c.data_type))
                }
                _ => None,
            })
        })
        .collect();
    let schema = |source: &str, column: &str| {
        schema_types
            .get(&(source.to_string(), column.to_string()))
            .copied()
    };
    let extra = [
        ("Products In View", "COUNTROWS ( Product )"),
        ("Colors In View", "DISTINCTCOUNT ( Product[Color] )"),
        ("Max List In View", "MAX ( Product[ListPrice] )"),
    ];
    let mut failures = Vec::new();
    let names: Vec<(String, String)> = MEASURES
        .iter()
        .map(|(n, _)| (n.to_string(), format!("m:{n}")))
        .chain(extra.iter().enumerate().map(|(i, (n, e))| {
            f.model.table_mut("Sales").unwrap().measures.push(Measure {
                id: format!("m:both{i}"),
                name: n.to_string(),
                expression: e.to_string(),
                language: ExpressionLanguage::Dax,
                description: None,
                format_string: None,
                display_folder: None,
                hidden: false,
                extras: Default::default(),
            });
            (n.to_string(), format!("m:both{i}"))
        }))
        .collect();
    for (name, id) in names {
        for (shape, base) in shapes(&f.model) {
            let q = VisualQuery {
                values: vec![Projection {
                    field: FieldRef::Measure {
                        table: "Sales".into(),
                        measure: id.clone(),
                    },
                    aggregation: None,
                    display_name: None,
                }],
                ..base
            };
            let expected = interp::run(&f.model, &f.data, &q).map(canonical);
            let got = visual::compile(&f.model, &schema, &q)
                .map_err(|e| e.to_string())
                .and_then(|c| f.db.arrow(&c.sql).map_err(|e| e.to_string()))
                .map(|b| canonical(arrow_values(b)));
            match (expected, got) {
                (Ok(e), Ok(g)) => {
                    let ok = g.len() == e.len()
                        && g.iter()
                            .zip(&e)
                            .all(|(a, b)| a.iter().zip(b).all(|(x, y)| same(x, y)));
                    if !ok {
                        failures.push(format!(
                            "{name} / {shape}:\n  expected:\n    {}\n  got:\n    {}",
                            show(&e).replace('\n', "\n    "),
                            show(&g).replace('\n', "\n    ")
                        ));
                    }
                }
                // Both fail: the measure errors, as in Power BI.
                (Err(_), Err(_)) => {}
                (e, g) => {
                    failures.push(format!("{name} / {shape}: {:?} vs {:?}", e.err(), g.err()))
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} cases differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// Agreement isn't correctness: running totals must accumulate. By year and month,
/// the running total never falls and ends at the grand total; the one over month
/// numbers starts again each year.
#[test]
fn running_totals_accumulate() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let col = |t: &str, c: &str| Projection {
        field: FieldRef::Column {
            table: t.into(),
            column: format!("{t}.{c}"),
        },
        aggregation: None,
        display_name: None,
    };
    let m = |name: &str| Projection {
        field: FieldRef::Measure {
            table: "Sales".into(),
            measure: format!("m:{name}"),
        },
        aggregation: None,
        display_name: None,
    };
    let q = VisualQuery {
        groups: vec![col("Date", "Year"), col("Date", "MonthNumber")],
        values: vec![m("Quantity"), m("Running Qty"), m("Running Qty In Year")],
        order: vec![
            OrderBy {
                target: OrderTarget::Group(0),
                descending: false,
            },
            OrderBy {
                target: OrderTarget::Group(1),
                descending: false,
            },
        ],
        ..Default::default()
    };
    let compiled = visual::compile(&f.model, &schema, &q).unwrap();
    let rows = arrow_values(f.db.arrow(&compiled.sql).unwrap());
    let num = |v: &Value| match v {
        Value::Num(x) => *x,
        _ => 0.0,
    };
    let (mut total, mut year_total, mut last_year) = (0.0, 0.0, 0.0);
    for r in &rows {
        if num(&r[0]) != last_year {
            year_total = 0.0;
            last_year = num(&r[0]);
        }
        total += num(&r[2]);
        year_total += num(&r[2]);
        assert_eq!(num(&r[3]), total, "running total at {:?}", &r[..2]);
        assert_eq!(
            num(&r[4]),
            year_total,
            "running total in year at {:?}",
            &r[..2]
        );
    }
    assert_eq!(total, 269.0);
}

/// LOOKUPVALUE that finds several different values is an error in both engines, unless
/// an alternate result is given.
#[test]
fn lookupvalue_with_several_values_is_an_error() {
    let mut f = fixture();
    for (id, expr) in [
        (
            "m:clash",
            "LOOKUPVALUE ( Product[Product], Product[Color], \"Green\" )",
        ),
        (
            "m:clash-alt",
            "LOOKUPVALUE ( Product[Product], Product[Color], \"Green\", \"several\" )",
        ),
    ] {
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: id.into(),
            name: id.into(),
            expression: expr.into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let card = |id: &str| VisualQuery {
        values: vec![Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: id.into(),
            },
            aggregation: None,
            display_name: None,
        }],
        ..Default::default()
    };
    let q = card("m:clash");
    assert!(
        interp::run(&f.model, &f.data, &q)
            .unwrap_err()
            .contains("more than one value")
    );
    let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
    assert!(
        f.db.arrow(&sql)
            .unwrap_err()
            .to_string()
            .contains("more than one value")
    );
    let q = card("m:clash-alt");
    assert_eq!(
        interp::run(&f.model, &f.data, &q).unwrap(),
        vec![vec![t("several")]]
    );
    let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
    assert_eq!(
        arrow_values(f.db.arrow(&sql).unwrap()),
        vec![vec![t("several")]]
    );
}

/// Whole-number literals and `+` `-` `*` of them stay 64-bit integers. `&` then
/// writes the full decimal, which is what Power BI does for `Number Texts`
/// (`1000000000000000`, not the double's `1E+15`). A decimal point or an exponent
/// is a double, and so is division.
#[test]
fn integer_arithmetic_concatenates_in_full() {
    let mut f = fixture();
    let want = [
        ("1000000 * 1000000 * 1000 & \"\"", "1000000000000000"),
        ("1000000000000000.0 & \"\"", "1E+15"),
        ("1E+15 & \"\"", "1E+15"),
        ("FORMAT ( 1000000000000000, \"General Number\" )", "1E+15"),
        (
            "FORMAT ( 1000000 * 1000000 * 1000, \"General Number\" )",
            "1E+15",
        ),
        ("-1000000000000000 & \"\"", "-1000000000000000"),
        ("1 / 2 & \"\"", "0.5"),
        ("2 + 2 & \"\"", "4"),
        (
            "VAR n = 1000000 * 1000000 RETURN n * 1000 & \"\"",
            "1000000000000000",
        ),
        ("IF ( 0, \"y\", \"n\" )", "n"),
        ("IF ( 1, \"y\", \"n\" )", "y"),
        ("IF ( 1 = 1.0, \"y\", \"n\" )", "y"),
        ("IF ( 1 == 1.0, \"y\", \"n\" )", "y"),
        (
            "1 / 3 & \"|\" & 1000000 * 1000000 * 1000 & \"|\" & 10 / 3 * 1000000000000000000",
            "0.333333333333333|1000000000000000|3.33333333333333E+18",
        ),
    ];
    for (i, (expr, _)) in want.iter().enumerate() {
        let id = format!("m:int-{i}");
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: id.clone(),
            name: id.clone(),
            expression: (*expr).into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    let overflow = ["9223372036854775807 + 1", "10000000000 * 10000000000"];
    for (i, expr) in overflow.iter().enumerate() {
        let id = format!("m:int-overflow-{i}");
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: id.clone(),
            name: id.clone(),
            expression: (*expr).into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| {
                matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)
            })
            .map(|c| c.data_type)
    };
    for (i, (expr, text)) in want.iter().enumerate() {
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: format!("m:int-{i}"),
                },
                aggregation: None,
                display_name: None,
            }],
            ..Default::default()
        };
        let interp = interp::run(&f.model, &f.data, &q).unwrap();
        let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
        let got = arrow_values(f.db.arrow(&sql).unwrap());
        assert_eq!(interp, vec![vec![t(text)]], "{expr}");
        assert_eq!(got, vec![vec![t(text)]], "{expr}\n{sql}");
    }
    // The conformance card, quantity included: Power BI's recorded answer.
    let q = VisualQuery {
        values: vec![Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: "m:Number Texts".into(),
            },
            aggregation: None,
            display_name: None,
        }],
        ..Default::default()
    };
    let power_bi = "0.333333333333333|3.33333333333333E-05|3.33333333333333E-04|0.0000333333|1000000000000000|3.33333333333333E+18|-0.666666666666667|123456.5|38.4285714285714";
    assert_eq!(
        interp::run(&f.model, &f.data, &q).unwrap(),
        vec![vec![t(power_bi)]]
    );
    let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
    assert_eq!(
        arrow_values(f.db.arrow(&sql).unwrap()),
        vec![vec![t(power_bi)]]
    );
    // Past i64 is an error in both engines, which is what Power BI does.
    for (i, expr) in overflow.iter().enumerate() {
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: format!("m:int-overflow-{i}"),
                },
                aggregation: None,
                display_name: None,
            }],
            ..Default::default()
        };
        assert!(interp::run(&f.model, &f.data, &q).is_err(), "{expr}");
        let sql = visual::compile(&f.model, &schema, &q).unwrap().sql;
        assert!(f.db.arrow(&sql).is_err(), "{expr}\n{sql}");
    }
}

/// Row-level security: with role filters on Store and Product, every measure agrees,
/// and ALL inside a measure doesn't see past them.
#[test]
fn security_filters_agree_with_the_reference_interpreter() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let security = vec![
        visual::RowFilter {
            table: "Store".into(),
            expression: "Store[Region] <> \"North\"".into(),
        },
        visual::RowFilter {
            table: "Product".into(),
            expression: "Product[Category] <> \"Apparel\"".into(),
        },
    ];
    let mut failures = Vec::new();
    for (name, _) in MEASURES {
        for (shape, base) in shapes(&f.model) {
            let q = VisualQuery {
                values: vec![Projection {
                    field: FieldRef::Measure {
                        table: "Sales".into(),
                        measure: format!("m:{name}"),
                    },
                    aggregation: None,
                    display_name: None,
                }],
                security: security.clone(),
                ..base
            };
            let expected = interp::run(&f.model, &f.data, &q).map(canonical);
            let got = visual::compile(&f.model, &schema, &q)
                .map_err(|e| e.to_string())
                .and_then(|c| f.db.arrow(&c.sql).map_err(|e| e.to_string()))
                .map(|b| canonical(arrow_values(b)));
            match (expected, got) {
                (Ok(e), Ok(g)) => {
                    let ok = g.len() == e.len()
                        && g.iter()
                            .zip(&e)
                            .all(|(a, b)| a.iter().zip(b).all(|(x, y)| same(x, y)));
                    if !ok {
                        failures.push(format!(
                            "{name} / {shape}:\n  expected:\n    {}\n  got:\n    {}",
                            show(&e).replace('\n', "\n    "),
                            show(&g).replace('\n', "\n    ")
                        ));
                    }
                }
                // Both fail: the measure errors, as in Power BI.
                (Err(_), Err(_)) => {}
                (e, g) => {
                    failures.push(format!("{name} / {shape}: {:?} vs {:?}", e.err(), g.err()))
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} cases differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    // All products, as the role sees them: no Apparel.
    let q = VisualQuery {
        values: vec![Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: "m:Product Count".into(),
            },
            aggregation: None,
            display_name: None,
        }],
        security,
        ..Default::default()
    };
    assert_eq!(
        interp::run(&f.model, &f.data, &q).unwrap(),
        vec![vec![n(5.0)]]
    );
}

/// Calculated columns that aggregate (v1.5): fixed cases on every kind of table.
const COLUMNS: &[(&str, &str)] = &[
    (
        "Sales",
        "VAR own = Sales[ProductKey] VAR alike = FILTER ( Sales, Sales[ProductKey] = own ) RETURN SUMX ( VALUES ( Store[StoreKey] ), COUNTROWS ( FILTER ( alike, Sales[StoreKey] = Store[StoreKey] ) ) * Store[StoreKey] )",
    ),
    (
        "Product",
        "VAR _top = TOPN ( 2, ALL ( Product[Product] ), [Quantity] ) RETURN CALCULATE ( [Quantity], TOPN ( 1, _top, [Quantity] + 0 ) )",
    ),
    // Date/time arithmetic in a row.
    ("Sales", "Sales[OrderedAt] + 3"),
    ("Sales", "RELATED ( 'Date'[Date] ) - 0.25"),
    (
        "Sales",
        "IF ( Sales[OrderedAt] < RELATED ( 'Date'[Date] ) - 14, 1, 0 )",
    ),
    ("Sales", "Sales[OrderedAt] - RELATED ( 'Date'[Date] )"),
    (
        "Sales",
        "DATEDIFF ( Sales[OrderedAt], RELATED ( 'Date'[Date] ), DAY )",
    ),
    // Parent-child paths.
    (
        "Account",
        "PATH ( Account[AccountKey], Account[ParentKey] )",
    ),
    (
        "Account",
        "PATHITEM ( PATH ( Account[AccountKey], Account[ParentKey] ), 2, INTEGER )",
    ),
    (
        "Account",
        "PATHLENGTH ( PATH ( Account[AccountKey], Account[ParentKey] ) )",
    ),
    (
        "Account",
        "LOOKUPVALUE ( Account[Name], Account[AccountKey], PATHITEM ( PATH ( Account[AccountKey], Account[ParentKey] ), 1, INTEGER ) )",
    ),
    (
        "Account",
        "PATHCONTAINS ( PATH ( Account[AccountKey], Account[ParentKey] ), 2 )",
    ),
    (
        "Account",
        "PATHITEMREVERSE ( PATH ( Account[AccountKey], Account[ParentKey] ), 2 )",
    ),
    // Context transition: the row becomes a filter.
    ("Product", "CALCULATE ( SUM ( Sales[Amount] ) )"),
    ("Product", "COUNTROWS ( RELATEDTABLE ( Sales ) )"),
    (
        "Product",
        "SUMX ( RELATEDTABLE ( Sales ), Sales[Qty] * Sales[Price] )",
    ),
    ("Product", "[Quantity]"),
    ("Product", "[Avg Per Category]"),
    ("Product", "MEDIANX ( RELATEDTABLE ( Sales ), Sales[Qty] )"),
    (
        "Product",
        "PERCENTILEX.INC ( RELATEDTABLE ( Sales ), Sales[Price], 0.8 )",
    ),
    ("Product", "STDEVX.P ( RELATEDTABLE ( Sales ), Sales[Qty] )"),
    ("Sales", "CEILING ( Sales[Price] * 1.07, 0.05 )"),
    ("Product", "CONTAINSSTRING ( Product[Product], \"e\" )"),
    (
        "Sales",
        "HOUR ( Sales[OrderedAt] ) + MINUTE ( Sales[OrderedAt] ) / 100",
    ),
    ("Sales", "WEEKNUM ( RELATED ( 'Date'[Date] ), 2 )"),
    (
        "Sales",
        "NETWORKDAYS ( RELATED ( 'Date'[Date] ), Sales[OrderedAt] + 10 )",
    ),
    (
        "Product",
        "REPLACE ( Product[Product], 2, 1, \"_\" ) & EXACT ( Product[Color], \"Red\" )",
    ),
    (
        "Product",
        "SEARCH ( \"a\", Product[Product], 1, 0 ) + FIND ( \"e\", Product[Product], 1, 0 )",
    ),
    ("Sales", "POWER ( Sales[Qty], 2 ) + SIGN ( Sales[Qty] - 3 )"),
    // No transition: the whole table.
    ("Product", "SUM ( Sales[Amount] )"),
    ("Product", "COUNTROWS ( Product )"),
    (
        "Product",
        "DIVIDE ( CALCULATE ( SUM ( Sales[Amount] ) ), CALCULATE ( SUM ( Sales[Amount] ), ALLEXCEPT ( Product, Product[Category] ) ) )",
    ),
    // Earlier rows.
    (
        "Product",
        "COUNTROWS ( FILTER ( Product, Product[ListPrice] > EARLIER ( Product[ListPrice] ) ) ) + 1",
    ),
    ("Product", "RANKX ( ALL ( Product ), Product[ListPrice] )"),
    (
        "Product",
        "VAR p = Product[ListPrice] RETURN COUNTROWS ( FILTER ( ALL ( Product ), Product[ListPrice] <= p ) )",
    ),
    (
        "Product",
        "SUMX ( FILTER ( Product, Product[Category] = EARLIER ( Product[Category] ) && Product[ListPrice] <= EARLIER ( Product[ListPrice] ) ), Product[ListPrice] )",
    ),
    (
        "Product",
        "LOOKUPVALUE ( Product[Product], Product[ListPrice], Product[ListPrice] + 0 )",
    ),
    // A fact table without a key: the row's columns are the filter.
    ("Sales", "[Quantity]"),
    (
        "Sales",
        "DIVIDE ( Sales[Amount], CALCULATE ( SUM ( Sales[Amount] ), ALLEXCEPT ( Sales, Sales[ProductKey] ) ) )",
    ),
    (
        "Sales",
        "CALCULATE ( COUNTROWS ( Sales ), ALLEXCEPT ( Sales, Sales[ProductKey] ) )",
    ),
    (
        "Sales",
        "Sales[Qty] * RELATED ( Product[ListPrice] ) - SUM ( Sales[Qty] )",
    ),
    (
        "Sales",
        "COUNTROWS ( FILTER ( Sales, Sales[ProductKey] = EARLIER ( Sales[ProductKey] ) && Sales[OrderId] <= EARLIER ( Sales[OrderId] ) ) )",
    ),
    ("Targets", "CALCULATE ( COUNTROWS ( Targets ) )"),
    ("Store", "CALCULATE ( [Sales Amount] )"),
    ("Store", "RANKX ( ALL ( Store ), CALCULATE ( [Quantity] ) )"),
    ("Date", "CALCULATE ( [Quantity] )"),
    (
        "Date",
        "CALCULATE ( [Quantity], FILTER ( ALL ( Date ), Date[Date] <= EARLIER ( Date[Date] ) ) )",
    ),
    ("Date", "CALCULATE ( [Quantity], DATESYTD ( Date[Date] ) )"),
];

#[test]
fn calculated_columns_agree_with_the_reference_interpreter() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let mut failures = Vec::new();
    for (table, expr) in COLUMNS {
        let expected = match interp::calculated_column(&f.model, &f.data, table, expr) {
            Ok(v) => v,
            Err(e) => {
                failures.push(format!("{table}: {expr}: the interpreter failed: {e}"));
                continue;
            }
        };
        let got = visual::calculated_column(&f.model, &schema, table, expr)
            .map_err(|e| e.to_string())
            .and_then(|(sql, _)| {
                f.db.arrow(&format!("SELECT v FROM ({sql}) ORDER BY rid"))
                    .map_err(|e| format!("{e}\n{sql}"))
            })
            .map(|b| {
                arrow_values(b)
                    .into_iter()
                    .map(|mut r| r.remove(0))
                    .collect::<Vec<_>>()
            });
        match got {
            Ok(g)
                if g.len() == expected.len()
                    && g.iter().zip(&expected).all(|(a, b)| same(a, b)) => {}
            Ok(g) => failures.push(format!(
                "{table}: {expr}:\n  expected: {expected:?}\n  got:      {g:?}"
            )),
            Err(e) => failures.push(format!("{table}: {expr}: {e}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} columns differ:\n\n{}",
        failures.len(),
        COLUMNS.len(),
        failures.join("\n\n")
    );
}

/// Random calculated columns: the random measures evaluated per row, with context
/// transition (CALCULATE) and without, plus row and earlier-row pieces.
#[test]
fn random_calculated_columns_agree_with_the_reference_interpreter() {
    let cases: usize = std::env::var("CHARTED_DAX_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .map(|n: usize| n / 4)
        .unwrap_or(64);
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let tables: &[(&str, &[&str])] = &[
        (
            "Product",
            &[
                "Product[ListPrice]",
                "COUNTROWS ( FILTER ( Product, Product[ListPrice] < EARLIER ( Product[ListPrice] ) ) )",
                "CALCULATE ( SUM ( Sales[Qty] ), ALLEXCEPT ( Product, Product[Category] ) )",
                "MAXX ( RELATEDTABLE ( Sales ), Sales[Price] )",
            ],
        ),
        (
            "Store",
            &[
                "LEN ( Store[Region] )",
                "COUNTROWS ( RELATEDTABLE ( Targets ) )",
            ],
        ),
        (
            "Date",
            &[
                "Date[MonthNumber]",
                "CALCULATE ( [Orders], FILTER ( ALL ( Date ), Date[Date] <= EARLIER ( Date[Date] ) ) )",
            ],
        ),
    ];
    let mut r = Rng(0x05EE_DC01);
    let mut failures = Vec::new();
    for i in 0..cases {
        let (table, pieces) = tables[r.below(tables.len())];
        let measure = random_expr(&mut r, 2);
        let expr = match r.below(4) {
            0 => format!("CALCULATE ( {measure} )"),
            1 => measure,
            2 => format!("{} + CALCULATE ( {measure} )", r.pick(pieces)),
            _ => format!(
                "IF ( {} > 2, {}, CALCULATE ( {measure} ) )",
                r.pick(pieces),
                r.pick(pieces)
            ),
        };
        let expected = interp::calculated_column(&f.model, &f.data, table, &expr);
        let got = visual::calculated_column(&f.model, &schema, table, &expr)
            .map_err(|e| e.to_string())
            .and_then(|(sql, _)| {
                f.db.arrow(&format!("SELECT v FROM ({sql}) ORDER BY rid"))
                    .map_err(|e| e.to_string())
            })
            .map(|b| {
                arrow_values(b)
                    .into_iter()
                    .map(|mut x| x.remove(0))
                    .collect::<Vec<_>>()
            });
        match (expected, got) {
            (Ok(e), Ok(g)) if g.len() == e.len() && g.iter().zip(&e).all(|(a, b)| same(a, b)) => {}
            (Ok(e), Ok(g)) => failures.push(format!(
                "#{i} {table}: {expr}\n  expected: {e:?}\n  got:      {g:?}"
            )),
            // A gapped DATEADD errors on both sides. Any other interpreter error is a failure.
            (Err(e), Err(g)) if e.contains("contiguous") && g.contains("contiguous") => {}
            (Err(e), got) => failures.push(format!(
                "#{i} {table}: {expr}: the interpreter failed ({e}) but the SQL didn't ({got:?})"
            )),
            (_, Err(e)) => failures.push(format!("#{i} {table}: {expr}: {e}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {cases} random columns differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// Calculated tables: the rows of table expressions evaluated with no filters.
const TABLES: &[&str] = &[
    "Product",
    "VALUES ( Product[Category] )",
    "ALL ( Date[Year], Date[Quarter] )",
    "FILTER ( Product, Product[ListPrice] > 100 )",
    "FILTER ( VALUES ( Product[Product] ), [Quantity] > 10 )",
    "TOPN ( 3, VALUES ( Product[Product] ), [Sales Amount] )",
    "CALCULATETABLE ( VALUES ( Store[Region] ), Product[Category] = \"Camping\" )",
    "CALCULATETABLE ( Targets, Store[Region] = \"North\" )",
    "ADDCOLUMNS ( VALUES ( Product[Category] ), \"Sales\", [Sales Amount] )",
    "SUMMARIZECOLUMNS ( Product[Category], Date[Year], \"Qty\", [Quantity] )",
    "SUMMARIZECOLUMNS ( Product[Category], Store[Region], FILTER ( ALL ( Date[Year] ), Date[Year] = 2025 ), \"Orders\", [Orders] )",
    "SUMMARIZE ( Sales, Product[Category], Store[Region] )",
    "SELECTCOLUMNS ( Product, \"Name\", Product[Product], \"Double Price\", Product[ListPrice] * 2 )",
    "CALENDAR ( DATE ( 2025, 1, 1 ), DATE ( 2025, 1, 31 ) )",
    "CALENDAR ( MIN ( Date[Date] ), MAX ( Date[Date] ) )",
    "GENERATESERIES ( 0, 1, 0.25 )",
    "{ 10, 20, 30 }",
    "{ ( \"Quantity\", NAMEOF ( [Quantity] ), 0 ), ( \"Category\", NAMEOF ( Product[Category] ), 1 ) }",
    "TOPN ( 2, ADDCOLUMNS ( VALUES ( Product[Category] ), \"Q\", [Quantity] ), [Q] )",
    "GENERATE ( VALUES ( Product[Category] ), TOPN ( 1, VALUES ( Store[Region] ), [Quantity] ) )",
    "GENERATE ( VALUES ( Date[Year] ), SUMMARIZECOLUMNS ( Product[Color], \"Q\", [Quantity] ) )",
    "CROSSJOIN ( VALUES ( Product[Category] ), VALUES ( Store[Region] ), { 1, 2 } )",
    "ROW ( \"Quantity\", [Quantity], \"Best\", MAXX ( VALUES ( Product[Category] ), [Quantity] ) )",
    "DATATABLE ( \"Name\", STRING, \"Size\", INTEGER, \"Price\", CURRENCY, \"New\", BOOLEAN, \"Since\", DATETIME, { { \"a\", 1, 2.5, TRUE, \"2025-01-31\" }, { BLANK (), -3, 4, FALSE, BLANK () } } )",
    "GENERATE ( GENERATESERIES ( 1, 3 ), FILTER ( VALUES ( Product[ProductKey] ), Product[ProductKey] <= [Value] ) )",
];

#[test]
fn calculated_tables_agree_with_the_reference_interpreter() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns.iter().find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)).map(|c| c.data_type)
    };
    let mut failures = Vec::new();
    for expr in TABLES {
        let expected = match interp::calculated_table(&f.model, &f.data, expr) {
            Ok(t) => t,
            Err(e) => {
                failures.push(format!("{expr}: the interpreter failed: {e}"));
                continue;
            }
        };
        let got = visual::calculated_table(&f.model, &schema, expr)
            .map_err(|e| e.to_string())
            .and_then(|(sql, shape)| {
                f.db.arrow(&sql)
                    .map(|b| (shape, arrow_values(b)))
                    .map_err(|e| format!("{e}\n{sql}"))
            });
        match got {
            Ok((shape, rows)) => {
                let names: Vec<String> = shape.iter().map(|(n, _)| n.clone()).collect();
                if names != expected.columns {
                    failures.push(format!(
                        "{expr}: columns {names:?} vs {:?}",
                        expected.columns
                    ));
                }
                let (g, e) = (canonical(rows), canonical(expected.rows.clone()));
                let ok = g.len() == e.len()
                    && g.iter().zip(&e).all(|(a, b)| {
                        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
                    });
                if !ok {
                    failures.push(format!(
                        "{expr}:\n  expected:\n    {}\n  got:\n    {}",
                        show(&e).replace('\n', "\n    "),
                        show(&g).replace('\n', "\n    ")
                    ));
                }
            }
            Err(e) => failures.push(format!("{expr}: {e}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} tables differ:\n\n{}",
        failures.len(),
        TABLES.len(),
        failures.join("\n\n")
    );
}

fn col_field(table: &str, name: &str) -> Projection {
    Projection {
        field: FieldRef::Column {
            table: table.into(),
            column: format!("{table}.{name}"),
        },
        aggregation: None,
        display_name: None,
    }
}

fn basic_filter(table: &str, name: &str, values: Vec<Option<String>>) -> QueryFilter {
    QueryFilter {
        field: col_field(table, name),
        filter: FilterKind::Basic {
            values,
            exclude: false,
        },
    }
}

fn with_measure(model: &Model, name: &str, expression: &str) -> Model {
    let mut model = model.clone();
    model.table_mut("Sales").unwrap().measures.push(Measure {
        id: format!("m:{name}"),
        name: name.into(),
        expression: expression.into(),
        language: ExpressionLanguage::Dax,
        description: None,
        format_string: None,
        display_folder: None,
        hidden: false,
        extras: Default::default(),
    });
    model
}

/// SQL and the interpreter, for one measure in one shape.
fn both(f: &Fixture, model: &Model, measure: &str, query: VisualQuery) -> Vec<Vec<Value>> {
    let q = VisualQuery {
        values: vec![Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: format!("m:{measure}"),
            },
            aggregation: None,
            display_name: None,
        }],
        ..query
    };
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column))
            .map(|c| c.data_type)
    };
    let expected = canonical(interp::run(model, &f.data, &q).unwrap());
    let compiled = visual::compile(model, &schema, &q).unwrap();
    let got = canonical(arrow_values(f.db.arrow(&compiled.sql).unwrap()));
    assert_eq!(show(&got), show(&expected), "{measure}\n{}", compiled.sql);
    got
}

/// Whole rows of a table as a CALCULATE filter are rows of its expanded table: they filter
/// the tables they look up as well, and replace the filters those had. Power BI Desktop's
/// answer to the first ("Row Then Sales Rows", December 2026) is 680, four times the
/// quantity of the 170 pieces in sales of more than three.
#[test]
fn whole_rows_filter_the_tables_they_look_up() {
    let f = fixture();
    let card = || VisualQuery::default();
    let by_category = || VisualQuery {
        groups: vec![col_field("Product", "Category")],
        ..Default::default()
    };
    let filter = "FILTER ( Sales, Sales[Qty] > 3 )";
    let all = "FILTER ( ALL ( Sales ), Sales[Qty] > 3 )";
    let mut cases: Vec<(String, VisualQuery, &str)> = vec![
        // In a row, which the filter's own tables forget.
        (
            format!("SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity], {filter} ) )"),
            card(),
            "680",
        ),
        // The same rows from a variable, which another context reads.
        (
            format!(
                "VAR big = {filter} RETURN SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity], big ) )"
            ),
            card(),
            "680",
        ),
        // All of the sales, so every category has the whole.
        (
            format!("CALCULATE ( [Quantity], {all} )"),
            by_category(),
            "\u{2205} | 170\n\"Apparel\" | 170\n\"Camping\" | 170\n\"Footwear\" | 170",
        ),
        // Narrowed instead with KEEPFILTERS.
        (
            format!(
                "CALCULATE ( [Quantity], {all} ) - CALCULATE ( [Quantity], KEEPFILTERS ( {all} ) )"
            ),
            VisualQuery {
                filters: vec![basic_filter(
                    "Product",
                    "Category",
                    vec![Some("Camping".into())],
                )],
                ..Default::default()
            },
            "",
        ),
        // Products and days that such sales have, where the sales aren't what is counted.
        (
            "CALCULATE ( COUNTROWS ( Product ), FILTER ( Sales, Sales[Price] > 200 ) )".into(),
            card(),
            "",
        ),
        (
            "CALCULATE ( COUNTROWS ( Product ), FILTER ( Sales, Sales[OrderId] <= 3 ) )".into(),
            card(),
            "",
        ),
        // The table is what is filtered: its columns say so, and the key keeps its value
        // when a filter on another column goes.
        (
            format!(
                "CALCULATE ( IF ( ISFILTERED ( Product[Color] ), 1, 0 ) + IF ( ISFILTERED ( Store ), 10, 0 ), {filter} )"
            ),
            card(),
            "11",
        ),
        (
            format!(
                "CALCULATE ( CALCULATE ( [Quantity], ALL ( Product[Category] ) ), {filter} ) - CALCULATE ( [Quantity], {filter} )"
            ),
            by_category(),
            "",
        ),
        // The target of one sale's month and shop, together.
        (String::new(), card(), ""),
    ];
    // What the sales themselves say, for the cases above without a number.
    let sales = &f.data.tables["Sales"];
    let at = |name: &str| sales.columns.iter().position(|c| c == name).unwrap();
    let number = |r: &Vec<Value>, c: &str| match &r[at(&format!("Sales.{c}"))] {
        Value::Num(x) => *x,
        Value::Int(x) => *x as f64,
        _ => 0.0,
    };
    let products = |keep: &dyn Fn(&Vec<Value>) -> bool| {
        let mut keys: Vec<i64> = (sales.rows.iter())
            .filter(|r| keep(r))
            .map(|r| number(r, "ProductKey") as i64)
            .filter(|k| *k <= 8)
            .collect();
        keys.sort_unstable();
        keys.dedup();
        keys.len().to_string()
    };
    let camping: f64 = (sales.rows.iter())
        .filter(|r| number(r, "Qty") > 3.0 && number(r, "ProductKey") <= 3.0)
        .map(|r| number(r, "Qty"))
        .sum();
    let (dear, first) = (
        products(&|r| number(r, "Price") > 200.0),
        products(&|r| number(r, "OrderId") <= 3.0),
    );
    let others = (170.0 - camping).to_string();
    // The first order whose month and shop have a target.
    let targets = &f.data.tables["Targets"].rows;
    let (order, target) = (sales.rows.iter())
        .find_map(|r| {
            let of = |t: &&Vec<Value>| {
                t[0].key() == r[at("Sales.OrderDateKey")].key()
                    && t[1].key() == r[at("Sales.StoreKey")].key()
            };
            let target = targets.iter().find(of)?[2].key()?;
            Some((number(r, "OrderId"), target))
        })
        .expect("an order with a target");
    cases[3].2 = &others;
    cases[4].2 = &dear;
    cases[5].2 = &first;
    cases[8].0 = format!("CALCULATE ( [Target], FILTER ( Sales, Sales[OrderId] = {order} ) )");
    cases[8].2 = &target;
    let zero = "\"Apparel\" | 0\n\"Camping\" | 0\n\"Footwear\" | 0";
    cases[7].2 = zero;
    for (i, (expression, query, want)) in cases.into_iter().enumerate() {
        let name = format!("Rows {i}");
        let got = both(
            &f,
            &with_measure(&f.model, &name, &expression),
            &name,
            query,
        );
        let got: Vec<String> = got
            .iter()
            .map(|r| {
                let cells = r.iter().map(told);
                cells.collect::<Vec<String>>().join(" | ")
            })
            .collect();
        assert_eq!(got.join("\n"), want, "{expression}");
    }
}

/// Questions the golden measures leave open, as Power BI Desktop 2.154.956.0 answered them on
/// 27 December 2026: rows as it gave them, sorted.
#[test]
fn power_bi_desktop_answered_these() {
    let f = fixture();
    let blank = "\u{2205}";
    let each = format!("{blank} | 170\n\"Apparel\" | 170\n\"Camping\" | 170\n\"Footwear\" | 170");
    let colors = format!(
        "{blank} | \"blank\"\n\"Boots\" | \"Brown\"\n\"Cap\" | \"blank\"\n\"Jacket\" | \"Red\"\n\"Lamp\" | \"Green\"\n\"Sandals\" | \"Black\"\n\"Scarf\" | \"Red\"\n\"Stove\" | \"Black\"\n\"Tent\" | \"Green\""
    );
    let cases: &[(&str, Option<&str>, &str)] = &[
        // A column's blanks count in MEDIANX, though not in MEDIAN.
        ("MEDIAN ( Sales[Amount] )", None, "190"),
        ("PERCENTILE.INC ( Sales[Amount], 0.6 )", None, "240"),
        (
            "IFERROR ( MEDIANX ( Sales, Sales[Amount] ), -1 )",
            None,
            "155",
        ),
        ("MEDIANX ( Sales, Sales[Amount] )", None, "155"),
        ("MEDIANX ( Sales, Sales[Amount] + 0 )", None, "155"),
        ("PERCENTILEX.INC ( Sales, Sales[Amount], 0.9 )", None, "600"),
        // Whole rows filter the tables they look up.
        (
            "CALCULATE ( [Quantity], FILTER ( ALL ( Sales ), Sales[Qty] > 3 ) )",
            Some("Category"),
            &each,
        ),
        (
            "CALCULATE ( [Quantity], KEEPFILTERS ( FILTER ( ALL ( Sales ), Sales[Qty] > 3 ) ) )",
            Some("Category"),
            "\"Apparel\" | 69\n\"Camping\" | 47\n\"Footwear\" | 54",
        ),
        (
            "CALCULATE ( COUNTROWS ( Product ), FILTER ( Sales, Sales[OrderId] <= 3 ) )",
            None,
            "3",
        ),
        (
            "CALCULATE ( COUNTROWS ( Product ), Sales )",
            Some("Category"),
            "\"Apparel\" | 3\n\"Camping\" | 3\n\"Footwear\" | 2",
        ),
        // No row in Power BI: a card's blank.
        (
            "CALCULATE ( [Target], FILTER ( Sales, Sales[OrderId] = 1 ) )",
            None,
            blank,
        ),
        (
            "VAR _big = FILTER ( Sales, Sales[Qty] > 3 ) RETURN SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Quantity], _big ) )",
            None,
            "680",
        ),
        (
            "CALCULATE ( IF ( ISFILTERED ( Product[Color] ), 1, 0 ), FILTER ( Sales, Sales[Qty] > 3 ) )",
            None,
            "1",
        ),
        ("IFERROR ( 0 / 0, 9999 )", None, "9999"),
        ("IFERROR ( 1e300 * 1e300, 9999 )", None, "9999"),
        ("IFERROR ( 1 / ( 1 / 0 ), 9999 )", None, "0"),
        (
            "IF ( ISBLANK ( LASTNONBLANK ( Product[Color], 1 ) ), \"blank\", LASTNONBLANK ( Product[Color], 1 ) )",
            Some("Product"),
            &colors,
        ),
        ("FORMAT ( TRUE (), \"General Number\" )", None, "\"-1\""),
        (
            "FORMAT ( -5, \"Currency\", \"en-AU\" ) & \" \" & FORMAT ( -5, \"Currency\", \"en-GB\" ) & \" \" & FORMAT ( -5, \"Currency\", \"de-DE\" ) & \" \" & FORMAT ( -5, \"Currency\", \"da-DK\" )",
            None,
            "\"-$5.00 -£5.00 -5,00 € -5,00 kr.\"",
        ),
        (
            "FORMAT ( DATE ( 2025, 1, 5 ), \"ddd\", \"es-ES\" ) & \" \" & FORMAT ( DATE ( 2025, 1, 6 ), \"ddd\", \"es-ES\" ) & \" \" & FORMAT ( DATE ( 2025, 1, 11 ), \"ddd\", \"es-ES\" )",
            None,
            "\"do. lu. sá.\"",
        ),
    ];
    let mut wrong = Vec::new();
    for (i, (expression, group, want)) in cases.iter().enumerate() {
        let name = format!("Asked {i}");
        let query = VisualQuery {
            groups: group.iter().map(|c| col_field("Product", c)).collect(),
            ..Default::default()
        };
        let mut got: Vec<String> =
            both(&f, &with_measure(&f.model, &name, expression), &name, query)
                .iter()
                .map(|r| r.iter().map(told).collect::<Vec<_>>().join(" | "))
                .collect();
        got.sort_by_key(|r| !r.starts_with(blank));
        if got.join("\n") != *want {
            wrong.push(format!("{expression}\n{}\nnot\n{want}", got.join("\n")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

fn told(v: &Value) -> String {
    match v {
        Value::Blank => "\u{2205}".into(),
        Value::Num(x) => x.to_string(),
        Value::Int(x) => x.to_string(),
        Value::Text(s) => format!("{s:?}"),
        Value::Bool(b) => b.to_string(),
    }
}

/// A number that is infinite or not a number is an error to IFERROR and ISERROR, though not
/// on its own; an infinity that becomes something else isn't.
#[test]
fn iferror_catches_a_division_by_zero() {
    let f = fixture();
    for (i, (expression, want)) in [
        ("IFERROR ( 1 / 0, 9999 )", 9999.0),
        ("IFERROR ( -1 / 0, 9999 )", 9999.0),
        ("IFERROR ( 0 / 0, 9999 )", 9999.0),
        ("IFERROR ( [Quantity] / ( [Quantity] - [Quantity] ), 9999 )", 9999.0),
        ("IFERROR ( 6 / 3, 9999 )", 2.0),
        ("IFERROR ( IFERROR ( 1 / 0, 1 / 0 ), 5 )", 5.0),
        ("IFERROR ( LEN ( FORMAT ( 1 / 0, \"0\" ) ), 9999 )", 3.0),
        ("IF ( ISERROR ( 1 / 0 ), 1, 2 )", 1.0),
        ("IF ( ISERROR ( 1 / 1 ), 1, 2 )", 2.0),
        ("SUMX ( Product, IFERROR ( 1 / ( Product[ProductKey] - 1 ), 100 ) ) - 100 - ( 1 + 1 / 2 + 1 / 3 + 1 / 4 + 1 / 5 + 1 / 6 + 1 / 7 )", 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("Caught {i}");
        let model = with_measure(&f.model, &name, expression);
        let got = both(&f, &model, &name, VisualQuery::default());
        assert!(
            matches!(got[0][0], Value::Num(x) if (x - want).abs() < 1e-9),
            "{expression}: {}",
            show(&got)
        );
    }
}

/// Rows alike in every column are still separate rows of an iterated table, and of one a
/// variable holds: each is counted once, not once for every row like it.
#[test]
fn rows_alike_are_separate_rows() {
    let mut f = fixture();
    f.db.execute("INSERT INTO targets VALUES (202502, 1, 1210)")
        .unwrap();
    f.data
        .tables
        .get_mut("Targets")
        .unwrap()
        .rows
        .push(vec![n(202502.0), n(1.0), n(1210.0)]);
    for (i, expression) in [
        "SUMX ( Targets, SUMX ( VALUES ( Store[Region] ), Targets[Target] ) )",
        "VAR here = Targets RETURN SUMX ( here, COUNTROWS ( FILTER ( here, Targets[Target] = 1210 ) ) )",
        "VAR here = SELECTCOLUMNS ( Targets, \"T\", Targets[Target] ) RETURN SUMX ( here, VAR own = [T] RETURN COUNTROWS ( FILTER ( here, [T] > own ) ) )",
        "SUMX ( { 1, 1, 2 }, COUNTROWS ( FILTER ( Targets, Targets[StoreKey] > [Value] ) ) )",
        "SUMX ( GENERATE ( { 1, 1 }, VALUES ( Store[Region] ) ), COUNTROWS ( FILTER ( Targets, Targets[StoreKey] > [Value] ) ) )",
    ]
    .iter()
    .enumerate()
    {
        let name = format!("Alike {i}");
        let model = with_measure(&f.model, &name, expression);
        for (_, shape) in shapes(&model) {
            both(&f, &model, &name, shape);
        }
    }
}

/// `ALLSELECTED` of a date table's date column ignores a filter on another column of
/// that table, as Power BI does. `ALLSELECTED` of the whole table keeps it, and a
/// filter on the date column itself stays. A filter on another table stays too.
#[test]
fn allselected_of_the_date_column_ignores_a_filter_on_another_column() {
    let f = fixture();
    let shape = |name: &str| {
        shapes(&f.model)
            .into_iter()
            .find(|(n, _)| *n == name)
            .unwrap()
            .1
    };
    let n = |x: f64| Value::Num(x);
    let text = |s: &str| Value::Text(s.into());
    let expect = |rows: Vec<Vec<Value>>| show(&canonical(rows));

    // The two conformance queries. Power BI's running total matches ALL ( Date[Date] ),
    // which already agreed: prior years are included up to the visible max date.
    let region = shape("by region in 2025");
    let running = both(&f, &f.model, "Running Qty", region.clone());
    let all_time = both(&f, &f.model, "Running Qty All Time", region.clone());
    assert_eq!(show(&running), show(&all_time));
    assert_eq!(
        show(&running),
        expect(vec![
            vec![text("North"), n(71.0)],
            vec![text("South"), n(86.0)],
            vec![text("Online"), n(112.0)],
        ])
    );

    let month = shape("by month in 2025, camping");
    let running = both(&f, &f.model, "Running Qty", month.clone());
    let all_time = both(&f, &f.model, "Running Qty All Time", month);
    assert_eq!(show(&running), show(&all_time));
    assert_eq!(
        show(&running),
        expect(
            [
                33.0, 33.0, 41.0, 51.0, 51.0, 61.0, 72.0, 72.0, 78.0, 82.0, 82.0, 82.0
            ]
            .into_iter()
            .enumerate()
            .map(|(i, q)| vec![n(i as f64 + 1.0), n(q)])
            .collect()
        )
    );

    // Within the year, ALLSELECTED of the month column still sees the year filter.
    let in_year = both(&f, &f.model, "Running Qty In Year", region);
    assert_eq!(
        show(&in_year),
        expect(vec![
            vec![text("North"), n(48.0)],
            vec![text("South"), n(51.0)],
            vec![text("Online"), n(88.0)],
        ])
    );

    let year = basic_filter("Date", "Year", vec![Some("2025".into())]);
    let card = |filters: Vec<QueryFilter>| VisualQuery {
        filters,
        ..VisualQuery::default()
    };
    let count = |model: &Model, measure: &str, filters: Vec<QueryFilter>| match &both(
        &f,
        model,
        measure,
        card(filters),
    )[0][0]
    {
        Value::Num(x) => *x,
        other => panic!("{measure}: {other:?}"),
    };

    let dates = with_measure(
        &f.model,
        "Selected Dates",
        "COUNTROWS ( ALLSELECTED ( Date[Date] ) )",
    );
    let table = with_measure(
        &f.model,
        "Selected Date Table",
        "COUNTROWS ( ALLSELECTED ( Date ) )",
    );
    let products = with_measure(
        &f.model,
        "Selected Product Names",
        "COUNTROWS ( ALLSELECTED ( Product[Product] ) )",
    );
    // 24 month-end dates in the fixture, 12 of them in 2025.
    assert_eq!(count(&dates, "Selected Dates", vec![year.clone()]), 24.0);
    // A year filter written in the expression is not a visual filter table: it stays.
    let explicit = with_measure(
        &f.model,
        "Dates In 2025",
        "CALCULATE ( COUNTROWS ( ALLSELECTED ( Date[Date] ) ), Date[Year] = 2025 )",
    );
    assert_eq!(count(&explicit, "Dates In 2025", vec![]), 12.0);
    assert_eq!(
        count(&table, "Selected Date Table", vec![year.clone()]),
        12.0
    );
    // A filter on the date column itself is an explicit filter ALLSELECTED keeps.
    let days = basic_filter(
        "Date",
        "Date",
        vec![Some("2025-01-31".into()), Some("2025-03-31".into())],
    );
    assert_eq!(count(&dates, "Selected Dates", vec![days]), 2.0);
    // A filter on another table is kept: three camping products, not all eight.
    let camping = basic_filter("Product", "Category", vec![Some("Camping".into())]);
    assert_eq!(
        count(&products, "Selected Product Names", vec![camping]),
        3.0
    );

    // A DateTime column on a fact table keeps a sibling visual filter, even when the
    // column is in a relationship. Only a marked date table drops that filter.
    let mut linked = f.model.clone();
    linked.relationships.push(rel(
        "r-ordered-at",
        ("Sales", "OrderedAt"),
        ("Date", "Date"),
        true,
    ));
    let ordered = with_measure(
        &linked,
        "Selected Order Times",
        "COUNTROWS ( ALLSELECTED ( Sales[OrderedAt] ) )",
    );
    let every = with_measure(
        &linked,
        "Every Order Time",
        "COUNTROWS ( ALL ( Sales[OrderedAt] ) )",
    );
    let store = basic_filter("Sales", "StoreKey", vec![Some("1".into())]);
    let selected = count(&ordered, "Selected Order Times", vec![store]);
    let all = count(&every, "Every Order Time", vec![]);
    assert!(
        selected < all,
        "a relationship date column kept the store filter ({selected} of {all})"
    );
}

/// Power BI's TOPN sort puts a blank number between zero and the negatives, so a
/// blank does not tie with zero. Ties at the cut are still all kept, including an
/// all-blank group.
#[test]
fn topn_blank_sorts_between_zero_and_negatives() {
    let f = fixture();
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = f.model.tables.iter().find(|t| t.source == source)?;
        t.columns
            .iter()
            .find(|c| {
                matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column)
            })
            .map(|c| c.data_type)
    };
    let mut model = f.model.clone();
    let add = |model: &mut Model, id: &str, name: &str, expression: &str| {
        model.table_mut("Sales").unwrap().measures.push(Measure {
            id: id.into(),
            name: name.into(),
            expression: expression.into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    };
    add(
        &mut model,
        "m:Signed Top",
        "Signed Top",
        "COUNTROWS ( TOPN ( 1, FILTER ( VALUES ( Product[Product] ), Product[Product] IN { \"Tent\", \"Stove\", \"Lamp\" } ), SWITCH ( Product[Product], \"Tent\", -1, \"Stove\", 0, BLANK () ) ) )",
    );
    add(
        &mut model,
        "m:Signed Top Asc",
        "Signed Top Asc",
        "COUNTROWS ( TOPN ( 2, FILTER ( VALUES ( Product[Product] ), Product[Product] IN { \"Tent\", \"Stove\", \"Lamp\" } ), SWITCH ( Product[Product], \"Tent\", -1, \"Stove\", 0, BLANK () ), ASC ) )",
    );

    let eval = |model: &Model, name: &str, shape_name: &str| -> Vec<Vec<Value>> {
        let value = Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: format!("m:{name}"),
            },
            aggregation: None,
            display_name: None,
        };
        let (_, base) = shapes(model)
            .into_iter()
            .find(|(s, _)| *s == shape_name)
            .unwrap();
        let q = VisualQuery {
            values: vec![value],
            order: (0..base.groups.len())
                .map(|i| OrderBy {
                    target: OrderTarget::Group(i),
                    descending: false,
                })
                .collect(),
            ..base
        };
        let interp_rows = canonical(interp::run(model, &f.data, &q).unwrap());
        let compiled = visual::compile(model, &schema, &q).unwrap();
        let sql_rows = canonical(arrow_values(f.db.arrow(&compiled.sql).unwrap()));
        assert!(
            interp_rows.len() == sql_rows.len()
                && interp_rows.iter().zip(&sql_rows).all(|(a, b)| {
                    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
                }),
            "{name} / {shape_name}:\n  interpreter:\n{}\n  sql:\n{}",
            show(&interp_rows),
            show(&sql_rows)
        );
        sql_rows
    };
    let num = |rows: &[Vec<Value>], at: &[f64]| -> f64 {
        rows.iter()
            .find(|r| {
                at.iter().zip(r.iter()).all(|(want, got)| match got {
                    Value::Num(n) => n == want,
                    _ => false,
                })
            })
            .map(|r| match r.last() {
                Some(Value::Num(n)) => *n,
                _ => panic!("no number"),
            })
            .unwrap_or_else(|| panic!("missing {at:?} in\n{}", show(rows)))
    };

    // Descending: 0 beats blank, which beats -1. Only Stove (0) is kept.
    assert_eq!(num(&eval(&model, "Signed Top", "card"), &[]), 1.0);
    // Ascending top 2: Tent (-1) and Lamp (blank). Stove (0) is strictly worse.
    assert_eq!(num(&eval(&model, "Signed Top Asc", "card"), &[]), 2.0);

    let tens = eval(&f.model, "Top Tens Count", "by year and month");
    // A real zero does not tie with blanks (2024-08 has one small quantity).
    assert_eq!(num(&tens, &[2024.0, 8.0]), 1.0);
    assert_eq!(num(&tens, &[2024.0, 2.0]), 2.0);
    assert_eq!(num(&tens, &[2025.0, 10.0]), 6.0);
    // Every row blank: the tie is kept, including the blank product row.
    assert_eq!(num(&tens, &[2024.0, 11.0]), 9.0);
    assert_eq!(num(&tens, &[2025.0, 12.0]), 9.0);
    let camp = eval(&f.model, "Top Tens Count", "by month in 2025, camping");
    assert_eq!(num(&camp, &[1.0]), 1.0);
    assert_eq!(num(&camp, &[9.0]), 2.0);
    assert_eq!(num(&camp, &[2.0]), 3.0);

    // Numeric ties at the cut are still all kept (Jan 2025 is three products, not two).
    let top2 = eval(&f.model, "Top 2 Products Qty", "by year and month");
    assert_eq!(num(&top2, &[2025.0, 1.0]), 22.0);
    assert_eq!(num(&top2, &[2025.0, 8.0]), 21.0);
    assert_eq!(num(&top2, &[2025.0, 10.0]), 12.0);
}

/// `SUMX ( TOPN ( 2, VALUES ( Product[Product] ), [Quantity] ), [Quantity] )` ranks each
/// product, also under a slicer on Product[Category]: July 2025 camping is Lamp 8 + Stove
/// 2 = 10. Power BI's own visual query says 11 there (Tent's 1 as well) though TOPN keeps
/// two rows in it, and every other way of asking gives 10: see conformance/known.json.
#[test]
fn topn_by_a_bare_measure_ranks_each_row_under_a_slicer_on_the_same_table() {
    let f = fixture();
    let shapes = shapes(&f.model);
    let base = |name: &str| -> VisualQuery {
        shapes
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("missing shape {name}"))
            .1
            .clone()
    };
    let rows = |measure: &str, shape: &str| -> Vec<Vec<Value>> {
        let q = VisualQuery {
            values: vec![Projection {
                field: FieldRef::Measure {
                    table: "Sales".into(),
                    measure: format!("m:{measure}"),
                },
                aggregation: None,
                display_name: None,
            }],
            ..base(shape)
        };
        let schema = |source: &str, column: &str| -> Option<DataType> {
            let t = f.model.tables.iter().find(|t| t.source == source)?;
            t.columns
                .iter()
                .find(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == column))
                .map(|c| c.data_type)
        };
        let expected = canonical(interp::run(&f.model, &f.data, &q).expect(measure));
        let compiled = visual::compile(&f.model, &schema, &q).unwrap_or_else(|e| {
            panic!("{measure} / {shape}: {e}");
        });
        let got = canonical(arrow_values(f.db.arrow(&compiled.sql).unwrap_or_else(
            |e| {
                panic!("{measure} / {shape}: {e}\n{}", compiled.sql);
            },
        )));
        assert!(
            got.len() == expected.len()
                && got.iter().zip(&expected).all(|(a, b)| {
                    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
                }),
            "{measure} / {shape}:\n  interpreter:\n{}\n  sql:\n{}",
            show(&expected),
            show(&got)
        );
        expected
    };
    let at = |rows: &[Vec<Value>], keys: &[Value]| -> f64 {
        let row = rows
            .iter()
            .find(|r| {
                r.len() == keys.len() + 1
                    && r[..keys.len()].iter().zip(keys).all(|(a, b)| same(a, b))
            })
            .unwrap_or_else(|| panic!("no row {keys:?} in {}", show(rows)));
        match row.last() {
            Some(Value::Num(n)) => *n,
            other => panic!("value {other:?} for {keys:?}"),
        }
    };
    let month = |m: f64| Value::Num(m);

    let camping = rows("Top 2 Products Qty", "by month in 2025, camping");
    let want = [
        (1.0, 3.0),
        (3.0, 8.0),
        (4.0, 10.0),
        (6.0, 10.0),
        (7.0, 10.0),
        (9.0, 6.0),
        (10.0, 4.0),
    ];
    assert_eq!(camping.len(), want.len(), "{}", show(&camping));
    for (m, qty) in want {
        assert_eq!(at(&camping, &[month(m)]), qty, "month {m}");
    }

    // No filter on Product, a group-by, and a filter on another table.
    assert_eq!(at(&rows("Top 2 Products Qty", "card"), &[]), 81.0);
    assert_eq!(
        at(
            &rows("Top 2 Products Qty", "by category"),
            &[Value::Text("Camping".into())]
        ),
        57.0
    );
    assert_eq!(
        at(
            &rows("Top 2 Products Qty", "by year and month"),
            &[month(2025.0), month(7.0)]
        ),
        12.0
    );
    assert_eq!(
        at(
            &rows("Top 2 Products Qty", "by year and month"),
            &[month(2025.0), month(1.0)]
        ),
        22.0
    );
    assert_eq!(
        at(
            &rows("Top 2 Products Qty", "by region in 2025"),
            &[Value::Text("North".into())]
        ),
        18.0
    );

    // Grouped by product, VALUES has one product: the sum is that product's quantity.
    let by_product = rows("Top 2 Products Qty", "by product, camping");
    let quantity = rows("Quantity", "by product, camping");
    assert_eq!(by_product.len(), quantity.len());
    for (a, b) in by_product.iter().zip(&quantity) {
        assert!(a.iter().zip(b).all(|(x, y)| same(x, y)), "{a:?} vs {b:?}");
    }

    // A column as the order, and an expression around the measure.
    assert_eq!(
        at(
            &rows("Cheapest Two", "by month in 2025, camping"),
            &[month(7.0)]
        ),
        160.0
    );
    assert_eq!(
        at(
            &rows("Top Tens Count", "by month in 2025, camping"),
            &[month(7.0)]
        ),
        1.0
    );
}
