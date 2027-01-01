//! Reads a plain list of tables and columns, in the ways people write one down:
//!
//! ```text
//! Sales: OrderID, OrderDate date, Amount decimal(10,2)
//! Customer(CustomerID int, Name)
//!
//! Product
//!   ProductID int PK
//!   Name
//!
//! TABLE_NAME  COLUMN_NAME  DATA_TYPE      (a query's result, with tabs or commas)
//! Sales.CustomerID -> Customer.CustomerID
//! ```

use charted_model::DataType;

use crate::{Builder, SchemaColumn, SchemaRead, SchemaRelationship, guess, same, sql, sqltypes};

/// `from` and `to` as written, resolved once every table is known.
struct Link {
    line: u32,
    from: (String, String),
    to: (String, Option<String>),
}

struct Lines<'a> {
    list: Vec<(u32, &'a str)>,
}

pub fn read(text: &str, out: &mut SchemaRead) {
    let lines = Lines {
        list: (1..)
            .zip(text.lines())
            .filter(|(_, l)| !["--", "//"].iter().any(|c| l.trim_start().starts_with(c)))
            .collect(),
    };
    let mut links = Vec::new();
    let sheet = grid(&lines, out, &mut links) || dotted(&lines, out, &mut links);
    if !sheet {
        blocks(&lines, out, &mut links);
    }
    for l in &links {
        link(l, out);
    }
}

/// Text cut at `by` outside quotes and brackets.
fn cut(text: &str, by: char) -> Vec<&str> {
    let (mut out, mut start, mut depth) = (Vec::new(), 0, 0i32);
    let mut quote: Option<char> = None;
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '`' => quote = Some(c),
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                c if c == by && depth <= 0 => {
                    out.push(&text[start..i]);
                    start = i + c.len_utf8();
                }
                _ => {}
            },
        }
    }
    out.push(&text[start..]);
    out
}

/// A name without its quotes.
fn bare(text: &str) -> String {
    let t = text.trim();
    for (a, b) in [('"', '"'), ('`', '`'), ('[', ']'), ('\'', '\'')] {
        if t.len() > 1 && t.starts_with(a) && t.ends_with(b) {
            let inner = &t[1..t.len() - 1];
            if !inner.contains(b) {
                return inner.trim().to_string();
            }
        }
    }
    t.to_string()
}

/// The parts of `db.schema.table`, unquoted.
fn parts(text: &str) -> Vec<String> {
    cut(text.trim(), '.').into_iter().map(bare).collect()
}

/// Adds a column to the table it names, starting that table when it's new.
fn put(
    builders: &mut Vec<Builder>,
    table: Vec<String>,
    c: Column,
    line: u32,
    out: &mut SchemaRead,
    links: &mut Vec<Link>,
) {
    let is = |b: &Builder| {
        let t = &b.table;
        table.last().is_some_and(|n| same(n, &t.name))
            && table.iter().rev().nth(1).map(String::as_str) == t.schema.as_deref()
    };
    // The last one first: the columns of a table are together.
    let at = match builders.iter().rposition(is) {
        Some(at) => at,
        // One more than there can be, so that the rest are said to be left out.
        None if builders.len() > crate::MAX_TABLES => return,
        None => {
            builders.push(Builder::new(table, line));
            builders.len() - 1
        }
    };
    c.add(&mut builders[at], line, out, links);
}

