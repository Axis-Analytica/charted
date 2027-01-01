//! *Start from a schema*: a project with made-up rows, marked as made up for as long as
//! they are.

use charted_compiler::steps::Source;
use charted_core::api::{App, DataRequest, Request};
use charted_core::madeup::{self, SchemaCheck};
use charted_core::project::Project;
use charted_engine::sql;
use charted_model::{Cardinality, CrossFilter, DataType, Summarize};
use charted_schema::{Schema, SchemaRead};

const STAR: &str = "
CREATE TABLE dbo.dim_date (date_key int PRIMARY KEY, full_date date NOT NULL, year int, month_name varchar(12), month_number int, weekday varchar(12), day_of_week int);
CREATE TABLE dbo.customer (customer_id int PRIMARY KEY, name varchar(60), city varchar(40), country varchar(40));
CREATE TABLE dbo.customer_note (customer_id int PRIMARY KEY REFERENCES dbo.customer, note text);
CREATE TABLE dbo.orders (order_id int PRIMARY KEY, customer_id int REFERENCES dbo.customer, order_date_key int REFERENCES dbo.dim_date, ship_date_key int REFERENCES dbo.dim_date);
CREATE TABLE warehouse.sales.order_lines (order_id int REFERENCES dbo.orders, line_number int, customer_id int REFERENCES dbo.customer, quantity int, amount decimal(12,2), discount_rate decimal(5,4), at time, stamp timestamptz, photo varbinary(max), PRIMARY KEY (order_id, line_number));
";

fn app(dir: &std::path::Path) -> App {
    App::new(dir.join("state"))
}

fn read(app: &App, text: &str) -> SchemaRead {
    let bytes = app
        .data(DataRequest::ReadSchema { text: text.into() })
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn start(
    app: &mut App,
    dir: &std::path::Path,
    name: &str,
    schema: Schema,
) -> charted_core::AppState {
    app.handle(Request::StartFromSchema {
        name: name.into(),
        dir: Some(dir.display().to_string()),
        schema,
        template: None,
    })
    .unwrap()
}

#[test]
fn a_project_starts_from_a_schema_and_stays_marked() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = app(tmp.path());
    // No project is open, and the text is only read.
    let found = read(&a, STAR);
    assert!(found.messages.is_empty(), "{:?}", found.messages);
    let state = start(&mut a, tmp.path(), "Before the data", found.schema);
    let p = state.project.unwrap();
    assert!(!p.dirty && p.undo_label.is_none());
    assert_eq!(p.model.tables.len(), 5);
    assert_eq!(p.made_up.len(), 5);
    assert!(p.tables.iter().all(|t| t.rows > 0));
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);

    // The model says what the schema said.
    let table = |n: &str| p.model.table_by_name(n).unwrap();
    let column = |t: &str, c: &str| table(t).column_by_name(c).unwrap();
    assert!(table("dim_date").is_date_table && !table("orders").is_date_table);
    assert_eq!(column("dim_date", "full_date").data_type, DataType::Date);
    assert_eq!(column("order_lines", "amount").data_type, DataType::Decimal);
    assert_eq!(column("order_lines", "at").data_type, DataType::Time);
    assert_eq!(
        column("order_lines", "stamp").data_type,
        DataType::DateTimeTz
    );
    assert_eq!(column("order_lines", "photo").data_type, DataType::Binary);
    assert!(column("customer", "customer_id").is_key);
    assert_eq!(
        column("orders", "customer_id").summarize_by,
        Summarize::None
    );
    assert_eq!(
        column("order_lines", "amount").summarize_by,
        Summarize::Default
    );
    assert_eq!(
        column("order_lines", "discount_rate").summarize_by,
        Summarize::Average
    );
    assert_eq!(
        column("customer", "city").data_category.as_deref(),
        Some("City")
    );
    assert_eq!(
        column("dim_date", "month_name").sort_by.as_ref(),
        Some(&column("dim_date", "month_number").id)
    );
    assert_eq!(
        column("dim_date", "weekday").sort_by.as_ref(),
        Some(&column("dim_date", "day_of_week").id)
    );

    // Every relationship is there; those that would give two ways are off.
    let rels: Vec<(String, bool, Cardinality, CrossFilter)> = (p.model.relationships.iter())
        .map(|r| {
            let t = p.model.table(&r.from_table).unwrap();
            let c = t.column(&r.from_column).unwrap();
            (
                format!("{}.{}", t.name, c.name),
                r.active,
                r.from_cardinality,
                r.cross_filter,
            )
        })
        .collect();
    use Cardinality::{Many, One};
    use CrossFilter::{Both, Single};
    assert_eq!(
        rels,
        [
            ("customer_note.customer_id".to_string(), true, One, Both),
            ("orders.customer_id".into(), true, Many, Single),
            ("orders.order_date_key".into(), true, Many, Single),
            ("orders.ship_date_key".into(), false, Many, Single),
            ("order_lines.order_id".into(), true, Many, Single),
            ("order_lines.customer_id".into(), false, Many, Single),
        ]
    );
    // Every key finds its row, in the data as loaded.
    let db = a.session().unwrap().database();
    for r in &p.model.relationships {
        let (from, to) = (
            p.model.table(&r.from_table).unwrap(),
            p.model.table(&r.to_table).unwrap(),
        );
        let name = |t: &charted_model::Table, c: &str| sql::ident(&t.column(c).unwrap().name);
        let orphans = db
            .query_u64(&format!(
                "SELECT count(*) FROM {} f ANTI JOIN {} t ON f.{} = t.{}",
                sql::ident(&from.source),
                sql::ident(&to.source),
                name(from, &r.from_column),
                name(to, &r.to_column)
            ))
            .unwrap();
        assert_eq!(orphans, 0, "{}", from.name);
    }

    // Working hours in UTC, whatever this computer's time zone.
    let odd = "SELECT count(*) FROM order_lines WHERE extract(hour FROM stamp AT TIME ZONE 'UTC') NOT BETWEEN 8 AND 19";
    assert_eq!(db.query_u64(odd).unwrap(), 0);

    // Saved, closed and opened again without its cache, all of it is still so.
    let lines = table("order_lines").id.clone();
    a.handle(Request::CloseProject).unwrap();
    let dir = tmp.path().join("Before the data");
    std::fs::remove_dir_all(dir.join(".cache")).unwrap();
    let p2 = a
        .handle(Request::OpenProject {
            path: dir.display().to_string(),
        })
        .unwrap()
        .project
        .unwrap();
    assert_eq!(p2.made_up, p.made_up);
    assert_eq!(p2.model, p.model);
    let from = p2
        .made_up
        .iter()
        .find(|m| m.table == lines)
        .unwrap()
        .origin
        .clone()
        .unwrap();
    assert_eq!(
        (
            from.database.as_deref(),
            from.schema.as_deref(),
            from.table.as_str()
        ),
        (Some("warehouse"), Some("sales"), "order_lines")
    );

    // An export can ask the project alone.
    a.handle(Request::CloseProject).unwrap();
    let project = Project::open(&dir).unwrap();
    assert_eq!(madeup::tables(&project.model, &project.queries), p.made_up);
}

