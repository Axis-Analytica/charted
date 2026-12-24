//! The metadata database as TMSL JSON (a `model.bim`), which charted imports already, so
//! a `.pbix` model takes the same path as a Power BI project's.

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

use crate::{Cell, Error, Limits, Metadata, Row};

type Object = Map<String, Value>;

/// The tabular object model's numbers for the kinds of object an annotation is on.
mod on {
    pub const MODEL: i64 = 1;
    pub const TABLE: i64 = 3;
    pub const COLUMN: i64 = 4;
    pub const PARTITION: i64 = 6;
    pub const EXPRESSION: i64 = 41;
}

/// Rows by the number in one of their columns.
struct By<'a>(HashMap<i64, Vec<&'a Row>>);

impl<'a> By<'a> {
    fn new(rows: &'a [Row], column: &str) -> Self {
        let mut map: HashMap<i64, Vec<&Row>> = HashMap::new();
        for r in rows {
            if let Some(k) = r.int(column) {
                map.entry(k).or_default().push(r);
            }
        }
        Self(map)
    }

    fn of(&self, id: i64) -> &[&'a Row] {
        self.0.get(&id).map_or(&[], Vec::as_slice)
    }

    fn one(&self, id: Option<i64>) -> Option<&'a Row> {
        self.of(id?).first().copied()
    }
}