/// A query's result: a header naming its columns, or two to four columns with tabs
/// between them (schema), table, column, (type).
fn grid(lines: &Lines, out: &mut SchemaRead, links: &mut Vec<Link>) -> bool {
    let rows: Vec<(u32, &str)> = (lines.list.iter().copied())
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    let Some((_, head)) = rows.first() else {
        return false;
    };
    let by = ['\t', ',', ';', '|']
        .into_iter()
        .find(|c| cut(head, *c).len() > 1);
    let Some(by) = by else { return false };
    let cells = |l: &str| -> Vec<String> { cut(l, by).into_iter().map(bare).collect() };
    let heads: Vec<String> = (cells(head).iter())
        .map(|h| h.to_lowercase().replace([' ', '_'], ""))
        .collect();
    let find = |names: &[&str]| heads.iter().position(|h| names.contains(&h.as_str()));
    let mut at = (
        find(&["tablename", "table"]),
        find(&["columnname", "column", "field", "fieldname"]),
        find(&["datatype", "type", "columntype"]),
        find(&["tableschema", "schemaname", "schema"]),
    );
    let mut from = 1;
    if at.0.is_none() || at.1.is_none() {
        // Without a header only tabs are clear enough, and tables that repeat.
        let n = heads.len();
        let same_width = rows.iter().all(|(_, l)| cells(l).len() == n);
        let table = if n == 4 { 1 } else { 0 };
        let first = |i: usize| rows.get(i).and_then(|(_, l)| cells(l).get(table).cloned());
        let repeats = (1..rows.len()).any(|i| first(i) == first(i - 1));
        if by != '\t' || !(2..=4).contains(&n) || !same_width || !repeats {
            return false;
        }
        at = (
            Some(table),
            Some(table + 1),
            (n > 2).then_some(table + 2),
            (n == 4).then_some(0),
        );
        from = 0;
    }
    let (Some(table), Some(column)) = (at.0, at.1) else {
        return false;
    };
    let mut builders = Vec::new();
    for (line, l) in &rows[from..] {
        let row = cells(l);
        let get = |i: Option<usize>| i.and_then(|i| row.get(i)).filter(|s| !s.is_empty());
        // The rule under psql's and sqlcmd's headers.
        if l.chars().all(|c| "-+|= \t,".contains(c)) {
            continue;
        }
        let (Some(t), Some(c)) = (get(Some(table)), get(Some(column))) else {
            out.problem(
                *line,
                "charted can't read \"%1\" here; it was left out.",
                &[l.trim()],
            );
            continue;
        };
        let mut name = parts(t);
        if let (Some(s), 1) = (get(at.3), name.len()) {
            name.insert(0, s.clone());
        }
        let c = Column {
            name: c.clone(),
            sql_type: get(at.2).cloned().unwrap_or_default(),
            ..Default::default()
        };
        put(&mut builders, name, c, *line, out, links);
    }
    finish(builders, out);
    true
}

/// Every line names its table: `Sales.Amount decimal`, `Sales[Amount]`.
fn dotted(lines: &Lines, out: &mut SchemaRead, links: &mut Vec<Link>) -> bool {
    /// The table, the column, and what comes after them.
    fn head(l: &str) -> Option<(Vec<String>, String, &str)> {
        let l = l.trim().trim_end_matches([',', ';']);
        if let Some(open) = l.find('[').filter(|o| *o > 0 && !l[..*o].ends_with('.')) {
            let close = open + l[open..].find(']')?;
            let table = parts(l[..open].trim().trim_matches('\''));
            return Some((
                table,
                l[open + 1..close].trim().to_string(),
                &l[close + 1..],
            ));
        }
        // The first word, quotes and all.
        let mut quote = None;
        let end = l
            .char_indices()
            .find(|(_, c)| {
                match quote {
                    Some(q) if *c == q => quote = None,
                    Some(_) => {}
                    None if "\"`".contains(*c) => quote = Some(*c),
                    None if *c == '[' => quote = Some(']'),
                    None => return c.is_whitespace(),
                }
                false
            })
            .map_or(l.len(), |(i, _)| i);
        let mut names = parts(&l[..end]);
        if names.len() < 2 || names.iter().any(String::is_empty) {
            return None;
        }
        let column = names.pop()?;
        Some((names, column, &l[end..]))
    }
    let rows: Vec<&(u32, &str)> = (lines.list.iter())
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    if rows.is_empty() || !rows.iter().all(|(_, l)| head(l).is_some()) {
        return false;
    }
    let mut builders = Vec::new();
    for (line, l) in rows {
        if arrow(l, *line, links) {
            continue;
        }
        let Some((table, column, rest)) = head(l) else {
            continue;
        };
        let mut c = Column::read(
            &format!("x {}", rest.trim_start_matches([':', ' ', '-'])),
            *line,
            out,
        );
        c.name = column;
        put(&mut builders, table, c, *line, out, links);
    }
    finish(builders, out);
    true
}

fn finish(builders: Vec<Builder>, out: &mut SchemaRead) {
    for b in builders {
        b.finish(out);
    }
}

