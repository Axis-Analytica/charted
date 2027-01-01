//! Reads `CREATE TABLE` and `ALTER TABLE … ADD` statements, in the spellings of
//! PostgreSQL, SQL Server, MySQL and Snowflake. Other statements are left out, and said
//! to be.

use charted_model::DataType;

use crate::token::{Tok, Token, Tokens, tokens};
use crate::{Builder, SchemaColumn, SchemaRead, SchemaRelationship, guess, same, sqltypes};

/// Whether the text is SQL rather than a plain list.
pub fn is_sql(list: &[Token]) -> bool {
    list.windows(2)
        .enumerate()
        .any(|(i, w)| starts_statement(list, i) || (w[0].is("create") && w[1].is("table")))
}

/// Statements that can start without the one before being closed by a semicolon.
fn starts_statement(list: &[Token], i: usize) -> bool {
    let t = &list[i];
    let next = |n: usize, words: &[&str]| list.get(i + n).is_some_and(|t| t.is_any(words));
    t.first
        && (t.is("create")
            && (next(
                1,
                &[
                    "table",
                    "or",
                    "temp",
                    "temporary",
                    "transient",
                    "global",
                    "local",
                    "unlogged",
                    "external",
                    "view",
                    "index",
                    "unique",
                    "schema",
                    "database",
                    "sequence",
                    "type",
                    "clustered",
                    "nonclustered",
                    "function",
                    "trigger",
                    "extension",
                    "hybrid",
                    "dynamic",
                    "volatile",
                    "iceberg",
                    "materialized",
                ],
            ))
            || t.is("insert") && next(1, &["into"])
            || t.is("alter") && next(1, &["table"]))
}

/// A foreign key as written: resolved once every table is known.
struct Foreign {
    line: u32,
    table: Vec<String>,
    columns: Vec<String>,
    to: Vec<String>,
    to_columns: Vec<String>,
}

#[derive(Default)]
struct Later {
    foreign: Vec<Foreign>,
    /// Statements that aren't about tables, by their first word.
    others: Vec<(u32, String)>,
    /// What a comment says after something on its line.
    notes: std::collections::HashMap<u32, String>,
}

pub fn read(all: Tokens, out: &mut SchemaRead) {
    let list = &all.list;
    let mut later = Later {
        notes: all.notes.iter().cloned().collect(),
        ..Default::default()
    };
    let mut alters = Vec::new();
    let mut start = 0;
    let mut depth = 0u32;
    // Where the open brackets are.
    let mut opened: Vec<u32> = Vec::new();
    for i in 0..=list.len() {
        let t = list.get(i);
        let cut = match t {
            None => true,
            Some(t) if t.sym(';') => true,
            // SQL Server's batch separator, alone on its line.
            Some(t) if t.first && t.is("go") => list.get(i + 1).is_none_or(|n| n.first),
            Some(_) => i > start && starts_statement(list, i),
        };
        if cut {
            let statement = &list[start..i];
            let ended = t.is_some_and(|t| t.sym(';') || t.is("go"));
            start = if ended { i + 1 } else { i };
            if depth > 0 {
                out.problem(
                    opened.pop().unwrap_or(1),
                    "The bracket opened here is never closed.",
                    &[],
                );
            }
            depth = 0;
            opened.clear();
            if statement.first().is_some_and(|t| t.is("alter")) {
                alters.push(statement);
            } else {
                one(statement, &mut later, out);
            }
            continue;
        }
        let t = t.expect("inside the list");
        if t.sym('(') {
            depth += 1;
            opened.push(t.line);
        } else if t.sym(')') {
            depth = depth.saturating_sub(1);
            opened.pop();
        }
    }
    // An ALTER can come before the table it changes.
    for a in alters {
        alter(a, &mut later, out);
    }
    for f in &later.foreign {
        relate(f, out);
    }
    if let Some((line, _)) = later.others.first() {
        let mut words: Vec<&str> = Vec::new();
        for (_, w) in &later.others {
            if !words.contains(&w.as_str()) {
                words.push(w);
            }
        }
        out.note(
            *line,
            "Left out, as they don't define tables: %1.",
            &[&words.join(", ")],
        );
    }
    if let Some(line) = all.open {
        out.problem(
            line,
            "This text or comment is never closed, so what follows it wasn't read.",
            &[],
        );
    }
}

