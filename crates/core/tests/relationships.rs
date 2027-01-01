//! Relationships that aren't many-to-one: many-to-many (which Power BI calls limited),
//! one-to-one, and both directions. The SQL must agree with the reference interpreter,
//! and the numbers that matter are written out. None of these have been compared with
//! Power BI: the conformance model has only many-to-one relationships.

mod golden;

use charted_compiler::graph;
use charted_compiler::interp::{self, Value};
use charted_compiler::visual::{self, QueryFilter, RowFilter, VisualQuery};
use charted_model::*;
use golden::*;

/// Sales by region, with several representatives per region: Reps and Sales are
/// many-to-many, as are Budget and Product, by category. Keys are missing on both sides,
/// and blank on both. Detail is one-to-one with Product, and Stock meets it there.
fn model() -> Fixture {
    let b = || Value::Blank;
    let tables: Vec<FixtureTable> = vec![
        (
            "Product".into(),
            vec![
                ("ProductKey".into(), DataType::Int64),
                ("Category".into(), DataType::String),
            ],
            vec![
                vec![n(1.0), t("Tents")],
                vec![n(2.0), t("Tents")],
                vec![n(3.0), t("Boots")],
                vec![n(4.0), t("Hats")],
                vec![n(5.0), b()],
            ],
        ),
        (
            "Sales".into(),
            vec![
                ("ProductKey".into(), DataType::Int64),
                ("Region".into(), DataType::String),
                ("Qty".into(), DataType::Int64),
                ("Id".into(), DataType::Int64),
            ],
            vec![
                vec![n(1.0), t("North"), n(1.0), n(1.0)],
                vec![n(1.0), t("South"), n(2.0), n(2.0)],
                vec![n(2.0), t("North"), n(4.0), n(3.0)],
                vec![n(3.0), t("South"), n(8.0), n(4.0)],
                vec![n(3.0), t("Mars"), n(16.0), n(5.0)],
                vec![n(9.0), t("North"), n(32.0), n(6.0)],
                vec![n(4.0), b(), n(64.0), n(7.0)],
                vec![n(1.0), t("North"), n(1.0), n(8.0)],
            ],
        ),
        (
            "Reps".into(),
            vec![
                ("Rep".into(), DataType::String),
                ("Region".into(), DataType::String),
                ("Team".into(), DataType::String),
            ],
            vec![
                vec![t("Ann"), t("North"), t("A")],
                vec![t("Bob"), t("North"), t("A")],
                vec![t("Cat"), t("South"), t("B")],
                vec![t("Ann"), t("South"), t("A")],
                vec![t("Dan"), t("West"), t("C")],
                vec![t("Eve"), b(), t("B")],
            ],
        ),
        (
            "Team".into(),
            vec![
                ("Team".into(), DataType::String),
                ("Lead".into(), DataType::String),
            ],
            vec![
                vec![t("A"), t("Lea")],
                vec![t("B"), t("Lou")],
                vec![t("D"), t("Lea")],
            ],
        ),
        (
            "Budget".into(),
            vec![
                ("Category".into(), DataType::String),
                ("Year".into(), DataType::Int64),
                ("Amount".into(), DataType::Double),
            ],
            vec![
                vec![t("Tents"), n(2024.0), n(100.0)],
                vec![t("Tents"), n(2025.0), n(200.0)],
                vec![t("Boots"), n(2025.0), n(400.0)],
                vec![t("Skis"), n(2025.0), n(800.0)],
                vec![b(), n(2024.0), n(1600.0)],
            ],
        ),
        (
            "Detail".into(),
            vec![
                ("ProductKey".into(), DataType::Int64),
                ("Weight".into(), DataType::Double),
            ],
            vec![
                vec![n(1.0), n(10.0)],
                vec![n(2.0), n(20.0)],
                vec![n(3.0), n(20.0)],
                vec![n(7.0), n(70.0)],
            ],
        ),
        (
            "Stock".into(),
            vec![
                ("ProductKey".into(), DataType::Int64),
                ("Count".into(), DataType::Int64),
            ],
            vec![
                vec![n(1.0), n(5.0)],
                vec![n(3.0), n(6.0)],
                vec![n(7.0), n(7.0)],
                vec![n(8.0), n(8.0)],
            ],
        ),
    ];
    let (mut model, db, data) = load(&tables);
    let many = |mut r: Relationship| {
        r.to_cardinality = Cardinality::Many;
        r
    };
    let one = |mut r: Relationship| {
        r.from_cardinality = Cardinality::One;
        r
    };
    model.relationships = vec![
        rel(
            "product",
            ("Sales", "ProductKey"),
            ("Product", "ProductKey"),
            true,
        ),
        many(rel("reps", ("Sales", "Region"), ("Reps", "Region"), true)),
        rel("team", ("Reps", "Team"), ("Team", "Team"), true),
        many(rel(
            "budget",
            ("Budget", "Category"),
            ("Product", "Category"),
            true,
        )),
        one(rel(
            "detail",
            ("Detail", "ProductKey"),
            ("Product", "ProductKey"),
            true,
        )),
        rel(
            "stock",
            ("Stock", "ProductKey"),
            ("Detail", "ProductKey"),
            true,
        ),
    ];
    Fixture { model, db, data }
}

