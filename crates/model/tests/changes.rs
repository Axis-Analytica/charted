use charted_model::*;
use proptest::prelude::*;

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

fn fixture() -> Model {
    let sales = Table {
        id: "t-sales".into(),
        name: "Sales".into(),
        description: None,
        source: "sales".into(),
        columns: vec![
            col("c-s-date", "OrderDateKey", DataType::Int64),
            col("c-s-prod", "ProductKey", DataType::Int64),
            col("c-s-amt", "Amount", DataType::Double),
        ],
        measures: vec![Measure {
            id: "m-total".into(),
            name: "Total Sales".into(),
            expression: "SUM(Sales[Amount])".into(),
            description: None,
            format_string: Some("#,0".into()),
            display_folder: None,
            hidden: false,
            language: ExpressionLanguage::Dax,
            extras: Default::default(),
        }],
        hierarchies: vec![hierarchy("h-1", "Keys", &["c-s-date", "c-s-prod"])],
        hidden: false,
        is_date_table: false,
        calculation_group: None,
        calculated: None,
        extras: Default::default(),
    };
    let product = Table {
        id: "t-prod".into(),
        name: "Product".into(),
        description: None,
        source: "product".into(),
        columns: vec![
            col("c-p-key", "ProductKey", DataType::Int64),
            col("c-p-cat", "Category", DataType::String),
        ],
        measures: vec![],
        hierarchies: vec![],
        hidden: false,
        is_date_table: false,
        calculation_group: None,
        calculated: None,
        extras: Default::default(),
    };
    let top = Table {
        id: "t-top".into(),
        name: "Top".into(),
        description: None,
        source: calculated_table_source("t-top"),
        columns: vec![col("c-t-cat", "Category", DataType::String)],
        measures: vec![],
        hierarchies: vec![],
        hidden: false,
        is_date_table: false,
        calculation_group: None,
        calculated: Some(CalculatedTable {
            expression: "VALUES ( Product[Category] )".into(),
            language: ExpressionLanguage::Dax,
        }),
        extras: Default::default(),
    };
    Model {
        name: "Sales".into(),
        description: None,
        tables: vec![sales, product, top],
        relationships: vec![Relationship {
            id: "r-1".into(),
            from_table: "t-sales".into(),
            from_column: "c-s-prod".into(),
            to_table: "t-prod".into(),
            to_column: "c-p-key".into(),
            from_cardinality: Cardinality::Many,
            to_cardinality: Cardinality::One,
            cross_filter: CrossFilter::Single,
            active: true,
            extras: Default::default(),
        }],
        roles: vec![role("role-1", "Bikes", &["t-prod"])],
        extras: Default::default(),
        report: Report {
            base_theme: None,
            pages: vec![Page {
                id: "p-1".into(),
                settings: PageSettings::named("Overview"),
                visuals: vec![visual("v-1")],
            }],
            filters: vec![],
            diagram: Default::default(),
            theme: None,
            bookmarks: Vec::new(),
        },
    }
}

fn hierarchy(id: &str, name: &str, columns: &[&str]) -> Hierarchy {
    Hierarchy {
        id: id.into(),
        name: name.into(),
        description: None,
        levels: columns
            .iter()
            .map(|c| Level {
                name: format!("L {c}"),
                column: c.to_string(),
            })
            .collect(),
        hidden: false,
        display_folder: None,
        extras: Default::default(),
    }
}

fn visual(id: &str) -> Visual {
    Visual {
        id: id.into(),
        visual_type: "card".into(),
        position: Position {
            x: 10.0,
            y: 10.0,
            width: 200.0,
            height: 120.0,
            z: 0,
        },
        roles: [(
            "values".to_string(),
            vec![Projection {
                field: FieldRef::Column {
                    table: "t-sales".into(),
                    column: "c-s-amt".into(),
                },
                aggregation: Some(Aggregation::Sum),
                display_name: None,
            }],
        )]
        .into(),
        filters: vec![],
        sort: None,
        objects: Default::default(),
        selection: None,
        drill: Vec::new(),
        hidden: false,
    }
}