#[test]
fn the_mark_follows_the_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = app(tmp.path());
    let schema = read(&a, "Sales: SaleID int, Region text, Amount money").schema;
    let p = start(&mut a, tmp.path(), "P", schema).project.unwrap();
    let mut queries: Vec<_> = p.queries.iter().map(|q| q.definition.clone()).collect();

    // A query that starts from made-up rows gives made-up rows.
    let mut copy = queries[0].clone();
    copy.id = "copy".into();
    copy.name = "Copy".into();
    copy.table = "copy".into();
    copy.source = Source::Reference {
        query: queries[0].id.clone(),
    };
    queries.push(copy);
    let p = a
        .handle(Request::ApplyQueries {
            base: None,
            queries: queries.clone(),
        })
        .unwrap()
        .project
        .unwrap();
    assert_eq!(p.made_up.len(), 2);

    // Real rows in place of the made-up ones take the mark off, and the origin stays.
    std::fs::write(
        tmp.path().join("real.csv"),
        "SaleID,Region,Amount\n1,North,2.5\n",
    )
    .unwrap();
    queries[0].source = Source::Csv {
        path: tmp.path().join("real.csv").display().to_string(),
        delimiter: None,
        header: true,
        encoding: None,
        decimal: None,
    };
    let p = a
        .handle(Request::ApplyQueries {
            queries,
            base: None,
        })
        .unwrap()
        .project
        .unwrap();
    assert!(p.made_up.is_empty());
    assert_eq!(
        madeup::origin(p.model.table_by_name("Sales").unwrap())
            .unwrap()
            .table,
        "Sales"
    );
}

#[test]
fn a_schema_that_does_not_hold_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = app(tmp.path());
    let good = read(&a, "A: ID int, Name\nB: ID int, A_ID int -> A.ID").schema;
    start(&mut a, tmp.path(), "Good", good.clone());
    let refused = |a: &mut App, name: &str, schema: &Schema| {
        a.handle(Request::StartFromSchema {
            name: name.into(),
            dir: Some(tmp.path().display().to_string()),
            schema: schema.clone(),
            template: None,
        })
        .unwrap_err()
        .message
    };
    let mut bad = good.clone();
    bad.tables[0].columns[0].data_type = DataType::String;
    let checked = a
        .data(DataRequest::CheckSchema {
            schema: bad.clone(),
        })
        .unwrap();
    let checked: SchemaCheck = serde_json::from_slice(&checked).unwrap();
    assert!(
        checked
            .error
            .unwrap()
            .contains("the same type on both sides")
    );
    assert!(refused(&mut a, "Bad", &bad).contains("the same type on both sides"));
    assert!(!tmp.path().join("Bad").exists());
    // Names from elsewhere can't leave the folder, and a taken folder is left alone.
    assert!(refused(&mut a, "../Out", &good).contains("can't be a folder name"));
    assert!(refused(&mut a, "Good", &good).contains("already a folder"));
    assert_eq!(a.session().unwrap().project.manifest.name, "Good");
    // Tables can be added to an open project, but not twice.
    let e = a.add_schema(&good).unwrap_err().message;
    assert!(e.contains("already a table called \"A\""), "{e}");
    let more = read(&a, "../../C: ID int, constructor").schema;
    let p = a.add_schema(&more).unwrap().project.unwrap();
    assert_eq!(p.made_up.len(), 3);
    let files = std::fs::read_dir(tmp.path().join("Good/data/made-up"))
        .unwrap()
        .count();
    assert_eq!(files, 3);
}