/// `Sales.CustomerID -> Customer.CustomerID` on a line of its own.
fn arrow(l: &str, line: u32, links: &mut Vec<Link>) -> bool {
    let Some((a, b)) = ["->", "=>", "→"].iter().find_map(|x| l.split_once(x)) else {
        return false;
    };
    let field = |s: &str| {
        let s = s.trim().trim_end_matches([',', ';']);
        let s = match s.split_once('[') {
            Some((t, c)) if !t.is_empty() && !t.ends_with('.') => {
                format!("{}.{}", t.trim(), c.trim_end_matches(']'))
            }
            _ => s.to_string(),
        };
        let mut p = parts(&s);
        let column = p.pop()?;
        Some((p.pop()?, column))
    };
    let (Some(from), Some(to)) = (field(a), field(b)) else {
        return false;
    };
    links.push(Link {
        line,
        from,
        to: (to.0, Some(to.1)),
    });
    true
}

/// Tables with their columns after them: on the same line, or on the lines that follow.
fn blocks(lines: &Lines, out: &mut SchemaRead, links: &mut Vec<Link>) {
    let mut now: Option<Builder> = None;
    let mut blank = true;
    // Inside `Table (` … `)` over several lines.
    let mut inside = false;
    let indent = |l: &str| l.len() - l.trim_start().len();
    let titled = |l: &str| l.trim_start().starts_with("# ") || l.trim_start().starts_with("##");
    for (i, (line, raw)) in lines.list.iter().enumerate() {
        let line = *line;
        let mut l = raw.trim();
        if l.is_empty() {
            blank = true;
            continue;
        }
        if !inside && arrow(l, line, links) {
            continue;
        }
        if inside {
            let end = l.trim_end_matches(';').trim_end();
            // The bracket that closes the table, not one of a type.
            let closes = end.matches(')').count() > end.matches('(').count();
            // Anything can follow it on its line (") // sales").
            if closes && let Some(at) = end.rfind(')') {
                l = end[..at].trim();
            }
            if let Some(b) = &mut now {
                columns(l, line, b, out, links);
            }
            inside = !closes;
            blank = false;
            continue;
        }
        let bullet = l.starts_with(['-', '*', '•', '+'])
            && l.chars().nth(1).is_none_or(|c| c.is_whitespace());
        // `Name: …` and `Name(…)` start a table wherever they are, unless a type is what
        // follows (`amount: decimal`, `code (varchar(3))`).
        let named = (!bullet).then(|| heading(l)).flatten();
        if let Some((name, rest, open)) = named {
            finish(now.take().into_iter().collect(), out);
            let mut b = Builder::new(parts(name), line);
            columns(rest, line, &mut b, out, links);
            now = Some(b);
            inside = open;
            blank = false;
            continue;
        }
        let deeper = indent(raw) > 0;
        let next = lines.list.get(i + 1).map(|(_, l)| *l).unwrap_or("");
        let leads = !deeper
            && !bullet
            && cut(l, ',').len() == 1
            && (blank || titled(l) || indent(next) > 0 && now.is_some());
        if leads || now.is_none() {
            finish(now.take().into_iter().collect(), out);
            let mut name = l.trim_start_matches('#').trim().trim_end_matches(':');
            // "Table Sales", "## Sales"
            if let Some(rest) = name
                .get(..6)
                .filter(|p| p.eq_ignore_ascii_case("table "))
                .map(|_| &name[6..])
            {
                name = rest.trim();
            }
            // One line of names with nothing to say what table they are in.
            if cut(name, ',').len() > 1 {
                out.problem(
                    line,
                    "charted can't read \"%1\" here; it was left out.",
                    &[l],
                );
                blank = false;
                continue;
            }
            now = Some(Builder::new(parts(name), line));
        } else if let Some(b) = &mut now {
            let l = if bullet {
                l[l.chars().next().map_or(0, char::len_utf8)..].trim()
            } else {
                l
            };
            columns(l, line, b, out, links);
        }
        blank = false;
    }
    finish(now.into_iter().collect(), out);
}

