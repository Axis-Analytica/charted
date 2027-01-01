//! PostgreSQL as a source, against a real server: connecting and what can go wrong with
//! it, listing tables, every common type, a table that changes, reading only, and where the
//! password goes.
//!
//! The tests need a server they may make databases and users on, never one with data that
//! matters, so they are ignored until one is given:
//!
//! CHARTED_TEST_POSTGRES=postgresql://postgres:PASSWORD@127.0.0.1:5432 \
//!   cargo test -p charted-core --test postgres -- --ignored
//!
//! DuckDB's postgres extension is downloaded when it isn't there yet.

use arrow_ipc::reader::StreamReader;
use charted_compiler::steps::*;
use charted_core::postgres::{self, Problem, Trouble};
use charted_core::queryedit::{QueryInfo, QueryProfile};
use charted_core::sources::SourceState;
use charted_core::{ApiError, App, DataRequest, Request};
use charted_engine::{Database, sql};
use charted_model::{Condition, DataType, FilterOp};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// Every character that means something to a shell, a URL, SQL or a connection string.
const ODD_PASSWORD: &str = "pa'ss \\ \"word\" =ø;$1%:/@";

struct Server {
    host: String,
    port: u16,
    user: String,
    password: String,
}

fn server() -> Server {
    let url = std::env::var("CHARTED_TEST_POSTGRES").expect(
        "these tests need a PostgreSQL server: set CHARTED_TEST_POSTGRES=postgresql://user:password@host:port",
    );
    let rest = url.split_once("://").expect("a postgresql:// address").1;
    let (who, at) = rest.rsplit_once('@').expect("user:password@host:port");
    let (user, password) = who.split_once(':').expect("user:password");
    let (host, port) = (at.trim_end_matches('/').rsplit_once(':')).expect("host:port");
    Server {
        host: host.into(),
        port: port.parse().expect("a port"),
        user: user.into(),
        password: password.into(),
    }
}

/// A database of the test's own, dropped when the test ends, and an app with an empty
/// project that may use it.
struct Fx {
    server: Server,
    database: String,
    /// DuckDB, connected as the administrator to change things on the server.
    admin: Database,
    app: App,
    dir: tempfile::TempDir,
    /// Users made for the test, dropped with the database.
    users: Vec<String>,
}

static DATABASES: AtomicU32 = AtomicU32::new(0);