/// The model with one relationship filtering both ways.
fn both_ways(id: &str) -> Fixture {
    let mut f = model();
    let r = f.model.relationships.iter_mut().find(|r| r.id == id);
    r.unwrap().cross_filter = CrossFilter::Both;
    f
}

fn column(table: &str, name: &str) -> Projection {
    Projection {
        field: FieldRef::Column {
            table: table.into(),
            column: format!("{table}.{name}"),
        },
        aggregation: None,
        display_name: None,
    }
}

fn only(table: &str, name: &str, value: &str) -> QueryFilter {
    QueryFilter {
        field: column(table, name),
        filter: FilterKind::Basic {
            values: vec![Some(value.into())],
            exclude: false,
        },
    }
}

fn by(groups: &[(&str, &str)]) -> VisualQuery {
    VisualQuery {
        groups: groups.iter().map(|(t, c)| column(t, c)).collect(),
        ..Default::default()
    }
}

type Answer = Result<Vec<Vec<Value>>, String>;

/// A measure's rows from the interpreter and from the SQL.
fn run(f: &Fixture, expression: &str, query: VisualQuery) -> (Answer, Answer, String) {
    let mut model = f.model.clone();
    model.table_mut("Sales").unwrap().measures.push(Measure {
        id: "m".into(),
        name: "M".into(),
        expression: expression.into(),
        language: ExpressionLanguage::Dax,
        description: None,
        format_string: None,
        display_folder: None,
        hidden: false,
        extras: Default::default(),
    });
    let q = VisualQuery {
        values: vec![Projection {
            field: FieldRef::Measure {
                table: "Sales".into(),
                measure: "m".into(),
            },
            aggregation: None,
            display_name: None,
        }],
        ..query
    };
    let schema = |source: &str, column: &str| -> Option<DataType> {
        let t = model.tables.iter().find(|t| t.source == source)?;
        let c = t.columns.iter().find(|c| c.name == column)?;
        Some(c.data_type)
    };
    let want = interp::run(&model, &f.data, &q).map(canonical);
    let compiled = visual::compile(&model, &schema, &q).map_err(|e| e.to_string());
    let sql = compiled.as_ref().map(|c| c.sql.clone()).unwrap_or_default();
    let got = compiled
        .and_then(|c| f.db.arrow(&c.sql).map_err(|e| e.to_string()))
        .map(|bytes| canonical(arrow_values(bytes)));
    (want, got, sql)
}

fn agree(want: &Answer, got: &Answer) -> bool {
    match (want, got) {
        (Ok(a), Ok(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(x, y)| x.iter().zip(y).all(|(p, q)| same(p, q)))
        }
        (Err(_), Err(_)) => true,
        _ => false,
    }
}

fn told(a: &Answer) -> String {
    match a {
        Ok(rows) => show(rows),
        Err(e) => format!("error: {e}"),
    }
}

