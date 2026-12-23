//! DuckDB behaviour the DAX compiler relies on (the M11.0 spike, kept so an
//! upgrade that changes any of it fails here first).
use std::sync::Arc;

use duckdb::Connection;
use duckdb::arrow::array::{Array, StringArray};
use duckdb::arrow::datatypes::DataType;
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::vscalar::{ArrowFunctionSignature, VArrowScalar};

fn val(conn: &Connection, sql: &str) -> Result<Option<String>, String> {
    conn.query_row(&format!("SELECT CAST(({sql}) AS VARCHAR)"), [], |r| {
        r.get(0)
    })
    .map_err(|e| e.to_string())
}

fn conn() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch(
        "SET autoinstall_known_extensions = false; SET autoload_known_extensions = false;",
    )
    .unwrap();
    c
}

#[test]
fn try_turns_failed_conversions_into_null_but_refuses_error() {
    let c = conn();
    assert_eq!(val(&c, "TRY(CAST('a' AS INT))"), Ok(None));
    assert_eq!(val(&c, "TRY(CAST('2024-13-01' AS DATE))"), Ok(None));
    // error() is volatile, so IFERROR(ERROR(..)) can't lean on TRY as it is.
    assert!(val(&c, "TRY(error('x'))").unwrap_err().contains("volatile"));
}

/// What IFERROR and ISERROR compile to (`charted_compiler::visual::try_sql`).
#[test]
fn try_catches_a_failed_cast_standing_in_for_error() {
    let c = conn();
    // The compiler's stand-in for error(): it fails when evaluated, has no type of
    // its own, and is neither volatile nor folded when the plan is made.
    let raise = "(CASE WHEN CAST('charted error' AS BOOLEAN) THEN NULL END)";
    assert!(val(&c, raise).unwrap_err().contains("charted error"));
    for (other, ty) in [
        ("5.5", "DECIMAL(2,1)"),
        ("'x'", "VARCHAR"),
        ("DATE '2024-01-01'", "DATE"),
    ] {
        let sql = format!("CASE WHEN 1 = 2 THEN {raise} ELSE {other} END");
        assert_eq!(
            val(&c, &format!("typeof({sql})")),
            Ok(Some(ty.into())),
            "an untaken branch neither fails nor changes the type"
        );
    }
    // A struct tells a failure (a NULL struct) from a blank value (a NULL field).
    let tried = |x: &str| format!("TRY(struct_pack(v := {x})) IS NULL");
    assert_eq!(val(&c, &tried(raise)), Ok(Some("true".into())));
    assert_eq!(
        val(&c, &tried("CAST(NULL AS INT)")),
        Ok(Some("false".into()))
    );
    assert_eq!(val(&c, &tried("1 // 0")), Ok(Some("true".into())));
    // Row by row: only the failing rows are caught.
    assert_eq!(
        val(
            &c,
            &format!(
                "(SELECT list(list_transform([TRY(struct_pack(v := CASE WHEN s = 'a' THEN {raise} ELSE id END))], \
                 lambda _e: CASE WHEN _e IS NULL THEN -1 ELSE _e.v END)[1] ORDER BY id) \
                 FROM (VALUES (1, 'a'), (2, '5'), (3, NULL)) AS t(id, s))"
            )
        ),
        Ok(Some("[-1, 2, 3]".into()))
    );
    // An inner lambda's parameter hides an outer one of the same name.
    assert_eq!(
        val(
            &c,
            "list_transform([1], lambda _e: list_transform([2], lambda _e: _e + 1)[1] + _e)[1]"
        ),
        Ok(Some("4".into()))
    );
}

#[test]
fn try_refuses_a_subquery_so_it_is_computed_outside() {
    let c = conn();
    c.execute_batch("CREATE TABLE t AS SELECT * FROM (VALUES (1), (2)) AS v(id)")
        .unwrap();
    for sub in ["(SELECT max(id) FROM t)", "EXISTS (SELECT 1 FROM t)"] {
        assert!(
            val(&c, &format!("TRY(struct_pack(v := {sub}))"))
                .unwrap_err()
                .contains("subquery"),
            "{sub}"
        );
    }
    // The subquery's value goes in through a lambda, and TRY sees a plain value. A
    // correlated one works the same way.
    assert_eq!(
        val(
            &c,
            "(SELECT list(list_transform([struct_pack(s0 := (SELECT max(id) FROM t), s1 := EXISTS (SELECT 1 FROM t AS g WHERE g.id > o.id))], \
             lambda _s: TRY(struct_pack(v := CASE WHEN _s.s1 THEN CAST('x' AS INT) ELSE _s.s0 END)))[1] IS NULL ORDER BY o.id) FROM t AS o)"
        ),
        Ok(Some("[true, false]".into()))
    );
}