impl Fx {
    fn new(setup: &str) -> Self {
        postgres::keep_passwords_in_memory();
        let server = server();
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("state"));
        app.handle(Request::NewProject {
            name: "Shop".into(),
            dir: Some(dir.path().display().to_string()),
        })
        .unwrap();
        app.handle(Request::AllowExtension {
            name: "postgres".into(),
        })
        .unwrap_or_else(|e| panic!("{}", e.message));
        let admin = Database::open(None, &Default::default()).unwrap();
        admin.execute("LOAD postgres").unwrap();
        let n = DATABASES.fetch_add(1, Ordering::Relaxed);
        let database = format!("charted test's \"{}\" {n}", std::process::id());
        let fx = Self {
            server,
            database,
            admin,
            app,
            dir,
            users: vec![],
        };
        fx.attach("postgres", "server");
        // On its own, as a database can't be made in a transaction.
        fx.run_on(
            "server",
            &format!("CREATE DATABASE {}", sql::ident(&fx.database)),
        );
        fx.attach(&fx.database, "db");
        fx.run(setup);
        fx.keep(&fx.server.user, &fx.server.password);
        fx
    }

    fn attach(&self, database: &str, name: &str) {
        self.admin
            .execute(&format!(
                "CREATE SECRET {name} (TYPE postgres, HOST {}, PORT {}, DATABASE {}, USER {}, PASSWORD {}); ATTACH '' AS {name} (TYPE postgres, SECRET {name})",
                sql::string(&self.server.host),
                self.server.port,
                sql::string(database),
                sql::string(&self.server.user),
                sql::string(&self.server.password),
            ))
            .unwrap();
    }

    fn run_on(&self, name: &str, statement: &str) {
        self.admin
            .execute(&format!(
                "CALL postgres_execute({}, {}, use_transaction := false)",
                sql::string(name),
                sql::string(statement)
            ))
            .unwrap_or_else(|e| panic!("{e}\n{statement}"));
    }

    /// Runs statements on the server, as the administrator.
    fn run(&self, statements: &str) {
        for s in statements.split(";\n").filter(|s| !s.trim().is_empty()) {
            self.run_on("db", s);
        }
    }

    /// Makes a user, whose name is as odd as `like`, that may do nothing yet.
    fn user(&mut self, like: &str, password: &str) -> String {
        let user = format!("{like} {}", self.database);
        self.run(&format!(
            "CREATE ROLE {} LOGIN PASSWORD {}",
            sql::ident(&user),
            sql::string(password)
        ));
        self.keep(&user, password);
        self.users.push(user.clone());
        user
    }

    fn connection(&self, user: &str) -> postgres::Connection {
        postgres::Connection {
            host: self.server.host.clone(),
            port: self.server.port,
            database: self.database.clone(),
            user: user.into(),
        }
    }

    fn keep(&self, user: &str, password: &str) {
        self.connection(user).set_password(password).unwrap();
    }

    fn source(&self, schema: &str, table: &str) -> Source {
        Source::Postgres {
            host: self.server.host.clone(),
            port: self.server.port,
            database: self.database.clone(),
            user: self.server.user.clone(),
            schema: schema.into(),
            table: table.into(),
        }
    }

    fn query(&self, table: &str, steps: Vec<Step>) -> Query {
        query(table, self.source("public", table), steps)
    }

    fn preview(&self, q: &Query) -> Result<Vec<Vec<String>>, ApiError> {
        self.app
            .data(DataRequest::QueryPreview {
                query: q.clone(),
                queries: vec![],
                upto: q.steps.len(),
                limit: 1000,
            })
            .map(rows)
    }

    fn info(&self, q: &Query) -> QueryInfo {
        let bytes = self
            .app
            .data(DataRequest::QueryInfo {
                query: q.clone(),
                queries: vec![],
                upto: q.steps.len(),
            })
            .unwrap_or_else(|e| panic!("{}", e.message));
        serde_json::from_slice(&bytes).unwrap()
    }

    fn load(&mut self, queries: Vec<Query>) -> Result<(), ApiError> {
        self.app
            .handle(Request::ApplyQueries {
                queries,
                base: None,
            })
            .map(|_| ())
    }

    /// Rows of a loaded table, as text.
    fn loaded(&self, sql_text: &str) -> Vec<Vec<String>> {
        let db = self.app.session().unwrap().database();
        rows(db.arrow(sql_text).unwrap())
    }

    fn project(&self) -> std::path::PathBuf {
        self.app.session().unwrap().project.dir.clone()
    }
}

impl Drop for Fx {
    fn drop(&mut self) {
        let _ = self.admin.execute("DETACH db");
        let _ = self.admin.execute(&format!(
            "CALL postgres_execute('server', {}, use_transaction := false)",
            sql::string(&format!(
                "DROP DATABASE IF EXISTS {} WITH (FORCE)",
                sql::ident(&self.database)
            ))
        ));
        for u in &self.users {
            let drop = format!("DROP ROLE {}", sql::ident(u));
            let _ = self.admin.execute(&format!(
                "CALL postgres_execute('server', {}, use_transaction := false)",
                sql::string(&drop)
            ));
        }
    }
}

fn query(name: &str, source: Source, steps: Vec<Step>) -> Query {
    Query {
        id: format!("q-{name}"),
        name: name.into(),
        table: format!(
            "t_{}",
            name.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
        ),
        source,
        steps,
        step_names: Default::default(),
        no_load: false,
        power_bi: None,
    }
}

fn rows(bytes: Vec<u8>) -> Vec<Vec<String>> {
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut out = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let fmts: Vec<_> = (batch.columns().iter())
            .map(|c| arrow_cast::display::ArrayFormatter::try_new(c, &Default::default()).unwrap())
            .collect();
        for r in 0..batch.num_rows() {
            out.push(fmts.iter().map(|f| f.value(r).to_string()).collect());
        }
    }
    out
}

fn problem(e: &ApiError) -> Problem {
    assert_eq!(e.code, "postgres", "{}", e.message);
    serde_json::from_str(e.detail.as_deref().unwrap()).unwrap()
}

