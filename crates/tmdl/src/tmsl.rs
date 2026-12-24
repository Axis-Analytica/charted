//! The model as TMSL, the JSON of a template's `DataModelSchema`. It is made from the TMDL
//! files of the same export, line by line, so the two can't say different things: what the
//! TMDL writer learns to say comes along, and a line that isn't known here is an error.

use serde_json::{Map, Value, json};

use crate::File;
use crate::read::{Node, dotted, object, parse_tree, property, raw_expression, take_name};

type Object = Map<String, Value>;

/// Properties that are numbers in TMSL. Those that are true or false are told by their
/// value, but for texts that can be anything.
const NUMBERS: &[&str] = &[
    "compatibilityLevel",
    "precedence",
    "ordinal",
    "incrementalPeriods",
    "incrementalPeriodsOffset",
    "rollingWindowPeriods",
];
const TEXTS: &[&str] = &[
    "formatString",
    "displayFolder",
    "sourceColumn",
    "schemaName",
];
/// Properties that name an object of the model.
const NAMES: &[&str] = &[
    "sortByColumn",
    "column",
    "queryGroup",
    "dataSource",
    "expressionSource",
];

/// Objects with a name, the list TMSL keeps them in, and what it calls their name and the
/// expression after `=`.
const LISTS: &[(&str, &str, &str, &str)] = &[
    ("measure", "measures", "name", "expression"),
    ("column", "columns", "name", "expression"),
    ("hierarchy", "hierarchies", "name", ""),
    ("level", "levels", "name", ""),
    ("partition", "partitions", "name", ""),
    ("variation", "variations", "name", ""),
    ("calculationItem", "calculationItems", "name", "expression"),
    (
        "tablePermission",
        "tablePermissions",
        "name",
        "filterExpression",
    ),
    ("member", "members", "memberName", ""),
    ("queryGroup", "queryGroups", "folder", ""),
    ("annotation", "annotations", "name", "value"),
    ("extendedProperty", "extendedProperties", "name", "value"),
    ("changedProperty", "changedProperties", "", "property"),
];

/// The database of an export's files ([`crate::pbip`]) as TMSL. `name` is the database's.
pub fn database(files: &[File], name: &str) -> Result<Value, String> {
    let mut model = Object::new();
    let mut out = json!({ "name": name });
    let mut tables = Vec::new();
    let mut roles = Vec::new();
    let mut relationships = Vec::new();
    let mut expressions = Vec::new();
    let mut cultures = Vec::new();
    let mut sources = Vec::new();
    for (path, text) in files.iter().filter(|(p, _)| p.ends_with(".tmdl")) {
        let nodes = parse_tree(text);
        for n in &nodes {
            let word = n.text.split_whitespace().next().unwrap_or_default();
            let named = object(&n.text);
            let at = |e: String| format!("{path}: {e}");
            match (word, named) {
                ("database", _) => {
                    let o = body(n).map_err(at)?;
                    out["compatibilityLevel"] =
                        o.get("compatibilityLevel").cloned().unwrap_or(json!(1567));
                }
                ("model", _) => model.extend(body(n).map_err(at)?),
                // Beside `model` in its file, as Desktop writes them.
                ("annotation" | "queryGroup", Some(_)) => {
                    put(&mut model, n).map_err(at)?;
                }
                // Says only in which order the objects come.
                ("ref", _) => {}
                ("table", Some((_, name, _))) => {
                    let mut t = start("name", &name, n);
                    t.extend(body(n).map_err(at)?);
                    let kind = t.get("partitions").map(|p| &p[0]["source"]["type"]);
                    if kind == Some(&json!("calculated")) {
                        calculated_columns(&mut t);
                    }
                    tables.push(Value::Object(t));
                }
                ("role", Some((_, name, _))) => {
                    let mut r = start("name", &name, n);
                    r.extend(body(n).map_err(at)?);
                    roles.push(Value::Object(r));
                }
                ("relationship", Some((_, name, _))) => {
                    relationships.push(relationship(n, &name).map_err(at)?);
                }
                ("expression", Some((_, name, expr))) => {
                    let mut e = start("name", &name, n);
                    e.insert("kind".into(), json!("m"));
                    e.insert("expression".into(), lines(&raw_expression(n, expr)));
                    e.extend(body(n).map_err(at)?);
                    expressions.push(Value::Object(e));
                }
                ("dataSource", Some((_, name, kind))) => {
                    let mut d = start("name", &name, n);
                    if let Some(k) = kind {
                        d.insert("type".into(), json!(k));
                    }
                    d.extend(body(n).map_err(at)?);
                    sources.push(Value::Object(d));
                }
                ("cultureInfo", Some((_, name, _))) => {
                    cultures.push(culture(n, &name).map_err(at)?);
                }
                _ => return Err(at(format!("a line that isn't known: {}", n.text))),
            }
        }
    }
    for (key, list) in [
        ("dataSources", sources),
        ("tables", tables),
        ("relationships", relationships),
        ("roles", roles),
        ("cultures", cultures),
        ("expressions", expressions),
    ] {
        if !list.is_empty() {
            model.insert(key.into(), list.into());
        }
    }
    out["model"] = model.into();
    Ok(out)
}

/// The columns a calculated table's own expression gives have a type of their own.
fn calculated_columns(table: &mut Object) {
    let columns = table.get_mut("columns").and_then(Value::as_array_mut);
    for c in columns
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        c.entry("type").or_insert(json!("calculatedTableColumn"));
    }
}

/// An object's name and description.
fn start(key: &str, name: &str, n: &Node) -> Object {
    let mut o = Object::new();
    if !key.is_empty() {
        o.insert(key.into(), json!(name));
    }
    if !n.doc.is_empty() {
        o.insert("description".into(), json!(n.doc.join("\n")));
    }
    o
}

