//! *Start from a schema*: reads tables, columns and relationships from pasted text and
//! makes up rows that fit them, so a report can be designed before anyone gets to the
//! data.
//!
//! The text is `CREATE TABLE` statements ([`sql`]) or a plain list of tables and columns
//! ([`list`]). It is only read, never run. What can't be read gives a [`SchemaMessage`]
//! naming its line, and so does everything charted had to work out for itself: a type
//! taken from a column's name, a relationship suggested by two names that match.

mod guess;
mod list;
pub mod rows;
mod sql;
mod sqltypes;
mod token;
mod words;

use charted_model::DataType;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The most text that is read, in bytes: far more than a warehouse's worth of tables.
pub const MAX_TEXT: usize = 1_000_000;
pub const MAX_TABLES: usize = 200;
/// Per table.
pub const MAX_COLUMNS: usize = 400;
pub const MAX_RELATIONSHIPS: usize = 1_000;
/// Per table and column name (the model's own limit).
const MAX_NAME: usize = 100;
/// After this many messages the rest are counted instead of listed.
const MAX_MESSAGES: usize = 60;

/// Tables and how they relate, without any rows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Schema {
    pub tables: Vec<SchemaTable>,
    #[serde(default)]
    pub relationships: Vec<SchemaRelationship>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaTable {
    /// Its name in the model, unique here.
    pub name: String,
    /// Where it is in the database it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub database: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub schema: Option<String>,
    /// Its name there, when it isn't `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_name: Option<String>,
    /// The columns of its primary key.
    #[serde(default)]
    pub key: Vec<String>,
    pub columns: Vec<SchemaColumn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaColumn {
    pub name: String,
    pub data_type: DataType,
    /// The type as it was written; empty when none was.
    #[serde(default)]
    pub sql_type: String,
    /// The type was worked out from the column's name.
    #[serde(default)]
    pub guessed: bool,
    #[serde(default)]
    pub unique: bool,
    /// NOT NULL.
    #[serde(default)]
    pub required: bool,
    /// The only values it can have, where the schema lists them (ENUM, CHECK … IN).
    #[serde(default)]
    pub values: Vec<String>,
    /// The least and the most a number can be, where the schema says both (CHECK … BETWEEN).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub range: Option<(f64, f64)>,
}

/// From the many side (the foreign key) to the one side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaRelationship {
    pub from_table: String,
    pub from_column: String,
    pub to_table: String,
    pub to_column: String,
    /// Suggested by the names; the schema doesn't say it.
    #[serde(default)]
    pub guessed: bool,
    /// Off when filters would otherwise reach a table two ways.
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

/// Something to tell about the text: `op` with `args` is a message the UI translates
/// (ui/src/schema/messages.ts), and `text` is the same in English.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaMessage {
    /// From 1; none when it is about the whole text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub line: Option<u32>,
    /// Something was left out or isn't right, rather than something to know.
    pub problem: bool,
    pub op: String,
    pub args: Vec<String>,
    pub text: String,
}

impl SchemaMessage {
    pub fn new(line: Option<u32>, problem: bool, op: &'static str, args: &[&str]) -> Self {
        debug_assert!(MESSAGES.contains(&op), "add {op:?} to MESSAGES");
        // A name can be anything; a message only needs enough of it to be recognised.
        let args: Vec<String> = args
            .iter()
            .map(|a| {
                let short: String = a.chars().take(80).collect();
                if short.len() < a.len() {
                    short + "…"
                } else {
                    short
                }
            })
            .collect();
        let mut text = op.to_string();
        for (i, a) in args.iter().enumerate() {
            text = text.replace(&format!("%{}", i + 1), a);
        }
        Self {
            line,
            problem,
            op: op.into(),
            args,
            text,
        }
    }
}