const SMALL: &str = "CREATE TABLE t (id int, name text);
INSERT INTO t VALUES (1, 'one'), (2, 'two')";

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn connecting_says_what_is_wrong_and_what_to_do() {
    let mut fx = Fx::new(SMALL);
    let q = fx.query("t", vec![]);
    let with = |f: &dyn Fn(&mut postgres::Connection)| {
        let mut c = fx.connection(&fx.server.user);
        f(&mut c);
        c.set_password("made-up-wrong-pass").unwrap();
        let q = query(
            "t",
            Source::Postgres {
                host: c.host,
                port: c.port,
                database: c.database,
                user: c.user,
                schema: "public".into(),
                table: "t".into(),
            },
            vec![],
        );
        fx.preview(&q).unwrap_err()
    };
    let e = with(&|c| c.host = "no-such-host.invalid".into());
    assert_eq!(problem(&e).trouble, Trouble::Host, "{}", e.message);
    // Port 1 has no server on any machine that runs this.
    let e = with(&|c| c.port = 1);
    assert_eq!(problem(&e).trouble, Trouble::Refused, "{}", e.message);
    assert!(e.message.contains("port 1"), "{}", e.message);
    // The right password, but no such database.
    let mut c = fx.connection(&fx.server.user);
    c.database = "not there".into();
    c.set_password(&fx.server.password).unwrap();
    let e = fx
        .app
        .data(DataRequest::PostgresTables {
            host: c.host,
            port: c.port,
            database: c.database,
            user: c.user,
        })
        .unwrap_err();
    assert_eq!(problem(&e).trouble, Trouble::Database, "{}", e.message);
    assert!(e.message.contains("not there"));

    // A refused password can be given again, and none is asked for.
    assert_eq!(fx.preview(&q).unwrap().len(), 2);
    let set = |fx: &mut Fx, password: &str| {
        let c = fx.connection(&fx.server.user);
        fx.app
            .handle(Request::SetPassword {
                host: c.host,
                port: c.port,
                database: c.database,
                user: c.user,
                password: password.into(),
            })
            .unwrap();
    };
    set(&mut fx, "made-up-wrong-pass");
    let e = fx.preview(&q).unwrap_err();
    assert_eq!(e.code, "passwordRefused", "{}", e.message);
    let name = format!(
        "{}@{}:{}/{}",
        fx.server.user, fx.server.host, fx.server.port, fx.database
    );
    assert_eq!(e.detail.as_deref(), Some(name.as_str()));
    assert!(!e.message.contains("made-up-wrong-pass"));
    let right = fx.server.password.clone();
    set(&mut fx, &right);
    assert_eq!(fx.preview(&q).unwrap().len(), 2);
    let mut other = q.clone();
    if let Source::Postgres { user, .. } = &mut other.source {
        *user = "nobody yet".into();
    }
    let e = fx.preview(&other).unwrap_err();
    assert_eq!(e.code, "password");
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn a_missing_table_or_right_is_named() {
    let mut fx = Fx::new(SMALL);
    let e = fx.preview(&fx.query("gone", vec![])).unwrap_err();
    let p = problem(&e);
    assert_eq!(p.trouble, Trouble::Table);
    assert_eq!(p.table.as_deref(), Some("public.gone"));
    let reader = fx.user("reader", "made-up-reader");
    let mut q = fx.query("t", vec![]);
    if let Source::Postgres { user, .. } = &mut q.source {
        *user = reader.clone();
    }
    for e in [fx.preview(&q).unwrap_err(), fx.load(vec![q]).unwrap_err()] {
        let p = problem(&e);
        assert_eq!(p.trouble, Trouble::Permission, "{}", e.message);
        assert!(e.message.contains("GRANT SELECT"), "{}", e.message);
    }
    let tables = fx
        .app
        .session()
        .unwrap()
        .postgres_tables(&fx.connection(&reader))
        .unwrap();
    assert!(!tables[0].readable);
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn odd_names_and_passwords_work_everywhere() {
    let table = "Order's Lines; -- \"x\" \\";
    let schema = "Sales \"EU\"";
    let mut fx = Fx::new(&format!(
        "CREATE SCHEMA {s};\nCREATE TABLE {s}.{t} (\"Order Id\" int, \"Prix (€)\" numeric(10,2), \"a\"\"b\" text, \"select\" text, \"Æ;--\" text);\n\
         INSERT INTO {s}.{t} VALUES (1, 9.5, 'q', 's', 'æ')",
        s = sql::ident(schema),
        t = sql::ident(table),
    ));
    let odd = fx.user("o'reilly \\ \"x\" @home:1/", ODD_PASSWORD);
    fx.run(&format!(
        "GRANT USAGE ON SCHEMA {s} TO {u};\nGRANT SELECT ON {s}.{t} TO {u}",
        s = sql::ident(schema),
        t = sql::ident(table),
        u = sql::ident(&odd),
    ));
    let mut q = query(table, fx.source(schema, table), vec![]);
    if let Source::Postgres { user, .. } = &mut q.source {
        *user = odd.clone();
    }
    assert_eq!(fx.preview(&q).unwrap(), [["1", "9.5", "q", "s", "æ"]]);
    let names: Vec<String> = fx.info(&q).columns.into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["Order Id", "Prix (€)", "a\"b", "select", "Æ;--"]);
    let tables = fx
        .app
        .session()
        .unwrap()
        .postgres_tables(&fx.connection(&odd))
        .unwrap();
    assert_eq!((&*tables[0].schema, &*tables[0].name), (schema, table));
    let id = q.table.clone();
    fx.load(vec![q]).unwrap();
    assert_eq!(
        fx.loaded(&format!("SELECT \"Order Id\" FROM {id}")),
        [["1"]]
    );
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn tables_and_views_are_listed_without_the_servers_own() {
    let fx = Fx::new(
        "CREATE TABLE b (id int);\nCREATE VIEW a AS SELECT * FROM b;\nCREATE MATERIALIZED VIEW m AS SELECT * FROM b;
CREATE SCHEMA other;\nCREATE TABLE other.c (id int);\nCREATE TABLE parts (id int, day date) PARTITION BY RANGE (day);
CREATE TABLE parts_2024 PARTITION OF parts FOR VALUES FROM ('2024-01-01') TO ('2025-01-01')",
    );
    let c = fx.connection(&fx.server.user);
    let tables = fx.app.session().unwrap().postgres_tables(&c).unwrap();
    let names: Vec<(String, bool)> = tables
        .iter()
        .map(|t| (format!("{}.{}", t.schema, t.name), t.view))
        .collect();
    let want = [
        ("other.c", false),
        ("public.a", true),
        ("public.b", false),
        ("public.m", true),
        ("public.parts", false),
    ];
    assert_eq!(names, want.map(|(n, v)| (n.to_string(), v)));
    assert!(tables.iter().all(|t| t.readable));
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn every_common_type_loads_as_a_type_charted_has() {
    // name, PostgreSQL type, a value, the type here, the value loaded.
    #[rustfmt::skip]
    let kinds = [
        ("i2", "smallint", "7", DataType::Int64, "7"),
        ("i4", "integer", "-8", DataType::Int64, "-8"),
        ("i8", "bigint", "9007199254740993", DataType::Int64, "9007199254740993"),
        ("n", "numeric", "0.1", DataType::Double, "0.1"),
        ("n2", "numeric(10,2)", "12.34", DataType::Decimal, "12.34"),
        ("n38", "numeric(38,4)", "1234567890123456789012345678901234.5678", DataType::Decimal, "1234567890123456789012345678901234.5678"),
        ("n50", "numeric(50,10)", "2.5", DataType::Double, "2.5"),
        ("mon", "money", "(-1234.56)::numeric::money", DataType::Decimal, "-1234.56"),
        ("txt", "text", "'tekst æøå 日本 🎉'", DataType::String, "tekst æøå 日本 🎉"),
        ("vc", "varchar(9)", "''", DataType::String, ""),
        ("c", "char(3)", "'c'", DataType::String, "c"),
        ("u", "uuid", "'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'", DataType::String, "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
        ("b", "boolean", "true", DataType::Boolean, "true"),
        ("d", "date", "'2024-02-29'", DataType::Date, "2024-02-29"),
        ("ti", "time", "'13:14:15.5'", DataType::Time, "13:14:15.500"),
        ("titz", "timetz", "'13:14:15+02'", DataType::String, "13:14:15+02"),
        ("ts", "timestamp", "'2024-02-29 13:14:15.5'", DataType::DateTime, "2024-02-29T13:14:15.500"),
        ("iv", "interval", "'1 year 2 days 03:00'", DataType::String, "1 year 2 days 03:00:00"),
        ("j", "json", "'{\"a\":1}'", DataType::String, "{\"a\":1}"),
        ("jb", "jsonb", "'{\"b\":[1,2]}'", DataType::String, "{\"b\": [1, 2]}"),
        ("ai", "int[]", "'{1,2,NULL}'", DataType::String, "[1,2,null]"),
        ("at", "text[]", "ARRAY['x,y', 'z\"q']", DataType::String, "[\"x,y\",\"z\\\"q\"]"),
        ("m", "mood", "'happy'", DataType::String, "happy"),
        ("by", "bytea", "'\\xdeadbeef'", DataType::Binary, "deadbeef"),
        ("f4", "real", "1.5", DataType::Double, "1.5"),
        ("f8", "double precision", "'Infinity'", DataType::Double, "inf"),
        ("nan", "double precision", "'NaN'", DataType::Double, "NaN"),
        ("dom", "pct", "99.99", DataType::Decimal, "99.99"),
        ("dom2", "pct2", "1.5", DataType::Decimal, "1.50"),
        ("nnan", "numeric(5,2)", "'NaN'", DataType::Decimal, ""),
        ("dinf", "date", "'infinity'", DataType::Date, ""),
        ("tinf", "timestamp", "'-infinity'", DataType::DateTime, ""),
        ("ip", "inet", "'10.0.0.1/8'", DataType::String, "10.0.0.1/8"),
        ("r", "int4range", "'[1,5)'", DataType::String, "[1,5)"),
        ("comp", "pair", "ROW(1, 'b')::pair", DataType::String, "{\"a\":1,\"b\":\"b\"}"),
    ];
    let columns: Vec<String> = (kinds.iter())
        .map(|k| format!("{} {}", sql::ident(k.0), k.1))
        .collect();
    let values: Vec<&str> = kinds.iter().map(|k| k.2).collect();
    let mut fx = Fx::new(&format!(
        "CREATE TYPE mood AS ENUM ('sad', 'ok', 'happy');\nCREATE DOMAIN pct AS numeric(5,2);\nCREATE DOMAIN pct2 AS pct;\n\
         CREATE TYPE pair AS (a int, b text);\nCREATE TABLE kinds ({});\nINSERT INTO kinds VALUES ({});\nINSERT INTO kinds DEFAULT VALUES",
        columns.join(", "),
        values.join(", ")
    ));
    let q = fx.query("kinds", vec![]);
    let info = fx.info(&q);
    for (k, c) in kinds.iter().zip(&info.columns) {
        assert_eq!((k.0, k.3), (&*c.name, c.data_type), "{}", c.duckdb_type);
    }
    assert_eq!(fx.preview(&q).unwrap().len(), 2);
    fx.load(vec![q]).unwrap();
    let got = fx.loaded("SELECT * FROM t_kinds ORDER BY i2 NULLS LAST");
    for (k, v) in kinds.iter().zip(&got[0]) {
        assert_eq!(v, k.4, "{} ({})", k.0, k.1);
    }
    assert!(got[1].iter().all(String::is_empty), "{:?}", got[1]);
    let model = &fx.app.session().unwrap().project.model;
    for (k, c) in kinds.iter().zip(&model.tables[0].columns) {
        assert_eq!((k.0, k.3), (&*c.name, c.data_type));
    }
    // A time with a zone is a moment, whatever zone it was written in.
    fx.run("CREATE TABLE z (made timestamptz);\nINSERT INTO z VALUES ('2024-02-29 13:14:15+02')");
    let z = fx.query("z", vec![]);
    fx.load(vec![z]).unwrap();
    assert_eq!(
        fx.loaded("SELECT epoch(made)::BIGINT FROM t_z"),
        [["1709205255"]]
    );
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn an_empty_table_loads_with_its_columns() {
    let mut fx = Fx::new("CREATE TABLE empty (id int, name text, amount numeric(10,2))");
    let q = fx.query("empty", vec![]);
    assert!(fx.preview(&q).unwrap().is_empty());
    fx.load(vec![q]).unwrap();
    let t = &fx.app.session().unwrap().project.model.tables[0];
    let types: Vec<DataType> = t.columns.iter().map(|c| c.data_type).collect();
    assert_eq!(
        types,
        [DataType::Int64, DataType::String, DataType::Decimal]
    );
}

/// DuckDB remembers a table's columns; a stale memory gave wrong values without an error.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn a_refresh_sees_rows_and_columns_that_changed() {
    let mut fx = Fx::new(SMALL);
    let q = fx.query("t", vec![]);
    fx.load(vec![q.clone()]).unwrap();
    let refresh = |fx: &mut Fx, change: &str| {
        fx.run(change);
        fx.app
            .handle(Request::Refresh)
            .unwrap_or_else(|e| panic!("{change}: {}", e.message));
        let s = fx.app.session().unwrap();
        let t = &s.project.model.tables[0];
        t.columns
            .iter()
            .map(|c| (c.name.clone(), c.data_type))
            .collect::<Vec<_>>()
    };
    let is = |n: &str, t| (n.to_string(), t);
    refresh(
        &mut fx,
        "INSERT INTO t VALUES (3, 'three');\nDELETE FROM t WHERE id = 1",
    );
    assert_eq!(fx.loaded("SELECT id FROM t_t ORDER BY 1"), [["2"], ["3"]]);
    let c = refresh(&mut fx, "ALTER TABLE t ADD COLUMN qty int DEFAULT 5");
    assert_eq!(c.last(), Some(&is("qty", DataType::Int64)));
    // The same name as another type: read as the old one, 5 would be other bytes.
    let c = refresh(
        &mut fx,
        "ALTER TABLE t DROP COLUMN name;\nALTER TABLE t RENAME COLUMN qty TO name",
    );
    assert_eq!(c, [is("id", DataType::Int64), is("name", DataType::Int64)]);
    assert_eq!(fx.loaded("SELECT DISTINCT name::VARCHAR FROM t_t"), [["5"]]);
    let c = refresh(
        &mut fx,
        "ALTER TABLE t ALTER COLUMN name TYPE text USING 'x' || name",
    );
    assert_eq!(c[1].1, DataType::String);
    assert_eq!(fx.loaded("SELECT DISTINCT name FROM t_t"), [["x5"]]);
    assert_eq!(fx.preview(&q).unwrap()[0][1], "x5");
    // The table goes: the rows already here stay.
    fx.run("DROP TABLE t");
    let e = fx.app.handle(Request::Refresh).unwrap_err();
    assert_eq!(problem(&e).trouble, Trouble::Table);
    assert_eq!(fx.loaded("SELECT count(*) FROM t_t"), [["2"]]);
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn nothing_is_ever_written_on_the_server() {
    let fx = Fx::new(
        "CREATE TABLE counter (n int);\nINSERT INTO counter VALUES (0);
CREATE FUNCTION bump() RETURNS int LANGUAGE sql AS 'UPDATE counter SET n = n + 1 RETURNING n';
CREATE VIEW writes AS SELECT bump() AS n",
    );
    let e = fx.preview(&fx.query("writes", vec![])).unwrap_err();
    assert!(e.message.contains("read-only transaction"), "{}", e.message);
    let counter = fx.query("counter", vec![]);
    assert_eq!(fx.preview(&counter).unwrap(), [["0"]]);
    let info = fx.info(&counter);
    let from = info.sql.split(" FROM ").nth(1).unwrap().to_string();
    let db = fx.app.session().unwrap().database();
    let e = db.execute(&format!("INSERT INTO {from} VALUES (1)"));
    assert!(e.unwrap_err().to_string().contains("read-only"));
}

/// Filters, the columns kept and a row limit run on the server; the rest runs here.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn filters_columns_and_limits_run_on_the_server() {
    let fx = Fx::new(
        "CREATE TABLE sales AS SELECT g AS id, date '2024-01-01' + g AS day, 'c' || g % 10 AS who, g AS qty FROM generate_series(1, 1000) g;\nANALYZE sales",
    );
    let q = fx.query(
        "sales",
        vec![
            Step::FilterRows {
                column: "day".into(),
                conditions: vec![Condition {
                    op: FilterOp::GreaterOrEqual,
                    value: Some("2026-01-01".into()),
                    value2: None,
                }],
                or: false,
            },
            Step::SelectColumns {
                columns: vec!["day".into(), "qty".into()],
            },
        ],
    );
    assert_eq!(fx.preview(&q).unwrap().len(), 270);
    let db = fx.app.session().unwrap().database();
    let plan: String = charted_engine::text_rows(
        &db.connection().unwrap(),
        &format!("EXPLAIN {}", fx.info(&q).sql),
        2,
    )
    .unwrap()
    .into_iter()
    .flatten()
    .flatten()
    .collect();
    assert!(plan.contains("Filters: day >="), "{plan}");
    assert!(!plan.contains("who"), "{plan}");
}

#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn loaded_tables_take_relationships_and_measures() {
    use charted_model::*;
    let mut fx = Fx::new(
        "CREATE TABLE customer (id int PRIMARY KEY, country text);\nINSERT INTO customer VALUES (1, 'DK'), (2, 'EG');
CREATE TABLE orders (id int, customer_id int REFERENCES customer, price money, qty int);
INSERT INTO orders VALUES (1, 1, 10.50, 2), (2, 1, 1, 3), (3, 2, 1000, 1)",
    );
    let queries = vec![fx.query("customer", vec![]), fx.query("orders", vec![])];
    fx.load(queries).unwrap();
    let model = fx.app.session().unwrap().project.model.clone();
    let (c, o) = (
        model.table_by_name("customer").unwrap(),
        model.table_by_name("orders").unwrap(),
    );
    let id = |t: &Table, n: &str| t.column_by_name(n).unwrap().id.clone();
    fx.app
        .handle(Request::Commit {
            label: "Test".into(),
            changes: vec![
                Change::AddRelationship {
                    relationship: serde_json::from_value(serde_json::json!({
                        "id": "r", "fromTable": o.id, "fromColumn": id(o, "customer_id"),
                        "toTable": c.id, "toColumn": id(c, "id"),
                        "fromCardinality": "Many", "toCardinality": "One", "active": true
                    }))
                    .unwrap(),
                    index: None,
                },
                Change::AddMeasure {
                    table: o.id.clone(),
                    measure: serde_json::from_value(serde_json::json!({
                        "id": "m", "name": "Revenue",
                        "expression": "SUMX(orders, orders[price] * orders[qty])"
                    }))
                    .unwrap(),
                    index: None,
                },
            ],
        })
        .unwrap_or_else(|e| panic!("{}", e.message));
    let query = serde_json::from_value(serde_json::json!({
        "groups": [{ "field": { "kind": "column", "table": c.id, "column": id(c, "country") } }],
        "values": [{ "field": { "kind": "measure", "table": o.id, "measure": "m" } }]
    }))
    .unwrap();
    let got = rows(fx.app.data(DataRequest::Visual { query }).unwrap());
    let number = |r: &[String]| r[1].parse::<f64>().unwrap();
    assert_eq!((&*got[0][0], number(&got[0])), ("DK", 24.0));
    assert_eq!((&*got[1][0], number(&got[1])), ("EG", 1000.0));
}

/// A connection that breaks off while reading leaves what was loaded.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn a_connection_lost_midway_keeps_the_data() {
    let mut fx = Fx::new(
        "CREATE TABLE speed (s float8);\nINSERT INTO speed VALUES (0);
CREATE VIEW slow AS SELECT g AS id, pg_sleep((SELECT s FROM speed))::text AS nap FROM generate_series(1, 200) g",
    );
    let q = fx.query("slow", vec![]);
    fx.load(vec![q]).unwrap();
    fx.run("UPDATE speed SET s = 0.1");
    let stop = format!(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE application_name = 'charted' AND datname = {}",
        sql::string(&fx.database)
    );
    let admin = fx.admin.clone();
    let end = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let ended = admin.json_rows(
            &format!(
                "SELECT * FROM postgres_query('server', {})",
                sql::string(&stop)
            ),
            None,
        );
        assert!(!ended.unwrap().is_empty());
    });
    let e = fx.app.handle(Request::Refresh).unwrap_err();
    end.join().unwrap();
    assert_eq!(problem(&e).trouble, Trouble::Lost, "{}", e.message);
    assert_eq!(fx.loaded("SELECT count(*) FROM t_slow"), [["200"]]);
    fx.run("UPDATE speed SET s = 0");
    fx.app.handle(Request::Refresh).unwrap();
}