/// `Name: a, b` or `Name(a, b)`: the name, the columns, and whether the bracket is still
/// open.
fn heading(l: &str) -> Option<(&str, &str, bool)> {
    let l = l.trim_end_matches(';').trim_end();
    if let [name, rest] = cut(l, ':').as_slice() {
        let rest = rest.trim();
        let typed = cut(rest, ',').len() == 1 && sqltypes::plain(rest).is_some();
        return (!typed && !name.trim().is_empty() && cut(name, ',').len() == 1).then_some((
            name.trim(),
            rest,
            false,
        ));
    }
    let open = l.find('(')?;
    let name = l[..open].trim();
    if name.is_empty() || cut(name, ',').len() > 1 {
        return None;
    }
    let depth = l.matches('(').count() as i32 - l.matches(')').count() as i32;
    if depth > 0 {
        return Some((name, l[open + 1..].trim(), true));
    }
    if !l.ends_with(')') || depth < 0 {
        return None;
    }
    let inner = l[open + 1..l.len() - 1].trim();
    // `code varchar(3)`, `amount (decimal)`, `price numeric(10, 2)`.
    let numbers = inner
        .chars()
        .all(|c| c.is_ascii_digit() || ", ".contains(c));
    let typed = sqltypes::plain(inner).is_some() || is_mark(inner);
    (!numbers && !typed).then_some((name, inner, false))
}

fn is_mark(text: &str) -> bool {
    ["pk", "fk", "primary key", "foreign key", "key"].contains(&text.trim().to_lowercase().as_str())
}

fn columns(text: &str, line: u32, b: &mut Builder, out: &mut SchemaRead, links: &mut Vec<Link>) {
    for piece in cut(text, ',') {
        if piece.trim().is_empty() {
            continue;
        }
        if b.full(line, out) {
            return;
        }
        Column::read(piece, line, out).add(b, line, out, links);
    }
}

/// A column as a list writes it.
#[derive(Default)]
struct Column {
    name: String,
    sql_type: String,
    key: bool,
    /// The table (and column) it refers to.
    to: Option<(String, Option<String>)>,
}

impl Column {
    /// `CustomerID int FK -> Customer.CustomerID`: a name, then perhaps a type and marks.
    fn read(text: &str, line: u32, out: &mut SchemaRead) -> Self {
        let mut c = Self::default();
        let mut text = text.trim().to_string();
        // Where it refers to.
        let low = text.to_lowercase();
        let marks = ["->", "=>", "→", " references ", " fk to "];
        // Lower case can change a letter's length: only cut where both agree.
        if let Some((at, m)) = (marks.iter())
            .find_map(|m| low.find(m).map(|at| (at, m)))
            .filter(|(at, m)| text.is_char_boundary(*at) && text.is_char_boundary(at + m.len()))
        {
            let to = text[at + m.len()..]
                .trim()
                .trim_end_matches(')')
                .to_string();
            text.truncate(at);
            let to = to.replace(['(', '['], ".");
            let mut p = parts(to.trim_end_matches([']', ';']));
            c.to = match p.len() {
                0 => None,
                1 => Some((p.remove(0), None)),
                _ => {
                    let column = p.pop();
                    p.pop().map(|t| (t, column))
                }
            };
        }
        // Marks at the end.
        loop {
            let low = text.to_lowercase();
            let mark = [
                "not null",
                "null",
                "primary key",
                "foreign key",
                "unique",
                "pk",
                "fk",
            ]
            .into_iter()
            .find_map(|m| {
                [format!("({m})"), format!("[{m}]"), format!(" {m}")]
                    .into_iter()
                    .find(|x| low.ends_with(x.as_str()) && low.len() == text.len())
                    .map(|x| (m, x.len()))
            });
            let Some((m, n)) = mark else { break };
            c.key |= matches!(m, "pk" | "primary key");
            text.truncate(text.len() - n);
            text = text.trim_end().to_string();
        }
        let text = text.trim();
        // A quoted name ends where its quote does.
        if let Some(q) = text.chars().next().filter(|q| "\"`[".contains(*q))
            && let Some(end) = text[1..].find(if q == '[' { ']' } else { q })
        {
            c.name = text[1..=end].trim().to_string();
            c.sql_type = text[end + 2..]
                .trim()
                .trim_start_matches([':', '-', ' '])
                .trim()
                .to_string();
            return c;
        }
        // `name: type`, `name - type`, `name (type)`.
        for by in [":", " - ", "\t"] {
            if let Some((a, b)) = text.split_once(by) {
                c.name = a.trim().to_string();
                c.sql_type = b.trim().to_string();
                return c;
            }
        }
        if let Some((a, b)) = text.strip_suffix(')').and_then(|t| t.split_once('('))
            && sqltypes::plain(b).is_some()
        {
            c.name = a.trim().to_string();
            c.sql_type = b.trim().to_string();
            return c;
        }
        // `name type`: the longest end that is a type.
        let spaces: Vec<usize> = (text.char_indices())
            .filter(|(_, c)| c.is_whitespace())
            .map(|(i, _)| i)
            .take(12)
            .collect();
        for at in spaces {
            let (a, b) = (text[..at].trim(), text[at..].trim());
            if sqltypes::plain(b).is_none() {
                continue;
            }
            // "Order Date" can be a name as well as "Order", a date.
            let capital = |s: &str| s.chars().next().is_some_and(char::is_uppercase);
            let lower = b.chars().skip(1).any(char::is_lowercase);
            if capital(a) && capital(b) && lower {
                out.note(
                    line,
                    "Read \"%1\" as the column \"%2\" with the type %3. Put the name in quotes if that's wrong.",
                    &[text, a, b],
                );
            }
            c.name = a.to_string();
            c.sql_type = b.to_string();
            return c;
        }
        c.name = text.to_string();
        c
    }