/// Every message there is, so that a test can check that the UI knows them all.
pub const MESSAGES: &[&str] = &[
    "There are no tables here. Paste CREATE TABLE statements, or a list of tables and their columns.",
    "The text is too long: charted reads up to 1 MB of schema.",
    "charted reads up to %1 tables; the rest were left out.",
    "\"%1\" has more than %2 columns; the rest were left out.",
    "Messages not shown: %1.",
    "This text or comment is never closed, so what follows it wasn't read.",
    "The bracket opened here is never closed.",
    "charted can't read \"%1\" here; it was left out.",
    "Left out, as they don't define tables: %1.",
    "The table \"%1\" gets its columns from somewhere else, so it was left out. List its columns instead.",
    "\"%1\" isn't a table charted can read the columns of; it was left out.",
    "The table \"%1\" has no columns; it was left out.",
    "The table \"%1\" is here twice; the second one was left out.",
    "\"%1\" has two columns called \"%2\"; the second was left out.",
    "The name \"%1\" is too long or has characters charted can't use; it was left out.",
    "charted doesn't know the type \"%1\", so \"%2\" is read as text. Change it if that's wrong.",
    "\"%1\" has no type here, so it was taken from its name: %2.",
    "A comma seems to be missing before \"%1\"; it was read as a column of its own.",
    "\"%1\" refers to the table \"%2\", which isn't here; there is no relationship for it.",
    "\"%1\" refers to a column that isn't here; there is no relationship for it.",
    "The key of %1 has several columns, and a relationship has one; it was left out.",
    "\"%1\" refers to its own table, which a relationship can't do; it was left out.",
    "\"%1\" is %2 and \"%3\" is %4. Give them the same type to relate them.",
    "\"%1\" and \"%2\" are related twice; one was left out.",
    "The table \"%1\", which this changes, isn't here.",
    "The keys were taken from the columns' names.",
    "Relationships suggested by the columns' names: %1. Check them before you go on.",
    "Read \"%1\" as the column \"%2\" with the type %3. Put the name in quotes if that's wrong.",
];

/// What was read from a text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaRead {
    pub schema: Schema,
    pub messages: Vec<SchemaMessage>,
}

impl SchemaRead {
    fn note(&mut self, line: u32, op: &'static str, args: &[&str]) {
        self.push(SchemaMessage::new(Some(line), false, op, args));
    }

    fn problem(&mut self, line: u32, op: &'static str, args: &[&str]) {
        self.push(SchemaMessage::new(Some(line), true, op, args));
    }

    fn push(&mut self, m: SchemaMessage) {
        // Text of another kind altogether can give one for every line.
        if self.messages.len() < 1_000 {
            self.messages.push(m);
        }
    }
}