/// A project whose cached rows aren't there (a copy from someone else) opens when the
/// database can't be read, says so, and tries again the next time.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn a_project_opens_when_its_database_is_out_of_reach() {
    let mut fx = Fx::new(SMALL);
    let q = fx.query("t", vec![]);
    fx.load(vec![q]).unwrap();
    fx.app.handle(Request::Save).unwrap();
    let project = fx.project();
    fx.app.handle(Request::CloseProject).unwrap();
    std::fs::remove_dir_all(project.join(".cache")).unwrap();
    let open = |fx: &mut Fx| {
        fx.app
            .handle(Request::OpenProject {
                path: project.display().to_string(),
            })
            .unwrap_or_else(|e| panic!("{}", e.message));
        fx.app.session().unwrap().source_status()
    };
    fx.keep(&fx.server.user, "made-up-wrong-pass");
    let status = open(&mut fx);
    assert_eq!(
        (&*status[0].name, status[0].state),
        ("t", SourceState::Unloaded)
    );
    assert_eq!(fx.loaded("SELECT count(*) FROM t_t"), [["0"]]);
    let e = fx.app.handle(Request::Refresh).unwrap_err();
    assert_eq!(e.code, "passwordRefused");
    fx.app.handle(Request::CloseProject).unwrap();
    fx.keep(&fx.server.user, &fx.server.password);
    assert!(open(&mut fx).is_empty());
    assert_eq!(fx.loaded("SELECT count(*) FROM t_t"), [["2"]]);
}