#[test]
fn float_division_by_zero_follows_ieee() {
    let c = conn();
    assert_eq!(
        val(&c, "current_setting('ieee_floating_point_ops')"),
        Ok(Some("true".into()))
    );
    assert_eq!(val(&c, "1/0"), Ok(Some("inf".into())));
    assert_eq!(val(&c, "-1.0/0"), Ok(Some("-inf".into())));
    assert_eq!(val(&c, "ln(0)"), Ok(Some("-inf".into())));
    // x86_64 prints the sign bit; arm and macOS print "nan".
    for sql in ["0.0/0", "sqrt(-1)"] {
        let got = val(&c, sql);
        assert!(
            matches!(got, Ok(Some(ref s)) if s == "nan" || s == "-nan"),
            "{sql} is a NaN, got {got:?}"
        );
    }
    // Integer division still errors.
    assert!(val(&c, "1 // 0").is_err());
}

#[test]
fn clocks_work_without_extensions() {
    let c = conn();
    for f in [
        "now()",
        "current_timestamp",
        "current_date",
        "localtimestamp",
    ] {
        assert!(matches!(val(&c, f), Ok(Some(_))), "{f}");
    }
}

#[test]
fn a_json_literal_is_a_list_of_texts_without_extensions() {
    // A long basic filter is `x IN (SELECT unnest(from_json(…)))`.
    let c = conn();
    let list =
        r#"from_json('["it''s", "a\\b", "q\"q", "é☃", "", "2024-01-01 00:00:00"]', '["VARCHAR"]')"#;
    assert_eq!(
        val(&c, &format!("typeof({list})")),
        Ok(Some("VARCHAR[]".into()))
    );
    assert_eq!(val(&c, &format!("len({list})")), Ok(Some("6".into())));
    for text in ["'it''s'", "'a\\b'", "'q\"q'", "'é☃'", "''"] {
        assert_eq!(
            val(&c, &format!("{text} IN (SELECT unnest({list}))")),
            Ok(Some("true".into())),
            "{text}"
        );
    }
    assert_eq!(
        val(&c, &format!("'no' IN (SELECT unnest({list}))")),
        Ok(Some("false".into()))
    );
    // As an IN list: a blank is neither in nor out.
    assert_eq!(
        val(&c, &format!("NULL IN (SELECT unnest({list}))")),
        Ok(None)
    );
}

#[test]
fn quantile_over_a_list() {
    let c = conn();
    assert_eq!(
        val(&c, "list_aggregate([1,2,3,4], 'quantile_cont', 0.25)"),
        Ok(Some("1.75".into()))
    );
}

struct Shout;
impl VArrowScalar for Shout {
    type State = ();
    fn invoke(_: &(), input: RecordBatch) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        let a = input
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap();
        let out: StringArray = a.iter().map(|s| s.map(|s| s.to_uppercase())).collect();
        Ok(Arc::new(out))
    }
    fn signatures() -> Vec<ArrowFunctionSignature> {
        vec![ArrowFunctionSignature::exact(
            vec![DataType::Utf8],
            DataType::Utf8,
        )]
    }
}

#[test]
fn a_udf_registered_once_is_seen_by_cloned_connections_only() {
    let c = conn();
    c.register_scalar_function::<Shout>("shout").unwrap();
    assert_eq!(
        val(&c.try_clone().unwrap(), "shout('hi')"),
        Ok(Some("HI".into()))
    );
    assert!(val(&conn(), "shout('hi')").is_err());
}

#[test]
fn a_lambda_binds_aggregates_once() {
    // Arguments used twice in a template go through a one-element list, so they're
    // written (and computed) once. The arrow syntax (`s -> …`) is refused.
    let c = conn();
    c.execute_batch(
        "CREATE TABLE t AS SELECT * FROM (VALUES (1, 10.0), (1, 20.0), (2, 7.0)) v(g, x)",
    )
    .unwrap();
    let got: Vec<f64> = c
        .prepare("SELECT list_transform([struct_pack(a := sum(x), b := 4)], lambda s: s.a - s.b * floor(s.a / s.b))[1] FROM t GROUP BY g ORDER BY g")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(got, vec![2.0, 3.0]);
    assert!(val(&c, "list_transform([1], x -> x)[1]").is_err());
}

#[test]
fn an_interrupt_before_the_statement_starts_is_forgotten() {
    // DuckDB clears its interrupt flag as each statement starts, so stopping a query
    // takes repeated interrupts (`RunningQuery::stop` in charted-core).
    let c = conn();
    let handle = c.interrupt_handle();
    let sql = "SELECT count(*) FROM range(1000)";
    let count = |stmt: &mut duckdb::Statement<'_>| stmt.query_row([], |r| r.get::<_, i64>(0));

    handle.interrupt();
    let mut stmt = c.prepare(sql).unwrap();
    assert_eq!(count(&mut stmt), Ok(1000), "interrupted before the prepare");
    handle.interrupt();
    assert_eq!(count(&mut stmt), Ok(1000), "interrupted before it runs");
}
