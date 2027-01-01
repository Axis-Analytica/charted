//! Starting from a schema: the tables a user describes, filled with made-up rows, so the
//! report can be built before anyone gets to the data. The same reader and the same rows
//! as the *Start from a schema* window (`charted_core::madeup`).

use charted_core::madeup;
use serde_json::{Value, json};
use std::fmt::Write;

use super::{Cx, Done, Fail, Res, Step, ToolDef, action, fail, opt_bool, schema, str_arg};

pub fn def() -> ToolDef {
    ToolDef {
        name: "start_from_schema",
        description: "Creates tables from a schema, filled with made-up rows that fit it (unique keys, foreign keys that match, dates of the last years), so that a report can be built without the real data. For a project that has no tables yet. text is CREATE TABLE statements (PostgreSQL, SQL Server, MySQL, Snowflake), with FOREIGN KEY or REFERENCES for relationships, or a plain list such as \"Sales: SaleID int PK, CustomerID int -> Customer.CustomerID, SaleDate date, Amount decimal\". It is read, never run. Use action check first: it lists the tables, types and relationships found and names the line of anything it can't read, and changes nothing; correct the text and check again, then create. Where the text or the user says which values a column has (a status, a yes/no letter), write them as CHECK (Status IN ('Paid', 'Open')) and the made-up rows use them; on a key they are its rows, listed from the cheapest to the dearest. CHECK (Price BETWEEN 2 AND 9) says how large a number is. Without that they get values of their own: look at the column with distinct_values before a measure filters on it. Relationships suggested by the names alone are marked; suggested false leaves them out. Creating loads data, so it can't be undone. The rows are marked as made up everywhere: never present their numbers as facts.".into(),
        input_schema: schema(
            json!({
                "action": { "type": "string", "enum": ["check", "create"] },
                "text": { "type": "string", "description": "The schema" },
                "suggested": { "type": "boolean", "description": "Keep relationships suggested by the names (default true)" }
            }),
            &["action", "text"],
        ),
    }
}

pub fn call(cx: &Cx, name: &str, args: &Value) -> Option<Res<Done>> {
    (name == "start_from_schema").then(|| start(cx, args))
}

fn start(cx: &Cx, args: &Value) -> Res<Done> {
    let act = action(args, &["check", "create"])?;
    let mut found = madeup::read(str_arg(args, "text")?);
    if opt_bool(args, "suggested") == Some(false) {
        found.schema.relationships.retain(|r| !r.guessed);
        found.schema = madeup::check(found.schema).schema;
    }
    let mut out = madeup::describe(&found);
    if act == "check" {
        out.push_str("Nothing was changed.");
        return Done::read(out);
    }
    if found.schema.tables.is_empty() {
        return fail(out);
    }
    // Loading clears the undo history, which holds nothing of worth only while the
    // project is empty.
    cx.with_model(|m, _| match m.tables.is_empty() {
        true => Ok(()),
        false => fail(
            "this project already has tables; start from a schema in a new project (the user makes one with File, New project)",
        ),
    })?;
    if cx.turn.draft().is_some() {
        return Err(Fail(
            "there's a query draft; discard it or ask the user to apply it first".into(),
        ));
    }
    let state = cx.add_schema(&found.schema)?;
    let project = state
        .project
        .ok_or_else(|| Fail("no project is open".into()))?;
    let rows: Vec<String> = (project.model.tables.iter())
        .filter_map(|t| {
            let s = project.tables.iter().find(|s| s.id == t.id)?;
            Some(format!("{} {}", t.name, s.rows))
        })
        .collect();
    let _ = write!(
        out,
        "Created, with made-up rows: {}. There are no measures yet.",
        rows.join(", ")
    );
    let names: Vec<&str> = (found.schema.tables.iter())
        .map(|t| t.name.as_str())
        .collect();
    Ok(Done {
        text: out,
        step: Some(Step::new(
            "Made tables with made-up rows: %1",
            &[&names.join(", ")],
        )),
    })
}
