//! `metadata.sqlitedb`: the tabular model's metadata as a SQLite database, one table
//! per object type (the same objects and properties as TMSL and TMDL).
//!
//! This turns it into TMSL JSON (`model.bim`), which charted already imports, so a
//! `.pbix` model takes the same path as a Power BI project's.

use rusqlite::types::ValueRef;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

type Row = HashMap<String, Value>;

pub struct Tom {
    conn: rusqlite::Connection,
}

impl Tom {
    /// Opens the database from its bytes (SQLite needs a file).
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("pbix-spike-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("metadata.sqlitedb");
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        let conn = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| format!("metadata.sqlitedb: {e}"))?;
        Ok(Self { conn })
    }

    /// Every row of a table, by column name. A table an older file lacks is empty.
    pub fn rows(&self, table: &str) -> Vec<Row> {
        let Ok(mut st) = self.conn.prepare(&format!("SELECT * FROM [{table}]")) else {
            return Vec::new();
        };
        let names: Vec<String> = st.column_names().map(|s| s.to_string()).collect();
        let Ok(mut rows) = st.query([]) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        while let Ok(Some(r)) = rows.next() {
            let mut row = Row::new();
            for (i, n) in names.iter().enumerate() {
                let v = match r.get_ref(i) {
                    Ok(ValueRef::Integer(x)) => json!(x),
                    Ok(ValueRef::Real(x)) => json!(x),
                    Ok(ValueRef::Text(t)) => json!(String::from_utf8_lossy(t)),
                    _ => Value::Null,
                };
                row.insert(n.clone(), v);
            }
            out.push(row);
        }
        out
    }

    /// The model as TMSL JSON.
    pub fn tmsl(&self, name: &str) -> Value {
        let tables = self.rows("Table");
        let columns = self.rows("Column");
        let col_name: HashMap<i64, String> = columns
            .iter()
            .filter_map(|c| Some((int(c, "ID")?, column_name(c)?)))
            .collect();
        // Internal tables (hierarchy and relationship storage) have bit 1 set.
        let user: BTreeMap<i64, &Row> = tables
            .iter()
            .filter(|t| int(t, "SystemFlags").unwrap_or(0) & 1 == 0)
            .filter_map(|t| Some((int(t, "ID")?, t)))
            .collect();
        let table_name = |id: Option<i64>| id.and_then(|i| text(user.get(&i)?, "Name"));
        let annotations = self.rows("Annotation");
        let notes = |kind: i64, id: i64| -> Vec<Value> {
            annotations
                .iter()
                .filter(|a| int(a, "ObjectType") == Some(kind) && int(a, "ObjectID") == Some(id))
                .map(|a| json!({ "name": a["Name"], "value": a["Value"] }))
                .collect()
        };
        let measures = self.rows("Measure");
        let partitions = self.rows("Partition");
        let hierarchies = self.rows("Hierarchy");
        let levels = self.rows("Level");
        let groups = self.rows("CalculationGroup");
        let items = self.rows("CalculationItem");
        let formats = self.rows("FormatStringDefinition");
        let mut out_tables = Vec::new();
        for (id, t) in &user {
            let mut o = Map::new();
            copy(
                &mut o,
                t,
                &[
                    ("Name", "name"),
                    ("Description", "description"),
                    ("DataCategory", "dataCategory"),
                    ("LineageTag", "lineageTag"),
                ],
            );
            flag(&mut o, t, "IsHidden", "isHidden");
            flag(&mut o, t, "IsPrivate", "isPrivate");
            let cols: Vec<Value> = columns
                .iter()
                .filter(|c| int(c, "TableID") == Some(*id))
                .map(|c| {
                    let mut o = Map::new();
                    o.insert("name".into(), json!(column_name(c)));
                    let kind = match int(c, "Type") {
                        Some(2) => "calculated",
                        Some(3) => "rowNumber",
                        Some(4) => "calculatedTableColumn",
                        _ => "data",
                    };
                    if kind != "data" {
                        o.insert("type".into(), json!(kind));
                    }
                    // 1 means "automatic": the type the engine inferred.
                    let dt = match int(c, "ExplicitDataType") {
                        Some(1) | None => int(c, "InferredDataType"),
                        x => x,
                    };
                    o.insert("dataType".into(), json!(data_type(dt)));
                    copy(
                        &mut o,
                        c,
                        &[
                            ("SourceColumn", "sourceColumn"),
                            ("Expression", "expression"),
                            ("FormatString", "formatString"),
                            ("DisplayFolder", "displayFolder"),
                            ("DataCategory", "dataCategory"),
                            ("Description", "description"),
                            ("LineageTag", "lineageTag"),
                        ],
                    );
                    flag(&mut o, c, "IsHidden", "isHidden");
                    flag(&mut o, c, "IsKey", "isKey");
                    if let Some(s) = summarize(int(c, "SummarizeBy")) {
                        o.insert("summarizeBy".into(), json!(s));
                    }
                    if let Some(s) = int(c, "SortByColumnID").and_then(|i| col_name.get(&i)) {
                        o.insert("sortByColumn".into(), json!(s));
                    }
                    list(&mut o, "annotations", notes(4, int(c, "ID").unwrap_or(0)));
                    Value::Object(o)
                })
                .collect();
            list(&mut o, "columns", cols);
            let ms: Vec<Value> = measures
                .iter()
                .filter(|m| int(m, "TableID") == Some(*id))
                .map(|m| {
                    let mut o = Map::new();
                    copy(
                        &mut o,
                        m,
                        &[
                            ("Name", "name"),
                            ("Expression", "expression"),
                            ("FormatString", "formatString"),
                            ("DisplayFolder", "displayFolder"),
                            ("Description", "description"),
                            ("LineageTag", "lineageTag"),
                        ],
                    );
                    flag(&mut o, m, "IsHidden", "isHidden");
                    if let Some(f) = int(m, "FormatStringDefinitionID")
                        .and_then(|i| formats.iter().find(|f| int(f, "ID") == Some(i)))
                    {
                        o.insert(
                            "formatStringDefinition".into(),
                            json!({ "expression": f["Expression"] }),
                        );
                    }
                    Value::Object(o)
                })
                .collect();
            list(&mut o, "measures", ms);
            let hs: Vec<Value> = hierarchies
                .iter()
                .filter(|h| int(h, "TableID") == Some(*id))
                .map(|h| {
                    let mut o = Map::new();
                    copy(
                        &mut o,
                        h,
                        &[
                            ("Name", "name"),
                            ("Description", "description"),
                            ("DisplayFolder", "displayFolder"),
                            ("LineageTag", "lineageTag"),
                        ],
                    );
                    flag(&mut o, h, "IsHidden", "isHidden");
                    let ls: Vec<Value> = levels
                        .iter()
                        .filter(|l| int(l, "HierarchyID") == int(h, "ID"))
                        .map(|l| {
                            json!({ "name": l["Name"], "ordinal": l["Ordinal"],
                            "column": int(l, "ColumnID").and_then(|i| col_name.get(&i)) })
                        })
                        .collect();
                    list(&mut o, "levels", ls);
                    Value::Object(o)
                })
                .collect();
            list(&mut o, "hierarchies", hs);
            let ps: Vec<Value> = partitions
                .iter()
                .filter(|p| int(p, "TableID") == Some(*id))
                .map(|p| {
                    let kind = match int(p, "Type") {
                        Some(1) => "query",
                        Some(2) => "calculated",
                        Some(4) => "m",
                        Some(5) => "entity",
                        Some(7) => "calculationGroup",
                        _ => "none",
                    };
                    let mut o = Map::new();
                    copy(&mut o, p, &[("Name", "name")]);
                    if let Some(m) = mode(int(p, "Mode")) {
                        o.insert("mode".into(), json!(m));
                    }
                    o.insert(
                        "source".into(),
                        json!({ "type": kind, "expression": p["QueryDefinition"] }),
                    );
                    list(&mut o, "annotations", notes(6, int(p, "ID").unwrap_or(0)));
                    Value::Object(o)
                })
                .collect();
            list(&mut o, "partitions", ps);
            if let Some(g) = groups.iter().find(|g| int(g, "TableID") == Some(*id)) {
                let its: Vec<Value> = items
                    .iter()
                    .filter(|i| int(i, "CalculationGroupID") == int(g, "ID"))
                    .map(|i| {
                        let mut o = Map::new();
                        copy(
                            &mut o,
                            i,
                            &[
                                ("Name", "name"),
                                ("Expression", "expression"),
                                ("Description", "description"),
                            ],
                        );
                        if let Some(n) = int(i, "Ordinal") {
                            o.insert("ordinal".into(), json!(n));
                        }
                        if let Some(f) = int(i, "FormatStringDefinitionID")
                            .and_then(|x| formats.iter().find(|f| int(f, "ID") == Some(x)))
                        {
                            o.insert(
                                "formatStringDefinition".into(),
                                json!({ "expression": f["Expression"] }),
                            );
                        }
                        Value::Object(o)
                    })
                    .collect();
                o.insert(
                    "calculationGroup".into(),
                    json!({ "precedence": g["Precedence"], "calculationItems": its }),
                );
            }
            list(&mut o, "annotations", notes(3, *id));
            out_tables.push(Value::Object(o));
        }
        let relationships: Vec<Value> = self
            .rows("Relationship")
            .iter()
            .filter_map(|r| {
                let mut o = Map::new();
                copy(&mut o, r, &[("Name", "name")]);
                o.insert(
                    "fromTable".into(),
                    json!(table_name(int(r, "FromTableID"))?),
                );
                o.insert(
                    "fromColumn".into(),
                    json!(col_name.get(&int(r, "FromColumnID")?)?),
                );
                o.insert("toTable".into(), json!(table_name(int(r, "ToTableID"))?));
                o.insert(
                    "toColumn".into(),
                    json!(col_name.get(&int(r, "ToColumnID")?)?),
                );
                o.insert("isActive".into(), json!(int(r, "IsActive") != Some(0)));
                if int(r, "CrossFilteringBehavior") == Some(2) {
                    o.insert("crossFilteringBehavior".into(), json!("bothDirections"));
                }
                let card = |k: &str| if int(r, k) == Some(2) { "many" } else { "one" };
                o.insert("fromCardinality".into(), json!(card("FromCardinality")));
                o.insert("toCardinality".into(), json!(card("ToCardinality")));
                Some(Value::Object(o))
            })
            .collect();
        let expressions: Vec<Value> = self
            .rows("Expression")
            .iter()
            .map(|e| {
                let mut o = Map::new();
                copy(
                    &mut o,
                    e,
                    &[
                        ("Name", "name"),
                        ("Expression", "expression"),
                        ("Description", "description"),
                    ],
                );
                o.insert("kind".into(), json!("m"));
                list(&mut o, "annotations", notes(41, int(e, "ID").unwrap_or(0)));
                Value::Object(o)
            })
            .collect();
        let members = self.rows("RoleMembership");
        let permissions = self.rows("TablePermission");
        let roles: Vec<Value> = self
            .rows("Role")
            .iter()
            .map(|r| {
                let mut o = Map::new();
                copy(
                    &mut o,
                    r,
                    &[("Name", "name"), ("Description", "description")],
                );
                o.insert(
                    "modelPermission".into(),
                    json!(match int(r, "ModelPermission") {
                        Some(2) => "read",
                        Some(3) => "readRefresh",
                        Some(4) => "refresh",
                        Some(5) => "administrator",
                        _ => "none",
                    }),
                );
                let ms: Vec<Value> = members
                    .iter()
                    .filter(|m| int(m, "RoleID") == int(r, "ID"))
                    .map(|m| json!({ "memberName": m["MemberName"] }))
                    .collect();
                list(&mut o, "members", ms);
                let ps: Vec<Value> = permissions
                    .iter()
                    .filter(|p| int(p, "RoleID") == int(r, "ID"))
                    .filter_map(|p| {
                        Some(json!({ "name": table_name(int(p, "TableID"))?,
                        "filterExpression": p["FilterExpression"] }))
                    })
                    .collect();
                list(&mut o, "tablePermissions", ps);
                Value::Object(o)
            })
            .collect();
        let model = self.rows("Model").into_iter().next().unwrap_or_default();
        let mut m = Map::new();
        copy(
            &mut m,
            &model,
            &[("Culture", "culture"), ("Description", "description")],
        );
        list(&mut m, "tables", out_tables);
        list(&mut m, "relationships", relationships);
        list(&mut m, "expressions", expressions);
        list(&mut m, "roles", roles);
        list(
            &mut m,
            "annotations",
            notes(1, int(&model, "ID").unwrap_or(1)),
        );
        json!({ "name": name, "model": m })
    }
}

