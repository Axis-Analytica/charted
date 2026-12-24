//! Makes up rows that fit a schema: every key is unique, every foreign key has its row,
//! dates are in the last few years, and amounts, cities, names and statuses look like
//! what their columns are called. The same schema, seed and day give the same rows.
//!
//! Names of people, companies and products are put together from syllables and invented
//! words (`charted_samplegen::names`); only cities and countries are real. Email
//! addresses are at example.com and phone numbers in the range kept for fiction.

use std::collections::{HashMap, HashSet};

use charted_model::DataType;
use charted_samplegen::calendar::{civil_from_days, days_from_civil, weekday};
use charted_samplegen::names::{
    BRANDS, CATEGORIES, CITIES, COLORS, FIRST_ENDINGS, FIRST_SYLLABLES, LAST_ENDS, LAST_STARTS,
    PRODUCT_WORDS,
};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::{Schema, SchemaColumn, SchemaTable, same, sqltypes, words};

/// The most values made in all, so that the rows can travel in a file.
const MAX_CELLS: usize = 300_000;
/// Rows of a table that other tables look things up in, of one that joins others (orders)
/// and of one that only refers to others (order lines).
const LOOKUP: usize = 8;
const PARTY: usize = 240;
const ENTITY: usize = 90;
const HEADER: usize = 900;
const FACT: usize = 2_400;

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Num(f64),
    Bool(bool),
    Text(String),
    /// Days since 1970-01-01.
    Day(i64),
    /// Seconds since then.
    Moment(i64),
    /// Seconds since midnight.
    Clock(i64),
}

/// A table's rows, column by column in the schema's order.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    pub count: usize,
    pub columns: Vec<Vec<Cell>>,
}

/// Whether a table is a calendar: one row per day, made whole rather than at random.
pub fn is_date_table(schema: &Schema, t: &SchemaTable) -> bool {
    let about = words::about(&t.name);
    let named = about.iter().any(|w| w == "date" || w == "calendar")
        && about
            .iter()
            .all(|w| ["date", "calendar", "day"].contains(&w.as_str()));
    named
        && !schema
            .relationships
            .iter()
            .any(|r| same(&r.from_table, &t.name))
        && t.columns.iter().any(|c| {
            matches!(c.data_type, DataType::Date | DataType::DateTime)
                || t.key.iter().any(|k| same(k, &c.name)) && c.data_type == DataType::Int64
        })
}

