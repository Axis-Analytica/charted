//! JSON held in text columns: finding out what a column holds, expanding objects into
//! columns and lists into rows, the M each step exports as, and splitting a JSON column
//! out into a table of its own.

use arrow_ipc::reader::StreamReader;
use charted_compiler::steps::*;
use charted_core::queryedit::{
    Analysis, StructureInfo, StructureKind, StructureShape, StructuredFormat,
};
use charted_core::{App, DataRequest, Request};
use charted_model::DataType;
use std::collections::BTreeMap;

fn rows(bytes: Vec<u8>) -> Vec<Vec<String>> {
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut out = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let fmts: Vec<_> = batch
            .columns()
            .iter()
            .map(|c| arrow_cast::display::ArrayFormatter::try_new(c, &Default::default()).unwrap())
            .collect();
        for r in 0..batch.num_rows() {
            out.push(fmts.iter().map(|f| f.value(r).to_string()).collect());
        }
    }
    out
}

/// One CSV line, every value quoted (JSON is full of commas and quotes).
fn line(values: &[&str]) -> String {
    values
        .iter()
        .map(|v| format!("\"{}\"", v.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(",")
        + "\n"
}

const PAYLOAD_1: &str = r#"{"name":"Ada","age":36,"score":9.5,"vip":true,"joined":"2024-01-31","seen":"2024-02-01T10:30:00","address":{"city":"Oslo","zip":"0150"},"tags":["a","b"],"big":12345678901234567890,"first name":"A \"q\"","a.b":1,"sl/ash":"s","ti~lde":"t","naïve 日本":"ünï","it's":"apos"}"#;
const PAYLOAD_2: &str = r#"{"name":"Bo","age":41,"score":7,"vip":false,"joined":"2023-12-01","seen":"2024-02-02 08:00:00","address":{"city":"Lima"},"tags":[]}"#;
const PAYLOAD_3: &str = r#"{"name":null,"age":null}"#;

/// Orders with a column of objects (`payload`: flat and nested values, missing keys,
/// nulls, keys with spaces, quotes, dots, slashes and non-ASCII letters, big and decimal
/// numbers, true/false, ISO dates), a column of lists (`items`), one that mixes both and
/// one of plain text; each also has rows that are blank, not JSON, or a lone value.
fn orders_csv() -> String {
    let mut s = line(&["id", "payload", "items", "mixed", "plain"]);
    s += &line(&[
        "1",
        PAYLOAD_1,
        r#"[{"sku":"A1","qty":2,"price":9.99},{"sku":"B2","qty":1}]"#,
        r#"{"k":1}"#,
        "hello",
    ]);
    s += &line(&["2", PAYLOAD_2, "[]", "[10,20]", "world"]);
    s += &line(&[
        "3",
        PAYLOAD_3,
        r#"[{"sku":"C3","qty":5,"price":1.5},7,"loose",null,[1,2]]"#,
        "",
        "12",
    ]);
    s += &line(&["4", "{oops", "not json", "", "x"]);
    s += &line(&["5", "", "", "", ""]);
    s += &line(&["6", "5", "42", "", "y"]);
    s += &line(&["7", r#""just text""#, "null", "", "z"]);
    s
}

struct Fx {
    app: App,
    dir: tempfile::TempDir,
}

impl Fx {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("state"));
        app.handle(Request::NewProject {
            name: "Json".into(),
            dir: Some(dir.path().display().to_string()),
        })
        .unwrap();
        app.handle(Request::OpenProject {
            path: dir.path().join("Json").display().to_string(),
        })
        .unwrap();
        std::fs::write(dir.path().join("orders.csv"), orders_csv()).unwrap();
        Self { app, dir }
    }

    fn path(&self, file: &str) -> String {
        self.dir.path().join(file).display().to_string()
    }

    fn orders(&self, steps: Vec<Step>) -> Query {
        query(
            "orders",
            "Orders",
            Source::Csv {
                path: self.path("orders.csv"),
                delimiter: None,
                header: true,
                encoding: None,
                decimal: None,
            },
            steps,
        )
    }

    fn try_preview(&self, q: &Query, all: &[Query]) -> Result<Vec<Vec<String>>, String> {
        self.app
            .data(DataRequest::QueryPreview {
                query: q.clone(),
                queries: all.to_vec(),
                upto: q.steps.len(),
                limit: 1000,
            })
            .map(rows)
            .map_err(|e| e.message)
    }

    fn preview(&self, q: &Query, all: &[Query]) -> Vec<Vec<String>> {
        self.try_preview(q, all)
            .unwrap_or_else(|e| panic!("{}: {e}", q.name))
    }

    /// Column names and types after the query's last step.
    fn columns(&self, q: &Query, all: &[Query]) -> Vec<(String, DataType)> {
        let info: charted_core::queryedit::QueryInfo = serde_json::from_slice(
            &self
                .app
                .data(DataRequest::QueryInfo {
                    query: q.clone(),
                    queries: all.to_vec(),
                    upto: q.steps.len(),
                })
                .unwrap(),
        )
        .unwrap();
        info.columns
            .into_iter()
            .map(|c| (c.name, c.data_type))
            .collect()
    }

    fn structure(&self, q: &Query, upto: usize, column: &str, all: bool) -> StructureInfo {
        serde_json::from_slice(
            &self
                .app
                .data(DataRequest::QueryAnalyze {
                    query: q.clone(),
                    queries: vec![],
                    upto,
                    analysis: Analysis::Structure {
                        column: column.into(),
                        format: StructuredFormat::Json,
                        all,
                    },
                })
                .unwrap(),
        )
        .unwrap()
    }
}

fn query(id: &str, name: &str, source: Source, steps: Vec<Step>) -> Query {
    Query {
        id: id.into(),
        name: name.into(),
        table: id.into(),
        source,
        steps,
        step_names: BTreeMap::new(),
        no_load: false,
        power_bi: None,
    }
}

fn field(key: &str, name: &str, data_type: DataType) -> JsonField {
    JsonField {
        key: key.into(),
        name: name.into(),
        data_type,
    }
}

fn select(columns: &[&str]) -> Step {
    Step::SelectColumns {
        columns: columns.iter().map(|c| c.to_string()).collect(),
    }
}

fn payload_fields() -> Vec<JsonField> {
    vec![
        field("name", "payload.name", DataType::String),
        field("age", "payload.age", DataType::Int64),
        field("score", "payload.score", DataType::Double),
        field("vip", "payload.vip", DataType::Boolean),
        field("joined", "payload.joined", DataType::Date),
        field("seen", "payload.seen", DataType::DateTime),
        field("address", "payload.address", DataType::String),
        field("tags", "payload.tags", DataType::String),
        field("big", "payload.big", DataType::Double),
        field("first name", "payload.first name", DataType::String),
        field("a.b", "payload.a.b", DataType::Int64),
        field("sl/ash", "payload.sl/ash", DataType::String),
        field("ti~lde", "payload.ti~lde", DataType::String),
        field("naïve 日本", "payload.naïve 日本", DataType::String),
        field("it's", "payload.it's", DataType::String),
        field("absent", "payload.absent", DataType::String),
    ]
}

#[test]
fn objects_expand_into_typed_columns() {
    let fx = Fx::new();
    let q = fx.orders(vec![
        select(&["id", "payload"]),
        Step::ExpandJsonColumns {
            column: "payload".into(),
            fields: payload_fields(),
            keep: false,
        },
    ]);
    // The column goes and its fields follow the others, each with its type.
    let cols = fx.columns(&q, &[]);
    assert_eq!(cols[0].0, "id");
    assert_eq!(
        cols[1..]
            .iter()
            .map(|c| (c.0.as_str(), c.1))
            .collect::<Vec<_>>(),
        payload_fields()
            .iter()
            .map(|f| (f.name.as_str(), f.data_type))
            .collect::<Vec<_>>()
    );
    let r = fx.preview(&q, &[]);
    assert_eq!(r.len(), 7);
    assert_eq!(
        r[0],
        [
            "1",
            "Ada",
            "36",
            "9.5",
            "true",
            "2024-01-31",
            "2024-02-01T10:30:00",
            // Nested values stay JSON text, for another step to expand.
            r#"{"city":"Oslo","zip":"0150"}"#,
            r#"["a","b"]"#,
            "1.2345678901234567e19",
            "A \"q\"",
            "1",
            "s",
            "t",
            "ünï",
            "apos",
            ""
        ]
    );
    // Missing keys are blank.
    assert_eq!(
        r[1],
        [
            "2",
            "Bo",
            "41",
            "7.0",
            "false",
            "2023-12-01",
            "2024-02-02T08:00:00",
            r#"{"city":"Lima"}"#,
            "[]",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            ""
        ]
    );
    // JSON nulls, text that isn't JSON, a blank, a number and a quoted text: all blank,
    // and none of them stops the query.
    for row in &r[2..] {
        assert!(row[1..].iter().all(String::is_empty), "{row:?}");
    }
    assert_eq!(
        r.iter().map(|x| x[0].as_str()).collect::<Vec<_>>(),
        ["1", "2", "3", "4", "5", "6", "7"]
    );

    // Kept: the column stays where it was, the fields are added.
    let kept = fx.orders(vec![
        select(&["id", "payload"]),
        Step::ExpandJsonColumns {
            column: "payload".into(),
            fields: vec![field("age", "Age", DataType::Int64)],
            keep: true,
        },
    ]);
    assert_eq!(
        fx.columns(&kept, &[])
            .iter()
            .map(|c| c.0.as_str())
            .collect::<Vec<_>>(),
        ["id", "payload", "Age"]
    );
    assert_eq!(fx.preview(&kept, &[])[1], ["2", PAYLOAD_2, "41"]);

    // A nested object expands again, from the text the first step left.
    let mut nested = q.clone();
    nested.steps.push(Step::ExpandJsonColumns {
        column: "payload.address".into(),
        fields: vec![
            field("city", "City", DataType::String),
            field("zip", "Zip", DataType::Int64),
        ],
        keep: false,
    });
    let r = fx.preview(&nested, &[]);
    let n = r[0].len();
    assert_eq!(r[0][n - 2..], ["Oslo", "150"]);
    assert_eq!(r[1][n - 2..], ["Lima", ""]);
    assert_eq!(r[3][n - 2..], ["", ""]);

    // A value that doesn't convert is blank, as with a type change.
    let wrong = fx.orders(vec![Step::ExpandJsonColumns {
        column: "payload".into(),
        fields: vec![
            field("name", "n", DataType::Int64),
            field("address", "a", DataType::Date),
            field("score", "whole", DataType::Int64),
        ],
        keep: false,
    }]);
    let r = fx.preview(&wrong, &[]);
    assert_eq!(r[0][r[0].len() - 3..], ["", "", "10"]);

    // What can't run says why.
    let bad = |fields: Vec<JsonField>, column: &str| {
        fx.try_preview(
            &fx.orders(vec![Step::ExpandJsonColumns {
                column: column.into(),
                fields,
                keep: false,
            }]),
            &[],
        )
        .unwrap_err()
    };
    assert!(bad(vec![], "payload").contains("at least one field"));
    assert!(
        bad(
            vec![
                field("a", "x", DataType::String),
                field("b", "x", DataType::String)
            ],
            "payload"
        )
        .contains("both become the column \"x\"")
    );
    assert!(
        bad(vec![field("a", " ", DataType::String)], "payload").contains("needs a column name")
    );
    assert!(bad(vec![field("a", "x", DataType::String)], "gone").contains("gone"));
}

#[test]
fn lists_expand_into_rows_in_order() {
    let fx = Fx::new();
    let q = fx.orders(vec![
        select(&["id", "items"]),
        Step::ExpandJsonRows {
            column: "items".into(),
        },
    ]);
    assert_eq!(
        fx.preview(&q, &[]),
        [
            // One row per item, in the list's order.
            vec!["1", r#"{"sku":"A1","qty":2,"price":9.99}"#],
            vec!["1", r#"{"sku":"B2","qty":1}"#],
            // An empty list keeps its row, blank.
            vec!["2", ""],
            // Objects and lists stay JSON; a number or text is its value; null is blank.
            vec!["3", r#"{"sku":"C3","qty":5,"price":1.5}"#],
            vec!["3", "7"],
            vec!["3", "loose"],
            vec!["3", ""],
            vec!["3", "[1,2]"],
            // Not JSON, blank, a lone number and a JSON null: kept once, blank.
            vec!["4", ""],
            vec!["5", ""],
            vec!["6", ""],
            vec!["7", ""],
        ]
    );
    // The items then expand as objects (what isn't one gives blanks).
    let mut both = q.clone();
    both.steps.push(Step::ExpandJsonColumns {
        column: "items".into(),
        fields: vec![
            field("sku", "sku", DataType::String),
            field("qty", "qty", DataType::Int64),
            field("price", "price", DataType::Double),
        ],
        keep: false,
    });
    assert_eq!(
        fx.columns(&both, &[]),
        [
            ("id".to_string(), DataType::Int64),
            ("sku".to_string(), DataType::String),
            ("qty".to_string(), DataType::Int64),
            ("price".to_string(), DataType::Double)
        ]
    );
    let r = fx.preview(&both, &[]);
    assert_eq!(r.len(), 12);
    assert_eq!(r[0], ["1", "A1", "2", "9.99"]);
    assert_eq!(r[1], ["1", "B2", "1", ""]);
    assert_eq!(r[3], ["3", "C3", "5", "1.5"]);
    assert_eq!(r[4], ["3", "", "", ""]);

    // A column that mixes objects and lists: each step takes what it can.
    let mixed_rows = fx.orders(vec![
        select(&["id", "mixed"]),
        Step::ExpandJsonRows {
            column: "mixed".into(),
        },
    ]);
    let r = fx.preview(&mixed_rows, &[]);
    assert_eq!(r[..3], [["1", ""], ["2", "10"], ["2", "20"]]);
    assert_eq!(r.len(), 8);

    // Expanding a column that isn't there is an error, not a crash.
    let gone = fx.orders(vec![Step::ExpandJsonRows {
        column: "gone".into(),
    }]);
    assert!(fx.try_preview(&gone, &[]).unwrap_err().contains("gone"));
}

#[test]
fn the_analysis_says_what_a_column_holds() {
    let fx = Fx::new();
    let q = fx.orders(vec![]);
    let p = fx.structure(&q, 0, "payload", false);
    assert_eq!(p.format, StructuredFormat::Json);
    assert_eq!(p.shape, StructureShape::Objects);
    assert_eq!(
        (p.rows, p.objects, p.arrays, p.scalars, p.invalid, p.blank),
        (7, 3, 0, 2, 1, 1)
    );
    assert!(p.complete);
    // The keys in the order first seen, with what their values are.
    assert_eq!(
        p.fields
            .iter()
            .map(|f| (f.key.as_str(), f.kind, f.data_type, f.count))
            .collect::<Vec<_>>(),
        [
            ("name", StructureKind::Text, DataType::String, 3),
            ("age", StructureKind::WholeNumber, DataType::Int64, 3),
            ("score", StructureKind::Decimal, DataType::Double, 2),
            ("vip", StructureKind::Boolean, DataType::Boolean, 2),
            ("joined", StructureKind::Date, DataType::Date, 2),
            ("seen", StructureKind::DateTime, DataType::DateTime, 2),
            ("address", StructureKind::Object, DataType::String, 2),
            ("tags", StructureKind::Array, DataType::String, 2),
            // Too big for a whole number.
            ("big", StructureKind::Decimal, DataType::Double, 1),
            ("first name", StructureKind::Text, DataType::String, 1),
            ("a.b", StructureKind::WholeNumber, DataType::Int64, 1),
            ("sl/ash", StructureKind::Text, DataType::String, 1),
            ("ti~lde", StructureKind::Text, DataType::String, 1),
            ("naïve 日本", StructureKind::Text, DataType::String, 1),
            ("it's", StructureKind::Text, DataType::String, 1),
        ]
    );
    let by = |k: &str| p.fields.iter().find(|f| f.key == k).unwrap();
    assert_eq!(by("name").sample.as_deref(), Some("Ada"));
    assert_eq!(by("name").share, 1.0);
    assert!((by("score").share - 2.0 / 3.0).abs() < 1e-9);
    assert_eq!(
        by("address").sample.as_deref(),
        Some(r#"{"city":"Oslo","zip":"0150"}"#)
    );
    assert_eq!(by("first name").sample.as_deref(), Some("A \"q\""));
    assert_eq!(by("vip").sample.as_deref(), Some("true"));

    // Lists: how many items, and the fields of the items that are objects.
    let i = fx.structure(&q, 0, "items", false);
    assert_eq!(i.shape, StructureShape::Arrays);
    assert_eq!(
        (i.rows, i.objects, i.arrays, i.scalars, i.invalid, i.blank),
        (7, 0, 3, 1, 1, 2)
    );
    assert_eq!((i.items, i.item_objects), (7, 3));
    assert_eq!(
        i.fields
            .iter()
            .map(|f| (f.key.as_str(), f.kind, f.count))
            .collect::<Vec<_>>(),
        [
            ("sku", StructureKind::Text, 3),
            ("qty", StructureKind::WholeNumber, 3),
            ("price", StructureKind::Decimal, 2),
        ]
    );

    let m = fx.structure(&q, 0, "mixed", false);
    assert_eq!(m.shape, StructureShape::Mixed);
    assert_eq!((m.objects, m.arrays, m.blank), (1, 1, 5));
    assert!(m.fields.is_empty());

    // Plain text isn't JSON; a bare number is, but there is nothing to expand.
    let t = fx.structure(&q, 0, "plain", false);
    assert_eq!(t.shape, StructureShape::None);
    assert_eq!((t.invalid, t.scalars, t.blank), (5, 1, 1));
    let n = fx.structure(&q, 0, "id", false);
    assert_eq!((n.shape, n.scalars), (StructureShape::None, 7));

    // At a later step, it reads what that step gives: the expanded items.
    let expanded = fx.orders(vec![Step::ExpandJsonRows {
        column: "items".into(),
    }]);
    let e = fx.structure(&expanded, 1, "items", false);
    assert_eq!(e.shape, StructureShape::Mixed);
    assert_eq!((e.rows, e.objects, e.arrays), (12, 3, 1));
}

#[test]
fn the_analysis_samples_unless_asked_for_every_row() {
    let fx = Fx::new();
    let mut s = line(&["n", "doc"]);
    for n in 0..1500 {
        let doc = if n == 1200 {
            r#"{"a":1,"late":"2024-05-06"}"#.to_string()
        } else {
            format!(r#"{{"a":{n}}}"#)
        };
        s += &line(&[&n.to_string(), &doc]);
    }
    std::fs::write(fx.dir.path().join("many.csv"), s).unwrap();
    let q = query(
        "many",
        "Many",
        Source::Csv {
            path: fx.path("many.csv"),
            delimiter: None,
            header: true,
            encoding: None,
            decimal: None,
        },
        vec![],
    );
    let first = fx.structure(&q, 0, "doc", false);
    assert_eq!((first.rows, first.complete), (1000, false));
    assert_eq!(
        first
            .fields
            .iter()
            .map(|f| f.key.as_str())
            .collect::<Vec<_>>(),
        ["a"]
    );
    let all = fx.structure(&q, 0, "doc", true);
    assert_eq!((all.rows, all.complete, all.objects), (1500, true, 1500));
    assert_eq!(
        all.fields
            .iter()
            .map(|f| (f.key.as_str(), f.kind, f.count))
            .collect::<Vec<_>>(),
        [
            ("a", StructureKind::WholeNumber, 1500),
            ("late", StructureKind::Date, 1)
        ]
    );
}

#[test]
fn nested_values_of_a_json_file_expand_too() {
    let fx = Fx::new();
    std::fs::write(
        fx.dir.path().join("people.json"),
        r#"[{"id":1,"who":{"name":"Ada","langs":["en","no"]}},{"id":2,"who":{"name":"Bo","langs":[]}}]"#,
    )
    .unwrap();
    let q = query(
        "people",
        "People",
        Source::Json {
            path: fx.path("people.json"),
        },
        vec![],
    );
    let s = fx.structure(&q, 0, "who", false);
    assert_eq!((s.shape, s.objects), (StructureShape::Objects, 2));
    assert_eq!(
        s.fields
            .iter()
            .map(|f| (f.key.as_str(), f.kind))
            .collect::<Vec<_>>(),
        [
            ("name", StructureKind::Text),
            ("langs", StructureKind::Array)
        ]
    );
    let mut e = q.clone();
    e.steps = vec![
        Step::ExpandJsonColumns {
            column: "who".into(),
            fields: vec![
                field("name", "name", DataType::String),
                field("langs", "lang", DataType::String),
            ],
            keep: false,
        },
        Step::ExpandJsonRows {
            column: "lang".into(),
        },
    ];
    assert_eq!(
        fx.preview(&e, &[]),
        [["1", "Ada", "en"], ["1", "Ada", "no"], ["2", "Bo", ""]]
    );
}

#[test]
fn each_step_exports_as_m_that_parses_expands_and_writes_text_back() {
    let rows = Step::ExpandJsonRows {
        column: "items".into(),
    };
    let cols = |keep| Step::ExpandJsonColumns {
        column: "items".into(),
        fields: vec![
            field("sku", "items.sku", DataType::String),
            field("q\"ty", "Qty", DataType::Int64),
        ],
        keep,
    };
    let q = query(
        "o",
        "Orders",
        Source::Csv {
            path: "orders.csv".into(),
            delimiter: None,
            header: true,
            encoding: None,
            decimal: None,
        },
        vec![rows.clone(), cols(false), cols(true)],
    );
    assert_eq!(
        q.step_display_names(),
        [
            "Source",
            "Expanded JSON to Rows",
            "Expanded JSON",
            "Expanded JSON 2"
        ]
    );
    let m = to_m(&q, &[]);
    let expected = r##"let
    Source = Csv.Document(File.Contents(SourceFolder & "orders.csv"), [Delimiter=",", Encoding=65001, QuoteStyle=QuoteStyle.Csv]),
    #"Promoted Headers" = Table.PromoteHeaders(Source, [PromoteAllScalars=true]),
    #"Expanded JSON to Rows" = let
        ToText = each if _ is null or _ is text then _ else Text.FromBinary(Json.FromValue(_)),
        Parsed = Table.TransformColumns(#"Promoted Headers", {{"items", each let v = if _ is text then (try Json.Document(_) otherwise null) else _ in if v is list and not List.IsEmpty(v) then List.Transform(v, ToText) else null}}),
        Expanded = Table.ExpandListColumn(Parsed, "items"),
        Typed = Table.TransformColumnTypes(Expanded, {{"items", type text}})
    in
        Typed,
    #"Expanded JSON" = let
        ToText = each if _ is null or _ is text then _ else Text.FromBinary(Json.FromValue(_)),
        Parsed = Table.TransformColumns(#"Expanded JSON to Rows", {{"items", each let v = if _ is text then (try Json.Document(_) otherwise null) else _ in if v is record then v else null}}),
        Expanded = Table.ExpandRecordColumn(Parsed, "items", {"sku", "q""ty"}, {"items.sku", "Qty"}),
        AsText = Table.TransformColumns(Expanded, {{"items.sku", ToText}, {"Qty", ToText}}),
        Typed = Table.TransformColumnTypes(AsText, {{"items.sku", type text}, {"Qty", Int64.Type}}, "en-US"),
        Ordered = Table.ReorderColumns(Typed, List.RemoveItems(Table.ColumnNames(#"Expanded JSON to Rows"), {"items"}) & {"items.sku", "Qty"})
    in
        Ordered,
    #"Expanded JSON 2" = let
        ToText = each if _ is null or _ is text then _ else Text.FromBinary(Json.FromValue(_)),
        Copied = Table.DuplicateColumn(#"Expanded JSON", "items", "__json"),
        Parsed = Table.TransformColumns(Copied, {{"__json", each let v = if _ is text then (try Json.Document(_) otherwise null) else _ in if v is record then v else null}}),
        Expanded = Table.ExpandRecordColumn(Parsed, "__json", {"sku", "q""ty"}, {"items.sku", "Qty"}),
        AsText = Table.TransformColumns(Expanded, {{"items.sku", ToText}, {"Qty", ToText}}),
        Typed = Table.TransformColumnTypes(AsText, {{"items.sku", type text}, {"Qty", Int64.Type}}, "en-US")
    in
        Typed
in
    #"Expanded JSON 2""##;
    assert_eq!(m, expected);
    // Other steps have no JSON M of their own.
    assert_eq!(json_step_m(&Step::RemoveBlankRows, "Source"), None);
}

/// Splitting a JSON column out into its own table, as the query editor's "Extract to
/// new table" builds the queries: a second query that keeps the key and the column and
/// expands it, and the column removed from the first.
#[test]
fn a_json_column_moves_out_into_a_table_of_its_own() {
    let mut fx = Fx::new();
    let item_steps = |first: Step| {
        vec![
            first,
            Step::ExpandJsonRows {
                column: "items".into(),
            },
            Step::ExpandJsonColumns {
                column: "items".into(),
                fields: vec![
                    field("sku", "sku", DataType::String),
                    field("qty", "qty", DataType::Int64),
                    field("price", "price", DataType::Double),
                ],
                keep: false,
            },
        ]
    };
    // With the column removed from the first query, the second can't start from the
    // first's result (the column is gone from it): it starts from the same source and
    // the same steps up to there.
    let orders = fx.orders(vec![
        select(&["id", "payload", "items"]),
        Step::RemoveColumns {
            columns: vec!["items".into()],
        },
    ]);
    let mut items = fx.orders(item_steps(select(&["id", "payload", "items"])));
    items.id = "orders_items".into();
    items.name = "Orders items".into();
    items.table = "orders_items".into();
    items.steps.insert(1, select(&["id", "items"]));
    let all = vec![orders.clone(), items.clone()];
    assert_eq!(
        fx.columns(&orders, &all)
            .iter()
            .map(|c| c.0.as_str())
            .collect::<Vec<_>>(),
        ["id", "payload"]
    );
    let r = fx.preview(&items, &all);
    assert_eq!(r.len(), 12);
    assert_eq!(r[0], ["1", "A1", "2", "9.99"]);
    // A reference to the first query would no longer find the column.
    let mut broken = items.clone();
    broken.source = Source::Reference {
        query: "orders".into(),
    };
    broken.steps.remove(0);
    assert!(fx.try_preview(&broken, &all).unwrap_err().contains("items"));

    // With the column kept, the second query is a reference to the first.
    let kept = fx.orders(vec![select(&["id", "payload", "items"])]);
    let referenced = query(
        "orders_items",
        "Orders items",
        Source::Reference {
            query: "orders".into(),
        },
        item_steps(select(&["id", "items"])),
    );
    let all_kept = vec![kept.clone(), referenced.clone()];
    assert_eq!(fx.preview(&referenced, &all_kept), r);
    assert!(
        to_m(&referenced, &all_kept).starts_with("let\n    Source = Orders,\n"),
        "{}",
        to_m(&referenced, &all_kept)
    );

    // Both load, and relate by the key.
    fx.app
        .handle(Request::ApplyQueries {
            queries: all,
            base: None,
        })
        .unwrap();
    let get = |app: &App, sql: &str| rows(app.session().unwrap().database().arrow(sql).unwrap());
    assert_eq!(
        get(
            &fx.app,
            "SELECT o.id, count(i.sku), sum(i.qty) FROM orders o LEFT JOIN orders_items i USING (id) GROUP BY ALL ORDER BY 1 LIMIT 3"
        ),
        [["1", "2", "3"], ["2", "0", ""], ["3", "1", "5"]]
    );
    let model = &fx.app.session().unwrap().project.model;
    let t = model.table_by_name("Orders items").unwrap();
    assert_eq!(
        t.columns
            .iter()
            .map(|c| (c.name.as_str(), c.data_type))
            .collect::<Vec<_>>(),
        [
            ("id", DataType::Int64),
            ("sku", DataType::String),
            ("qty", DataType::Int64),
            ("price", DataType::Double)
        ]
    );
    assert!(
        model
            .table_by_name("Orders")
            .unwrap()
            .columns
            .iter()
            .all(|c| c.name != "items")
    );
}

/// Steps keep working when the ones around them move or go: each reads its column from
/// whatever comes before it.
#[test]
fn json_steps_survive_reordering_and_deleting_neighbours() {
    let fx = Fx::new();
    let rows = Step::ExpandJsonRows {
        column: "items".into(),
    };
    let cols = Step::ExpandJsonColumns {
        column: "items".into(),
        fields: vec![field("sku", "sku", DataType::String)],
        keep: false,
    };
    let keep = select(&["id", "items"]);
    // Rows then columns, or the select moved after them: the same table.
    let a = fx.preview(
        &fx.orders(vec![keep.clone(), rows.clone(), cols.clone()]),
        &[],
    );
    let moved = fx.orders(vec![rows.clone(), cols.clone(), select(&["id", "sku"])]);
    assert_eq!(fx.preview(&moved, &[]), a);
    // Columns before rows: the lists aren't objects, so the field is blank, not an error.
    let swapped = fx.orders(vec![keep.clone(), cols.clone()]);
    assert!(fx.preview(&swapped, &[]).iter().all(|r| r[1].is_empty()));
    // With the expand to columns deleted, the rows step stands alone; with the rows
    // step deleted too, the later step that needs "sku" says so.
    assert_eq!(
        fx.preview(&fx.orders(vec![keep.clone(), rows]), &[]).len(),
        12
    );
    let orphan = fx.orders(vec![keep, select(&["id", "sku"])]);
    assert!(fx.try_preview(&orphan, &[]).unwrap_err().contains("sku"));
}