/// Both engines' answer, which must be `expected`.
#[track_caller]
fn gives(f: &Fixture, expression: &str, query: VisualQuery, expected: &str) {
    let (want, got, sql) = run(f, expression, query);
    assert_eq!(told(&want), expected, "the interpreter, {expression}");
    assert_eq!(told(&got), expected, "the SQL, {expression}\n{sql}");
}

#[test]
fn many_to_many_filters_by_the_keys_and_counts_rows_once() {
    let f = model();
    let qty = "SUM ( Sales[Qty] )";
    // Ann has two regions and shares North with Bob: her rows count once, and the parts
    // add up to more than the whole. Sales of a region with no representative, or of
    // none, belong to nobody, and there's no blank row for them.
    gives(&f, qty, by(&[]), "128");
    gives(
        &f,
        qty,
        by(&[("Reps", "Rep")]),
        "\"Ann\" | 48\n\"Bob\" | 38\n\"Cat\" | 10",
    );
    // Through the team, whose row is missing for Dan's.
    gives(
        &f,
        qty,
        by(&[("Team", "Lead")]),
        "\"Lea\" | 48\n\"Lou\" | 10",
    );
    // Two filters on Reps must hold for one and the same representative.
    let cat_in_a = VisualQuery {
        filters: vec![only("Reps", "Rep", "Cat"), only("Reps", "Team", "A")],
        ..by(&[])
    };
    gives(&f, qty, cat_in_a, "∅");
    // Aggregates that repeated rows would change.
    let ann = || VisualQuery {
        filters: vec![only("Reps", "Team", "A")],
        ..by(&[])
    };
    gives(&f, "COUNTROWS ( Sales )", ann(), "6");
    gives(&f, "AVERAGE ( Sales[Qty] )", ann(), "8");
    gives(&f, "SUMX ( Sales, Sales[Qty] * 2 )", ann(), "96");
    // The single direction: Sales doesn't filter Reps.
    gives(
        &f,
        "COUNTROWS ( Reps )",
        by(&[("Sales", "Region")]),
        "∅ | 6\n\"Mars\" | 6\n\"North\" | 6\n\"South\" | 6",
    );
}

#[test]
fn many_to_many_on_a_dimensions_attribute() {
    let f = model();
    let budget = "SUM ( Budget[Amount] )";
    gives(&f, budget, by(&[]), "3100");
    gives(
        &f,
        budget,
        by(&[("Product", "Category")]),
        "\"Boots\" | 400\n\"Tents\" | 300",
    );
    // One product's budget is its category's.
    let first = VisualQuery {
        filters: vec![only("Product", "ProductKey", "1")],
        ..by(&[])
    };
    gives(&f, budget, first, "300");
    // Row by row: both tents have the category's budget, the total has it once.
    gives(
        &f,
        "SUMX ( Product, CALCULATE ( SUM ( Budget[Amount] ) ) )",
        by(&[]),
        "1000",
    );
    gives(
        &f,
        "CALCULATE ( SUM ( Budget[Amount] ), Product[Category] <> \"Boots\" )",
        by(&[]),
        "300",
    );
}

#[test]
fn many_to_many_both_ways() {
    let f = both_ways("reps");
    gives(
        &f,
        "COUNTROWS ( Reps )",
        by(&[("Sales", "Region")]),
        "\"North\" | 2\n\"South\" | 2",
    );
    // From products through sales to representatives.
    gives(
        &f,
        "COUNTROWS ( Reps )",
        by(&[("Product", "Category")]),
        "∅ | 2\n\"Boots\" | 2\n\"Tents\" | 4",
    );
}