pub(crate) fn from_metadata(db: &Metadata, limits: &Limits) -> Result<Value, Error> {
    if !db.has("Table") || !db.has("Column") {
        return Err(Error::Damaged("its model's metadata has no tables"));
    }
    let tables = db.rows("Table")?;
    if tables.len() > limits.max_tables {
        return Err(Error::TooLarge("the number of its tables"));
    }
    let columns = db.rows("Column")?;
    let column_name = |c: &Row| -> Option<String> {
        // Its own name, or the one inferred from a calculated table.
        let own = c.text("ExplicitName").or_else(|| c.text("InferredName"))?;
        Some(own.to_string())
    };
    let columns_by_id: HashMap<i64, String> = columns
        .iter()
        .filter_map(|c| Some((c.int("ID")?, column_name(c)?)))
        .collect();
    // The engine's own tables (storage of hierarchies and relationships) have bit 1 set.
    let user: BTreeMap<i64, &Row> = tables
        .iter()
        .filter(|t| t.int("SystemFlags").unwrap_or(0) & 1 == 0)
        .filter_map(|t| Some((t.int("ID")?, t)))
        .collect();
    let table_name = |id: Option<i64>| user.get(&id?)?.text("Name");
    let annotations = db.rows("Annotation")?;
    let annotations = By::new(&annotations, "ObjectID");
    let notes = |kind: i64, id: Option<i64>| -> Vec<Value> {
        annotations
            .of(id.unwrap_or(-1))
            .iter()
            .filter(|a| a.int("ObjectType") == Some(kind))
            .map(|a| json!({ "name": value(a, "Name"), "value": value(a, "Value") }))
            .collect()
    };
    let measures = db.rows("Measure")?;
    let measures = By::new(&measures, "TableID");
    let partitions = db.rows("Partition")?;
    let partitions = By::new(&partitions, "TableID");
    let hierarchies = db.rows("Hierarchy")?;
    let hierarchies = By::new(&hierarchies, "TableID");
    let levels = db.rows("Level")?;
    let levels = By::new(&levels, "HierarchyID");
    let groups = db.rows("CalculationGroup")?;
    let groups = By::new(&groups, "TableID");
    let items = db.rows("CalculationItem")?;
    let items = By::new(&items, "CalculationGroupID");
    let formats = db.rows("FormatStringDefinition")?;
    let formats = By::new(&formats, "ID");
    let columns_of = By::new(&columns, "TableID");

    let column = |c: &Row| -> Option<Value> {
        let mut o = Object::new();
        o.insert("name".into(), json!(column_name(c)?));
        match c.int("Type") {
            Some(2) => o.insert("type".into(), json!("calculated")),
            Some(3) => o.insert("type".into(), json!("rowNumber")),
            Some(4) => o.insert("type".into(), json!("calculatedTableColumn")),
            _ => None,
        };
        // 1 is "automatic": the type the engine inferred.
        let kind = match c.int("ExplicitDataType") {
            Some(1) | None => c.int("InferredDataType"),
            own => own,
        };
        o.insert("dataType".into(), json!(data_type(kind)));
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
        if let Some(s) = summarize(c.int("SummarizeBy")) {
            o.insert("summarizeBy".into(), json!(s));
        }
        if let Some(s) = c.int("SortByColumnID").and_then(|i| columns_by_id.get(&i)) {
            o.insert("sortByColumn".into(), json!(s));
        }
        list(&mut o, "annotations", notes(on::COLUMN, c.int("ID")));
        Some(Value::Object(o))
    };
    let format_of = |o: &mut Object, r: &Row| {
        if let Some(f) = formats.one(r.int("FormatStringDefinitionID")) {
            o.insert(
                "formatStringDefinition".into(),
                json!({ "expression": value(f, "Expression") }),
            );
        }
    };
    let measure = |m: &Row| -> Value {
        let mut o = Object::new();
        copy(
            &mut o,
            m,
            &[
                ("Name", "name"),
                ("Expression", "expression"),
                ("FormatString", "formatString"),
                ("DisplayFolder", "displayFolder"),
                ("DataCategory", "dataCategory"),
                ("Description", "description"),
                ("LineageTag", "lineageTag"),
            ],
        );
        flag(&mut o, m, "IsHidden", "isHidden");
        format_of(&mut o, m);
        Value::Object(o)
    };
    let hierarchy = |h: &Row| -> Value {
        let mut o = Object::new();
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
        let of = levels.of(h.int("ID").unwrap_or(-1));
        let of = of.iter().map(|l| {
            json!({
                "name": value(l, "Name"),
                "ordinal": value(l, "Ordinal"),
                "column": l.int("ColumnID").and_then(|i| columns_by_id.get(&i)),
            })
        });
        list(&mut o, "levels", of.collect());
        Value::Object(o)
    };
    let partition = |p: &Row| -> Value {
        let kind = match p.int("Type") {
            Some(1) => "query",
            Some(2) => "calculated",
            Some(4) => "m",
            Some(5) => "entity",
            Some(7) => "calculationGroup",
            _ => "none",
        };
        let mut o = Object::new();
        copy(&mut o, p, &[("Name", "name")]);
        if let Some(m) = mode(p.int("Mode")) {
            o.insert("mode".into(), json!(m));
        }
        o.insert(
            "source".into(),
            json!({ "type": kind, "expression": value(p, "QueryDefinition") }),
        );
        list(&mut o, "annotations", notes(on::PARTITION, p.int("ID")));
        Value::Object(o)
    };
    let calculation_group = |g: &Row| -> Value {
        let of = items.of(g.int("ID").unwrap_or(-1)).iter().map(|i| {
            let mut o = Object::new();
            copy(
                &mut o,
                i,
                &[
                    ("Name", "name"),
                    ("Expression", "expression"),
                    ("Description", "description"),
                    ("Ordinal", "ordinal"),
                ],
            );
            format_of(&mut o, i);
            Value::Object(o)
        });
        json!({ "precedence": value(g, "Precedence"), "calculationItems": of.collect::<Vec<_>>() })
    };

    let mut out = Vec::new();
    for (id, t) in &user {
        let mut o = Object::new();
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
        flag(&mut o, t, "ShowAsVariationsOnly", "showAsVariationsOnly");
        let all = |rows: &[&Row], one: &dyn Fn(&Row) -> Value| -> Vec<Value> {
            rows.iter().map(|r| one(r)).collect()
        };
        let of = columns_of.of(*id).iter().filter_map(|c| column(c));
        list(&mut o, "columns", of.collect());
        list(&mut o, "measures", all(measures.of(*id), &measure));
        list(&mut o, "hierarchies", all(hierarchies.of(*id), &hierarchy));
        list(&mut o, "partitions", all(partitions.of(*id), &partition));
        if let Some(g) = groups.one(Some(*id)) {
            o.insert("calculationGroup".into(), calculation_group(g));
        }
        list(&mut o, "annotations", notes(on::TABLE, Some(*id)));
        out.push(Value::Object(o));
    }

    let relationship = |r: &Row| -> Option<Value> {
        let mut o = Object::new();
        copy(&mut o, r, &[("Name", "name")]);
        for (key, id) in [("fromTable", "FromTableID"), ("toTable", "ToTableID")] {
            o.insert(key.into(), json!(table_name(r.int(id))?));
        }
        for (key, id) in [("fromColumn", "FromColumnID"), ("toColumn", "ToColumnID")] {
            o.insert(key.into(), json!(columns_by_id.get(&r.int(id)?)?));
        }
        o.insert("isActive".into(), json!(r.int("IsActive") != Some(0)));
        if r.int("CrossFilteringBehavior") == Some(2) {
            o.insert("crossFilteringBehavior".into(), json!("bothDirections"));
        }
        for (key, column) in [
            ("fromCardinality", "FromCardinality"),
            ("toCardinality", "ToCardinality"),
        ] {
            let many = r.int(column) == Some(2);
            o.insert(key.into(), json!(if many { "many" } else { "one" }));
        }
        Some(Value::Object(o))
    };
    let expression = |e: &Row| -> Value {
        let mut o = Object::new();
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
        list(&mut o, "annotations", notes(on::EXPRESSION, e.int("ID")));
        Value::Object(o)
    };
    let members = db.rows("RoleMembership")?;
    let members = By::new(&members, "RoleID");
    let permissions = db.rows("TablePermission")?;
    let permissions = By::new(&permissions, "RoleID");
    let role = |r: &Row| -> Value {
        let id = r.int("ID").unwrap_or(-1);
        let mut o = Object::new();
        copy(
            &mut o,
            r,
            &[("Name", "name"), ("Description", "description")],
        );
        let may = match r.int("ModelPermission") {
            Some(2) => "read",
            Some(3) => "readRefresh",
            Some(4) => "refresh",
            Some(5) => "administrator",
            _ => "none",
        };
        o.insert("modelPermission".into(), json!(may));
        let of = members.of(id).iter();
        let of = of.map(|m| json!({ "memberName": value(m, "MemberName") }));
        list(&mut o, "members", of.collect());
        let of = permissions.of(id).iter().filter_map(|p| {
            Some(json!({
                "name": table_name(p.int("TableID"))?,
                "filterExpression": value(p, "FilterExpression"),
            }))
        });
        list(&mut o, "tablePermissions", of.collect());
        Value::Object(o)
    };

    let mut m = Object::new();
    let models = db.rows("Model")?;
    if let Some(model) = models.first() {
        copy(
            &mut m,
            model,
            &[("Culture", "culture"), ("Description", "description")],
        );
    }
    let model_id = models.first().and_then(|r| r.int("ID")).unwrap_or(1);
    list(&mut m, "tables", out);
    let of = db.rows("Relationship")?;
    list(
        &mut m,
        "relationships",
        of.iter().filter_map(relationship).collect(),
    );
    let of = db.rows("Expression")?;
    list(&mut m, "expressions", of.iter().map(expression).collect());
    let of = db.rows("Role")?;
    list(&mut m, "roles", of.iter().map(role).collect());
    list(&mut m, "annotations", notes(on::MODEL, Some(model_id)));
    Ok(json!({ "model": m }))
}