/// Reads tables, columns and relationships from `text`. Never fails: what can't be read
/// is in the messages.
pub fn read(text: &str) -> SchemaRead {
    if text.len() > MAX_TEXT {
        return SchemaRead {
            messages: vec![SchemaMessage::new(
                None,
                true,
                "The text is too long: charted reads up to 1 MB of schema.",
                &[],
            )],
            ..Default::default()
        };
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = SchemaRead::default();
    let tokens = token::tokens(text);
    if sql::is_sql(&tokens.list) {
        sql::read(tokens, &mut out);
    } else {
        list::read(text, &mut out);
    }
    guess::keys_and_relationships(&mut out);
    if out.schema.tables.is_empty() && !out.messages.iter().any(|m| m.problem) {
        out.messages.push(SchemaMessage::new(
            None,
            true,
            "There are no tables here. Paste CREATE TABLE statements, or a list of tables and their columns.",
            &[],
        ));
    }
    // In the order of the text; what is about all of it comes first.
    out.messages.sort_by_key(|m| m.line);
    if out.messages.len() > MAX_MESSAGES {
        // Problems before notes, then back in order.
        out.messages.sort_by_key(|m| !m.problem);
        let more = out.messages.split_off(MAX_MESSAGES).len();
        out.messages.sort_by_key(|m| m.line);
        out.messages.push(SchemaMessage::new(
            None,
            false,
            "Messages not shown: %1.",
            &[&more.to_string()],
        ));
    }
    out
}

impl Schema {
    pub fn table(&self, name: &str) -> Option<&SchemaTable> {
        self.tables.iter().find(|t| same(&t.name, name))
    }

    /// Why rows can't be made for it, as a schema can come from outside too (the UI, an
    /// agent). `read` only gives schemas that pass.
    pub fn check(&self) -> Result<(), String> {
        if self.tables.is_empty() {
            return Err("the schema has no tables".into());
        }
        if self.tables.len() > MAX_TABLES || self.relationships.len() > MAX_RELATIONSHIPS {
            return Err(format!(
                "the schema is too large: charted takes up to {MAX_TABLES} tables and {MAX_RELATIONSHIPS} relationships"
            ));
        }
        for (i, t) in self.tables.iter().enumerate() {
            if !valid_name(&t.name) {
                return Err(format!("\"{}\" can't be a table's name", t.name));
            }
            if self.tables[..i].iter().any(|o| same(&o.name, &t.name)) {
                return Err(format!("two tables are called \"{}\"", t.name));
            }
            if t.columns.is_empty() || t.columns.len() > MAX_COLUMNS {
                return Err(format!(
                    "\"{}\" needs between 1 and {MAX_COLUMNS} columns",
                    t.name
                ));
            }
            for (k, c) in t.columns.iter().enumerate() {
                if !valid_name(&c.name) {
                    return Err(format!(
                        "\"{}\" can't be a column's name (in \"{}\")",
                        c.name, t.name
                    ));
                }
                if t.columns[..k].iter().any(|o| same(&o.name, &c.name)) {
                    return Err(format!(
                        "\"{}\" has two columns called \"{}\"",
                        t.name, c.name
                    ));
                }
                if c.data_type == DataType::Unknown {
                    return Err(format!("\"{}\"[{}] needs a type", t.name, c.name));
                }
            }
        }
        for r in &self.relationships {
            let side = |table: &str, column: &str| {
                self.table(table)
                    .and_then(|t| t.column(column))
                    .ok_or_else(|| {
                        format!("a relationship names {table}[{column}], which isn't there")
                    })
            };
            let from = side(&r.from_table, &r.from_column)?;
            let to = side(&r.to_table, &r.to_column)?;
            if same(&r.from_table, &r.to_table) {
                return Err("a relationship must connect two different tables".into());
            }
            if from.data_type != to.data_type {
                return Err(format!(
                    "{}[{}] and {}[{}] have different types; a relationship needs the same type on both sides",
                    r.from_table, r.from_column, r.to_table, r.to_column
                ));
            }
        }
        for (i, r) in self.relationships.iter().enumerate() {
            if self.relationships[..i].iter().any(|o| o.same_columns(r)) {
                return Err(format!(
                    "{}[{}] and {}[{}] are related twice",
                    r.from_table, r.from_column, r.to_table, r.to_column
                ));
            }
        }
        Ok(())
    }
}

impl SchemaTable {
    pub fn column(&self, name: &str) -> Option<&SchemaColumn> {
        self.columns.iter().find(|c| same(&c.name, name))
    }

    /// The column that is its whole primary key.
    pub fn single_key(&self) -> Option<&SchemaColumn> {
        match self.key.as_slice() {
            [k] => self.column(k),
            _ => None,
        }
    }
}

impl SchemaRelationship {
    /// Whether it joins the same two columns, either way round.
    pub fn same_columns(&self, o: &Self) -> bool {
        let ends = |a: &str, b: &str, c: &str, d: &str| same(a, c) && same(b, d);
        let (f, t) = (
            (self.from_table.as_str(), self.from_column.as_str()),
            (self.to_table.as_str(), self.to_column.as_str()),
        );
        (ends(f.0, f.1, &o.from_table, &o.from_column) && ends(t.0, t.1, &o.to_table, &o.to_column))
            || (ends(f.0, f.1, &o.to_table, &o.to_column)
                && ends(t.0, t.1, &o.from_table, &o.from_column))
    }
}

/// Names are told apart as the model does it, without regard to case.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.trim() == n
        && !n.chars().any(char::is_control)
        && n.chars().count() <= MAX_NAME
}

/// What a column's name says about how its values are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meaning {
    /// A number that stands for something: a key, a year, a line of an order. Its sum
    /// means nothing.
    pub is_label: bool,
    /// A part of a whole (a rate, a discount), which is averaged rather than summed.
    pub is_share: bool,
    /// Its category for maps: City, Country.
    pub category: Option<&'static str>,
    /// The part of a calendar that repeats: `month` or `weekday`.
    pub calendar: Option<&'static str>,
}

pub fn meaning(column: &str) -> Meaning {
    let w = words::split(column);
    let any = |xs: &[&str]| w.iter().any(|x| xs.contains(&x.as_str()));
    let last = |xs: &[&str]| w.last().is_some_and(|x| xs.contains(&x.as_str()));
    Meaning {
        is_label: last(&[
            "id", "key", "sk", "code", "number", "no", "year", "month", "sequence",
        ]) || any(&["latitude", "longitude", "lat", "lng", "lon"]),
        is_share: any(&["rate", "ratio", "percent", "pct", "percentage", "share"])
            || any(&["discount"]) && !any(&["amount", "total", "value"]),
        category: if last(&["city", "town"]) {
            Some("City")
        } else if last(&["country"]) || w == ["country", "name"] {
            Some("Country")
        } else {
            None
        },
        calendar: if any(&["weekday"]) || any(&["day"]) && any(&["week", "name"]) {
            Some("weekday")
        } else if any(&["month"]) && !any(&["year", "fiscal", "day", "start", "end", "is"]) {
            Some("month")
        } else {
            None
        },
    }
}