/// The password is nowhere a project goes: not in its folder (the loaded data included),
/// charted's own folder, a bundle, or an export to Power BI, whose M asks for the right
/// function and says nothing of who signs in.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn the_password_is_never_written_down() {
    let mut fx = Fx::new(SMALL);
    let q = fx.query("t", vec![]);
    fx.load(vec![q]).unwrap();
    fx.app.handle(Request::Save).unwrap();
    let out = fx.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    fx.app
        .handle(Request::SaveBundle {
            path: out.join("shop.chartedz").display().to_string(),
        })
        .unwrap();
    fx.app
        .handle(Request::ExportPbip {
            dir: out.join("pbip").display().to_string(),
            options: None,
        })
        .unwrap();
    // A bundle is compressed, so it is looked at unpacked.
    charted_core::bundle::unpack(&out.join("shop.chartedz"), &out.join("unpacked")).unwrap();
    fx.app.handle(Request::CloseProject).unwrap();
    let mut files = 0;
    let mut m = String::new();
    each_file(fx.dir.path(), &mut |path, bytes| {
        files += 1;
        let holds = |s: &str| bytes.windows(s.len()).any(|w| w == s.as_bytes());
        assert!(!holds(&fx.server.password), "{}", path.display());
        if path.extension().is_some_and(|e| e == "tmdl") && holds("PostgreSQL.Database") {
            m = String::from_utf8_lossy(bytes).into_owned();
            assert!(!holds(&format!("{}@", fx.server.user)));
        }
    });
    assert!(files > 10);
    let want = format!(
        "PostgreSQL.Database(\"{}:{}\", {})",
        fx.server.host,
        fx.server.port,
        sql::ident(&fx.database)
    );
    assert!(m.contains(&want), "{m}");
    assert!(m.contains("[Schema=\"public\",Item=\"t\"]}[Data]"), "{m}");
}