#[test]
fn many_to_many_gives_no_lookup_and_no_expanded_table() {
    let f = model();
    for expression in [
        "SUMX ( Sales, LEN ( RELATED ( Reps[Rep] ) ) )",
        "COUNTROWS ( SUMMARIZE ( Sales, Reps[Rep] ) )",
    ] {
        let (want, got, _) = run(&f, expression, by(&[]));
        assert!(want.is_err() && got.is_err(), "{expression}: {got:?}");
    }
    // ALL ( Sales ) clears Sales and what its rows look up, not Reps.
    let all = "CALCULATE ( SUM ( Sales[Qty] ), ALL ( Sales ) )";
    gives(
        &f,
        all,
        by(&[("Reps", "Rep")]),
        "\"Ann\" | 48\n\"Bob\" | 38\n\"Cat\" | 10",
    );
    let boots = VisualQuery {
        filters: vec![only("Product", "Category", "Boots")],
        ..by(&[])
    };
    gives(&f, all, boots, "128");
    // Nor does a relationship that filters both ways make Sales part of Product.
    let f = both_ways("product");
    let north = VisualQuery {
        filters: vec![only("Sales", "Region", "North")],
        ..by(&[])
    };
    gives(
        &f,
        "CALCULATE ( COUNTROWS ( Product ), ALL ( Product ) )",
        north,
        "2",
    );
}

#[test]
fn a_role_reaches_through_a_many_to_many_relationship() {
    let role = |table: &str, expression: &str| {
        vec![RowFilter {
            table: table.into(),
            expression: expression.into(),
        }]
    };
    let f = model();
    let secured = |security| VisualQuery {
        security,
        ..by(&[])
    };
    gives(
        &f,
        "SUM ( Sales[Qty] )",
        secured(role("Reps", "Reps[Rep] = \"Cat\"")),
        "10",
    );
    gives(
        &f,
        "SUM ( Sales[Qty] )",
        secured(role("Team", "Team[Lead] = \"Lea\"")),
        "48",
    );
    // Only the single direction, also where filters go both ways.
    let f = both_ways("reps");
    gives(
        &f,
        "COUNTROWS ( Reps )",
        secured(role("Sales", "Sales[Region] = \"North\"")),
        "6",
    );
}

#[test]
fn one_to_one_is_one_path_and_works_both_ways() {
    let f = model();
    assert_eq!(graph::ambiguities(&f.model), Vec::new());
    // Stock → Detail → Product: a product's stock.
    gives(
        &f,
        "SUM ( Stock[Count] )",
        by(&[("Product", "Category")]),
        "∅ | 15\n\"Boots\" | 6\n\"Tents\" | 5",
    );
    // Sales → Product → Detail.
    gives(
        &f,
        "SUM ( Sales[Qty] )",
        by(&[("Detail", "Weight")]),
        "∅ | 96\n10 | 4\n20 | 28",
    );
    gives(
        &f,
        "SUMX ( Stock, RELATED ( Product[ProductKey] ) )",
        by(&[]),
        "4",
    );
    // A second real path is still found.
    let mut two = f.model.clone();
    two.relationships.push(rel(
        "direct",
        ("Stock", "ProductKey"),
        ("Product", "ProductKey"),
        true,
    ));
    assert!(graph::ambiguities(&two).contains(&("Stock".into(), "Product".into())));
}

/// A row whose key another table lacks belongs to that table's blank row.
#[test]
fn a_row_with_an_unknown_key_filters_by_the_blank_row() {
    let mut f = model();
    for key in [false, true] {
        let sales = f.model.table_mut("Sales").unwrap();
        sales.column_mut("Sales.Id").unwrap().is_key = key;
        // Seven rows of a known product and one of an unknown one: a category for each.
        gives(
            &f,
            "SUMX ( Sales, CALCULATE ( COUNTROWS ( FILTER ( VALUES ( Product[Category] ), TRUE () ) ) ) )",
            by(&[]),
            "8",
        );
        gives(
            &f,
            "SUMX ( Sales, CALCULATE ( SUMX ( VALUES ( Product[Category] ), CALCULATE ( SUM ( Sales[Qty] ) ) ) ) )",
            by(&[]),
            "128",
        );
    }
}

#[test]
fn a_table_beyond_two_paths_is_refused() {
    let mut f = model();
    f.model.relationships.push(rel(
        "direct",
        ("Stock", "ProductKey"),
        ("Product", "ProductKey"),
        true,
    ));
    for relationship in &mut f.model.relationships {
        // Budget is now beyond Product, which Stock reaches in two ways.
        if relationship.id == "budget" {
            relationship.cross_filter = CrossFilter::Both;
        }
    }
    let (_, got, _) = run(&f, "SUM ( Stock[Count] )", by(&[("Budget", "Year")]));
    assert!(got.unwrap_err().contains("more than one active path"));
}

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