fn partitions(model: &mut Value) -> impl Iterator<Item = (Option<String>, &mut Value)> {
    let tables = model
        .pointer_mut("/model/tables")
        .and_then(Value::as_array_mut);
    tables.into_iter().flatten().flat_map(|t| {
        let name = t.get("name").and_then(Value::as_str).map(str::to_string);
        let of = t.get_mut("partitions").and_then(Value::as_array_mut);
        of.into_iter().flatten().map(move |p| (name.clone(), p))
    })
}

fn points_at_a_query(partition: &Value) -> bool {
    partition.pointer("/source/type").and_then(Value::as_str) == Some("query")
}

/// Whether a table's partition only points at a query kept elsewhere in the file.
pub(crate) fn wants_queries(model: &mut Value) -> bool {
    partitions(model).any(|(_, p)| points_at_a_query(p))
}

/// Gives each table whose partition points at a query that query's M. Queries that load
/// no table become shared expressions.
pub(crate) fn adopt_queries(model: &mut Value, queries: &[(String, String)]) {
    let by_name: HashMap<&str, &str> = queries
        .iter()
        .map(|(n, m)| (n.as_str(), m.as_str()))
        .collect();
    let mut used = std::collections::HashSet::new();
    for (table, p) in partitions(model) {
        if points_at_a_query(p)
            && let Some((name, m)) = table.and_then(|t| by_name.get_key_value(t.as_str()))
            && let Some(p) = p.as_object_mut()
        {
            p.insert("source".into(), json!({ "type": "m", "expression": m }));
            used.insert(*name);
        }
    }
    let rest = queries.iter().filter(|(n, _)| !used.contains(n.as_str()));
    let rest = rest.map(|(n, m)| json!({ "name": n, "kind": "m", "expression": m }));
    let rest: Vec<Value> = rest.collect();
    if let Some(m) = model.get_mut("model").and_then(Value::as_object_mut)
        && !rest.is_empty()
        && let Some(all) = m
            .entry("expressions")
            .or_insert_with(|| json!([]))
            .as_array_mut()
    {
        all.extend(rest);
    }
}

/// A cell as JSON: null for a blank, a missing column and binary.
fn value(r: &Row, column: &str) -> Value {
    match r.get(column) {
        Some(Cell::Int(v)) => json!(v),
        Some(Cell::Real(v)) => json!(v),
        Some(Cell::Text(v)) => json!(v),
        Some(Cell::Null | Cell::Blob(_)) | None => Value::Null,
    }
}

fn copy(o: &mut Object, r: &Row, columns: &[(&str, &str)]) {
    for (from, to) in columns {
        let v = value(r, from);
        if !v.is_null() && v.as_str() != Some("") {
            o.insert((*to).into(), v);
        }
    }
}

fn flag(o: &mut Object, r: &Row, from: &str, to: &str) {
    if r.int(from).is_some_and(|v| v != 0) {
        o.insert(to.into(), json!(true));
    }
}

fn list(o: &mut Object, key: &str, of: Vec<Value>) {
    if !of.is_empty() {
        o.insert(key.into(), Value::Array(of));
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