fn int(r: &Row, k: &str) -> Option<i64> {
    r.get(k)?.as_i64()
}

fn text(r: &Row, k: &str) -> Option<String> {
    r.get(k)?.as_str().map(str::to_string)
}

/// A column's name: its own, or the one inferred from a calculated table.
fn column_name(c: &Row) -> Option<String> {
    text(c, "ExplicitName").or_else(|| text(c, "InferredName"))
}

fn copy(o: &mut Map<String, Value>, r: &Row, keys: &[(&str, &str)]) {
    for (from, to) in keys {
        if let Some(v) = r
            .get(*from)
            .filter(|v| !v.is_null() && v.as_str() != Some(""))
        {
            o.insert((*to).into(), v.clone());
        }
    }
}

fn flag(o: &mut Map<String, Value>, r: &Row, from: &str, to: &str) {
    if int(r, from).is_some_and(|v| v != 0) {
        o.insert(to.into(), json!(true));
    }
}

fn list(o: &mut Map<String, Value>, k: &str, v: Vec<Value>) {
    if !v.is_empty() {
        o.insert(k.into(), Value::Array(v));
    }
}

/// The tabular object model's `DataType` numbers as TMSL names.
fn data_type(t: Option<i64>) -> &'static str {
    match t {
        Some(6) => "int64",
        Some(8) => "double",
        Some(9) => "dateTime",
        Some(10) => "decimal",
        Some(11) => "boolean",
        Some(17) => "binary",
        Some(20) => "variant",
        _ => "string",
    }
}

fn summarize(t: Option<i64>) -> Option<&'static str> {
    Some(match t? {
        2 => "none",
        3 => "sum",
        4 => "min",
        5 => "max",
        6 => "count",
        7 => "average",
        8 => "distinctCount",
        _ => return None,
    })
}

fn mode(t: Option<i64>) -> Option<&'static str> {
    Some(match t? {
        0 => "import",
        1 => "directQuery",
        3 => "push",
        4 => "dual",
        5 => "directLake",
        _ => return None,
    })
}
