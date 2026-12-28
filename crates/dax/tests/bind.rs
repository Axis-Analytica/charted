use charted_dax::{
    AggFunc, Anchor, Bound, DateOp, FilterArg, Period, ScalarFunc, TableExpr, check,
};
use charted_model::*;

fn col(id: &str, name: &str, ty: DataType) -> Column {
    Column {
        id: id.into(),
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

fn model() -> Model {
    let measure = |id: &str, name: &str, e: &str| Measure {
        id: id.into(),
        name: name.into(),
        expression: e.into(),
        language: ExpressionLanguage::Dax,
        description: None,
        format_string: None,
        display_folder: None,
        hidden: false,
        extras: Default::default(),
    };
    Model {
        name: "m".into(),
        tables: vec![
            Table {
                id: "t-s".into(),
                name: "Sales Lines".into(),
                description: None,
                source: "sales".into(),
                columns: vec![
                    col("c-amt", "Amount", DataType::Decimal),
                    col("c-qty", "Qty", DataType::Int64),
                    col("c-ch", "Channel", DataType::String),
                ],
                measures: vec![measure("m-total", "Total", "SUM ( 'Sales Lines'[Amount] )")],
                hidden: false,
                hierarchies: Vec::new(),
                is_date_table: false,
                calculation_group: None,
                calculated: None,
                extras: Default::default(),
            },
            Table {
                id: "t-p".into(),
                name: "Product".into(),
                description: None,
                source: "product".into(),
                columns: vec![col("c-cat", "Category", DataType::String)],
                measures: vec![],
                hidden: false,
                hierarchies: Vec::new(),
                is_date_table: false,
                calculation_group: None,
                calculated: None,
                extras: Default::default(),
            },
            Table {
                id: "t-d".into(),
                name: "Date".into(),
                description: None,
                source: "date".into(),
                columns: vec![
                    col("c-date", "Date", DataType::Date),
                    col("c-ship", "Ship Date", DataType::Date),
                ],
                measures: vec![],
                hidden: false,
                hierarchies: Vec::new(),
                is_date_table: true,
                calculation_group: None,
                calculated: None,
                extras: Default::default(),
            },
        ],
        ..Default::default()
    }
}

fn ok(src: &str) -> Bound {
    let (b, d) = check(&model(), src);
    assert!(d.is_empty(), "{src}: {d:?}");
    b.unwrap()
}

fn err(src: &str) -> String {
    let (b, d) = check(&model(), src);
    assert!(b.is_none() && !d.is_empty(), "{src} should fail");
    d[0].message.clone()
}

#[test]
fn binds_aggregates_measures_and_scalars() {
    assert!(matches!(
        ok("SUM ( 'Sales Lines'[Amount] )"),
        Bound::Aggregate { func: AggFunc::Sum, source: TableExpr::Table(ref table), .. } if table == "t-s"
    ));
    // Names are case-insensitive; Table[Measure] is a measure reference.
    assert!(matches!(ok("[total]"), Bound::Measure { ref measure, .. } if measure == "m-total"));
    assert!(matches!(ok("'sales lines'[Total]"), Bound::Measure { .. }));
    ok("DIVIDE ( [Total] - SUM ( 'Sales Lines'[Qty] ), [Total], 0 )");
    ok("IF ( [Total] > 100, \"big\", BLANK () )");
    ok("SUMX ( 'Sales Lines', 'Sales Lines'[Qty] * [Amount] )");
    ok("COUNTROWS ( 'Sales Lines' ) + DISTINCTCOUNT ( Product[Category] )");
    ok("ROUND ( ABS ( [Total] ), 2 )");
    ok("COALESCE ( [Total], 0, 1 )");
    // Context transition: a measure inside an iterator.
    ok("SUMX ( VALUES ( Product[Category] ), [Total] )");
    ok("VAR t = [Total] RETURN IF ( t > 0, t, BLANK () )");
    ok("SWITCH ( TRUE (), [Total] > 10, \"big\", \"small\" )");
    ok("SELECTEDVALUE ( Product[Category], \"All\" )");
    ok("COUNTROWS ( FILTER ( 'Sales Lines', 'Sales Lines'[Qty] > 2 ) )");
}

#[test]
fn calculate_filter_arguments() {
    let Bound::Calculate { filters, .. } = ok(
        "CALCULATE ( [Total], Product[Category] = \"Packs\", ALL ( 'Sales Lines' ), KEEPFILTERS ( 'Sales Lines'[Qty] > 1 ) )",
    ) else {
        panic!("not a CALCULATE")
    };
    assert!(
        matches!(&filters[0], FilterArg::Table(TableExpr::Filter { source, .. }) if matches!(**source, TableExpr::All { ref columns, .. } if columns.len() == 1))
    );
    assert!(matches!(&filters[1], FilterArg::RemoveFilters { columns, .. } if columns.is_empty()));
    assert!(matches!(&filters[2], FilterArg::Keep(_)));
    assert!(
        err("CALCULATE ( [Total], 'Sales Lines'[Qty] > Product[Category] )")
            .contains("columns of one table")
    );
}

fn func(src: &str) -> ScalarFunc {
    match ok(src) {
        Bound::Call { func, .. } => func,
        other => panic!("{src}: not a call: {other:?}"),
    }
}

#[test]
fn binds_text_math_and_date_functions() {
    for src in [
        "UPPER ( SELECTEDVALUE ( Product[Category] ) ) & LOWER ( \"A\" )",
        "LEN ( TRIM ( \" a  b \" ) ) + INT ( [Total] / 3 )",
        "LEFT ( \"abc\" ) & RIGHT ( \"abc\", 2 ) & MID ( \"abcdef\", 2, 3 )",
        "SUBSTITUTE ( \"a-b-c\", \"-\", \"+\" ) & SUBSTITUTE ( \"a-b-c\", \"-\", \"+\", 2 )",
        "EOMONTH ( MAX ( 'Date'[Date] ), -1 )",
        "EDATE ( DATE ( 2024, 13, 1 ), 2 )",
    ] {
        ok(src);
    }
    assert!(matches!(ok("PI ()"), Bound::Number(x) if x == std::f64::consts::PI));
    assert!(matches!(
        ok("CONCATENATE ( \"a\", [Total] )"),
        Bound::Binary {
            op: charted_dax::BinaryOp::Concat,
            ..
        }
    ));
    // MIN and MAX of a column aggregate; of two values they compare.
    assert!(matches!(
        ok("MIN ( 'Sales Lines'[Qty] )"),
        Bound::Aggregate {
            func: AggFunc::Min,
            ..
        }
    ));
    assert_eq!(func("MIN ( [Total], 0 )"), ScalarFunc::Min);
    assert_eq!(func("MAX ( [Total], BLANK () )"), ScalarFunc::Max);
    assert_eq!(
        func("DATEDIFF ( MIN ( 'Date'[Date] ), MAX ( 'Date'[Date] ), quarter )"),
        ScalarFunc::DateDiff(Period::Quarter)
    );
    assert_eq!(func("FORMAT ( [Total], \"$#,0.0%\" )"), ScalarFunc::Format);
    assert_eq!(
        func("FORMAT ( MAX ( 'Date'[Date] ), \"mmm yyyy\", \"de-DE\" )"),
        ScalarFunc::Format
    );
    // The format and the locale may be computed.
    assert_eq!(
        func("FORMAT ( [Total], IF ( [Total] > 9, \"#,0\", \"0.0\" ), \"de-\" & \"DE\" )"),
        ScalarFunc::Format
    );
    assert!(err("FORMAT ( [Total], \"0\", \"xx-XX\" )").contains("doesn't know the locale"));
    assert!(err("FORMAT ( [Total] )").contains("takes 2 to 3 argument(s)"));
    assert_eq!(func("IFERROR ( [Total], 0 )"), ScalarFunc::IfError);
    assert_eq!(func("ISERROR ( [Total] )"), ScalarFunc::IsError);
    assert_eq!(func("ERROR ( \"no\" )"), ScalarFunc::Error);
    assert!(err("IFERROR ( 1 )").contains("takes 2 argument(s)"));
    assert!(err("DATEDIFF ( 1, 2, WEEK )").contains("DAY, MONTH, QUARTER or YEAR"));
    assert!(err("MID ( \"abc\", 2 )").contains("takes 3 argument(s)"));
}

/// The first time-intelligence filter in an expression.
fn dates_op(src: &str) -> DateOp {
    let mut found = None;
    charted_dax::bind::walk(&ok(src), &mut |b| {
        if let Bound::Calculate { filters, .. } = b
            && let Some(FilterArg::Table(TableExpr::Dates { op, .. })) = filters.first()
            && found.is_none()
        {
            found = Some(op.clone());
        }
    });
    found.unwrap_or_else(|| panic!("{src}: no time-intelligence filter"))
}

#[test]
fn binds_rolling_periods_and_date_ranges() {
    assert_eq!(
        dates_op(
            "CALCULATE ( [Total], DATESINPERIOD ( 'Date'[Date], MAX ( 'Date'[Date] ), -12, MONTH ) )"
        ),
        DateOp::InPeriod(Anchor::Last, -12, Period::Month)
    );
    // A variable defined just outside CALCULATE stands for its definition.
    assert_eq!(
        dates_op(
            "VAR d = FIRSTDATE ( 'Date'[Date] ) RETURN CALCULATE ( [Total], DATESINPERIOD ( 'Date'[Date], d, 2, QUARTER ) )"
        ),
        DateOp::InPeriod(Anchor::First, 2, Period::Quarter)
    );
    assert_eq!(
        dates_op(
            "CALCULATE ( [Total], DATESBETWEEN ( 'Date'[Date], DATE ( 2024, 1, 1 ), BLANK () ) )"
        ),
        DateOp::Between(Anchor::Date(2024, 1, 1), Anchor::Open)
    );
    // A variable's definition sees only the variables defined before it.
    assert_eq!(
        dates_op(
            "VAR d = MAX ( 'Date'[Date] ) VAR d = d RETURN CALCULATE ( [Total], DATESBETWEEN ( 'Date'[Date], d, d ) )"
        ),
        DateOp::Between(Anchor::Last, Anchor::Last)
    );
    // Other dates are expressions evaluated in the outer context.
    let expr = |op: DateOp| match op {
        DateOp::InPeriod(Anchor::Expr(e), ..) | DateOp::Between(Anchor::Expr(e), _) => *e,
        other => panic!("not an expression anchor: {other:?}"),
    };
    assert!(matches!(
        expr(dates_op(
            "CALCULATE ( [Total], DATESINPERIOD ( 'Date'[Date], MAX ( 'Date'[Ship Date] ), -1, YEAR ) )"
        )),
        Bound::Aggregate { .. }
    ));
    assert!(matches!(
        expr(dates_op(
            "CALCULATE ( [Total], DATESINPERIOD ( 'Date'[Date], EOMONTH ( MAX ( 'Date'[Date] ), -1 ), -3, MONTH ) )"
        )),
        Bound::Call {
            func: ScalarFunc::EoMonth,
            ..
        }
    ));
    assert!(matches!(
        expr(dates_op(
            "CALCULATE ( [Total], DATESBETWEEN ( 'Date'[Date], TODAY (), BLANK () ) )"
        )),
        Bound::Call {
            func: ScalarFunc::Today,
            ..
        }
    ));
    // Defined outside an iterator, the variable keeps its outer value.
    assert!(matches!(
        expr(dates_op(
            "VAR d = MAX ( 'Date'[Date] ) RETURN SUMX ( VALUES ( Product[Category] ), CALCULATE ( [Total], DATESINPERIOD ( 'Date'[Date], d, -1, YEAR ) ) )"
        )),
        Bound::Var(_)
    ));
}

#[test]
fn removefilters_without_arguments_clears_everything() {
    let Bound::Calculate { filters, .. } =
        ok("CALCULATE ( [Total], REMOVEFILTERS (), Product[Category] = \"A\" )")
    else {
        panic!("not a CALCULATE")
    };
    assert_eq!(filters[0], FilterArg::RemoveAll);
    assert!(matches!(
        ok("CALCULATE ( [Total], ALL () )"),
        Bound::Calculate { filters, .. } if filters == vec![FilterArg::RemoveAll]
    ));
    assert!(err("COUNTROWS ( ALL () )").contains("only works as a CALCULATE filter"));
}

#[test]
fn explains_what_is_wrong() {
    assert!(err("SUM ( Sales[Amount] )").contains("no table named 'Sales'"));
    assert!(err("SUM ( 'Sales Lines'[Amt] )").contains("no column named [Amt]"));
    assert!(err("[Nope]").contains("no measure named [Nope]"));
    assert!(err("'Sales Lines'[Amount]").contains("can't be determined"));
    assert!(err("SUM ( 'Sales Lines'[Channel] )").contains("isn't numeric"));
    assert!(err("SUMX ( 'Sales Lines', Product[Category] )").contains("RELATED"));
    assert!(err("RELATED ( Product[Category] )").contains("needs a row context"));
    assert!(err("CROSSFILTER ( 1, 2 )").contains("isn't supported by charted yet"));
    assert!(err("TOTALYTD ( [Total], Product[Category] )").contains("isn't a date column"));
    assert!(err("FOO ( 1 )").contains("isn't a DAX function"));
    assert!(err("DIVIDE ( 1 )").contains("takes 2 to 3 argument(s), not 1"));
    assert!(err("COUNTROWS ( [Total] )").contains("this needs a table"));
    // Said for what it is, not as if there were no table.
    let (_, ds) =
        charted_dax::check_table(&model(), "VAR x = [Total] RETURN FILTER ( Product, x > 1 )");
    assert!(
        ds[0].message.contains("it was worked out before the rows"),
        "{ds:?}"
    );
    assert!(err("SUM ( 'Sales Lines'[Amount] ").contains("expected \")\""));
}

#[test]
fn a_calculated_table_can_start_with_var() {
    let (t, ds) =
        charted_dax::check_table(&model(), "VAR x = 1 RETURN VALUES ( Product[Category] )");
    assert!(t.is_some() && ds.is_empty(), "{ds:?}");
}

#[test]
fn omitted_arguments_only_where_allowed() {
    assert_eq!(err("IF ( [Total] > 1, , 2 )"), "this argument is missing");
    let Bound::Rank {
        value,
        ascending,
        dense,
        ..
    } = ok("RANKX ( ALL ( Product[Category] ), [Total], , ASC, DENSE )")
    else {
        panic!("not a RANKX")
    };
    assert!(value.is_none() && ascending && dense);
    assert!(err("RANKX ( ALL ( Product[Category] ), [Total], , UP )").contains("ASC or DESC"));
}

#[test]
fn table_variables_are_read_in_the_context_that_defines_them() {
    assert!(matches!(
        ok("VAR t = VALUES ( Product[Category] ) RETURN COUNTROWS ( t )"),
        Bound::Aggregate { .. }
    ));
    // Inside an iterator or a CALCULATE its rows are read by name.
    for text in [
        "VAR t = VALUES ( Product[Category] ) RETURN SUMX ( VALUES ( Product[Category] ), COUNTROWS ( t ) )",
        "VAR t = VALUES ( Product[Category] ) RETURN CALCULATE ( COUNTROWS ( t ), ALL ( Product ) )",
        "VAR t = VALUES ( Product[Category] ) RETURN COUNTROWS ( CALCULATETABLE ( t, ALL ( Product ) ) )",
        "VAR x = 1 VAR t = FILTER ( VALUES ( Product[Category] ), [Total] > x ) RETURN VAR x = 2 RETURN COUNTROWS ( t )",
    ] {
        assert!(
            format!("{:?}", ok(text)).contains("LetTable"),
            "{text} doesn't keep the variable"
        );
    }
    // `[q]` is the column, whatever the variables are called.
    ok(
        "VAR q = ADDCOLUMNS ( VALUES ( Product[Category] ), \"q\", [Total] ) RETURN SUMX ( q, VAR own = [q] RETURN own * 2 )",
    );
    assert!(
        err(
            "COUNTROWS ( GENERATE ( VALUES ( Product[Category] ), VALUES ( Product[Category] ) ) )"
        )
        .contains("both have the column")
    );
    assert!(err("VAR t = SUMMARIZE ( 'Sales Lines', 'Sales Lines'[Qty], 'Sales Lines'[Channel] ) RETURN t + 1").contains("columns"));
}

#[test]
fn a_table_of_one_cell_stands_for_its_value() {
    for src in [
        "VALUES ( Product[Category] )",
        "VAR t = VALUES ( Product[Category] ) RETURN \"in \" & t",
        "SELECTCOLUMNS ( TOPN ( 1, Product, Product[Category] ), Product[Category] )",
        "ROW ( \"a\", 1 ) + 1",
    ] {
        ok(src);
    }
    // Which has to be one column, and isn't what clears a filter.
    assert!(
        err("SUMMARIZE ( 'Sales Lines', 'Sales Lines'[Qty], 'Sales Lines'[Channel] )")
            .contains("2 columns")
    );
    assert!(err("ALL ( Product[Category] )").contains("returns a table"));
}

#[test]
fn variables_inside_a_table_expression() {
    ok(
        "COUNTROWS ( GENERATE ( VALUES ( Product[Category] ), VAR c = Product[Category] RETURN FILTER ( ALL ( 'Sales Lines'[Qty] ), \"x\" = c ) ) )",
    );
    ok(
        "CALCULATE ( [Total], VAR t = FILTER ( ALL ( Product[Category] ), Product[Category] = \"A\" ) RETURN t )",
    );
    // A row of the same table hides the one the variable read, and a total depends on where
    // it is worked out.
    for src in [
        "COUNTROWS ( GENERATE ( VALUES ( Product[Category] ), VAR c = Product[Category] RETURN FILTER ( SELECTCOLUMNS ( ALL ( Product[Category] ), \"x\", Product[Category] ), [x] = c && COUNTROWS ( FILTER ( ALL ( Product[Category] ), Product[Category] = c ) ) > 0 ) ) )",
        "COUNTROWS ( GENERATE ( VALUES ( Product[Category] ), VAR n = COUNTROWS ( Product ) RETURN FILTER ( ALL ( 'Sales Lines'[Qty] ), 'Sales Lines'[Qty] = n ) ) )",
    ] {
        assert!(
            err(src).contains("it was worked out before the rows"),
            "{src}"
        );
    }
}

#[test]
fn functions_power_bi_has_and_charted_doesnt_are_told_from_misspelt_ones() {
    assert!(err("USERNAME ()").contains("isn't supported by charted yet"));
    assert!(
        err("COUNTROWS ( UNION ( Product, Product ) )").contains("isn't supported by charted yet")
    );
    assert!(
        err(
            "CALCULATE ( [Total], CROSSFILTER ( 'Sales Lines'[Channel], Product[Category], BOTH ) )"
        )
        .contains("CROSSFILTER isn't supported")
    );
    assert!(err("SUMM ( Product[Category] )").contains("isn't a DAX function"));
}

#[test]
fn contains_and_is_on_or_after_take_their_arguments_in_groups() {
    ok("CONTAINS ( 'Sales Lines', 'Sales Lines'[Qty], 1, 'Sales Lines'[Channel], \"Web\" )");
    assert!(err("CONTAINS ( Product, Product[Category] )").contains("argument"));
    assert!(
        err("CONTAINS ( VALUES ( 'Sales Lines'[Qty] ), Product[Category], \"A\" )")
            .contains("this isn't one")
    );
    ok("ISONORAFTER ( 1, 2 )");
    ok("ISONORAFTER ( 1, 2, DESC, 3, 4 )");
    assert!(err("ISONORAFTER ( 1, 2, DESC, 3 )").contains("in pairs"));
}

#[test]
fn tables_written_out_and_crossed() {
    assert!(err("COUNTROWS ( DATATABLE ( \"a\", NUMBER, { { 1 } } ) )").contains("the type is"));
    assert!(err("COUNTROWS ( DATATABLE ( \"a\", INTEGER, { { \"x\" } } ) )").contains("constants"));
    assert!(
        err("COUNTROWS ( DATATABLE ( \"a\", DATETIME, { { \"2025-02-30\" } } ) )")
            .contains("constants")
    );
    assert!(
        err("COUNTROWS ( DATATABLE ( \"a\", INTEGER, \"b\", STRING, { { 1 } } ) )")
            .contains("needs 2 values")
    );
    assert!(err("SUMX ( ROW ( \"a\" ), 1 )").contains("2"));
    assert!(
        err("COUNTROWS ( CROSSJOIN ( ALL ( Product ), VALUES ( Product[Category] ) ) )")
            .contains("both have the column")
    );
    ok("ROW ( \"a\", 1 )");
}

#[test]
fn table_constructors_and_nameof() {
    assert!(err("COUNTROWS ( { ( 1, 2 ), ( 3 ) } )").contains("needs 2 values"));
    assert!(err("( 1, 2 ) + 1").contains("in a table"));
    assert!(err("NAMEOF ( 1 )").contains("column or a measure"));
    assert!(err("NAMEOF ( [Nope] )").contains("no measure named"));
    assert!(
        matches!(ok("NAMEOF ( Product[Category] )"), Bound::Text(t) if t == "'Product'[Category]")
    );
}

#[test]
fn calculation_items() {
    use charted_dax::calcitem::{Selected, apply};
    // SELECTEDMEASURE and its kin only bind in a calculation item.
    assert!(err("SELECTEDMEASURE ()").contains("calculation item"));
    let item = |src: &str| charted_dax::check_item(&model(), src);
    assert!(item("CALCULATE ( SELECTEDMEASURE (), Product[Category] = \"Bikes\" )").is_empty());
    assert!(item("IF ( ISSELECTEDMEASURE ( [Total] ), SELECTEDMEASURENAME (), \"\" )").is_empty());
    assert!(
        item("SELECTEDMEASURE ( 1 )")[0]
            .message
            .contains("SELECTEDMEASURE")
    );
    assert!(
        item("ISSELECTEDMEASURE ( 1 )")[0]
            .message
            .contains("measures")
    );

    // Applied to a measure, they become its reference, name and format string.
    let m = Selected {
        reference: "'Sales'[Total]",
        name: "Total",
        format_string: Some("#,0"),
    };
    assert_eq!(
        apply(
            "CALCULATE ( SELECTEDMEASURE ( ), x ) + selectedmeasure()",
            &m
        ),
        "CALCULATE ( 'Sales'[Total], x ) + 'Sales'[Total]"
    );
    assert_eq!(
        apply(
            "IF ( ISSELECTEDMEASURE ( [Total], 'Sales'[Other] ), SELECTEDMEASURENAME () )",
            &m
        ),
        "IF ( TRUE ( ), \"Total\" )"
    );
    assert_eq!(apply("ISSELECTEDMEASURE ( [Other] )", &m), "FALSE ( )");
    assert_eq!(
        apply(
            "SELECTEDMEASUREFORMATSTRING () & \"\"\"SELECTEDMEASURE ()\"",
            &m
        ),
        "\"#,0\" & \"\"\"SELECTEDMEASURE ()\""
    );
}

/// Power BI takes `[Column]` in a measure as a column of the measure's own table.
#[test]
fn a_measure_can_leave_out_its_own_table() {
    let mut m = model();
    let of = |m: &Model, src: &str| charted_dax::check_measure(m, src, Some("t-s"));
    for (short, long) in [
        ("SUM ( [Amount] )", "SUM ( 'Sales Lines'[Amount] )"),
        (
            "CALCULATE ( [Total], [Channel] = \"Web\" )",
            "CALCULATE ( [Total], 'Sales Lines'[Channel] = \"Web\" )",
        ),
        (
            "SUMX ( 'Sales Lines', [Qty] * [Amount] )",
            "SUMX ( 'Sales Lines', 'Sales Lines'[Qty] * 'Sales Lines'[Amount] )",
        ),
    ] {
        let (b, d) = of(&m, short);
        assert!(d.is_empty(), "{short}: {d:?}");
        assert_eq!(b, Some(ok(long)), "{short}");
        // Without a table there is nothing to look in.
        if short.starts_with("SUM ") {
            assert!(err(short).contains("name the table of [Amount]"));
        }
    }
    // It still isn't a single value, and another table's column still needs its table.
    assert!(of(&m, "[Amount] + 1").1[0].message.contains("aggregation"));
    assert!(
        of(&m, "MAX ( [Category] )").1[0]
            .message
            .contains("name the table")
    );
    // Measures come first where a value is meant.
    m.tables[0].columns[1].name = "Total".into();
    assert!(matches!(of(&m, "[Total]").0, Some(Bound::Measure { .. })));
}

/// The model with an automatic date table behind 'Sales Lines'[Sold].
fn with_auto_dates() -> Model {
    let mut m = model();
    m.tables[0]
        .columns
        .push(col("c-sold", "Sold", DataType::Date));
    let mut t = m.tables[2].clone();
    t.id = "t-auto".into();
    t.name = "LocalDateTable_1".into();
    t.is_date_table = false;
    t.hidden = true;
    t.columns = vec![
        col("c-ad", "Date", DataType::Date),
        col("c-am", "Month", DataType::String),
    ];
    t.calculated = Some(CalculatedTable {
        expression: "CALENDAR ( MIN ( 'Sales Lines'[Sold] ), MAX ( 'Sales Lines'[Sold] ) )".into(),
        language: ExpressionLanguage::Dax,
    });
    t.extras = [(
        "powerbi".to_string(),
        serde_json::json!({ (AUTO_DATE): true }),
    )]
    .into();
    m.tables.push(t);
    m.relationships.push(Relationship {
        id: "r".into(),
        from_table: "t-s".into(),
        from_column: "c-sold".into(),
        to_table: "t-auto".into(),
        to_column: "c-ad".into(),
        from_cardinality: Cardinality::Many,
        to_cardinality: Cardinality::One,
        cross_filter: CrossFilter::Single,
        active: true,
        extras: Default::default(),
    });
    m
}

#[test]
fn a_date_columns_parts_are_its_automatic_date_tables_columns() {
    let m = with_auto_dates();
    let ok = |src: &str, row: Option<&str>| {
        let (b, d) = charted_dax::check_in(&m, src, row);
        assert!(d.is_empty(), "{src}: {d:?}");
        b.unwrap()
    };
    let err = |src: &str| charted_dax::check(&m, src).1[0].message.clone();
    let Bound::Calculate { filters, .. } = ok(
        "CALCULATE ( [Total], ALL ( 'Sales Lines'[Sold].[Month] ) )",
        None,
    ) else {
        panic!("not a CALCULATE")
    };
    assert!(
        matches!(&filters[0], FilterArg::RemoveFilters { table, columns, .. } if table == "t-auto" && columns == &["c-am"]),
        "{filters:?}"
    );
    ok("TOTALYTD ( [Total], 'Sales Lines'[Sold] . [Date] )", None);
    // In a row of the table, with or without its name, it is that row's.
    for src in ["'Sales Lines'[Sold].[Month]", "[sold].[month]"] {
        assert!(
            matches!(ok(src, Some("t-s")), Bound::Related { ref table, ref column } if table == "t-auto" && column == "c-am"),
            "{src}"
        );
    }
    ok(
        "COUNTROWS ( FILTER ( 'Sales Lines', 'Sales Lines'[Sold].[Month] = \"May\" ) )",
        None,
    );
    assert_eq!(
        err("'Sales Lines'[Sold].[Month]"),
        "a single value for column 'Sales Lines'[Sold].[Month] can't be determined here; wrap it in an aggregation such as SUM"
    );
    assert_eq!(
        err("VALUES ( 'Sales Lines'[Sold].[Week] )"),
        "the date hierarchy of 'Sales Lines'[Sold] has no [Week]; it has [Date], [Month]"
    );
    assert_eq!(
        err("VALUES ( 'Date'[Ship Date].[Month] )"),
        "'Date'[Ship Date] has no date hierarchy; use a column of the date table instead of .[Month]"
    );
    assert_eq!(
        err("VALUES ( [Sold].[Month] )"),
        "name the table of [Sold], as in Sales[Sold].[Month]"
    );
    assert!(!charted_dax::check(&m, "[Total] . 1").1.is_empty());
}

#[test]
fn a_date_columns_parts_complete_after_its_dot() {
    let m = with_auto_dates();
    let labels = |src: &str, home: Option<&str>| -> Vec<String> {
        charted_dax::ide::complete(&m, src, src.len(), home)
            .into_iter()
            .map(|c| c.label)
            .collect()
    };
    assert_eq!(
        labels("ALL ( 'Sales Lines'[Sold].", None),
        ["[Date]", "[Month]"]
    );
    assert_eq!(labels("ALL ( 'Sales Lines'[Sold].[mo", None), ["[Month]"]);
    assert_eq!(labels("[Sold].[", Some("t-s")), ["[Date]", "[Month]"]);
    // The hidden table itself isn't offered.
    assert!(labels("Loc", None).is_empty());
    let src = "ALL ( 'Sales Lines'[Sold].[Month] )";
    let h = charted_dax::ide::hover(&m, src, src.len() - 5, None).unwrap();
    assert!(
        h.contents.contains("Sales Lines[Sold].[Month]"),
        "{}",
        h.contents
    );
}

/// A variable in front of a calculated table has no row to read, though the places it is
/// used in have one.
#[test]
fn a_variable_in_front_of_a_table_reads_no_row() {
    for src in [
        "VAR c = Product[Category] RETURN FILTER ( Product, Product[Category] = c )",
        "VAR c = RELATED ( Product[Category] ) RETURN FILTER ( 'Sales Lines', RELATED ( Product[Category] ) = c )",
        "VAR n = COUNTROWS ( Product ) RETURN FIRSTNONBLANK ( Product[Category], n )",
    ] {
        let (bound, ds) = charted_dax::check_table(&model(), src);
        assert!(bound.is_none() && !ds.is_empty(), "{src}");
    }
    let (bound, ds) = charted_dax::check_table(
        &model(),
        "VAR n = COUNTROWS ( Product ) RETURN FILTER ( Product, LEN ( Product[Category] ) < n )",
    );
    assert!(bound.is_some(), "{ds:?}");
}