fn role(id: &str, name: &str, tables: &[&str]) -> Role {
    Role {
        id: id.into(),
        name: name.into(),
        description: None,
        filters: tables
            .iter()
            .map(|t| RoleFilter {
                table: t.to_string(),
                expression: "TRUE()".into(),
            })
            .collect(),
        members: vec!["someone@example.com".into()],
        extras: Default::default(),
    }
}

fn role_change() -> impl Strategy<Value = Change> {
    let id = prop_oneof![
        Just("role-1".to_string()),
        Just("role-2".to_string()),
        Just("role-missing".to_string())
    ];
    let name = prop_oneof![
        Just("Bikes".to_string()),
        Just("North".to_string()),
        Just("".to_string())
    ];
    let tables = proptest::collection::vec(
        prop_oneof![Just("t-sales"), Just("t-prod"), Just("t-missing")],
        0..3,
    );
    prop_oneof![
        (id.clone(), name.clone(), tables.clone(), 0usize..3).prop_map(|(id, n, ts, i)| {
            Change::AddRole {
                role: role(&id, &n, &ts),
                index: Some(i),
            }
        }),
        id.clone().prop_map(|role| Change::RemoveRole { role }),
        (id, name, tables).prop_map(|(id, n, ts)| Change::UpdateRole {
            role: role(&id, &n, &ts)
        }),
    ]
}

fn arb_change() -> impl Strategy<Value = Change> {
    let table = prop_oneof![
        Just("t-sales".to_string()),
        Just("t-prod".to_string()),
        Just("t-top".to_string()),
        Just("t-missing".to_string())
    ];
    let column = prop_oneof![
        Just("c-s-date".to_string()),
        Just("c-s-prod".to_string()),
        Just("c-s-amt".to_string()),
        Just("c-p-key".to_string()),
        Just("c-p-cat".to_string()),
        Just("c-t-cat".to_string()),
    ];
    let name = prop_oneof![
        Just("Sales".to_string()),
        Just("Facts".to_string()),
        Just(" bad".to_string()),
        "[A-Z][a-z]{1,8}"
    ];
    prop_oneof![
        (table.clone(), name.clone()).prop_map(|(table, name)| Change::RenameTable { table, name }),
        (table.clone(), column.clone(), name.clone()).prop_map(|(table, column, name)| {
            Change::RenameColumn {
                table,
                column,
                name,
            }
        }),
        (
            table.clone(),
            column.clone(),
            proptest::option::of("[#,0.%]{1,6}")
        )
            .prop_map(|(table, column, f)| Change::SetColumn {
                table,
                column,
                property: ColumnProperty::FormatString(f)
            }),
        (table.clone(), column.clone(), any::<bool>()).prop_map(|(table, column, h)| {
            Change::SetColumn {
                table,
                column,
                property: ColumnProperty::Hidden(h),
            }
        }),
        (
            table.clone(),
            column.clone(),
            proptest::option::of(column.clone())
        )
            .prop_map(|(table, column, s)| Change::SetColumn {
                table,
                column,
                property: ColumnProperty::SortBy(s)
            }),
        (table.clone(), column.clone(), any::<bool>()).prop_map(|(table, column, g)| {
            let mut extras = Extras::new();
            if g {
                extras.insert(
                    "charted".into(),
                    serde_json::json!({ "group": { "kind": "bin" } }),
                );
            }
            Change::SetColumn {
                table,
                column,
                property: ColumnProperty::Extras(extras),
            }
        }),
        (table.clone(), column.clone())
            .prop_map(|(table, column)| Change::RemoveColumn { table, column }),
        table
            .clone()
            .prop_map(|table| Change::RemoveTable { table }),
        Just(Change::RemoveRelationship {
            relationship: "r-1".into()
        }),
        (table.clone(), name.clone()).prop_map(|(table, name)| Change::AddMeasure {
            table,
            measure: Measure {
                id: format!("m-{name}"),
                name,
                expression: "1".into(),
                description: None,
                format_string: None,
                display_folder: None,
                hidden: false,
                language: ExpressionLanguage::Dax,
                extras: Default::default(),
            },
            index: None,
        }),
        (table.clone(), any::<bool>())
            .prop_map(|(table, hidden)| Change::SetTableHidden { table, hidden }),
        (table, "[A-Z]{1,3}").prop_map(|(table, n)| Change::SetTableExpression {
            table,
            expression: format!("TOPN ( {}, Product )", n.len()),
        }),
        name.prop_map(|name| Change::AddTable {
            table: Table {
                id: format!("t-calc-{name}"),
                source: calculated_table_source(&format!("t-calc-{name}")),
                name,
                description: None,
                columns: vec![],
                measures: vec![],
                hierarchies: vec![],
                hidden: false,
                is_date_table: false,
                calculation_group: None,
                calculated: Some(CalculatedTable {
                    expression: "Product".into(),
                    language: ExpressionLanguage::Dax,
                }),
                extras: Default::default(),
            },
            index: Some(1),
        }),
        hierarchy_change(),
        report_change(),
        role_change(),
    ]
}