/// A type's name for a message.
fn type_name(t: DataType) -> &'static str {
    match t {
        DataType::String | DataType::Unknown => "text",
        DataType::Int64 => "a whole number",
        DataType::Double => "a decimal number",
        DataType::Decimal => "a fixed decimal number",
        DataType::Boolean => "true or false",
        DataType::Date => "a date",
        DataType::Time => "a time",
        DataType::DateTime => "a date and time",
        DataType::DateTimeTz => "a date, time and time zone",
        DataType::Binary => "binary",
    }
}

/// Puts a table's parts together as its reader found them, leaving out what the model
/// couldn't hold. `columns` come with their lines.
struct Builder {
    table: SchemaTable,
    line: u32,
}

impl Builder {
    /// `parts` is the name as written, outermost part first (`db.schema.table`).
    fn new(mut parts: Vec<String>, line: u32) -> Self {
        let source = parts.pop().unwrap_or_default();
        let schema = parts.pop().filter(|s| !s.is_empty());
        let database = parts.pop().filter(|s| !s.is_empty());
        Self {
            table: SchemaTable {
                name: source.trim().to_string(),
                database,
                schema,
                source_name: None,
                ..Default::default()
            },
            line,
        }
    }

    /// Adds a column; false when it was left out.
    fn column(&mut self, c: SchemaColumn, line: u32, out: &mut SchemaRead) -> bool {
        if !valid_name(&c.name) {
            out.problem(
                line,
                "The name \"%1\" is too long or has characters charted can't use; it was left out.",
                &[&c.name],
            );
            return false;
        }
        if self.table.column(&c.name).is_some() {
            out.problem(
                line,
                "\"%1\" has two columns called \"%2\"; the second was left out.",
                &[&self.table.name, &c.name],
            );
            return false;
        }
        if self.full(line, out) {
            return false;
        }
        self.table.columns.push(c);
        true
    }

    /// Whether the table has all the columns it can have; says so once.
    fn full(&self, line: u32, out: &mut SchemaRead) -> bool {
        if self.table.columns.len() < MAX_COLUMNS {
            return false;
        }
        let max = MAX_COLUMNS.to_string();
        let known = "\"%1\" has more than %2 columns; the rest were left out.";
        if !(out.messages.iter()).any(|m| m.op == known && m.args[0] == self.table.name) {
            out.problem(line, known, &[&self.table.name, &max]);
        }
        true
    }

    /// Adds the finished table to what was read.
    fn finish(self, out: &mut SchemaRead) {
        let Self { mut table, line } = self;
        if !valid_name(&table.name) {
            return out.problem(
                line,
                "The name \"%1\" is too long or has characters charted can't use; it was left out.",
                &[&table.name],
            );
        }
        if table.columns.is_empty() {
            return out.problem(
                line,
                "The table \"%1\" has no columns; it was left out.",
                &[&table.name],
            );
        }
        if out.schema.tables.len() == MAX_TABLES {
            let known = "charted reads up to %1 tables; the rest were left out.";
            if !out.messages.iter().any(|m| m.op == known) {
                out.problem(line, known, &[&MAX_TABLES.to_string()]);
            }
            return;
        }
        if let Some(o) = out.schema.table(&table.name) {
            // The same name in two schemas: each keeps its schema's name too.
            let other = |a: &Option<String>, b: &Option<String>| match (a, b) {
                (Some(a), Some(b)) => !same(a, b),
                (None, None) => false,
                _ => true,
            };
            let elsewhere = other(&o.schema, &table.schema) || other(&o.database, &table.database);
            let full = match (&table.database, &table.schema) {
                (_, Some(s)) => format!("{s}.{}", table.name),
                (Some(d), None) => format!("{d}.{}", table.name),
                (None, None) => table.name.clone(),
            };
            if !elsewhere || out.schema.table(&full).is_some() || !valid_name(&full) {
                return out.problem(
                    line,
                    "The table \"%1\" is here twice; the second one was left out.",
                    &[&table.name],
                );
            }
            table.source_name = Some(std::mem::replace(&mut table.name, full));
        }
        out.schema.tables.push(table);
    }
}

#[cfg(test)]
mod tests;