/// The dotted name at `*at` (`db.schema.table`, `db..table`), moving past it.
fn qualified(list: &[Token], at: &mut usize) -> Option<Vec<String>> {
    let mut parts = vec![list.get(*at)?.name()?.trim().to_string()];
    *at += 1;
    while list.get(*at).is_some_and(|t| t.sym('.')) {
        *at += 1;
        if list.get(*at).is_some_and(|t| t.sym('.')) {
            parts.push(String::new());
            continue;
        }
        parts.push(list.get(*at)?.name()?.trim().to_string());
        *at += 1;
    }
    Some(parts)
}

/// The names in brackets at `*at` (`(a, b DESC)`), moving past them.
fn names(list: &[Token], at: &mut usize) -> Vec<String> {
    let mut out = Vec::new();
    if !list.get(*at).is_some_and(|t| t.sym('(')) {
        return out;
    }
    let mut want = true;
    let mut depth = 0;
    while let Some(t) = list.get(*at) {
        *at += 1;
        if t.sym('(') {
            depth += 1;
        } else if t.sym(')') {
            depth -= 1;
            if depth == 0 {
                break;
            }
        } else if t.sym(',') {
            want = true;
        } else if want && let Some(n) = t.name() {
            out.push(n.trim().to_string());
            want = false;
        }
    }
    out
}

/// Past the bracket at `*at` and everything in it.
fn skip_brackets(list: &[Token], at: &mut usize) {
    let mut depth = 0;
    while let Some(t) = list.get(*at) {
        *at += 1;
        if t.sym('(') {
            depth += 1;
        } else if t.sym(')') {
            depth -= 1;
        }
        if depth <= 0 {
            break;
        }
    }
}