fn hierarchy_change() -> impl Strategy<Value = Change> {
    let table = prop_oneof![
        Just("t-sales".to_string()),
        Just("t-prod".to_string()),
        Just("t-missing".to_string())
    ];
    let id = prop_oneof![
        Just("h-1".to_string()),
        Just("h-2".to_string()),
        Just("c-s-amt".to_string())
    ];
    let name = prop_oneof![
        Just("Keys".to_string()),
        Just("Amount".to_string()),
        Just("".to_string()),
        "[A-Z][a-z]{1,8}"
    ];
    let columns = proptest::sample::subsequence(
        vec!["c-s-date", "c-s-prod", "c-s-amt", "c-p-cat", "c-missing"],
        0..4,
    )
    .prop_shuffle();
    prop_oneof![
        (
            table.clone(),
            id.clone(),
            name.clone(),
            columns.clone(),
            0usize..3
        )
            .prop_map(|(table, id, name, cols, i)| Change::AddHierarchy {
                table,
                hierarchy: hierarchy(&id, &name, &cols),
                index: Some(i),
            }),
        (
            table.clone(),
            id.clone(),
            name,
            columns,
            any::<Option<String>>()
        )
            .prop_map(|(table, id, name, cols, folder)| {
                let mut h = hierarchy(&id, &name, &cols);
                h.display_folder = folder;
                Change::UpdateHierarchy {
                    table,
                    hierarchy: h,
                }
            }),
        (table, id).prop_map(|(table, hierarchy)| Change::RemoveHierarchy { table, hierarchy }),
    ]
}

fn report_change() -> impl Strategy<Value = Change> {
    let page = prop_oneof![
        Just("p-1".to_string()),
        Just("p-2".to_string()),
        Just("p-missing".to_string())
    ];
    let vis = prop_oneof![
        Just("v-1".to_string()),
        Just("v-2".to_string()),
        Just("v-missing".to_string())
    ];
    let name = prop_oneof![
        Just("Overview".to_string()),
        Just("Details".to_string()),
        Just("".to_string())
    ];
    prop_oneof![
        (page.clone(), name.clone()).prop_map(|(id, n)| Change::AddPage {
            page: Page {
                id,
                settings: PageSettings::named(n),
                visuals: vec![]
            },
            index: Some(0),
        }),
        page.clone().prop_map(|page| Change::RemovePage { page }),
        (page.clone(), name).prop_map(|(page, n)| Change::SetPage {
            page,
            settings: PageSettings::named(n)
        }),
        (page.clone(), 0usize..3).prop_map(|(page, index)| Change::MovePage { page, index }),
        (page.clone(), vis.clone()).prop_map(|(page, v)| Change::AddVisual {
            page,
            visual: visual(&v),
            index: None
        }),
        (page.clone(), vis.clone())
            .prop_map(|(page, visual)| Change::RemoveVisual { page, visual }),
        (page.clone(), vis, 0.0f64..500.0, any::<bool>(), -3i32..3).prop_map(
            |(page, v, x, hidden, z)| {
                let mut visual = visual(&v);
                visual.position.x = x;
                visual.position.z = z;
                visual.hidden = hidden;
                Change::UpdateVisual { page, visual }
            }
        ),
        (page, any::<bool>()).prop_map(|(page, hidden)| Change::SetPage {
            page,
            settings: PageSettings {
                hidden,
                ..PageSettings::named("Overview")
            }
        }),
        Just(Change::SetReportFilters { filters: vec![] }),
    ]
}