fn each_file(dir: &Path, f: &mut dyn FnMut(&Path, &[u8])) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            each_file(&p, f);
        } else if let Ok(bytes) = std::fs::read(&p) {
            f(&p, &bytes);
        }
    }
}

/// Previews and lookups run beside each other while the editor is used, each making
/// DuckDB read the table's columns again.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn previews_run_beside_each_other() {
    let fx = Fx::new(
        "CREATE TABLE many AS SELECT g AS id, md5(g::text) AS note FROM generate_series(1, 50000) g",
    );
    let q = fx.query("many", vec![]);
    let ask = |profile: bool| {
        let (query, queries, upto) = (q.clone(), vec![], 0);
        if profile {
            DataRequest::QueryProfile {
                query,
                queries,
                upto,
                full: true,
            }
        } else {
            DataRequest::QueryPreview {
                query,
                queries,
                upto,
                limit: 1000,
            }
        }
    };
    let app = std::sync::Mutex::new(&fx.app);
    std::thread::scope(|s| {
        for n in 0..8 {
            let (app, ask) = (&app, &ask);
            s.spawn(move || {
                for _ in 0..5 {
                    // As the app does: ready it under the lock, run it outside.
                    let job = app.lock().unwrap().data_job(ask(n % 2 == 0)).unwrap();
                    let bytes = job.run().unwrap_or_else(|e| panic!("{}", e.message));
                    if n % 2 == 0 {
                        let p: QueryProfile = serde_json::from_slice(&bytes).unwrap();
                        assert_eq!(p.rows, 50_000);
                    } else {
                        assert_eq!(rows(bytes).len(), 1000);
                    }
                }
            });
        }
    });
}