fn expression(r: &mut Rng, depth: usize) -> String {
    const LEAVES: &[&str] = &[
        "SUM ( Sales[Qty] )",
        "COUNTROWS ( Sales )",
        "AVERAGE ( Sales[Qty] )",
        "SUM ( Budget[Amount] )",
        "DISTINCTCOUNT ( Reps[Region] )",
        "COUNTROWS ( Reps )",
        "COUNTROWS ( Product )",
        "COUNTROWS ( VALUES ( Product[Category] ) )",
        "COUNTROWS ( VALUES ( Detail[Weight] ) )",
        "COUNTROWS ( VALUES ( Team[Lead] ) )",
        "SUM ( Stock[Count] )",
        "MAX ( Detail[Weight] )",
        "SUMX ( Stock, RELATED ( Product[ProductKey] ) )",
        "IF ( HASONEVALUE ( Reps[Rep] ), 1, 2 )",
        "COUNTROWS ( SUMMARIZE ( Sales, Product[Category], Detail[Weight] ) )",
        "COUNTROWS ( SUMMARIZE ( Reps, Team[Lead] ) )",
    ];
    const FILTERS: &[&str] = &[
        "Reps[Rep] = \"Ann\"",
        "Reps[Rep] <> \"Ann\"",
        "Team[Lead] = \"Lea\"",
        "KEEPFILTERS ( Reps[Team] = \"A\" )",
        "Product[Category] = \"Tents\"",
        "Detail[Weight] = 20",
        "Budget[Year] = 2025",
        "Sales[Region] = \"North\"",
        "ALL ( Reps )",
        "ALL ( Sales )",
        "ALL ( Product )",
        "ALL ( Detail )",
        "ALL ( Team[Lead] )",
        "VALUES ( Reps[Region] )",
        "VALUES ( Product[Category] )",
        "FILTER ( VALUES ( Reps[Rep] ), [Qty] > 40 )",
        "TOPN ( 1, ALL ( Reps[Rep] ), [Qty] )",
        "FILTER ( Sales, Sales[Qty] > 3 )",
        "Sales",
        "FILTER ( ALL ( Sales ), Sales[Qty] > 3 )",
        "FILTER ( Sales, [Qty] > 3 )",
        "FILTER ( Reps, [Qty] > 5 )",
        "Detail",
        "ALLEXCEPT ( Reps, Reps[Team] )",
        "REMOVEFILTERS ()",
        "SUMMARIZE ( Sales, Product[Category], Sales[Region] )",
        "FILTER ( SUMMARIZE ( Reps, Reps[Region], Team[Lead] ), [Qty] > 5 )",
        "CROSSJOIN ( VALUES ( Reps[Team] ), TOPN ( 2, ALL ( Product[Category] ), [Qty] ) )",
    ];
    const ITERS: &[&str] = &[
        "SUMX ( VALUES ( Reps[Rep] ), {} )",
        "SUMX ( Reps, {} )",
        "MAXX ( Product, {} )",
        "SUMX ( VALUES ( Product[Category] ), {} )",
        "SUMX ( Sales, {} )",
        "SUMX ( Detail, {} )",
        "SUMX ( VALUES ( Team[Lead] ), {} )",
        "SUMX ( FILTER ( VALUES ( Sales[Region] ), [Qty] > 5 ), {} )",
        "SUMX ( SUMMARIZE ( Sales, Product[Category] ), {} )",
        "SUMX ( Budget, {} )",
    ];
    if depth == 0 {
        return r.pick(LEAVES).into();
    }
    match r.below(5) {
        0 => r.pick(LEAVES).into(),
        1 | 2 => {
            let inner = expression(r, depth - 1);
            let first = r.pick(FILTERS);
            if r.below(2) == 0 {
                format!("CALCULATE ( {inner}, {first} )")
            } else {
                format!("CALCULATE ( {inner}, {first}, {} )", r.pick(FILTERS))
            }
        }
        3 => {
            let iter = r.pick(ITERS);
            // A measure or CALCULATE turns the row into a filter, a bare aggregate doesn't.
            let inner = expression(r, depth - 1);
            iter.replace(
                "{}",
                &if r.below(3) == 0 {
                    inner
                } else {
                    format!("CALCULATE ( {inner} )")
                },
            )
        }
        _ => format!(
            "( {} + {} )",
            expression(r, depth - 1),
            expression(r, depth - 1)
        ),
    }
}