proptest! {
    /// Applying any change and then its inverse restores the exact model, and a failed
    /// change leaves the model untouched.
    #[test]
    fn inverse_restores_model(changes in proptest::collection::vec(arb_change(), 1..12)) {
        let mut model = fixture();
        for change in changes {
            let before = model.clone();
            match apply(&mut model, change) {
                Ok(inverse) => {
                    let after = model.clone();
                    let mut reverted = after.clone();
                    for c in inverse { apply(&mut reverted, c).unwrap(); }
                    prop_assert_eq!(&reverted, &before);
                }
                Err(_) => prop_assert_eq!(&model, &before),
            }
        }
    }

    /// Undoing everything returns to the start; redoing everything returns to the end.
    #[test]
    fn undo_redo_round_trip(changes in proptest::collection::vec(arb_change(), 1..12)) {
        let start = fixture();
        let mut model = start.clone();
        let mut history = History::new();
        for c in changes {
            let _ = history.commit(&mut model, "edit", vec![c]);
        }
        let end = model.clone();
        while history.undo(&mut model).unwrap().is_some() {}
        prop_assert_eq!(&model, &start);
        prop_assert!(!history.is_dirty());
        while history.redo(&mut model).unwrap().is_some() {}
        prop_assert_eq!(&model, &end);
    }
}

#[test]
fn removing_a_table_takes_its_relationships_and_undo_restores_them() {
    let mut model = fixture();
    let mut history = History::new();
    history
        .commit(
            &mut model,
            "Delete table",
            vec![Change::RemoveTable {
                table: "t-prod".into(),
            }],
        )
        .unwrap();
    assert!(model.relationships.is_empty());
    assert!(history.is_dirty());
    history.undo(&mut model).unwrap();
    assert_eq!(model, fixture());
}

#[test]
fn a_failing_transaction_rolls_back_completely() {
    let mut model = fixture();
    let mut history = History::new();
    let err = history.commit(
        &mut model,
        "Rename two things",
        vec![
            Change::RenameTable {
                table: "t-sales".into(),
                name: "Facts".into(),
            },
            Change::RenameTable {
                table: "t-prod".into(),
                name: "Facts".into(),
            },
        ],
    );
    assert!(matches!(err, Err(ChangeError::NameTaken { .. })));
    assert_eq!(model, fixture());
    assert!(history.undo_label().is_none());
}

#[test]
fn names_are_validated() {
    let mut model = fixture();
    for bad in ["", "  x", "x ", "a\u{7}b"] {
        let r = apply(
            &mut model,
            Change::RenameTable {
                table: "t-sales".into(),
                name: bad.into(),
            },
        );
        assert!(matches!(r, Err(ChangeError::InvalidName { .. })), "{bad:?}");
    }
    let r = apply(
        &mut model,
        Change::RenameColumn {
            table: "t-sales".into(),
            column: "c-s-amt".into(),
            name: "total sales".into(),
        },
    );
    assert!(
        matches!(r, Err(ChangeError::NameTaken { .. })),
        "columns and measures share a namespace"
    );
}

#[test]
fn removing_a_column_takes_it_out_of_hierarchies_and_undo_puts_it_back() {
    let mut model = fixture();
    let mut history = History::new();
    // The relationship uses ProductKey; remove it first.
    history
        .commit(
            &mut model,
            "Delete column",
            vec![
                Change::RemoveRelationship {
                    relationship: "r-1".into(),
                },
                Change::RemoveColumn {
                    table: "t-sales".into(),
                    column: "c-s-prod".into(),
                },
            ],
        )
        .unwrap();
    let h = &model.tables[0].hierarchies[0];
    assert_eq!(h.levels.len(), 1);
    assert_eq!(h.levels[0].column, "c-s-date");
    history
        .commit(
            &mut model,
            "Delete column",
            vec![Change::RemoveColumn {
                table: "t-sales".into(),
                column: "c-s-date".into(),
            }],
        )
        .unwrap();
    assert!(
        model.tables[0].hierarchies.is_empty(),
        "an empty hierarchy goes"
    );
    history.undo(&mut model).unwrap();
    history.undo(&mut model).unwrap();
    assert_eq!(model, fixture());
}