/// Run with `--nocapture` for the times.
#[test]
#[ignore = "needs a server: CHARTED_TEST_POSTGRES"]
fn a_million_rows_load() {
    let mut fx = Fx::new(
        "CREATE TABLE big AS SELECT g AS id, 'Customer ' || g % 5000 AS customer, date '2020-01-01' + g % 2000 AS day, \
         (g % 1000 + 0.37)::numeric(12,2) AS amount, g % 50 AS qty, (g % 9)::numeric::money AS fee, md5(g::text) AS note, \
         timestamp '2024-01-01' + g * interval '1 min' AS made FROM generate_series(1, 1000000) g;
CREATE VIEW big_view AS SELECT * FROM big",
    );
    for name in ["big", "big_view"] {
        let q = fx.query(name, vec![]);
        let time = |what: &str, t: std::time::Instant| {
            println!("{name}: {what} in {} ms", t.elapsed().as_millis());
        };
        let t = std::time::Instant::now();
        assert_eq!(fx.preview(&q).unwrap().len(), 1000);
        time("preview", t);
        let t = std::time::Instant::now();
        fx.load(vec![q]).unwrap();
        time("load", t);
        let t = std::time::Instant::now();
        fx.app.handle(Request::Refresh).unwrap();
        time("refresh", t);
        let got = fx.loaded(&format!(
            "SELECT count(*), CAST(sum(amount) AS VARCHAR), CAST(sum(fee) AS VARCHAR) FROM t_{name}"
        ));
        assert_eq!(got, [["1000000", "499870000.00", "3999997.00"]]);
    }
}