/// `list` cut at the commas outside its brackets.
fn items(list: &[Token]) -> Vec<&[Token]> {
    let mut out = Vec::new();
    let (mut start, mut depth) = (0, 0i32);
    for (i, t) in list.iter().enumerate() {
        match t.tok {
            Tok::Sym('(') => depth += 1,
            Tok::Sym(')') => depth -= 1,
            Tok::Sym(',') if depth == 0 => {
                out.push(&list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&list[start..]);
    out.retain(|i| !i.is_empty());
    out
}

fn one(list: &[Token], later: &mut Later, out: &mut SchemaRead) {
    let Some(head) = list.first() else { return };
    if !head.is("create") {
        const KNOWN: &[&str] = &[
            "insert",
            "update",
            "delete",
            "merge",
            "select",
            "with",
            "set",
            "use",
            "drop",
            "comment",
            "grant",
            "revoke",
            "exec",
            "execute",
            "print",
            "begin",
            "commit",
            "end",
            "if",
            "declare",
            "truncate",
            "analyze",
            "call",
            "copy",
            "put",
            "lock",
            "unlock",
            "start",
            "rollback",
            "do",
            "vacuum",
            "deny",
            "raiserror",
            "return",
            "show",
            "describe",
            "explain",
            "create",
            "checkpoint",
            "delimiter",
            "go",
        ];
        return match head.name() {
            Some(w) if KNOWN.iter().any(|k| k.eq_ignore_ascii_case(w)) => {
                later.others.push((head.line, w.to_ascii_uppercase()));
            }
            _ => {
                let shown: Vec<String> = list.iter().take(6).map(Token::shown).collect();
                out.problem(
                    head.line,
                    "charted can't read \"%1\" here; it was left out.",
                    &[&shown.join(" ")],
                );
            }
        };
    }
    // CREATE [OR REPLACE] [TEMPORARY …] TABLE
    let mut at = 1;
    while list
        .get(at)
        .is_some_and(|t| !t.is("table") && matches!(t.tok, Tok::Word(_)) && at < 6)
    {
        const OTHER: &[&str] = &[
            "view",
            "index",
            "schema",
            "database",
            "sequence",
            "type",
            "function",
            "procedure",
            "proc",
            "trigger",
            "extension",
            "role",
            "user",
            "stage",
            "domain",
            "policy",
            "statistics",
            "synonym",
            "warehouse",
            "login",
            "partition",
            "stream",
            "task",
            "pipe",
            "rule",
            "aggregate",
            "fulltext",
            "tag",
            "masking",
        ];
        if list[at].is_any(OTHER) {
            let what = list[at].shown().to_ascii_uppercase();
            later.others.push((head.line, format!("CREATE {what}")));
            return;
        }
        at += 1;
    }
    let is_table = list.get(at).is_some_and(|t| t.is("table"));
    at += 1;
    if list.get(at).is_some_and(|t| t.is("if")) {
        // IF NOT EXISTS
        at += 3;
    }
    let name = if is_table {
        qualified(list, &mut at)
    } else {
        None
    };
    let Some(name) = name else {
        let shown: Vec<String> = list.iter().take(6).map(Token::shown).collect();
        return out.problem(
            head.line,
            "charted can't read \"%1\" here; it was left out.",
            &[&shown.join(" ")],
        );
    };
    let shown = name.last().cloned().unwrap_or_default();
    if !list.get(at).is_some_and(|t| t.sym('(')) {
        let elsewhere = list[at.min(list.len())..]
            .iter()
            .any(|t| t.is_any(&["as", "like", "clone", "of", "inherits", "partition"]));
        return out.problem(
            head.line,
            if elsewhere {
                "The table \"%1\" gets its columns from somewhere else, so it was left out. List its columns instead."
            } else {
                "\"%1\" isn't a table charted can read the columns of; it was left out."
            },
            &[&shown],
        );
    }
    let start = at + 1;
    skip_brackets(list, &mut at);
    let closed = list[..at].last().is_some_and(|t| t.sym(')'));
    let body = &list[start.min(list.len())..if closed { at - 1 } else { at }];
    let mut b = Builder::new(name.clone(), head.line);
    for item in items(body) {
        entry(item, &name, &mut b, later, out);
    }
    // The names a key uses are the columns', whatever their case.
    settle_key(&mut b.table);
    b.finish(out);
}

/// Writes the key's names as the columns have them, and drops what isn't a column.
fn settle_key(t: &mut crate::SchemaTable) {
    let key: Vec<String> = (t.key.iter())
        .filter_map(|k| t.column(k).map(|c| c.name.clone()))
        .collect();
    t.key = key;
}

/// One entry of a table: a constraint or a column (or several, where commas are missing).
fn entry(
    mut item: &[Token],
    table: &[String],
    b: &mut Builder,
    later: &mut Later,
    out: &mut SchemaRead,
) {
    while !constraint(item, table, b, later, out) {
        let Some(at) = column(item, table, b, later, out) else {
            return;
        };
        item = &item[at..];
        out.problem(
            item[0].line,
            "A comma seems to be missing before \"%1\"; it was read as a column of its own.",
            &[&item[0].shown()],
        );
    }
}

/// A table constraint, when `item` is one: keys and foreign keys are kept, checks give a
/// column's values, the rest says nothing about the shape.
fn constraint(
    item: &[Token],
    table: &[String],
    b: &mut Builder,
    later: &mut Later,
    out: &mut SchemaRead,
) -> bool {
    let mut at = 0;
    let bracket = |i: usize| item.get(i).is_some_and(|t| t.sym('('));
    if item[0].is("constraint") && !(item.len() == 2 && sqltypes::read(item, &mut 1).is_some()) {
        at = 2;
        // MySQL lets the name out.
        if item
            .get(1)
            .is_some_and(|t| t.is_any(&["primary", "foreign", "unique", "check"]))
        {
            at = 1;
        }
    }
    let Some(t) = item.get(at) else { return at > 0 };
    let next = |w: &str| item.get(at + 1).is_some_and(|t| t.is(w));
    if t.is("primary") && next("key") {
        while item.get(at).is_some_and(|t| !t.sym('(')) {
            at += 1;
        }
        b.table.key = names(item, &mut at);
        return true;
    }
    if t.is("foreign") && next("key") {
        let line = t.line;
        while item.get(at).is_some_and(|t| !t.sym('(')) {
            at += 1;
        }
        let columns = names(item, &mut at);
        if item.get(at).is_some_and(|t| t.is("references")) {
            at += 1;
            if let Some(to) = qualified(item, &mut at) {
                let to_columns = names(item, &mut at);
                later.foreign.push(Foreign {
                    line,
                    table: table.to_vec(),
                    columns,
                    to,
                    to_columns,
                });
                return true;
            }
        }
        out.problem(
            line,
            "charted can't read \"%1\" here; it was left out.",
            &["FOREIGN KEY"],
        );
        return true;
    }
    // `key varchar(20)` is a column; `KEY ix (a)` is an index.
    let index = |i: usize| {
        bracket(i)
            || (bracket(i + 1) && !matches!(item.get(i + 2).map(|t| &t.tok), Some(Tok::Number(_))))
    };
    if t.is("unique") {
        at += 1;
        while item.get(at).is_some_and(|t| !t.sym('(')) {
            at += 1;
        }
        if let [only] = names(item, &mut at).as_slice()
            && let Some(c) = b.table.columns.iter_mut().find(|c| same(&c.name, only))
        {
            c.unique = true;
        }
        return true;
    }
    if t.is("check") && bracket(at + 1) {
        check(&item[at + 1..], &mut b.table);
        return true;
    }
    if t.is_any(&["key", "index"]) && index(at + 1)
        || t.is_any(&["fulltext", "spatial"])
        || t.is("exclude") && (bracket(at + 1) || next("using"))
        || t.is("period") && next("for")
        || t.is("default") && index(at + 1)
    {
        return true;
    }
    if t.is("like") && item.len() > 1 {
        let from = item[1].shown();
        out.problem(
            t.line,
            "charted can't read \"%1\" here; it was left out.",
            &[&format!("LIKE {from}")],
        );
        return true;
    }
    at > 0
}

/// `CHECK (status IN ('a', 'b'))`, and PostgreSQL's own way to write it back
/// (`status = ANY (ARRAY['a'::text, …])`): the values a column can have. And
/// `CHECK (price BETWEEN 2 AND 9)`, or `price >= 2 AND price <= 9`: how large a number is.
fn check(list: &[Token], table: &mut crate::SchemaTable) {
    if let Some((at, range)) = range(list, table) {
        table.columns[at].range = Some(range);
        return;
    }
    if list
        .iter()
        .any(|t| t.is_any(&["and", "or", "not", "like", "between"]))
        || !list.iter().any(|t| t.is_any(&["in", "any"]))
    {
        return;
    }
    let of = |t: &Token| {
        let n = t.name()?;
        table.columns.iter().position(|c| same(n, &c.name))
    };
    let Some(at) = list.iter().find_map(of) else {
        return;
    };
    let c = &mut table.columns[at];
    let mut values = Vec::new();
    for t in list {
        match &t.tok {
            Tok::Text(s) => values.push(s.clone()),
            // ARRAY['a', 'b'] reads as a bracketed name.
            Tok::Name(n) if n.contains('\'') => {
                values.extend(tokens(n).list.into_iter().filter_map(|t| match t.tok {
                    Tok::Text(s) => Some(s),
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    if c.data_type == DataType::String {
        c.values = sqltypes::distinct(values.into_iter());
    }
}

/// The one numeric column a check is about, and the least and the most it allows.
fn range(list: &[Token], table: &crate::SchemaTable) -> Option<(usize, (f64, f64))> {
    if list.iter().any(|t| t.is_any(&["or", "not", "in", "any"])) {
        return None;
    }
    let mut column = None;
    let mut numbers = Vec::new();
    for (i, t) in list.iter().enumerate() {
        match &t.tok {
            Tok::Number(n) => {
                let n: f64 = n.parse().ok()?;
                let minus = i > 0 && list[i - 1].sym('-');
                numbers.push(if minus { -n } else { n });
            }
            _ => {
                let Some(n) = t.name() else { continue };
                let Some(c) = table.columns.iter().position(|c| same(n, &c.name)) else {
                    continue;
                };
                if column.is_some_and(|x| x != c) {
                    return None;
                }
                column = Some(c);
            }
        }
    }
    let first = |c: char| list.iter().position(|t| t.sym(c));
    let upwards = match (first('>'), first('<')) {
        (Some(more), Some(less)) => more < less,
        (None, None) => list.iter().any(|t| t.is("between")),
        _ => false,
    };
    let (column, [least, most]) = (column?, <[f64; 2]>::try_from(numbers).ok()?);
    let fits = upwards
        && least < most
        && (most - least).is_finite()
        && table.columns[column].data_type.is_numeric();
    fits.then_some((column, (least, most)))
}

/// Words that follow a column's type.
const OPTIONS: &[&str] = &[
    "not",
    "null",
    "primary",
    "key",
    "unique",
    "references",
    "constraint",
    "default",
    "check",
    "identity",
    "autoincrement",
    "auto_increment",
    "generated",
    "collate",
    "comment",
    "foreign",
    "on",
    "as",
    "encode",
    "masking",
    "with",
    "without",
    "character",
    "charset",
    "sparse",
    "persisted",
    "rowguidcol",
    "deferrable",
    "initially",
    "match",
    "visible",
    "invisible",
    "stored",
    "virtual",
    "tag",
    "compression",
    "storage",
    "order",
    "noorder",
    "clustered",
    "nonclustered",
    "enforced",
    "enable",
    "disable",
    "novalidate",
    "validate",
    "rely",
    "norely",
    "hidden",
    "filestream",
    "using",
    "index",
    "binary",
    "ascii",
    "unicode",
    "column_format",
    "srid",
    "start",
    "increment",
    "masked",
];

/// The values a comment lists: "Attended, Did not attend, Cancelled" or "monthly / annual".
/// None for anything that reads like a sentence.
fn listed(comment: &str) -> Vec<String> {
    const PROSE: &[&str] = &[
        "a", "an", "and", "are", "as", "be", "by", "can", "for", "from", "if", "in", "is", "it",
        "may", "must", "null", "of", "see", "the", "this", "to", "used", "when", "where", "with",
    ];
    // "One of: a, b".
    let text = match comment.split_once(':') {
        Some((before, after)) if before.split_whitespace().count() <= 3 => after,
        _ => comment,
    };
    let by = [',', '|', ';', '/'].into_iter().find(|c| text.contains(*c));
    let Some(by) = by else { return Vec::new() };
    let parts: Vec<&str> = (text.split(by))
        .map(|p| p.trim().trim_matches(['\'', '"', '.']))
        .map(|p| p.strip_prefix("or ").unwrap_or(p).trim())
        .collect();
    let plain = |p: &&str| {
        let words: Vec<&str> = p.split_whitespace().collect();
        (1..=3).contains(&words.len())
            && p.len() <= 30
            && p.starts_with(char::is_alphanumeric)
            && !p.contains(['(', ')', '=', '<', ':', '?', '!'])
            && !(words.iter()).any(|w| PROSE.contains(&w.to_ascii_lowercase().as_str()))
    };
    if !(2..=12).contains(&parts.len()) || !parts.iter().all(plain) {
        return Vec::new();
    }
    sqltypes::distinct(parts.into_iter().map(str::to_string))
}

/// Reads a column. Gives where the next one starts when the comma before it is missing.
fn column(
    item: &[Token],
    table: &[String],
    b: &mut Builder,
    later: &mut Later,
    out: &mut SchemaRead,
) -> Option<usize> {
    let line = item[0].line;
    let Some(name) = item[0].name().map(|n| n.trim().to_string()) else {
        let shown: Vec<String> = item.iter().take(6).map(Token::shown).collect();
        out.problem(
            line,
            "charted can't read \"%1\" here; it was left out.",
            &[&shown.join(" ")],
        );
        return None;
    };
    if b.full(line, out) {
        return None;
    }
    let mut at = 1;
    let named = matches!(item.get(1).map(|t| &t.tok), Some(Tok::Name(_)));
    let read = match item.get(1) {
        // Two of the options' words are types as well.
        Some(t) if named || !t.is_any(OPTIONS) || t.is_any(&["character", "binary"]) => {
            sqltypes::read(item, &mut at)
        }
        _ => None,
    };
    let mut c = SchemaColumn {
        name,
        data_type: DataType::String,
        sql_type: String::new(),
        guessed: false,
        unique: false,
        required: false,
        values: Vec::new(),
        range: None,
    };
    match read {
        Some(t) => {
            c.values = t.values;
            match t.data_type {
                Some(d) => c.data_type = d,
                None => out.note(
                    line,
                    "charted doesn't know the type \"%1\", so \"%2\" is read as text. Change it if that's wrong.",
                    &[&t.text, &c.name],
                ),
            }
            c.sql_type = t.text;
        }
        // No type (an SQL Server computed column has none).
        None => {
            c.data_type = guess::data_type(&c.name);
            c.guessed = true;
            out.note(
                line,
                "\"%1\" has no type here, so it was taken from its name: %2.",
                &[&c.name, crate::type_name(c.data_type)],
            );
        }
    }
    let mut key = false;
    let mut foreign = None;
    let mut checked = None;
    let mut missed = None;
    // What a comment on it says: its own (COMMENT '…') or one that ends its line.
    let mut said = (item.last().filter(|_| item[0].first))
        .and_then(|t| later.notes.get(&t.line))
        .cloned();
    while let Some(t) = item.get(at) {
        let next = |w: &str| item.get(at + 1).is_some_and(|t| t.is(w));
        if t.first
            && at > 0
            && !t.is_any(OPTIONS)
            && !item[at - 1].is_any(&["default", "collate", "comment", "constraint", "references"])
        {
            // A name and a type on a line of their own: the comma before them is missing.
            let typed = |t: &Token| {
                matches!(t.tok, Tok::Name(_)) || t.name().is_some() && !t.is_any(OPTIONS)
            };
            if t.name().is_some() && item.get(at + 1).is_some_and(typed) {
                missed = Some(at);
                break;
            }
        }
        if t.sym('(') {
            skip_brackets(item, &mut at);
            continue;
        }
        if t.is("primary") && next("key") {
            key = true;
            at += 1;
        } else if t.is("not") && next("null") {
            c.required = true;
            at += 1;
        } else if t.is("unique") {
            c.unique = true;
        } else if t.is("constraint") {
            // Its name can be any word.
            at += 1;
        } else if t.is("comment")
            && let Some(Tok::Text(text)) = item.get(at + 1).map(|t| &t.tok)
        {
            said = Some(text.clone());
            at += 1;
        } else if t.is("check") {
            checked = Some(at + 1);
        } else if t.is("references") {
            let line = t.line;
            let mut to_at = at + 1;
            if let Some(to) = qualified(item, &mut to_at) {
                let to_columns = names(item, &mut to_at);
                foreign = Some(Foreign {
                    line,
                    table: table.to_vec(),
                    columns: vec![c.name.clone()],
                    to,
                    to_columns,
                });
                at = to_at;
                continue;
            }
        }
        at += 1;
    }
    if let Some(said) = said
        && c.values.is_empty()
        && c.data_type == DataType::String
        && !key
        && !c.unique
        && foreign.is_none()
        && !crate::rows::is_key_like(&crate::words::split(&c.name))
    {
        c.values = listed(&said);
    }
    let name = c.name.clone();
    if b.column(c, line, out) {
        if key {
            b.table.key = vec![name];
        }
        if let Some(i) = checked {
            let mut end = i;
            skip_brackets(item, &mut end);
            check(&item[i..end], &mut b.table);
        }
        later.foreign.extend(foreign);
    }
    missed
}

/// The table a name as written means: its schema counts when the name alone isn't enough.
fn find(parts: &[String], out: &SchemaRead) -> Option<usize> {
    let name = parts.last()?;
    let schema = parts.iter().rev().nth(1).filter(|s| !s.is_empty());
    let mut found = (out.schema.tables.iter().enumerate())
        .filter(|(_, t)| same(t.source_name.as_ref().unwrap_or(&t.name), name));
    let first = found.next()?;
    let schema_is = |t: &crate::SchemaTable| {
        schema.is_none_or(|s| t.schema.as_ref().is_none_or(|o| same(o, s)))
    };
    std::iter::once(first)
        .chain(found)
        .find(|(_, t)| match (schema, &t.schema) {
            (Some(s), Some(o)) => same(o, s),
            (None, None) => true,
            _ => false,
        })
        .or(Some(first).filter(|(_, t)| schema_is(t)))
        .map(|(i, _)| i)
}

/// `ALTER TABLE x ADD …`: keys, foreign keys and columns. Its other forms (owners,
/// defaults, switching constraints on) say nothing about the shape.
fn alter(list: &[Token], later: &mut Later, out: &mut SchemaRead) {
    let head = &list[0];
    if !list.get(1).is_some_and(|t| t.is("table")) {
        return later.others.push((head.line, "ALTER".into()));
    }
    let mut at = 2;
    while list
        .get(at)
        .is_some_and(|t| t.is_any(&["only", "if", "exists"]))
    {
        at += 1;
    }
    let Some(name) = qualified(list, &mut at) else {
        return later.others.push((head.line, "ALTER TABLE".into()));
    };
    // SQL Server: WITH CHECK ADD, WITH NOCHECK ADD.
    if list.get(at).is_some_and(|t| t.is("with")) {
        at += 2;
    }
    if !list.get(at).is_some_and(|t| t.is("add")) {
        return later.others.push((head.line, "ALTER TABLE".into()));
    }
    let Some(i) = find(&name, out) else {
        return out.problem(
            head.line,
            "The table \"%1\", which this changes, isn't here.",
            &[&name.join(".")],
        );
    };
    let mut b = Builder {
        table: std::mem::take(&mut out.schema.tables[i]),
        line: head.line,
    };
    for item in items(&list[at..]) {
        // Each part can say ADD again, and can put its columns in brackets.
        let mut item = item;
        while item.len() > 1
            && (item[0].is_any(&["add", "column"]) && !item[1].sym('.')
                || item[0].is("if")
                || item[0].is("not")
                || item[0].is("exists"))
        {
            item = &item[1..];
        }
        let inner = if item[0].sym('(') && item.last().is_some_and(|t| t.sym(')')) {
            items(&item[1..item.len() - 1])
        } else {
            vec![item]
        };
        for item in inner {
            if item.len() > 1 {
                entry(item, &name, &mut b, later, out);
            }
        }
    }
    settle_key(&mut b.table);
    out.schema.tables[i] = b.table;
}

/// A foreign key as a relationship, or why it can't be one.
fn relate(f: &Foreign, out: &mut SchemaRead) {
    let Some(from) = find(&f.table, out) else {
        // Its table was left out, which was said.
        return;
    };
    let from_name = out.schema.tables[from].name.clone();
    let label = format!("{from_name}.{}", f.columns.join(", "));
    let Some(to) = find(&f.to, out) else {
        return out.problem(
            f.line,
            "\"%1\" refers to the table \"%2\", which isn't here; there is no relationship for it.",
            &[&label, &f.to.join(".")],
        );
    };
    let to_columns = if f.to_columns.is_empty() {
        out.schema.tables[to].key.clone()
    } else {
        f.to_columns.clone()
    };
    if f.columns.len() > 1 || to_columns.len() > 1 {
        return out.problem(
            f.line,
            "The key of %1 has several columns, and a relationship has one; it was left out.",
            &[&label],
        );
    }
    if from == to {
        return out.note(
            f.line,
            "\"%1\" refers to its own table, which a relationship can't do; it was left out.",
            &[&label],
        );
    }
    let (a, b) = (&out.schema.tables[from], &out.schema.tables[to]);
    let (Some(fc), Some(tc)) = (
        f.columns.first().and_then(|c| a.column(c)),
        to_columns.first().and_then(|c| b.column(c)),
    ) else {
        return out.problem(
            f.line,
            "\"%1\" refers to a column that isn't here; there is no relationship for it.",
            &[&label],
        );
    };
    let r = SchemaRelationship {
        from_table: a.name.clone(),
        from_column: fc.name.clone(),
        to_table: b.name.clone(),
        to_column: tc.name.clone(),
        guessed: false,
        active: true,
    };
    add_relationship(r, f.line, out);
}

/// Adds a relationship that was written down, if its types fit and it isn't there yet.
pub fn add_relationship(r: SchemaRelationship, line: u32, out: &mut SchemaRead) {
    let kind = |table: &str, column: &str| {
        let c = out.schema.table(table).and_then(|t| t.column(column));
        c.map(|c| (c.data_type, c.guessed))
    };
    let (Some((a, a_guessed)), Some((b, b_guessed))) = (
        kind(&r.from_table, &r.from_column),
        kind(&r.to_table, &r.to_column),
    ) else {
        return;
    };
    let (from, to) = (
        format!("{}.{}", r.from_table, r.from_column),
        format!("{}.{}", r.to_table, r.to_column),
    );
    if a != b {
        // A type that was only worked out follows the other side.
        let set = |out: &mut SchemaRead, table: &str, column: &str, t: DataType| {
            let table = out.schema.tables.iter_mut().find(|x| same(&x.name, table));
            if let Some(c) =
                table.and_then(|t| t.columns.iter_mut().find(|c| same(&c.name, column)))
            {
                c.data_type = t;
            }
        };
        if a_guessed {
            set(out, &r.from_table, &r.from_column, b);
        } else if b_guessed {
            set(out, &r.to_table, &r.to_column, a);
        } else {
            return out.problem(
                line,
                "\"%1\" is %2 and \"%3\" is %4. Give them the same type to relate them.",
                &[&from, crate::type_name(a), &to, crate::type_name(b)],
            );
        }
    }
    if out.schema.relationships.iter().any(|o| o.same_columns(&r)) {
        return out.note(
            line,
            "\"%1\" and \"%2\" are related twice; one was left out.",
            &[&from, &to],
        );
    }
    if out.schema.relationships.len() < crate::MAX_RELATIONSHIPS {
        out.schema.relationships.push(r);
    }
}