/// Text of several lines is a list of them, as Desktop writes it.
fn lines(text: &str) -> Value {
    match text.contains('\n') {
        true => text.split('\n').collect(),
        false => json!(text),
    }
}

/// What is indented under a node.
fn body(n: &Node) -> Result<Object, String> {
    let mut out = Object::new();
    for c in &n.children {
        put(&mut out, c)?;
    }
    Ok(out)
}

/// Puts a line, with what is under it, into the object it belongs to.
fn put(out: &mut Object, n: &Node) -> Result<(), String> {
    let text = n.text.as_str();
    if let Some((word, name, expr)) = object(text)
        && let Some((_, list, called, valued)) = LISTS.iter().find(|l| l.0 == word)
    {
        let mut o = start(called, &name, n);
        let under = body(n)?;
        match word.as_str() {
            "partition" => {
                o.extend(partition(n, expr.as_deref().unwrap_or("m"), under)?);
            }
            "changedProperty" => {
                o.insert("property".into(), json!(name));
            }
            "extendedProperty" => {
                let v = raw_expression(n, expr);
                let v: Value = serde_json::from_str(&v).map_err(|e| format!("{name}: {e}"))?;
                o.insert("type".into(), json!("json"));
                o.insert("value".into(), v);
            }
            "column" => {
                if expr.is_some() || n.block.is_some() {
                    o.insert("type".into(), json!("calculated"));
                    let e = raw_expression(n, expr);
                    o.insert("expression".into(), lines(&e));
                }
                o.extend(under);
            }
            _ => {
                if !valued.is_empty() && (expr.is_some() || n.block.is_some()) {
                    o.insert((*valued).into(), lines(&raw_expression(n, expr)));
                }
                if word == "variation"
                    && let Some(h) = under.get("defaultHierarchy").and_then(Value::as_str)
                {
                    let (table, hierarchy) = dotted(h);
                    let h = json!({ "table": table, "hierarchy": hierarchy });
                    o.extend(under.clone());
                    o.insert("defaultHierarchy".into(), h);
                } else {
                    o.extend(under);
                }
                if word == "level" {
                    let i = out.get(*list).and_then(Value::as_array).map_or(0, Vec::len);
                    o.insert("ordinal".into(), json!(i));
                }
            }
        }
        let all = out.entry(*list).or_insert_with(|| json!([]));
        if let Some(all) = all.as_array_mut() {
            all.push(Value::Object(o));
        }
        return Ok(());
    }
    // `key = expression`, such as a partition's source.
    if let Some((key, expr)) = text.split_once('=')
        && !key.trim().contains([' ', ':'])
    {
        let v = raw_expression(n, Some(expr.trim().to_string()));
        let key = key.trim();
        let v = match key {
            "formatStringDefinition" | "detailRowsDefinition" => json!({ "expression": lines(&v) }),
            _ => lines(&v),
        };
        out.insert(key.into(), v);
        // A property of it can be under it (`contentType`).
        for c in &n.children {
            put(out, c)?;
        }
        return Ok(());
    }
    let (key, v) = property(text);
    if key.contains(char::is_whitespace) || key.is_empty() {
        return Err(format!("a line that isn't known: {text}"));
    }
    let v = match v {
        Some(v) => value(&key, &v),
        // An object without a name (`dataAccessOptions`), or a flag.
        None if !n.children.is_empty() => Value::Object(body(n)?),
        None => json!(true),
    };
    if v.is_object() || n.children.is_empty() {
        out.insert(key, v);
        return Ok(());
    }
    Err(format!("{key} has lines under it that aren't known"))
}

fn value(key: &str, v: &str) -> Value {
    if NAMES.contains(&key) {
        return json!(take_name(v).0);
    }
    if NUMBERS.contains(&key)
        && let Ok(n) = v.parse::<i64>()
    {
        return json!(n);
    }
    match v {
        "true" | "false" if !TEXTS.contains(&key) => json!(v == "true"),
        _ => json!(v),
    }
}

/// A partition's properties, with its source and the kind that is after its name.
fn partition(n: &Node, kind: &str, mut under: Object) -> Result<Object, String> {
    let mut source = match under.remove("source") {
        Some(Value::Object(o)) => o,
        Some(v) => Object::from_iter([("expression".to_string(), v)]),
        None => Object::new(),
    };
    if kind == "calculationGroup" || !source.is_empty() {
        source.insert("type".into(), json!(kind));
        under.insert("source".into(), source.into());
        return Ok(under);
    }
    Err(format!("{} has no source", n.text))
}

fn relationship(n: &Node, name: &str) -> Result<Value, String> {
    let mut o = start("name", name, n);
    for (key, v) in body(n)? {
        let side = match key.as_str() {
            "fromColumn" => "from",
            "toColumn" => "to",
            _ => {
                o.insert(key, v);
                continue;
            }
        };
        let (table, column) = dotted(v.as_str().unwrap_or_default());
        o.insert(format!("{side}Table"), json!(table));
        o.insert(key, json!(column));
    }
    Ok(o.into())
}

fn culture(n: &Node, name: &str) -> Result<Value, String> {
    let mut o = start("name", name, n);
    let mut under = body(n)?;
    if let Some(text) = under.remove("linguisticMetadata") {
        let text = match &text {
            Value::Array(a) => {
                let all: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                all.join("\n")
            }
            v => v.as_str().unwrap_or_default().to_string(),
        };
        let content: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let kind = under.remove("contentType").unwrap_or(json!("json"));
        o.insert(
            "linguisticMetadata".into(),
            json!({ "content": content, "contentType": kind }),
        );
    }
    o.extend(under);
    Ok(o.into())
}