#[test]
fn hierarchies_are_validated() {
    let mut model = fixture();
    let add = |h: Hierarchy| Change::AddHierarchy {
        table: "t-sales".into(),
        hierarchy: h,
        index: None,
    };
    let cases = [
        hierarchy("h-2", "Amount", &["c-s-amt"]),
        hierarchy("h-2", "Total Sales", &["c-s-amt"]),
        hierarchy("h-2", "Keys", &["c-s-amt"]),
        hierarchy("h-2", "Other", &[]),
        hierarchy("h-2", "Other", &["c-p-cat"]),
        hierarchy("h-2", "Other", &["c-s-amt", "c-s-amt"]),
        hierarchy("h-1", "Other", &["c-s-amt"]),
    ];
    for h in cases {
        let before = model.clone();
        assert!(apply(&mut model, add(h.clone())).is_err(), "{h:?}");
        assert_eq!(model, before);
    }
    apply(&mut model, add(hierarchy("h-2", "Other", &["c-s-amt"]))).unwrap();
    // Columns can't take a hierarchy's name.
    let r = apply(
        &mut model,
        Change::RenameColumn {
            table: "t-sales".into(),
            column: "c-s-amt".into(),
            name: "Other".into(),
        },
    );
    assert!(matches!(r, Err(ChangeError::NameTaken { .. })));
}

#[test]
fn removing_a_table_drops_role_filters_on_it_and_undo_restores_them() {
    let mut model = fixture();
    let mut history = History::new();
    history
        .commit(
            &mut model,
            "Delete table",
            vec![Change::RemoveTable {
                table: "t-prod".into(),
            }],
        )
        .unwrap();
    assert!(model.roles[0].filters.is_empty());
    history.undo(&mut model).unwrap();
    assert_eq!(model, fixture());
}

#[test]
fn roles_are_validated() {
    let mut model = fixture();
    let dup = apply(
        &mut model,
        Change::AddRole {
            role: role("role-2", "bikes", &[]),
            index: None,
        },
    );
    assert!(matches!(dup, Err(ChangeError::NameTaken { .. })), "{dup:?}");
    let twice = apply(
        &mut model,
        Change::UpdateRole {
            role: role("role-1", "Bikes", &["t-prod", "t-prod"]),
        },
    );
    assert!(
        matches!(twice, Err(ChangeError::Invalid { .. })),
        "{twice:?}"
    );
    let missing = apply(
        &mut model,
        Change::UpdateRole {
            role: role("role-1", "Bikes", &["t-missing"]),
        },
    );
    assert!(matches!(missing, Err(ChangeError::UnknownTable { .. })));
    assert_eq!(model, fixture());
}

#[test]
fn a_calculated_tables_expression_changes_and_undoes() {
    let mut model = fixture();
    let before = model.clone();
    let inverse = apply(
        &mut model,
        Change::SetTableExpression {
            table: "t-top".into(),
            expression: "TOPN ( 3, Product )".into(),
        },
    )
    .unwrap();
    let calc = model.table("t-top").unwrap().calculated.clone().unwrap();
    assert_eq!(calc.expression, "TOPN ( 3, Product )");
    apply_all(&mut model, &inverse).unwrap();
    assert_eq!(model, before);
    // Only calculated tables have an expression.
    let err = apply(
        &mut model,
        Change::SetTableExpression {
            table: "t-sales".into(),
            expression: "Product".into(),
        },
    )
    .unwrap_err();
    assert!(matches!(err, ChangeError::Invalid { .. }), "{err}");
    assert_eq!(model, before);
    // The definition survives JSON (the project file and the bridge).
    let json = serde_json::to_string(&model).unwrap();
    let back: Model = serde_json::from_str(&json).unwrap();
    assert_eq!(back, model);
}

fn rename(table: &str, name: &str) -> Vec<Change> {
    vec![Change::RenameTable {
        table: table.into(),
        name: name.into(),
    }]
}

