//! Import then export of a Power BI model keeps every query it had, word for word where
//! charted didn't change it: M charted can't run, several partitions, partitions that
//! aren't M, functions, parameters and staging queries.

mod both;

use charted_compiler::steps::{Query, Source};
use charted_tmdl::read::{Imported, SkipCode, from_bim, from_tmdl};
use std::collections::BTreeMap;

const SQL: &str = "let\n    Source = Sql.Database(\"sql.example\", \"Planning\"),\n\n    Rows = Source{[Schema=\"dbo\",Item=\"Targets\"]}[Data] // the plan\nin\n    Rows";

fn files(list: &[(&str, &str)]) -> BTreeMap<String, String> {
    list.iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect()
}

fn indent(text: &str, by: usize) -> String {
    let pad = "\t".repeat(by);
    text.split('\n')
        .map(|l| {
            if l.is_empty() {
                "\n".into()
            } else {
                format!("{pad}{l}\n")
            }
        })
        .collect()
}

/// A table with one text column and these partitions (already TMDL).
fn table(name: &str, partitions: &str) -> String {
    format!(
        "table {name}\n\tlineageTag: t-{name}\n\n\tcolumn Region\n\t\tdataType: string\n\t\tlineageTag: c-{name}\n\t\tsourceColumn: Region\n\n{partitions}"
    )
}

fn m_partition(name: &str, m: &str) -> String {
    format!(
        "\tpartition {name} = m\n\t\tmode: import\n\t\tsource =\n{}\n",
        indent(m, 4)
    )
}

fn export(im: &Imported) -> BTreeMap<String, String> {
    let files = charted_tmdl::pbip("Shop", &im.model, &im.queries, "/data");
    both::agree(&files);
    files
        .into_iter()
        .filter_map(|(p, t)| {
            Some((
                p.strip_prefix("Shop.SemanticModel/definition/")?
                    .to_string(),
                t,
            ))
        })
        .collect()
}

fn query<'a>(im: &'a Imported, name: &str) -> &'a Query {
    im.queries
        .iter()
        .find(|q| q.name == name)
        .unwrap_or_else(|| panic!("no query {name}: {:?}", im.skipped))
}

