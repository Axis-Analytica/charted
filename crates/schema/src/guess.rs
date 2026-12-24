//! What names suggest where the text doesn't say: a column's type, a table's key, and
//! which columns relate two tables. Everything taken from here is marked as guessed.

use charted_model::DataType;

use crate::{MAX_RELATIONSHIPS, SchemaMessage, SchemaRead, SchemaRelationship, same, words};

const KEY_WORDS: &[&str] = &["id", "key", "sk", "code"];

/// A column's type by its name.
pub fn data_type(name: &str) -> DataType {
    let w = words::split(name);
    let Some(last) = w.last().map(String::as_str) else {
        return DataType::String;
    };
    let first = w[0].as_str();
    if w.len() > 1 && matches!(first, "is" | "has" | "was" | "can")
        || matches!(last, "flag" | "active" | "enabled" | "deleted")
    {
        return DataType::Boolean;
    }
    match last {
        "date" | "dob" | "birthday" | "on" => DataType::Date,
        "at" | "timestamp" | "datetime" => DataType::DateTime,
        "time" if w.len() > 1 => DataType::DateTime,
        "id" | "key" | "sk" | "year" | "quantity" | "qty" | "count" | "units" | "age" | "stock"
        | "rank" | "days" | "hours" | "minutes" | "seconds" | "points" | "rating" | "sequence" => {
            DataType::Int64
        }
        "number" | "no" | "num" if matches!(first, "month" | "week" | "day" | "line" | "year") => {
            DataType::Int64
        }
        "amount" | "price" | "cost" | "revenue" | "sales" | "total" | "value" | "budget"
        | "target" | "tax" | "fee" | "salary" | "balance" | "profit" | "margin" | "discount"
        | "rate" | "percent" | "percentage" | "pct" | "ratio" | "weight" | "height" | "width"
        | "length" | "score" | "latitude" | "longitude" | "lat" | "lng" | "lon" | "forecast"
        | "freight" | "spend" | "income" | "expense" => DataType::Double,
        _ => DataType::String,
    }
}

/// Fills in keys where no table has one, and suggests relationships where the text has
/// none: a schema that says some of them is taken at its word.
pub fn keys_and_relationships(out: &mut SchemaRead) {
    if out.schema.tables.iter().all(|t| t.key.is_empty()) {
        let mut found = false;
        for t in &mut out.schema.tables {
            if let Some(k) = own_key(t) {
                t.key = vec![k];
                found = true;
            }
        }
        if found && out.schema.tables.len() > 1 {
            out.messages.push(SchemaMessage::new(
                None,
                false,
                "The keys were taken from the columns' names.",
                &[],
            ));
        }
    }
    if !out.schema.relationships.is_empty() {
        return;
    }
    let found = suggest(out);
    if found.is_empty() {
        return;
    }
    for r in &found {
        // A type that was only worked out follows the key it refers to.
        let key = out
            .schema
            .table(&r.to_table)
            .and_then(|t| t.column(&r.to_column));
        let Some(kind) = key.map(|k| k.data_type) else {
            continue;
        };
        let table = (out.schema.tables.iter_mut()).find(|t| same(&t.name, &r.from_table));
        let column =
            table.and_then(|t| t.columns.iter_mut().find(|c| same(&c.name, &r.from_column)));
        if let Some(c) = column {
            c.data_type = kind;
        }
    }
    out.messages.push(SchemaMessage::new(
        None,
        false,
        "Relationships suggested by the columns' names: %1. Check them before you go on.",
        &[&found.len().to_string()],
    ));
    out.schema.relationships = found;
}

/// The column that names the table and ends like a key: `id`, `CustomerID` in Customers.
fn own_key(t: &crate::SchemaTable) -> Option<String> {
    let about = words::about(&t.name);
    (t.columns.iter())
        .find(|c| {
            let w = words::split(&c.name);
            matches!(w.as_slice(), [only] if only == "id") || is_key_of(&w, &about)
        })
        // A date table's key can be its date.
        .or_else(|| {
            let dates = about.iter().any(|w| w == "date" || w == "calendar");
            (t.columns.iter()).find(|c| dates && c.data_type == DataType::Date)
        })
        .map(|c| c.name.clone())
}

/// `customer_id` for a table about customers.
fn is_key_of(column: &[String], about: &[String]) -> bool {
    column.split_last().is_some_and(|(end, start)| {
        KEY_WORDS.contains(&end.as_str()) && ends_with(start, about) && start.len() == about.len()
    })
}

fn ends_with(words: &[String], end: &[String]) -> bool {
    words.len() >= end.len()
        && !end.is_empty()
        && (words[words.len() - end.len()..].iter())
            .zip(end)
            .all(|(a, b)| words::singular(a) == *b)
}

fn suggest(out: &SchemaRead) -> Vec<SchemaRelationship> {
    let tables = &out.schema.tables;
    struct Target {
        table: usize,
        column: String,
        /// How a column that refers to it ends.
        ends: Vec<Vec<String>>,
        kind: DataType,
    }
    let targets: Vec<Target> = (tables.iter().enumerate())
        .filter_map(|(i, t)| {
            let key = t.single_key()?;
            let about = words::about(&t.name);
            let w: Vec<String> = words::split(&key.name);
            let plain = matches!(w.as_slice(), [only] if KEY_WORDS.contains(&only.as_str()));
            let dates = key.data_type == DataType::Date;
            let ends = if plain {
                vec![[about.as_slice(), w.as_slice()].concat()]
            } else if is_key_of(&w, &about) || dates {
                vec![w.iter().map(|x| words::singular(x)).collect()]
            } else {
                return None;
            };
            Some(Target {
                table: i,
                column: key.name.clone(),
                ends,
                kind: key.data_type,
            })
        })
        .collect();
    let mut found: Vec<SchemaRelationship> = Vec::new();
    for (i, t) in tables.iter().enumerate() {
        for c in &t.columns {
            if t.single_key().is_some_and(|k| same(&k.name, &c.name)) {
                continue;
            }
            let w = words::split(&c.name);
            // The longest name that fits: `product_category_id` is a category of products.
            let best = (targets.iter())
                .filter(|x| x.table != i && (c.guessed || c.data_type == x.kind))
                .filter_map(|x| {
                    let n = (x.ends.iter())
                        .filter(|e| ends_with(&w, e))
                        .map(Vec::len)
                        .max()?;
                    Some((n, x))
                })
                .max_by_key(|(n, x)| (*n, std::cmp::Reverse(x.table)));
            if let Some((_, x)) = best
                && found.len() < MAX_RELATIONSHIPS
            {
                found.push(SchemaRelationship {
                    from_table: t.name.clone(),
                    from_column: c.name.clone(),
                    to_table: tables[x.table].name.clone(),
                    to_column: x.column.clone(),
                    guessed: true,
                    active: true,
                });
            }
        }
    }
    found
}