#[test]
fn an_agent_requests_commits_undo_in_one_step() {
    let mut model = fixture();
    let mut history = History::new();
    history
        .commit_grouped(
            &mut model,
            "Agent: tidy",
            rename("t-sales", "A"),
            Some("g1"),
        )
        .unwrap();
    history
        .commit_grouped(
            &mut model,
            "Agent: tidy",
            rename("t-sales", "B"),
            Some("g1"),
        )
        .unwrap();
    history
        .commit_grouped(&mut model, "Agent: tidy", rename("t-prod", "C"), Some("g1"))
        .unwrap();
    assert_eq!(history.undo_label(), Some("Agent: tidy"));
    assert_eq!(history.undo_group_id(), Some("g1"));
    assert_eq!(history.group_status("g1"), GroupStatus::Latest(1));
    assert_eq!(history.undo_group(&mut model, "g1").unwrap(), Some(1));
    assert_eq!(model, fixture());
    assert_eq!(history.group_status("g1"), GroupStatus::Gone);
    // Redo replays the whole request.
    history.redo(&mut model).unwrap();
    assert_eq!(model.table("t-sales").unwrap().name, "B");
    assert_eq!(model.table("t-prod").unwrap().name, "C");
    history.undo(&mut model).unwrap();
    assert_eq!(model, fixture());
}

#[test]
fn a_users_edit_during_a_request_buries_it() {
    let mut model = fixture();
    let mut history = History::new();
    history
        .commit_grouped(&mut model, "Agent: x", rename("t-sales", "A"), Some("g"))
        .unwrap();
    history
        .commit(&mut model, "Rename table", rename("t-prod", "Mine"))
        .unwrap();
    history
        .commit_grouped(&mut model, "Agent: x", rename("t-sales", "B"), Some("g"))
        .unwrap();
    // The agent's next commit starts a new entry, above the user's.
    assert_eq!(history.group_status("g"), GroupStatus::Buried);
    assert_eq!(history.undo_group(&mut model, "g").unwrap(), None);
    assert_eq!(model.table("t-sales").unwrap().name, "B");
    for _ in 0..3 {
        history.undo(&mut model).unwrap();
    }
    assert_eq!(model, fixture());
}

#[test]
fn joining_a_saved_entry_makes_the_model_unsaved() {
    let mut model = fixture();
    let mut history = History::new();
    history
        .commit_grouped(&mut model, "Agent: x", rename("t-sales", "A"), Some("g"))
        .unwrap();
    history.mark_saved();
    assert!(!history.is_dirty());
    history
        .commit_grouped(&mut model, "Agent: x", rename("t-sales", "B"), Some("g"))
        .unwrap();
    assert!(history.is_dirty());
    // Another group starts its own entry.
    history
        .commit_grouped(&mut model, "Agent: y", rename("t-sales", "C"), Some("h"))
        .unwrap();
    assert_eq!(history.group_status("g"), GroupStatus::Buried);
    assert_eq!(history.group_status("h"), GroupStatus::Latest(1));
}

/// The fixture with an automatic date table for a date column of Sales.
fn with_auto_dates() -> Model {
    let mut m = fixture();
    let sales = m.table_mut("t-sales").unwrap();
    sales.columns.push(col("c-s-day", "Sold", DataType::Date));
    let mut dates = m.table("t-prod").unwrap().clone();
    dates.id = "t-auto".into();
    dates.name = "LocalDateTable_1".into();
    dates.source = calculated_table_source("t-auto");
    dates.hidden = true;
    dates.columns = vec![
        col("c-a-date", "Date", DataType::Date),
        col("c-a-year", "Year", DataType::Int64),
    ];
    dates.hierarchies.clear();
    dates.measures.clear();
    dates.calculated = Some(CalculatedTable {
        expression: "CALENDAR ( MIN ( Sales[Sold] ), MAX ( Sales[Sold] ) )".into(),
        language: ExpressionLanguage::Dax,
    });
    dates.extras = [(
        "powerbi".to_string(),
        serde_json::json!({ (AUTO_DATE): true }),
    )]
    .into();
    m.tables.push(dates);
    m.relationships.push(Relationship {
        id: "r-auto".into(),
        from_table: "t-sales".into(),
        from_column: "c-s-day".into(),
        to_table: "t-auto".into(),
        to_column: "c-a-date".into(),
        from_cardinality: Cardinality::Many,
        to_cardinality: Cardinality::One,
        cross_filter: CrossFilter::Single,
        active: true,
        extras: Default::default(),
    });
    m
}