/// The blank lines of an expression are written with their indentation.
fn squash(text: &str) -> String {
    text.lines()
        .map(|l| if l.trim().is_empty() { "" } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_table_keeps_m_charted_cant_run() {
    let im = from_tmdl(
        &files(&[(
            "tables/Targets.tmdl",
            &table("Targets", &m_partition("'Targets-1a'", SQL)),
        )]),
        "Shop",
    );
    assert_eq!(im.model.tables.len(), 1);
    let out = export(&im);
    let t = &out["tables/Targets.tmdl"];
    assert!(
        t.contains("\tpartition 'Targets-1a' = m\n\t\tmode: import\n\t\tsource =\n"),
        "{t}"
    );
    assert!(squash(t).contains(&squash(&indent(SQL, 4))), "{t}");
    assert!(
        im.skipped
            .iter()
            .any(|s| s.name == "Targets" && s.code == SkipCode::QueryKept)
    );
}

#[test]
fn every_partition_is_kept() {
    let parts = format!(
        "{}{}\tpartition Old = m\n\t\tmode: directQuery\n\t\tdataView: sample\n\t\tqueryGroup: 'Raw Data'\n\t\tsource =\n{}\n\t\tannotation Note = kept\n\n",
        m_partition("'Sales-2022'", "Load(2022)"),
        m_partition("'Sales-2023'", "Load(2023)"),
        indent("Load(2021)", 4)
    );
    let im = from_tmdl(
        &files(&[
            ("tables/Sales.tmdl", &table("Sales", &parts)),
            (
                "model.tmdl",
                "model Model\n\tculture: en-US\n\nqueryGroup 'Raw Data'\n\n\tannotation PBI_QueryGroupOrder = 0\n\nref table Sales\n",
            ),
        ]),
        "Shop",
    );
    let out = export(&im);
    let t = &out["tables/Sales.tmdl"];
    for want in [
        "\tpartition 'Sales-2022' = m\n\t\tmode: import\n\t\tsource =\n\t\t\t\tLoad(2022)\n",
        "\tpartition 'Sales-2023' = m\n\t\tmode: import\n\t\tsource =\n\t\t\t\tLoad(2023)\n",
        "\tpartition Old = m\n\t\tmode: directQuery\n\t\tdataView: sample\n\t\tqueryGroup: 'Raw Data'\n\t\tsource =\n\t\t\t\tLoad(2021)\n\n\t\tannotation Note = kept\n",
    ] {
        assert!(t.contains(want), "{want}\nin\n{t}");
    }
    assert!(
        out["model.tmdl"]
            .contains("queryGroup 'Raw Data'\n\n\tannotation PBI_QueryGroupOrder = 0\n"),
        "{}",
        out["model.tmdl"]
    );
    assert!(
        im.skipped
            .iter()
            .any(|s| s.name == "Sales" && s.code == SkipCode::PartitionsKept)
    );
}

#[test]
fn partitions_that_arent_m_and_refresh_policies_are_kept() {
    let entity = "\tpartition Lake = entity\n\t\tmode: directLake\n\t\tsource\n\t\t\tentityName: targets\n\t\t\tschemaName: dbo\n\t\t\texpressionSource: DatabaseQuery\n\n";
    let policy = "\trefreshPolicy\n\t\tpolicyType: basic\n\t\trollingWindowGranularity: year\n\t\trollingWindowPeriods: 3\n\t\tsourceExpression =\n\t\t\t\tlet\n\t\t\t\t    a = Load(RangeStart)\n\t\t\t\tin\n\t\t\t\t    a\n\n";
    let range = "\tpartition '2024Q1' = policyRange\n\t\tmode: import\n\t\tsource\n\t\t\tstart: 2024-01-01T00:00:00\n\t\t\tend: 2024-04-01T00:00:00\n\t\t\tgranularity: quarter\n\n";
    let legacy = "\tpartition Legacy = query\n\t\tmode: import\n\t\tsource\n\t\t\tquery =\n\t\t\t\t\tSELECT *\n\t\t\t\t\tFROM dbo.Old\n\t\t\tdataSource: 'My server'\n\n";
    let im = from_tmdl(
        &files(&[
            ("tables/Lake.tmdl", &table("Lake", entity)),
            (
                "tables/Facts.tmdl",
                &table("Facts", &format!("{policy}{range}")),
            ),
            ("tables/Old.tmdl", &table("Old", legacy)),
            (
                "dataSources.tmdl",
                "dataSource 'My server'\n\tconnectionString: Provider=X;Data Source=y\n\timpersonationMode: impersonateServiceAccount\n",
            ),
            ("database.tmdl", "database\n\tcompatibilityLevel: 1604\n"),
        ]),
        "Shop",
    );
    let out = export(&im);
    for (file, want) in [
        ("tables/Lake.tmdl", entity),
        ("tables/Facts.tmdl", policy),
        ("tables/Facts.tmdl", range),
        ("tables/Old.tmdl", legacy),
        (
            "dataSources.tmdl",
            "dataSource 'My server'\n\tconnectionString: Provider=X;Data Source=y\n",
        ),
        ("database.tmdl", "compatibilityLevel: 1604"),
    ] {
        assert!(out[file].contains(want.trim_end()), "{}", out[file]);
    }
}

const EXPRESSIONS: &str = "/// When to start\nexpression RangeStart = #datetime(2020, 1, 1, 0, 0, 0) meta [IsParameterQuery=true, Type=\"DateTime\", IsParameterQueryRequired=true]\n\tlineageTag: e1\n\n\tannotation PBI_ResultType = DateTime\n\n\
expression Environment =\n\t\t\"DEV\" meta\n\t\t[\n\t\t    IsParameterQuery=true,\n\t\t    Type=\"Text\"\n\t\t]\n\tlineageTag: e2\n\tqueryGroup: Parameters\n\n\tannotation PBI_ResultType = Text\n\n\
expression fnClean =\n\t\t(t as table) as table =>\n\t\t    Table.Distinct(t)\n\tlineageTag: e3\n\n\tannotation PBI_ResultType = Function\n\n\
expression 'Raw Orders' =\n\t\tlet\n\t\t    Source = fnClean(Load(Environment))\n\t\tin\n\t\t    Source\n\tlineageTag: e4\n\tqueryGroup: Staging\n\n\tannotation PBI_NavigationStepName = Navigation\n\n\tannotation PBI_ResultType = Table\n";

#[test]
fn shared_expressions_are_kept() {
    let im = from_tmdl(
        &files(&[
            (
                "tables/Orders.tmdl",
                &table(
                    "Orders",
                    &m_partition(
                        "Orders",
                        "let\n    Source = #\"Raw Orders\"\nin\n    Source",
                    ),
                ),
            ),
            ("expressions.tmdl", EXPRESSIONS),
        ]),
        "Shop",
    );
    let out = export(&im);
    let e = squash(&out["expressions.tmdl"]);
    for x in EXPRESSIONS.split("\n\nexpression ") {
        assert!(e.contains(x.trim_end()), "{x}\nin\n{e}");
    }
    // A table that only starts from a kept query is kept with it.
    let t = &out["tables/Orders.tmdl"];
    assert!(t.contains("\t\t\t\t    Source = #\"Raw Orders\"\n"), "{t}");
    assert!(
        im.skipped
            .iter()
            .any(|s| s.name == "Orders" && s.code == SkipCode::QueryKept)
    );
    // Groups the model file didn't declare are, or the project wouldn't open.
    for g in ["Parameters", "Staging"] {
        assert!(
            out["model.tmdl"].contains(&format!("queryGroup {g}\n")),
            "{}",
            out["model.tmdl"]
        );
    }
    // A second trip changes nothing (charted's own parameter isn't kept twice).
    let again = export(&from_tmdl(&out, "Shop"));
    assert_eq!(again["expressions.tmdl"], out["expressions.tmdl"]);
    assert_eq!(again["tables/Orders.tmdl"], *t);
}

fn kept_m(im: &Imported, name: &str) -> String {
    match &query(im, name).source {
        Source::PowerQuery { m, .. } => m.clone(),
        s => panic!("{name} isn't kept: {s:?}"),
    }
}

#[test]
fn a_parameter_with_charteds_name_keeps_it() {
    let own = "expression SourceFolder = \"C:\\Data\\\" meta [IsParameterQuery=true, Type=\"Text\"]\n\tlineageTag: mine\n";
    let read = "let\n    Source = Csv.Document(File.Contents(SourceFolder & \"a.csv\"), [Delimiter=\",\"])\nin\n    Source";
    let mut im = from_tmdl(
        &files(&[
            ("tables/A.tmdl", &table("A", &m_partition("A", read))),
            (
                "tables/B.tmdl",
                &table("B", &m_partition("B", "Load(SourceFolder)")),
            ),
            ("expressions.tmdl", own),
        ]),
        "Shop",
    );
    let a = im.queries.iter_mut().find(|q| q.name == "A").unwrap();
    let Source::Csv { path, .. } = &mut a.source else {
        panic!("{:?}", a.source)
    };
    assert_eq!(path, "C:/Data/a.csv");
    *path = "data/a.csv".into();
    let out = export(&im);
    let e = &out["expressions.tmdl"];
    assert!(e.contains(own.trim_end()), "{e}");
    assert!(
        e.contains("expression 'SourceFolder 2' = \"/data/\""),
        "{e}"
    );
    assert!(
        out["tables/A.tmdl"].contains("File.Contents(#\"SourceFolder 2\" & \"data/a.csv\")"),
        "{}",
        out["tables/A.tmdl"]
    );
    // Reading it back finds the folder of charted's own queries.
    let back = from_tmdl(&out, "Shop");
    assert_eq!(back.parameters["SourceFolder"], "/data/");
    assert_eq!(back.queries.len(), im.queries.len());
}

#[test]
fn model_bim_takes_the_same_path() {
    let bim = serde_json::json!({ "name": "Shop", "compatibilityLevel": 1601, "model": {
        "queryGroups": [{ "folder": "Staging", "annotations": [{ "name": "PBI_QueryGroupOrder", "value": "0" }] }],
        "tables": [
            { "name": "Targets", "columns": [{ "name": "Region", "dataType": "string", "sourceColumn": "Region" }],
              "partitions": [{ "name": "P1", "mode": "import", "state": "ready", "queryGroup": "Staging",
                "source": { "type": "m", "expression": SQL.split('\n').collect::<Vec<_>>() },
                "annotations": [{ "name": "A", "value": "1" }] }] },
            { "name": "Lake", "columns": [], "partitions": [{ "name": "L", "mode": "directLake",
                "source": { "type": "entity", "entityName": "t", "expressionSource": "Raw Orders" } }],
              "refreshPolicy": { "policyType": "basic", "rollingWindowPeriods": 3, "sourceExpression": ["let", "  a = 1", "in a"] } }
        ],
        "expressions": [{ "name": "Raw Orders", "kind": "m", "expression": ["Load(1)"], "lineageTag": "x",
            "annotations": [{ "name": "PBI_ResultType", "value": "Table" }] }]
    }});
    let im = from_bim(&bim.to_string(), "Shop").unwrap();
    assert_eq!(kept_m(&im, "Targets"), SQL);
    let out = export(&im);
    for (file, want) in [
        (
            "tables/Targets.tmdl",
            "\tpartition P1 = m\n\t\tmode: import\n\t\tqueryGroup: Staging\n\t\tsource =\n",
        ),
        ("tables/Targets.tmdl", "\t\tannotation A = 1\n"),
        (
            "tables/Lake.tmdl",
            "\tpartition L = entity\n\t\tmode: directLake\n\t\tsource\n\t\t\tentityName: t\n\t\t\texpressionSource: 'Raw Orders'\n",
        ),
        (
            "tables/Lake.tmdl",
            "\t\tsourceExpression =\n\t\t\t\tlet\n\t\t\t\t  a = 1\n\t\t\t\tin a\n",
        ),
        (
            "expressions.tmdl",
            "expression 'Raw Orders' = Load(1)\n\tlineageTag: x\n\n\tannotation PBI_ResultType = Table\n",
        ),
        (
            "model.tmdl",
            "queryGroup Staging\n\n\tannotation PBI_QueryGroupOrder = 0\n",
        ),
        ("database.tmdl", "compatibilityLevel: 1601"),
    ] {
        assert!(out[file].contains(want), "{want}\nin\n{}", out[file]);
    }
    // And reading that TMDL gives the same M.
    assert_eq!(kept_m(&from_tmdl(&out, "Shop"), "Targets"), SQL);
}

/// M is untrusted text: whatever is in it comes back as it was.
#[test]
fn nasty_m_survives_write_and_read() {
    let nasty = [
        "a",
        "=",
        "Load(1) // = ",
        "let\n\n\n  a = 1\n\nin a",
        "let\n\ta = 1,\n \t b = 2\n  \tin a",
        "let a = 1  \nin a\t",
        "\n\nLoad(1)",
        "Load(1)\n\n",
        "    Load(1)\n  + 2",
        "  one line  ",
        "let a = \"\n```\n\" in a",
        "Load(\"```\")",
        "``` Load(1)",
        "Load(1) ```",
        "a = ```",
        "/// not a description\nLoad(1)",
        "Load(1)\npartition X = m\n\tsource = evil\ntable Evil",
        "annotation chartedQuery = {}\nLoad(1)",
        "\t \n\t\nLoad(1)\n \t \n",
        "Load(\"\u{fc}n\u{ef} \u{a0} \u{2028} 'q' #(lf)\")\u{a0}",
        "Load(1)\n\u{b}x\n\u{c}",
        "\"a\n    ``` \n b\"",
    ];
    for base in nasty {
        for name in ["T", "it's = a: \"name\""] {
            for m in [base.to_string(), format!("{base}\n& Load(0)")] {
                let part = |n: &str| serde_json::json!({ "name": n, "source": { "type": "m", "expression": m }, "annotations": [{ "name": "N", "value": m }] });
                let bim = serde_json::json!({ "model": {
                    "tables": [{ "name": "Orders", "columns": [{ "name": "Region", "dataType": "string", "sourceColumn": "Region" }],
                        "partitions": [part(name), part("Second")] }],
                    "expressions": [{ "name": name, "expression": m, "description": "a\nb" }, { "name": "After", "expression": "Load(2)" }]
                }});
                let im = from_bim(&bim.to_string(), "Shop").unwrap();
                let out = export(&im);
                let back = from_tmdl(&out, "Shop");
                assert!(
                    back.queries.iter().any(|q| q.name == "After"),
                    "{m:?}\n{}",
                    out["expressions.tmdl"]
                );
                assert_eq!(kept_m(&back, "After"), "Load(2)", "{m:?}");
                assert_eq!(back.model.tables.len(), 1);
                if let Source::PowerQuery { m: got, .. } = &query(&im, name).source {
                    assert_eq!(*got, m);
                    assert_eq!(kept_m(&back, name), m, "{}", out["expressions.tmdl"]);
                }
                let Source::PowerQuery { partitions, .. } = &query(&back, "Orders").source else {
                    panic!()
                };
                assert_eq!(partitions.len(), 2, "{m:?}\n{}", out["tables/Orders.tmdl"]);
                assert_eq!(partitions[0].name, name);
                assert_eq!(partitions[0].m, m, "{}", out["tables/Orders.tmdl"]);
                assert_eq!(partitions[1].m, m);
                // A second trip changes nothing.
                assert_eq!(export(&back), out, "{m:?}");
            }
        }
    }
}

#[test]
fn line_breaks_and_space_indented_files_are_read() {
    let t = table("Targets", &m_partition("Targets", SQL));
    let crlf = from_tmdl(
        &files(&[("tables/T.tmdl", &t.replace('\n', "\r\n"))]),
        "Shop",
    );
    assert_eq!(kept_m(&crlf, "Targets"), SQL);
    let im = from_tmdl(
        &files(&[("tables/T.tmdl", &t.replace('\t', "    "))]),
        "Shop",
    );
    assert_eq!(kept_m(&im, "Targets"), SQL);
    // Between ``` lines, on the same line as the `=` or the next.
    for open in ["= ```", "=\n\t\t\t\t```"] {
        let t = table(
            "Targets",
            &format!(
                "\tpartition Targets = m\n\t\tmode: import\n\t\tsource {open}\n\t\t\t\tlet a = 1  \n\n\t\t\t\t  in Load(a)\n\n\t\t\t\t```\n\n\t\tannotation X = 1\n"
            ),
        );
        let im = from_tmdl(&files(&[("tables/T.tmdl", &t)]), "Shop");
        assert_eq!(
            kept_m(&im, "Targets"),
            "let a = 1  \n\n  in Load(a)\n",
            "{open}"
        );
        let parts = query(&im, "Targets").power_bi.as_ref().unwrap();
        assert!(parts.properties.contains("annotation X = 1"), "{parts:?}");
    }
}