    fn add(self, b: &mut Builder, line: u32, out: &mut SchemaRead, links: &mut Vec<Link>) {
        if self.name.is_empty() {
            return;
        }
        let read = sqltypes::plain(&self.sql_type);
        let known = read.as_ref().and_then(|t| t.data_type);
        if known.is_none() && !self.sql_type.is_empty() {
            out.note(
                line,
                "charted doesn't know the type \"%1\", so \"%2\" is read as text. Change it if that's wrong.",
                &[&self.sql_type, &self.name],
            );
        }
        let guessed = self.sql_type.is_empty();
        let added = b.column(
            SchemaColumn {
                name: self.name.clone(),
                data_type: match known {
                    Some(t) => t,
                    None if guessed => guess::data_type(&self.name),
                    None => DataType::String,
                },
                sql_type: self.sql_type,
                guessed,
                unique: false,
                required: false,
                values: read.map(|t| t.values).unwrap_or_default(),
                range: None,
            },
            line,
            out,
        );
        if added && self.key {
            b.table.key.push(self.name.clone());
        }
        if added && let Some(to) = self.to {
            links.push(Link {
                line,
                from: (b.table.name.clone(), self.name),
                to,
            });
        }
    }
}

fn link(l: &Link, out: &mut SchemaRead) {
    let label = format!("{}.{}", l.from.0, l.from.1);
    let (Some(from), Some(to)) = (out.schema.table(&l.from.0), out.schema.table(&l.to.0)) else {
        let missing = if out.schema.table(&l.from.0).is_none() {
            &l.from.0
        } else {
            &l.to.0
        };
        return out.problem(
            l.line,
            "\"%1\" refers to the table \"%2\", which isn't here; there is no relationship for it.",
            &[&label, missing],
        );
    };
    if from == to {
        return out.note(
            l.line,
            "\"%1\" refers to its own table, which a relationship can't do; it was left out.",
            &[&label],
        );
    }
    // Without a column it's the key, or the column with the same name.
    let to_column = match &l.to.1 {
        Some(c) => to.column(c),
        None => to.single_key().or_else(|| to.column(&l.from.1)),
    };
    let (Some(a), Some(b)) = (from.column(&l.from.1), to_column) else {
        return out.problem(
            l.line,
            "\"%1\" refers to a column that isn't here; there is no relationship for it.",
            &[&label],
        );
    };
    let r = SchemaRelationship {
        from_table: from.name.clone(),
        from_column: a.name.clone(),
        to_table: to.name.clone(),
        to_column: b.name.clone(),
        guessed: false,
        active: true,
    };
    sql::add_relationship(r, l.line, out);
}