/// Random measures over the model as it is and with each relationship filtering both ways
/// (which makes some tables reachable twice: both engines aren't asked those).
#[test]
fn random_measures_agree_with_the_reference_interpreter() {
    let read = |name: &str, or: usize| {
        let v = std::env::var(name).ok().and_then(|s| s.parse().ok());
        v.unwrap_or(or)
    };
    let cases = read("CHARTED_DAX_CASES", 400);
    let mut r = Rng(read("CHARTED_DAX_SEED", 42) as u64);
    let mut models = vec![
        model(),
        both_ways("reps"),
        both_ways("product"),
        both_ways("budget"),
    ];
    // With key columns, by which a row is told apart.
    for id in ["reps", "product"] {
        let mut f = both_ways(id);
        for (table, key) in [("Sales", "Id"), ("Product", "ProductKey")] {
            let t = f.model.table_mut(table).unwrap();
            t.column_mut(&format!("{table}.{key}")).unwrap().is_key = true;
        }
        models.push(f);
    }
    for f in &mut models {
        assert_eq!(graph::ambiguities(&f.model), Vec::new());
        f.model.table_mut("Sales").unwrap().measures.push(Measure {
            id: "qty".into(),
            name: "Qty".into(),
            expression: "SUM ( Sales[Qty] )".into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }
    let mut failures = Vec::new();
    for _ in 0..cases {
        let text = expression(&mut r, 3);
        let which = r.below(models.len());
        let mut query = match r.below(9) {
            0 => by(&[]),
            1 => by(&[("Reps", "Rep")]),
            2 => by(&[("Product", "Category")]),
            3 => by(&[("Reps", "Team"), ("Product", "Category")]),
            4 => by(&[("Team", "Lead")]),
            5 => by(&[("Detail", "Weight")]),
            6 => by(&[("Sales", "Region")]),
            7 => by(&[("Budget", "Year")]),
            _ => by(&[("Reps", "Rep"), ("Reps", "Region")]),
        };
        match r.below(5) {
            0 => query.filters.push(only("Reps", "Team", "A")),
            1 => query.filters.push(only("Product", "Category", "Tents")),
            2 => query.security.push(RowFilter {
                table: "Reps".into(),
                expression: "Reps[Rep] <> \"Bob\"".into(),
            }),
            _ => {}
        }
        let (want, got, sql) = run(&models[which], &text, query.clone());
        if want.is_err() || !agree(&want, &got) {
            failures.push(format!(
                "{text}\n  model {which}, {:?}, {:?}, {:?}\n  expected:\n{}\n  got:\n{}\n{}",
                query.groups.iter().map(|g| &g.field).collect::<Vec<_>>(),
                query.filters.len(),
                query.security,
                told(&want),
                told(&got),
                if got.is_err() { &sql } else { "" }
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {cases} random cases differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

/// A table of a category, an amount and what was paid, blanks included.
fn paid() -> Fixture {
    let b = || Value::Blank;
    let tables: Vec<FixtureTable> = vec![(
        "Sales".into(),
        vec![
            ("Category".into(), DataType::String),
            ("Amount".into(), DataType::Double),
            ("Paid".into(), DataType::Double),
        ],
        vec![
            vec![t("A"), n(100.0), b()],
            vec![t("B"), n(30.0), n(1.0)],
            vec![t("C"), n(40.0), n(-1.0)],
            vec![b(), n(100.0), n(-1.0)],
        ],
    )];
    let (model, db, data) = load(&tables);
    Fixture { model, db, data }
}

/// A variable that reads a related column belongs to the row it was worked out in. Inside
/// another row charted can't keep it, and says so: it gave 64 here for 22, and so did the
/// interpreter, which reads the same formula.
#[test]
fn a_variable_keeps_its_row_through_a_relationship() {
    let f = model();
    // Per sale, how many sales are of a product in the same category: Tents 4 by 4, Boots
    // 2 by 2, Hats 1, and the sale of an unknown product.
    let inside = "SUMX ( Sales, COUNTROWS ( VAR c = RELATED ( Product[Category] ) RETURN FILTER ( Sales, RELATED ( Product[Category] ) = c ) ) )";
    let (want, got, _) = run(&f, inside, by(&[]));
    assert!(
        want.is_err() && got.is_err(),
        "{} {}",
        told(&want),
        told(&got)
    );
    assert!(told(&got).contains("before the rows"), "{}", told(&got));
    let in_front = "SUMX ( Sales, VAR c = RELATED ( Product[Category] ) RETURN COUNTROWS ( FILTER ( Sales, RELATED ( Product[Category] ) = c ) ) )";
    gives(&f, in_front, by(&[]), "22");
}

/// The total of a visual with a filter on a value adds up the rows shown.
#[test]
fn a_filter_for_blank_values_keeps_the_same_rows_in_the_total() {
    let f = paid();
    let paid = Projection {
        aggregation: Some(Aggregation::Sum),
        ..column("Sales", "Paid")
    };
    let filter = |conditions: Vec<(FilterOp, Option<&str>)>| QueryFilter {
        field: paid.clone(),
        filter: FilterKind::Advanced {
            conditions: conditions
                .into_iter()
                .map(|(op, v)| Condition {
                    op,
                    value: v.map(Into::into),
                    value2: None,
                })
                .collect(),
            or: true,
        },
    };
    let mut bad = vec![];
    for (what, conditions, rows, total) in [
        (
            "blank or > 0",
            vec![(FilterOp::IsBlank, None), (FilterOp::Greater, Some("0"))],
            "\"A\" | 100\n\"B\" | 30",
            "130",
        ),
        (
            "blank",
            vec![(FilterOp::IsBlank, None)],
            "\"A\" | 100",
            "100",
        ),
        (
            "not 1",
            vec![(FilterOp::NotEquals, Some("1"))],
            "∅ | 100\n\"A\" | 100\n\"C\" | 40",
            "240",
        ),
    ] {
        let detail = VisualQuery {
            filters: vec![filter(conditions.clone())],
            ..by(&[("Sales", "Category")])
        };
        let whole = VisualQuery {
            filters: vec![filter(conditions)],
            value_groups: vec![column("Sales", "Category")],
            ..by(&[])
        };
        for (q, expected) in [(detail, rows), (whole, total)] {
            let (want, got, _) = run(&f, "SUM ( Sales[Amount] )", q);
            // The interpreter doesn't decide which groups a total has.
            let agreed = want.is_err() || told(&want) == expected;
            if told(&got) != expected || !agreed {
                bad.push(format!(
                    "{what}: expected {expected:?}, SQL {:?}, interpreter {:?}",
                    told(&got),
                    told(&want)
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A blank category that is among the first is kept like any other.
#[test]
fn a_top_n_filter_keeps_a_blank_that_wins() {
    let f = paid();
    let amount = Projection {
        aggregation: Some(Aggregation::Sum),
        ..column("Sales", "Amount")
    };
    let q = |groups: &[(&str, &str)]| VisualQuery {
        filters: vec![QueryFilter {
            field: column("Sales", "Category"),
            filter: FilterKind::TopN {
                count: 1,
                bottom: false,
                by: amount.clone(),
            },
        }],
        ..by(groups)
    };
    gives(
        &f,
        "SUM ( Sales[Amount] )",
        q(&[("Sales", "Category")]),
        "∅ | 100\n\"A\" | 100",
    );
    gives(&f, "SUM ( Sales[Amount] )", q(&[]), "200");
}

/// LOOKUPVALUE's search removes the filters; its alternate is worked out before that, where
/// the function stands.
#[test]
fn lookupvalues_alternate_is_worked_out_where_the_function_stands() {
    let int = DataType::Int64;
    let (model, db, data) = load(&[(
        "Sales".into(),
        vec![("ID".into(), int), ("Amount".into(), int)],
        vec![vec![n(1.), n(10.)], vec![n(2.), n(20.)]],
    )]);
    let f = Fixture { model, db, data };
    let look =
        |id: u32, alt: &str| format!("LOOKUPVALUE ( Sales[Amount], Sales[ID], {id}, {alt} )");
    let all = |e: &str, want: &str| gives(&f, e, Default::default(), want);
    all(&look(99, "SUM ( Sales[Amount] )"), "30");
    all(&look(1, "SUM ( Sales[Amount] )"), "10");
    all(&look(99, "1 + 2"), "3");
    // Under the filters of the place it stands in, not of the whole table.
    let one = format!(
        "CALCULATE ( {}, Sales[ID] = 2 )",
        look(99, "SUM ( Sales[Amount] )")
    );
    all(&one, "20");
    // An error for "not found" is raised only when nothing is found.
    all(&look(1, "ERROR ( \"none\" )"), "10");
    let schema = |_: &str, _: &str| Some(DataType::Int64);
    let table = format!(
        "VAR other = SUM ( Sales[Amount] ) RETURN ROW ( \"V\", {} )",
        look(99, "other")
    );
    let (sql, _) = visual::calculated_table(&f.model, &schema, &table).unwrap();
    assert_eq!(arrow_values(f.db.arrow(&sql).unwrap()), vec![vec![n(30.)]]);
}

/// Subscriptions with the day each began, which refers to a calendar of two months.
fn begun() -> Fixture {
    let day = |month: u32, day: u32| t(&format!("2026-{month:02}-{day:02}"));
    let tables: Vec<FixtureTable> = vec![
        (
            "Calendar".into(),
            vec![
                ("Day".into(), DataType::Date),
                ("Month".into(), DataType::String),
            ],
            vec![
                vec![day(1, 5), t("Jan")],
                vec![day(1, 31), t("Jan")],
                vec![day(2, 9), t("Feb")],
                vec![day(2, 28), t("Feb")],
            ],
        ),
        (
            "Sales".into(),
            vec![
                ("Plan".into(), DataType::String),
                ("Begun".into(), DataType::Date),
            ],
            vec![
                vec![t("Basic"), day(1, 5)],
                vec![t("Basic"), day(2, 9)],
                vec![t("Full"), day(1, 5)],
            ],
        ),
    ];
    let (mut model, db, data) = load(&tables);
    model.relationships = vec![rel("day", ("Sales", "Begun"), ("Calendar", "Day"), true)];
    Fixture { model, db, data }
}

/// What runs at the end of each month: the filter on the day a subscription began leaves the
/// one on its plan, though a relationship uses that day. Only the calendar's own day, which
/// the relationship leads to, clears its table. It cleared Sales too, so that every plan had
/// the 3 of all of them.
#[test]
fn a_date_that_refers_to_a_calendar_keeps_the_other_filters() {
    let f = begun();
    let running = "VAR LastDay = MAX ( Calendar[Day] ) RETURN CALCULATE ( COUNTROWS ( Sales ), ALL ( Calendar ), Sales[Begun] <= LastDay )";
    gives(&f, running, by(&[]), "3");
    gives(
        &f,
        running,
        by(&[("Sales", "Plan")]),
        "\"Basic\" | 2\n\"Full\" | 1",
    );
    gives(
        &f,
        running,
        by(&[("Calendar", "Month"), ("Sales", "Plan")]),
        "\"Feb\" | \"Basic\" | 2\n\"Feb\" | \"Full\" | 1\n\"Jan\" | \"Basic\" | 1\n\"Jan\" | \"Full\" | 1",
    );
    // The calendar's day still clears the month.
    gives(
        &f,
        "VAR LastDay = MAX ( Calendar[Day] ) RETURN CALCULATE ( COUNTROWS ( Sales ), Calendar[Day] <= LastDay )",
        by(&[("Calendar", "Month")]),
        "\"Feb\" | 3\n\"Jan\" | 2",
    );
}