#[test]
fn an_automatic_date_table_is_reached_through_its_column() {
    let m = with_auto_dates();
    let (t, c) = m.auto_date_table("c-s-day").unwrap();
    assert_eq!((t.id.as_str(), c.id.as_str()), ("t-auto", "c-a-date"));
    let (t, c) = m.auto_date_owner("t-auto").unwrap();
    assert_eq!((t.id.as_str(), c.id.as_str()), ("t-sales", "c-s-day"));
    assert!(m.auto_date_table("c-s-date").is_none());
    assert!(m.auto_date_owner("t-prod").is_none());
    assert_eq!(
        m.column_label("t-auto", "c-a-year").unwrap(),
        "Sales[Sold].[Year]"
    );
}

#[test]
fn an_automatic_date_table_goes_with_what_it_is_for() {
    let start = with_auto_dates();
    for change in [
        Change::RemoveColumn {
            table: "t-sales".into(),
            column: "c-s-day".into(),
        },
        Change::RemoveTable {
            table: "t-sales".into(),
        },
        Change::RemoveRelationship {
            relationship: "r-auto".into(),
        },
    ] {
        let mut m = start.clone();
        let undo = apply(&mut m, change.clone()).unwrap();
        assert!(m.table("t-auto").is_none(), "{change:?}");
        assert!(m.relationship("r-auto").is_none(), "{change:?}");
        apply_all(&mut m, &undo).unwrap();
        assert_eq!(m, start, "{change:?}");
    }
}

/// Edits made while a save is under way: only what it wrote counts as saved.
#[test]
fn a_save_that_takes_a_while_marks_what_it_saved() {
    let mut m = fixture();
    let mut h = History::with_limit(3);
    let edit = |h: &mut History, m: &mut Model, name: &str, group: Option<&str>| {
        let table = m.tables[0].id.clone();
        let change = Change::RenameTable {
            table,
            name: name.into(),
        };
        h.commit_grouped(m, "Rename", vec![change], group).unwrap();
    };
    edit(&mut h, &mut m, "A", None);
    // Edited meanwhile, then undone to what was saved.
    h.begin_save();
    edit(&mut h, &mut m, "B", None);
    h.end_save(true);
    assert!(h.is_dirty());
    h.undo(&mut m).unwrap();
    assert!(!h.is_dirty());
    // Undone meanwhile.
    h.begin_save();
    h.undo(&mut m).unwrap();
    h.end_save(true);
    assert!(h.is_dirty());
    h.redo(&mut m).unwrap();
    assert!(!h.is_dirty());
    // Undone and edited: what was saved can't be reached any more.
    h.begin_save();
    h.undo(&mut m).unwrap();
    edit(&mut h, &mut m, "C", None);
    h.end_save(true);
    assert!(h.is_dirty());
    h.undo(&mut m).unwrap();
    assert!(h.is_dirty());
    // An agent's edit that joins the one that was being saved.
    edit(&mut h, &mut m, "D", Some("g"));
    h.begin_save();
    edit(&mut h, &mut m, "E", Some("g"));
    h.end_save(true);
    assert!(h.is_dirty());
    // So many edits that the oldest are forgotten.
    h.begin_save();
    for name in ["F", "G"] {
        edit(&mut h, &mut m, name, None);
    }
    h.end_save(true);
    h.undo(&mut m).unwrap();
    h.undo(&mut m).unwrap();
    assert!(!h.is_dirty());
    // One that failed leaves the last saved state, and query edits leave none.
    edit(&mut h, &mut m, "H", None);
    h.begin_save();
    h.end_save(false);
    assert!(h.is_dirty());
    h.begin_save();
    h.forget();
    h.end_save(true);
    assert!(h.is_dirty());
}