/// Makes up rows for every table, in the schema's order. `today` is days since
/// 1970-01-01. The schema must have passed `Schema::check`.
pub fn make(schema: &Schema, seed: u64, today: i64) -> Vec<Rows> {
    let mut m = Maker::new(schema, seed, today);
    m.all();
    (m.made.into_iter())
        .zip(&m.counts)
        .map(|(columns, count)| Rows {
            count: *count,
            columns: columns.into_iter().map(Option::unwrap_or_default).collect(),
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Link {
    column: usize,
    to: usize,
    to_column: usize,
}

struct Maker<'a> {
    schema: &'a Schema,
    rng: ChaCha8Rng,
    today: i64,
    /// The first day of the calendar.
    first: i64,
    /// Per table: its foreign keys, the columns others refer to, whether it is a calendar.
    links: Vec<Vec<Link>>,
    targets: Vec<HashSet<usize>>,
    dates: Vec<bool>,
    counts: Vec<usize>,
    made: Vec<Vec<Option<Vec<Cell>>>>,
}

impl<'a> Maker<'a> {
    fn new(schema: &'a Schema, seed: u64, today: i64) -> Self {
        let index: HashMap<String, usize> = (schema.tables.iter().enumerate())
            .map(|(i, t)| (t.name.to_ascii_lowercase(), i))
            .collect();
        let n = schema.tables.len();
        let mut links: Vec<Vec<Link>> = vec![Vec::new(); n];
        let mut targets = vec![HashSet::new(); n];
        for r in &schema.relationships {
            let place = |table: &str, column: &str| {
                let t = *index.get(&table.to_ascii_lowercase())?;
                let c = (schema.tables[t].columns.iter()).position(|c| same(&c.name, column))?;
                Some((t, c))
            };
            let (Some((t, column)), Some((to, to_column))) = (
                place(&r.from_table, &r.from_column),
                place(&r.to_table, &r.to_column),
            ) else {
                continue;
            };
            targets[to].insert(to_column);
            // One column can have one source of values.
            if !links[t].iter().any(|l| l.column == column) {
                links[t].push(Link {
                    column,
                    to,
                    to_column,
                });
            }
        }
        let (year, _, _) = civil_from_days(today);
        let mut m = Self {
            dates: schema
                .tables
                .iter()
                .map(|t| is_date_table(schema, t))
                .collect(),
            schema,
            rng: ChaCha8Rng::seed_from_u64(seed),
            today,
            first: days_from_civil(year - 2, 1, 1),
            links,
            targets,
            counts: vec![0; n],
            made: schema
                .tables
                .iter()
                .map(|t| vec![None; t.columns.len()])
                .collect(),
        };
        m.count();
        m
    }

    /// How many rows each table gets.
    fn count(&mut self) {
        let days = {
            let (year, _, _) = civil_from_days(self.today);
            (days_from_civil(year + 1, 1, 1) - self.first) as usize
        };
        let tables = &self.schema.tables;
        let mut want: Vec<usize> = (tables.iter().enumerate())
            .map(|(i, t)| {
                if self.dates[i] {
                    return days;
                }
                let about = words::about(&t.name);
                let known = [PEOPLE, COMPANIES, PLACES, PRODUCTS]
                    .iter()
                    .any(|k| about.iter().any(|w| k.contains(&w.as_str())));
                let referred = !self.targets[i].is_empty();
                let dated = t.columns.iter().any(|c| c.data_type.is_temporal())
                    || self.links[i].iter().any(|l| self.dates[l.to]);
                let numbers = (t.columns.iter().enumerate()).any(|(k, c)| {
                    c.data_type.is_numeric()
                        && !is_key_like(&words::split(&c.name))
                        && !self.links[i].iter().any(|l| l.column == k)
                });
                match (self.links[i].len(), referred) {
                    (0, true) if names_of(&about).is_some() || t.columns.len() <= 2 && !known => {
                        names_of(&about).map_or(LOOKUP, |v| v.len().min(48))
                    }
                    (0, true) if is_party(&about) => PARTY,
                    (0, true) => ENTITY,
                    (0, false) if dated && numbers => FACT,
                    (0, false) => PARTY,
                    (n, true) if dated && (numbers || n > 1) => HEADER,
                    (_, true) if is_party(&about) => PARTY,
                    (_, true) => ENTITY,
                    // A table of pairs.
                    (_, false) if !dated && !numbers => HEADER,
                    (_, false) => FACT,
                }
            })
            .collect();
        // What refers to others has more rows than they do.
        for (i, links) in self.links.iter().enumerate() {
            if !self.targets[i].is_empty() || self.dates[i] {
                continue;
            }
            let most = links.iter().map(|l| want[l.to]).max().unwrap_or(0);
            if !links.is_empty() && want[i] <= most {
                want[i] = most + most / 2;
            }
        }
        let cells: usize = (tables.iter().zip(&want))
            .map(|(t, n)| t.columns.len() * n)
            .sum();
        if cells > MAX_CELLS {
            for (i, n) in want.iter_mut().enumerate() {
                if !self.dates[i] {
                    *n = (*n * MAX_CELLS / cells).max(20.min(*n));
                }
            }
        }
        // Never more than the keys can tell apart.
        for (i, t) in tables.iter().enumerate() {
            if self.dates[i] {
                continue;
            }
            for (k, c) in t.columns.iter().enumerate() {
                if self.single(i, k) {
                    want[i] = want[i].min(room(c));
                }
            }
        }
        // A key that is a foreign key too has at most as many rows as what it refers to.
        for _ in 0..tables.len().min(20) {
            let mut settled = true;
            for (i, links) in self.links.iter().enumerate() {
                for l in links {
                    if self.single(i, l.column) && want[i] > want[l.to] {
                        want[i] = want[l.to];
                        settled = false;
                    }
                }
            }
            if settled {
                break;
            }
        }
        self.counts = want;
    }

    /// Whether every row needs a value of its own in this column.
    fn single(&self, table: usize, column: usize) -> bool {
        let t = &self.schema.tables[table];
        let c = &t.columns[column];
        c.unique
            || self.targets[table].contains(&column)
            || t.single_key().is_some_and(|k| same(&k.name, &c.name))
    }

    /// Every table, after the ones it refers to.
    fn all(&mut self) {
        // The keys of all of them can be made at once, so tables that refer to each other
        // in a circle still match.
        for t in 0..self.counts.len() {
            self.keys(t);
        }
        let mut left: Vec<usize> = (0..self.counts.len()).filter(|t| !self.dates[*t]).collect();
        while !left.is_empty() {
            let done = |l: &Link| !left.contains(&l.to);
            let there = |l: &Link| self.made[l.to][l.to_column].is_some();
            let next = (left.iter())
                .position(|t| self.links[*t].iter().all(done))
                .or_else(|| (left.iter()).position(|t| self.links[*t].iter().all(there)))
                .unwrap_or(0);
            let t = left.remove(next);
            self.fill(t);
        }
    }

    /// The columns whose values are all different and don't come from another table.
    fn keys(&mut self, t: usize) {
        let table = &self.schema.tables[t];
        if self.dates[t] {
            return self.calendar(t);
        }
        for (k, c) in table.columns.iter().enumerate() {
            if self.made[t][k].is_none()
                && self.single(t, k)
                && !self.links[t].iter().any(|l| l.column == k)
            {
                let cells = self.unique(table, c, self.counts[t]);
                self.made[t][k] = Some(cells);
            }
        }
    }

    fn unique(&mut self, t: &SchemaTable, c: &SchemaColumn, count: usize) -> Vec<Cell> {
        let w = words::split(&c.name);
        let about = words::about(&t.name);
        let small = sqltypes::number_limit(&c.sql_type).unwrap_or(f64::MAX) < 1e6;
        // Numbers that look like numbers someone gave out, not like positions.
        let from = if is_plain_id(&w) || small { 1 } else { 1001 };
        let mut taken = HashSet::new();
        (0..count)
            .map(|i| {
                let n = i as i64;
                match c.data_type {
                    DataType::Int64 => Cell::Int(n + from),
                    DataType::Double | DataType::Decimal => Cell::Num((n + from) as f64),
                    DataType::Boolean => Cell::Bool(i % 2 == 1),
                    DataType::Date => Cell::Day(self.today - (count as i64 - 1 - n)),
                    DataType::DateTime | DataType::DateTimeTz => {
                        Cell::Moment((self.today - (count as i64 - n)) * 86_400 + 9 * 3_600)
                    }
                    DataType::Time => Cell::Clock(n * 60 % 86_400),
                    DataType::Binary | DataType::Unknown => Cell::Null,
                    DataType::String => {
                        if let Some(v) = c.values.get(i) {
                            return Cell::Text(v.clone());
                        }
                        let low = c.sql_type.to_ascii_lowercase();
                        if low.contains("uuid") || low.contains("uniqueidentifier") {
                            return Cell::Text(self.uuid());
                        }
                        let size = sqltypes::text_size(&c.sql_type).unwrap_or(usize::MAX);
                        let named = w.last().is_some_and(|l| {
                            ["name", "title", "description", "email", "label"].contains(&l.as_str())
                        });
                        let mut text = if named {
                            let row = Row::new(self, i);
                            self.words_for(&about, &w, &row, i)
                        } else {
                            code(&about, i, size)
                        };
                        if text.chars().count() > size {
                            text = code(&about, i, size);
                        }
                        // Two people can be given one name.
                        let mut again = 2;
                        while !taken.insert(text.clone()) {
                            text = match text.split_once('@') {
                                Some((a, b)) => format!("{a}{again}@{b}"),
                                None => format!("{text} {again}"),
                            };
                            again += 1;
                            if text.chars().count() > size {
                                text = code(&about, i + again, size);
                            }
                        }
                        Cell::Text(text)
                    }
                }
            })
            .collect()
    }

    fn uuid(&mut self) -> String {
        let (a, b): (u64, u64) = (self.rng.random(), self.rng.random());
        format!(
            "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
            a >> 32,
            (a >> 16) & 0xffff,
            a & 0xfff,
            0x8000 | (b >> 48) & 0x3fff,
            b & 0xffff_ffff_ffff
        )
    }

    /// A day in the years the rows are about: more of them lately, and before the year
    /// ends.
    fn day(&mut self) -> i64 {
        const SEASON: [f64; 12] = [
            0.66, 0.62, 0.72, 0.74, 0.82, 0.86, 0.80, 0.74, 0.80, 0.86, 1.0, 0.98,
        ];
        let span = (self.today - self.first).max(1) as f64;
        loop {
            let at = self.rng.random::<f64>();
            let day = self.first + (at * span) as i64;
            let (_, month, _) = civil_from_days(day);
            let chance = (0.62 + 0.38 * at) * SEASON[month as usize - 1];
            if self.rng.random::<f64>() < chance {
                return day;
            }
        }
    }

    /// The other columns of a table, once every key it refers to is there.
    fn fill(&mut self, t: usize) {
        let schema = self.schema;
        let table = &schema.tables[t];
        let about = words::about(&table.name);
        let count = self.counts[t];
        let links = self.links[t].clone();
        let names: Vec<Vec<String>> = table
            .columns
            .iter()
            .map(|c| words::split(&c.name))
            .collect();
        let has = |w: &str| names.iter().flatten().any(|x| x == w);
        let has_quantity = has("quantity") || has("qty") || has("units");
        // Some customers and products sell more than others, so that charts have a shape.
        let mut weights: HashMap<usize, Vec<f64>> = HashMap::new();
        for l in &links {
            if self.dates[l.to] || weights.contains_key(&l.to) {
                continue;
            }
            let mut sum = 0.0;
            let mut w: Vec<f64> = (0..self.counts[l.to])
                .map(|_| 0.25 + self.rng.random::<f64>().powi(2) * 2.0)
                .collect();
            for x in &mut w {
                sum += *x;
                *x = sum;
            }
            weights.insert(l.to, w);
        }
        // The parts of a key of several columns; the last one that is only a number counts
        // up within the others (line 1, 2, 3 of an order).
        let key: Vec<usize> = if table.key.len() > 1 {
            (0..names.len())
                .filter(|i| table.key.iter().any(|k| same(k, &table.columns[*i].name)))
                .collect()
        } else {
            Vec::new()
        };
        let counter = (key.iter().rev()).copied().find(|k| {
            table.columns[*k].data_type == DataType::Int64
                && !links.iter().any(|l| l.column == *k)
                && self.made[t][*k].is_none()
        });
        let mut seen: HashMap<String, i64> = HashMap::new();
        let open: Vec<usize> = (0..names.len())
            .filter(|i| self.made[t][*i].is_none())
            .collect();
        let singles: Vec<usize> = (links.iter())
            .map(|l| l.column)
            .filter(|c| self.single(t, *c))
            .collect();
        let count = (links.iter())
            .filter(|l| singles.contains(&l.column))
            .map(|l| self.counts[l.to])
            .fold(count, usize::min);
        let mut columns: Vec<Vec<Cell>> = vec![Vec::with_capacity(count); names.len()];
        let mut rows = 0;
        let mut tries = 0;
        while rows < count && tries < count * 6 + 100 {
            tries += 1;
            let row = Row::new(self, rows);
            let mut cells: HashMap<usize, Cell> = HashMap::new();
            let mut later = 0;
            for l in &links {
                if self.made[t][l.column].is_some() {
                    continue;
                }
                let n = self.counts[l.to];
                let at = if singles.contains(&l.column) {
                    rows
                } else if self.dates[l.to] {
                    // The first date is when it happened; others follow it.
                    let day = row.when + later;
                    later += self.rng.random_range(1..=9);
                    ((day - self.first).max(0) as usize).min(n.saturating_sub(1))
                } else {
                    let w = &weights[&l.to];
                    let x = self.rng.random::<f64>() * w.last().copied().unwrap_or(0.0);
                    w.partition_point(|s| *s <= x).min(n.saturating_sub(1))
                };
                let cell = (self.made[l.to][l.to_column].as_ref())
                    .and_then(|c| c.get(at))
                    .cloned()
                    // A circle of keys that are all foreign keys: both sides count alike.
                    .unwrap_or_else(|| fallback(table.columns[l.column].data_type, at));
                cells.insert(l.column, cell);
            }
            for i in &open {
                if cells.contains_key(i) || Some(*i) == counter {
                    continue;
                }
                let made = self.cell(&about, &table.columns[*i], &names[*i], &row, has_quantity);
                cells.insert(*i, made);
            }
            if !key.is_empty() {
                let of: Vec<Cell> = (key.iter().filter(|k| Some(**k) != counter))
                    .map(|k| match &self.made[t][*k] {
                        Some(c) => c[rows].clone(),
                        None => cells[k].clone(),
                    })
                    .collect();
                let n = seen.entry(format!("{of:?}")).or_insert(0);
                *n += 1;
                match counter {
                    Some(c) => {
                        cells.insert(c, Cell::Int(*n));
                    }
                    None if *n > 1 => continue,
                    None => {}
                }
            }
            for i in &open {
                columns[*i].push(cells.remove(i).unwrap_or(Cell::Null));
            }
            rows += 1;
        }
        // A key with no more combinations left ends the table there.
        self.counts[t] = rows;
        for i in 0..names.len() {
            match &mut self.made[t][i] {
                Some(c) => c.truncate(rows),
                none => *none = Some(std::mem::take(&mut columns[i])),
            }
        }
    }

    /// One value, by what its column is called and what type it has.
    fn cell(
        &mut self,
        about: &[String],
        c: &SchemaColumn,
        w: &[String],
        row: &Row,
        has_quantity: bool,
    ) -> Cell {
        let is = |x: &str| w.iter().any(|y| y == x);
        let any = |xs: &[&str]| xs.iter().any(|x| is(x));
        if !c.values.is_empty() && c.data_type == DataType::String {
            // The first of a list is the usual one.
            let at = self.rng.random::<f64>().powf(1.6) * c.values.len() as f64;
            return Cell::Text(c.values[(at as usize).min(c.values.len() - 1)].clone());
        }
        match c.data_type {
            DataType::Boolean => Cell::Bool(
                self.rng.random::<f64>()
                    < if any(&["active", "enabled", "current", "valid"]) {
                        0.9
                    } else {
                        0.25
                    },
            ),
            DataType::Date => Cell::Day(self.date(w, row)),
            DataType::DateTime | DataType::DateTimeTz => {
                let seconds = self.rng.random_range(8 * 3_600..20 * 3_600);
                Cell::Moment(self.date(w, row) * 86_400 + seconds)
            }
            DataType::Time => Cell::Clock(self.rng.random_range(8 * 60..20 * 60) * 60),
            DataType::Binary | DataType::Unknown => Cell::Null,
            DataType::Int64 => {
                let n = self.whole(w, row);
                let most = sqltypes::number_limit(&c.sql_type).unwrap_or(f64::MAX);
                Cell::Int(n.min(most as i64))
            }
            DataType::Double | DataType::Decimal => {
                let n = self.number(w, row, has_quantity);
                let most = sqltypes::number_limit(&c.sql_type).unwrap_or(f64::MAX);
                Cell::Num(n.clamp(-most, most))
            }
            DataType::String => {
                if !c.required && any(&["note", "notes", "comment", "comments", "remarks"]) {
                    if self.rng.random::<f64>() < 0.7 {
                        return Cell::Null;
                    }
                    return self.fitted(c, "Checked with the team.".into());
                }
                let text = self.words_for(about, w, row, row.index);
                self.fitted(c, text)
            }
        }
    }

    fn fitted(&self, c: &SchemaColumn, text: String) -> Cell {
        let size = sqltypes::text_size(&c.sql_type).unwrap_or(usize::MAX);
        Cell::Text(if text.chars().count() <= size {
            text
        } else {
            let cut: String = text.chars().take(size).collect();
            let cut = cut.trim_end().to_string();
            if size <= 3 { cut.to_uppercase() } else { cut }
        })
    }

    fn date(&mut self, w: &[String], row: &Row) -> i64 {
        let any = |xs: &[&str]| w.iter().any(|x| xs.contains(&x.as_str()));
        if any(&["birth", "dob", "born", "birthday"]) {
            return days_from_civil(1996, 1, 1) + self.rng.random_range(-16_000..3_000);
        }
        let after = if any(&["due", "expiry", "expires", "expiration"]) {
            30
        } else if any(&[
            "ship",
            "shipped",
            "shipping",
            "delivery",
            "delivered",
            "end",
            "closed",
            "close",
            "completed",
            "paid",
            "payment",
            "resolved",
            "updated",
            "modified",
            "return",
            "returned",
            "arrival",
        ]) {
            return (row.when + self.rng.random_range(1..=12)).min(self.today);
        } else {
            0
        };
        row.when + after
    }

    fn whole(&mut self, w: &[String], row: &Row) -> i64 {
        let any = |xs: &[&str]| w.iter().any(|x| xs.contains(&x.as_str()));
        let (year, month, day) = civil_from_days(row.when);
        if any(&["quantity", "qty", "units"]) {
            return row.quantity;
        }
        if any(&["year"]) {
            return i64::from(year);
        }
        if any(&["month"]) {
            return i64::from(month);
        }
        if any(&["quarter"]) {
            return i64::from(month.div_ceil(3));
        }
        if any(&["day"]) && !any(&["days"]) {
            return i64::from(day);
        }
        if is_key_like(w) {
            return self.rng.random_range(1..=50);
        }
        if any(&["age"]) {
            return self.rng.random_range(19..=78);
        }
        if any(&["rating", "stars", "satisfaction"]) {
            return [5, 4, 4, 5, 3, 4, 2, 5, 3, 1][self.rng.random_range(0..10)];
        }
        if any(&["score", "percent", "pct", "percentage", "discount"]) {
            return self.rng.random_range(0..=20) * 5;
        }
        if any(&[
            "stock",
            "inventory",
            "capacity",
            "headcount",
            "employees",
            "visits",
            "clicks",
        ]) {
            return self.rng.random_range(5..=480);
        }
        if any(MONEY) {
            return (row.price * row.quantity as f64).round() as i64;
        }
        self.rng.random_range(1..=100)
    }

    fn number(&mut self, w: &[String], row: &Row, has_quantity: bool) -> f64 {
        let any = |xs: &[&str]| w.iter().any(|x| xs.contains(&x.as_str()));
        let quantity = if has_quantity {
            row.quantity as f64
        } else {
            1.0
        };
        let amount = row.price * quantity * (1.0 - row.discount);
        let n = if any(&["rate", "ratio", "percent", "pct", "percentage", "share"]) {
            (self.rng.random::<f64>() * 40.0).round() / 100.0
        } else if any(&["discount"]) {
            if any(&["amount", "total", "value"]) {
                row.price * quantity * row.discount
            } else {
                row.discount
            }
        } else if any(&["latitude", "lat"]) {
            35.0 + self.rng.random::<f64>() * 25.0
        } else if any(&["longitude", "lng", "lon"]) {
            -10.0 + self.rng.random::<f64>() * 35.0
        } else if any(&["quantity", "qty", "units"]) {
            row.quantity as f64
        } else if any(&["cost", "costs"]) {
            let one = row.price * 0.58;
            if any(&["unit", "standard"]) {
                one
            } else {
                one * quantity
            }
        } else if any(&["price"]) || any(&["unit"]) {
            row.price
        } else if any(&["tax", "vat"]) {
            amount * 0.2
        } else if any(&["profit", "margin"]) {
            amount - row.price * 0.58 * quantity
        } else if any(&["freight", "shipping", "fee"]) {
            4.0 + self.rng.random::<f64>() * 21.0
        } else if any(&["budget", "target", "forecast", "salary", "goal", "quota"]) {
            (180.0 + self.rng.random::<f64>() * 740.0).round() * 100.0
        } else if any(&["score", "rating"]) {
            1.0 + self.rng.random::<f64>() * 4.0
        } else if any(MONEY) {
            amount
        } else {
            row.price
        };
        (n * 100.0).round() / 100.0
    }

    /// Text for a column of a table about `about`.
    fn words_for(&mut self, about: &[String], w: &[String], row: &Row, i: usize) -> String {
        let last = w.last().map(String::as_str).unwrap_or("");
        let is = |x: &str| w.iter().any(|y| y == x);
        let any = |xs: &[&str]| xs.iter().any(|x| is(x));
        let place = CITIES[row.place];
        let person = format!("{} {}", row.first, row.last);
        if any(&["email", "mail"]) {
            return format!(
                "{}.{}@example.com",
                row.first.to_lowercase(),
                row.last.to_lowercase()
            );
        }
        if any(&["phone", "mobile", "fax", "telephone"]) {
            return format!("555-01{:02}", self.rng.random_range(0..100));
        }
        if any(&["url", "website", "link", "web"]) {
            return format!("https://example.com/{}", row.last.to_lowercase());
        }
        if any(&["zip", "postcode", "zipcode", "postal"]) {
            return format!("{:05}", self.rng.random_range(10_000..99_999));
        }
        if any(&["address", "street"]) {
            return format!("{} {} Street", self.rng.random_range(1..200), row.last);
        }
        if is("city") || is("town") {
            return place.0.into();
        }
        if is("country") && !is("code") {
            return place.1.into();
        }
        if any(&["region", "continent", "territory", "area"]) {
            return place.2.into();
        }
        if is("first") || is("given") || is("forename") {
            return row.first.clone();
        }
        if is("last") || is("surname") || is("family") {
            return row.last.clone();
        }
        if is("month") {
            let (_, month, _) = civil_from_days(row.when);
            return MONTHS[month as usize - 1].into();
        }
        if is("quarter") {
            let (_, month, _) = civil_from_days(row.when);
            return format!("Q{}", month.div_ceil(3));
        }
        if any(&["weekday", "day"]) {
            return DAYS[weekday(row.when) as usize - 1].into();
        }
        // A product's category is that of its name.
        let kind = CATEGORIES[row.kind % CATEGORIES.len()];
        let product = about.iter().any(|x| PRODUCTS.contains(&x.as_str())) && about.len() == 1;
        if product && is("category") {
            return kind.0.into();
        }
        if product && is("subcategory") {
            return kind.1[row.kind / CATEGORIES.len() % kind.1.len()].into();
        }
        // A list the column's own name is about: status, channel, currency.
        if let Some(v) = names_of(w) {
            let at = (self.rng.random::<f64>().powf(1.5) * v.len() as f64) as usize;
            return v[at.min(v.len() - 1)].clone();
        }
        // The name of the thing the table is about, or of what the column says it is.
        let names = ["name", "title", "label", "description", "fullname", "full"];
        if names.contains(&last) || w.iter().all(|x| about.contains(&words::singular(x))) {
            let of: Vec<String> = (w.iter())
                .filter(|x| !names.contains(&x.as_str()) && x.as_str() != "display")
                .map(|x| words::singular(x))
                .collect();
            let of = if of.is_empty() { about } else { &of };
            if let Some(v) = names_of(of) {
                return (v.get(i).cloned())
                    .unwrap_or_else(|| format!("{} {}", v[i % v.len()], i / v.len() + 1));
            }
            if of.iter().any(|x| PEOPLE.contains(&x.as_str())) {
                return person;
            }
            if of.iter().any(|x| COMPANIES.contains(&x.as_str())) {
                return company(row);
            }
            if of.iter().any(|x| PLACES.contains(&x.as_str())) {
                return place.0.into();
            }
            if of.iter().any(|x| PRODUCTS.contains(&x.as_str())) {
                return format!(
                    "{} {}",
                    PRODUCT_WORDS[row.word % PRODUCT_WORDS.len()],
                    kind.1[row.kind / CATEGORIES.len() % kind.1.len()]
                );
            }
            let thing = of.iter().map(|x| capital(x)).collect::<Vec<_>>().join(" ");
            return format!("{thing} {}", i + 1);
        }
        if w.iter().any(|x| PEOPLE.contains(&x.as_str())) && !is_key_like(w) {
            return person;
        }
        if w.iter().any(|x| COMPANIES.contains(&x.as_str())) && !is_key_like(w) {
            return company(row);
        }
        if is_key_like(w) || matches!(last, "number" | "no" | "sku" | "reference" | "ref") {
            let of: Vec<String> = (w.iter())
                .filter(|x| !is_key_like(std::slice::from_ref(x)))
                .cloned()
                .collect();
            let of = if of.is_empty() { about } else { &of };
            return code(of, i, usize::MAX);
        }
        // Anything else is a handful of groups, which is what a report can show.
        let thing = w.iter().map(|x| capital(x)).collect::<Vec<_>>().join(" ");
        let at = (self.rng.random::<f64>().powf(1.4) * 5.0) as u8;
        format!("{thing} {}", char::from(b'A' + at.min(4)))
    }

    /// One row per day, with what each column says about it.
    fn calendar(&mut self, t: usize) {
        let table = &self.schema.tables[t];
        for (k, c) in table.columns.iter().enumerate() {
            if self.made[t][k].is_some() {
                continue;
            }
            let w = words::split(&c.name);
            let single = self.single(t, k);
            let cells = (0..self.counts[t] as i64)
                .map(|i| calendar_cell(c, &w, single, self.first + i, i))
                .collect();
            self.made[t][k] = Some(cells);
        }
    }
}

fn calendar_cell(c: &SchemaColumn, w: &[String], single: bool, day: i64, i: i64) -> Cell {
    let (year, month, dom) = civil_from_days(day);
    let (year, month, dom) = (i64::from(year), i64::from(month), i64::from(dom));
    let is = |x: &str| w.iter().any(|y| y == x);
    let quarter = (month + 2) / 3;
    let number = || {
        if single || is_key_like(w) {
            return year * 10_000 + month * 100 + dom;
        }
        if is("month") {
            return if is("year") {
                year * 100 + month
            } else {
                month
            };
        }
        if is("quarter") {
            return quarter;
        }
        if is("week") && !is("day") {
            return (day - days_from_civil(year as i32, 1, 1)) / 7 + 1;
        }
        if is("weekday") || is("day") && is("week") {
            return i64::from(weekday(day));
        }
        if is("day") && is("year") {
            return day - days_from_civil(year as i32, 1, 1) + 1;
        }
        if is("year") {
            return year;
        }
        if is("day") { dom } else { i + 1 }
    };
    let name = MONTHS[month as usize - 1];
    let weekday_name = DAYS[weekday(day) as usize - 1];
    match c.data_type {
        DataType::Date => Cell::Day(day),
        DataType::DateTime | DataType::DateTimeTz => Cell::Moment(day * 86_400),
        DataType::Time => Cell::Clock(0),
        DataType::Boolean => Cell::Bool(match () {
            _ if is("weekend") => weekday(day) > 5,
            _ if is("weekday") || is("workday") || is("working") || is("business") => {
                weekday(day) <= 5
            }
            _ => false,
        }),
        DataType::Int64 => Cell::Int(number()),
        DataType::Double | DataType::Decimal => Cell::Num(number() as f64),
        DataType::Binary | DataType::Unknown => Cell::Null,
        DataType::String => {
            let text = if single || is("date") {
                format!("{year:04}-{month:02}-{dom:02}")
            } else if is("month") && is("year") {
                format!("{} {year}", &name[..3])
            } else if is("month") {
                name.into()
            } else if is("quarter") && is("year") {
                format!("Q{quarter} {year}")
            } else if is("quarter") {
                format!("Q{quarter}")
            } else if is("day") || is("weekday") {
                weekday_name.into()
            } else if is("season") {
                ["Winter", "Spring", "Summer", "Autumn"][(month % 12 / 3) as usize].into()
            } else if is("year") {
                year.to_string()
            } else {
                name.into()
            };
            let size = sqltypes::text_size(&c.sql_type).unwrap_or(usize::MAX);
            Cell::Text(text.chars().take(size).collect())
        }
    }
}

/// What a row's columns share, so that they agree: a city with its country, an amount
/// with its price and quantity.
struct Row {
    index: usize,
    when: i64,
    place: usize,
    first: String,
    last: String,
    price: f64,
    quantity: i64,
    discount: f64,
    kind: usize,
    word: usize,
}

impl Row {
    fn new(m: &mut Maker, index: usize) -> Self {
        let when = m.day();
        let r = &mut m.rng;
        let pick = |r: &mut ChaCha8Rng, v: &[&str]| v[r.random_range(0..v.len())].to_string();
        // Most things are cheap and a few are not.
        let price = (8.0 * (r.random::<f64>() * 3.6).exp()).round() - 0.05;
        Self {
            index,
            when,
            place: r.random_range(0..CITIES.len()),
            first: pick(r, FIRST_SYLLABLES) + &pick(r, FIRST_ENDINGS),
            last: pick(r, LAST_STARTS) + &pick(r, LAST_ENDS),
            price: price.max(1.0),
            quantity: [1, 1, 1, 2, 2, 3, 4, 5, 6, 10][r.random_range(0..10)],
            discount: [0.0, 0.0, 0.0, 0.0, 0.05, 0.1, 0.15, 0.25][r.random_range(0..8)],
            // Each category in turn, so that a short table has all of them.
            kind: index % CATEGORIES.len() + CATEGORIES.len() * r.random_range(0..200),
            word: r.random_range(0..1_000),
        }
    }
}

const MONEY: &[&str] = &[
    "amount", "total", "sales", "revenue", "value", "net", "gross", "spend", "income", "expense",
    "balance", "subtotal", "turnover",
];
const PEOPLE: &[&str] = &[
    "customer",
    "person",
    "employee",
    "user",
    "contact",
    "member",
    "patient",
    "student",
    "staff",
    "driver",
    "agent",
    "rep",
    "representative",
    "salesperson",
    "seller",
    "teacher",
    "doctor",
    "author",
    "client",
    "manager",
    "owner",
    "assignee",
    "buyer",
    "candidate",
];
const COMPANIES: &[&str] = &[
    "supplier",
    "vendor",
    "company",
    "account",
    "partner",
    "manufacturer",
    "organization",
    "organisation",
    "carrier",
    "shipper",
    "distributor",
    "tenant",
];
const PLACES: &[&str] = &[
    "store",
    "shop",
    "branch",
    "warehouse",
    "site",
    "location",
    "office",
    "facility",
    "plant",
    "city",
    "clinic",
    "school",
];
const PRODUCTS: &[&str] = &["product", "item", "article", "part", "material", "sku"];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

fn is_party(about: &[String]) -> bool {
    about.iter().any(|w| PEOPLE.contains(&w.as_str()))
}

fn company(row: &Row) -> String {
    const ENDS: [&str; 5] = ["Trading", "Supply", "Works", "Group", "Partners"];
    format!("{} {}", row.last, ENDS[row.kind % ENDS.len()])
}

/// The usual values of something people keep a list of, by the last of its words that
/// says what it is.
fn names_of(w: &[String]) -> Option<Vec<String>> {
    let own = |v: &[&str]| Some(v.iter().map(|s| s.to_string()).collect());
    let of = (w.iter().rev())
        .find(|x| !["name", "code", "type", "description"].contains(&x.as_str()))
        .or(w.last())?;
    let of = words::singular(of);
    let kinds = w.last().is_some_and(|x| x == "type");
    match of.as_str() {
        "status" | "state" if !kinds => {
            own(&["Completed", "Open", "In progress", "On hold", "Cancelled"])
        }
        "stage" => own(&["Qualified", "Proposal", "Negotiation", "Won", "Lost"]),
        "priority" | "severity" => own(&["Medium", "Low", "High", "Urgent"]),
        "channel" => own(&["Online", "Store", "Partner", "Phone"]),
        "segment" => own(&["Consumer", "Small business", "Enterprise", "Public sector"]),
        "category" | "group" => Some(CATEGORIES.iter().map(|c| c.0.to_string()).collect()),
        "subcategory" => Some(
            (CATEGORIES.iter().flat_map(|c| c.1))
                .map(|s| s.to_string())
                .collect(),
        ),
        "department" => own(&[
            "Sales",
            "Operations",
            "Finance",
            "Marketing",
            "Support",
            "People",
        ]),
        "currency" => own(&["USD", "EUR", "GBP", "DKK", "SEK", "CAD"]),
        "gender" | "sex" => own(&["Female", "Male", "Other"]),
        "brand" => own(BRANDS),
        "color" | "colour" => own(COLORS),
        "size" => own(&["Medium", "Large", "Small", "Extra large"]),
        "country" => {
            let mut v: Vec<String> = Vec::new();
            for c in CITIES {
                if !v.iter().any(|x| x == c.1) {
                    v.push(c.1.into());
                }
            }
            Some(v)
        }
        "city" => Some(CITIES.iter().map(|c| c.0.to_string()).collect()),
        "region" | "territory" => own(&["North", "South", "East", "West", "Central"]),
        "payment" | "method" => own(&["Card", "Bank transfer", "Invoice", "Cash"]),
        "source" | "medium" => own(&["Search", "Referral", "Email", "Social", "Direct"]),
        "role" | "position" | "job" => own(&[
            "Specialist",
            "Manager",
            "Analyst",
            "Coordinator",
            "Director",
        ]),
        "tier" | "level" | "plan" | "class" => own(&["Standard", "Basic", "Premium"]),
        "reason" => own(&["Changed mind", "Damaged", "Late", "Wrong item"]),
        "language" => own(&["English", "Danish", "German", "French", "Spanish"]),
        "unit" | "uom" => own(&["Each", "Box", "Pallet"]),
        "month" => own(&MONTHS),
        "weekday" => own(&DAYS),
        "quarter" => own(&["Q1", "Q2", "Q3", "Q4"]),
        _ if kinds => own(&["Standard", "Express", "Special", "Internal"]),
        _ => None,
    }
}

fn is_plain_id(w: &[String]) -> bool {
    w.last()
        .is_some_and(|l| ["id", "key", "sk"].contains(&l.as_str()))
}

fn is_key_like(w: &[String]) -> bool {
    w.last()
        .is_some_and(|l| ["id", "key", "sk", "code", "guid", "uuid"].contains(&l.as_str()))
}

fn capital(w: &str) -> String {
    let mut c = w.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// A code like CUS-0001, or only letters and digits where there is no room for that.
fn code(about: &[String], i: usize, size: usize) -> String {
    let letters: String = (about.last().map(String::as_str).unwrap_or("x").chars())
        .filter(char::is_ascii_alphabetic)
        .take(3)
        .collect::<String>()
        .to_uppercase();
    let long = format!("{letters}-{:04}", i + 1);
    if long.len() <= size {
        return long;
    }
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut n = i;
    let mut out = Vec::new();
    for _ in 0..size.min(8) {
        out.push(DIGITS[n % DIGITS.len()]);
        n /= DIGITS.len();
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

/// How many different values a key can have.
fn room(c: &SchemaColumn) -> usize {
    if !c.values.is_empty() {
        return c.values.len();
    }
    match c.data_type {
        DataType::Boolean => 2,
        DataType::Binary | DataType::Unknown => usize::MAX,
        DataType::Time => 1_440,
        DataType::Int64 | DataType::Double | DataType::Decimal => {
            sqltypes::number_limit(&c.sql_type).map_or(usize::MAX, |n| n.max(1.0) as usize)
        }
        DataType::String => match sqltypes::text_size(&c.sql_type) {
            Some(n) if n < 6 => 36usize.pow(n.max(1) as u32),
            _ => usize::MAX,
        },
        _ => usize::MAX,
    }
}

/// The value a key of this type has at a row, for keys that refer to each other.
fn fallback(t: DataType, i: usize) -> Cell {
    match t {
        DataType::Int64 => Cell::Int(i as i64 + 1),
        DataType::Double | DataType::Decimal => Cell::Num(i as f64 + 1.0),
        DataType::String => Cell::Text(format!("ROW-{:04}", i + 1)),
        _ => Cell::Null,
    }
}
