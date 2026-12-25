//! What makes the rows of a schema agree with each other: a target is near what was sold,
//! last year is near this year, a budget is that of the departments that spend.
//!
//! What a number is comes from its name; what it goes with, from the relationships. A plan
//! (budget, target, forecast) is worked out from the rows it is a plan for, in one of three
//! places: a column beside the actual one, a table of its own by month and by what both
//! refer to, or a column on what the actual rows refer to (a quota on a sales person).

use super::*;

const PLAN: &[&str] = &[
    "budget",
    "budgeted",
    "target",
    "forecast",
    "goal",
    "quota",
    "plan",
    "planned",
    "projected",
    "expected",
    "estimate",
    "estimated",
];
const BEFORE: &[&str] = &["previous", "prior", "prev", "ly", "py"];
const PERIOD: &[&str] = &[
    "year",
    "yearly",
    "annual",
    "month",
    "monthly",
    "quarter",
    "quarterly",
    "week",
    "weekly",
    "period",
];
/// Not amounts that add up to anything.
const NOT_A_SUM: &[&str] = &[
    "price",
    "unit",
    "discount",
    "tax",
    "vat",
    "rate",
    "ratio",
    "percent",
    "pct",
    "percentage",
    "share",
    "freight",
    "shipping",
    "fee",
];
/// The most rows of a table of targets.
const PLANS: usize = 7_200;

fn any(w: &[String], of: &[&str]) -> bool {
    w.iter().any(|x| of.contains(&x.as_str()))
}

pub(super) fn is_plan(w: &[String]) -> bool {
    any(w, PLAN)
}

/// Of the year (or month) before.
fn is_before(w: &[String]) -> bool {
    any(w, BEFORE) || any(w, &["last"]) && any(w, PERIOD)
}

/// A column of the same row to stay near.
#[derive(Clone, Copy)]
pub(super) struct Like {
    pub column: usize,
    pub of: usize,
    pub before: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Grain {
    Month,
    Quarter,
    Year,
    Whole,
}

/// How a column of the plan is found from a row of the actual table: through these links
/// (table and column), to that row or to a text on it.
#[derive(Clone)]
struct Dimension {
    column: usize,
    path: Vec<(usize, usize)>,
    text: Option<(usize, usize)>,
    /// The most values it can have.
    of: usize,
}

/// A table that holds the plan for another.
#[derive(Clone)]
pub(super) struct Against {
    actual: usize,
    /// Its numbers, and those of the actual table they are for.
    columns: Vec<(usize, usize)>,
    dimensions: Vec<Dimension>,
    grain: Grain,
}

/// A row of such a table, as far as the actual rows decide it.
pub(super) struct Planned {
    pub when: i64,
    pub at: HashMap<usize, usize>,
    pub cells: HashMap<usize, Cell>,
}

impl Maker<'_> {
    fn words_of(&self, t: usize) -> Vec<Vec<String>> {
        (self.schema.tables[t].columns.iter())
            .map(|c| words::split(&c.name))
            .collect()
    }

    /// Whether a column is a number that says how much, not which.
    fn measures(&self, t: usize, c: usize, w: &[String]) -> bool {
        self.schema.tables[t].columns[c].data_type.is_numeric()
            && !is_key_like(w)
            && !self.single(t, c)
            && !self.links[t].iter().any(|l| l.column == c)
    }

    /// The actual number in table `t` that one called `w` is the plan or the past of.
    fn actual_for(&self, t: usize, w: &[String], names: &[Vec<String>]) -> Option<usize> {
        let subject: Vec<&String> = (w.iter())
            .filter(|x| {
                !any(std::slice::from_ref(*x), PLAN)
                    && !any(std::slice::from_ref(*x), BEFORE)
                    && !any(std::slice::from_ref(*x), PERIOD)
                    && !["last", "actual"].contains(&x.as_str())
            })
            .collect();
        let money = subject.iter().all(|x| MONEY.contains(&x.as_str()));
        let score = |c: usize| -> i32 {
            let of = &names[c];
            if !self.measures(t, c, of) || is_plan(of) || is_before(of) {
                return 0;
            }
            let shared = subject.iter().filter(|x| of.contains(x)).count() as i32;
            if shared > 0 {
                return 100 * shared - of.len() as i32;
            }
            if !money || any(of, NOT_A_SUM) {
                return 0;
            }
            if any(of, &["actual"]) && unit_of(of).is_none() {
                4
            } else if any(of, MONEY) {
                3
            } else if any(of, &["cost", "costs"]) {
                2
            } else {
                0
            }
        };
        (0..names.len())
            .filter(|c| score(*c) > 0)
            // The first of the best.
            .max_by_key(|c| (score(*c), std::cmp::Reverse(*c)))
    }

    /// The columns that follow another one of their row.
    pub(super) fn likes(&self, t: usize) -> Vec<Like> {
        let names = self.words_of(t);
        (0..names.len())
            .filter(|c| self.measures(t, *c, &names[*c]))
            .filter(|c| is_plan(&names[*c]) || is_before(&names[*c]))
            .filter_map(|column| {
                Some(Like {
                    column,
                    of: self.actual_for(t, &names[column], &names)?,
                    before: is_before(&names[column]),
                })
            })
            .collect()
    }

    /// The numbers of a table that are a plan with no actual one beside them.
    fn plans(&self, t: usize) -> Vec<usize> {
        let names = self.words_of(t);
        let likes = self.likes(t);
        let about = is_plan(&words::about(&self.schema.tables[t].name));
        (0..names.len())
            .filter(|c| {
                let w = &names[*c];
                self.measures(t, *c, w)
                    && !likes.iter().any(|l| l.column == *c)
                    && !any(w, &["rate", "ratio", "percent", "pct", "percentage"])
                    && (is_plan(w)
                        || about
                            && (any(w, MONEY)
                                || any(w, &["cost", "costs", "quantity", "qty", "units"])))
            })
            .collect()
    }

    /// The tables a row of `t` leads to one row of, nearest first, and how.
    fn reach(&self, t: usize) -> Vec<(usize, Vec<(usize, usize)>)> {
        let mut out = vec![(t, Vec::new())];
        let mut i = 0;
        while i < out.len() {
            let (at, path) = out[i].clone();
            for l in &self.links[at] {
                if !self.dates[l.to] && !out.iter().any(|(x, _)| *x == l.to) {
                    let mut path = path.clone();
                    path.push((at, l.column));
                    out.push((l.to, path));
                }
            }
            i += 1;
        }
        out
    }

    fn is_dated(&self, t: usize) -> bool {
        self.links[t].iter().any(|l| self.dates[l.to])
            || (self.schema.tables[t].columns.iter()).any(|c| c.data_type.is_temporal())
    }

    /// What table `t` is the plan for, if it is one.
    pub(super) fn against(&self, t: usize) -> Option<Against> {
        let plans = self.plans(t);
        if plans.is_empty() || self.dates[t] {
            return None;
        }
        // One row for each of something is a plan on that (`settle_quotas`).
        if self.links[t].iter().any(|l| self.single(t, l.column)) {
            return None;
        }
        let names = self.words_of(t);
        let about = words::about(&self.schema.tables[t].name);
        let named = |x: &str| names.iter().any(|w| any(w, &[x]));
        let grain = if self.is_dated(t) || named("month") {
            Grain::Month
        } else if named("quarter") {
            Grain::Quarter
        } else if named("year") {
            Grain::Year
        } else {
            Grain::Whole
        };
        let mut best: Option<((usize, usize), Against)> = None;
        for actual in 0..self.schema.tables.len() {
            let other = words::about(&self.schema.tables[actual].name);
            if actual == t || self.dates[actual] || is_plan(&other) {
                continue;
            }
            let theirs = self.words_of(actual);
            let columns: Vec<(usize, usize)> = (plans.iter())
                .filter_map(|c| Some((*c, self.actual_for(actual, &names[*c], &theirs)?)))
                .collect();
            let reach = self.reach(actual);
            // What the actual rows refer to isn't a table of its own beside them.
            if columns.is_empty() || reach.iter().any(|(x, _)| *x == t) {
                continue;
            }
            let dated = reach.iter().any(|(x, _)| self.is_dated(*x));
            if grain != Grain::Whole && !dated {
                continue;
            }
            let dimensions: Vec<Dimension> = (0..names.len())
                .filter_map(|column| {
                    if let Some(l) = self.links[t].iter().find(|l| l.column == column) {
                        let (_, path) = reach.iter().find(|(x, _)| *x == l.to)?;
                        return Some(Dimension {
                            column,
                            path: path.clone(),
                            text: None,
                            of: self.counts[l.to],
                        });
                    }
                    let c = &self.schema.tables[t].columns[column];
                    if c.data_type != DataType::String || self.single(t, column) {
                        return None;
                    }
                    reach.iter().find_map(|(x, path)| {
                        let there = (self.schema.tables[*x].columns.iter())
                            .position(|o| o.data_type == c.data_type && same(&o.name, &c.name))?;
                        Some(Dimension {
                            column,
                            path: path.clone(),
                            text: Some((*x, there)),
                            of: 8,
                        })
                    })
                })
                .collect();
            if dimensions.is_empty() && grain == Grain::Whole {
                continue;
            }
            // The one that shares the most, then the one with its name in this one's.
            let alike = other.iter().filter(|w| about.contains(w)).count();
            let fit = (dimensions.len(), alike);
            if best.as_ref().is_none_or(|(b, _)| fit > *b) {
                best = Some((
                    fit,
                    Against {
                        actual,
                        columns,
                        dimensions,
                        grain,
                    },
                ));
            }
        }
        best.map(|(_, a)| a)
    }

    /// The most rows such a table gets.
    pub(super) fn plan_count(&self, a: &Against) -> usize {
        let periods = match a.grain {
            Grain::Month => 36,
            Grain::Quarter => 12,
            Grain::Year => 3,
            Grain::Whole => 1,
        };
        (a.dimensions.iter())
            .fold(periods, |n: usize, d| n.saturating_mul(d.of.max(1)))
            .min(PLANS)
    }

    /// The row of the table at the end of `path` that a row of its first table leads to.
    fn follow(&self, path: &[(usize, usize)], row: usize) -> Option<usize> {
        path.iter().try_fold(row, |i, (t, c)| {
            self.at[*t].get(c).and_then(|v| v.get(i)).copied()
        })
    }

    fn amount(&self, t: usize, c: usize, row: usize) -> f64 {
        match self.made[t][c].as_ref().and_then(|v| v.get(row)) {
            Some(Cell::Num(n)) => *n,
            Some(Cell::Int(n)) => *n as f64,
            _ => 0.0,
        }
    }

    /// The rows of a plan: for each group of the actual rows, what it did in the year, a
    /// little more or less, over the year's months as all of them go. The year that isn't
    /// over has a plan for all of it.
    pub(super) fn planned(&mut self, t: usize) -> Option<Vec<Planned>> {
        let a = self.against[t].clone()?;
        let most = self.counts[t];
        let (first_year, _, _) = civil_from_days(self.first);
        let (this_year, this_month, _) = civil_from_days(self.today);
        let years = (this_year - first_year + 1).max(1) as usize;
        struct Group {
            at: Vec<(usize, usize)>,
            cells: Vec<(usize, Cell)>,
            /// By year, each column's sum.
            sums: Vec<Vec<f64>>,
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut season = [0.0f64; 12];
        for row in 0..self.counts[a.actual] {
            let (year, month, _) = civil_from_days(self.when[a.actual][row]);
            let mut at = Vec::new();
            let mut cells = Vec::new();
            for d in &a.dimensions {
                let there = self.follow(&d.path, row)?;
                match d.text {
                    None => at.push((d.column, there)),
                    Some((x, c)) => {
                        cells.push((d.column, self.made[x][c].as_ref()?.get(there)?.clone()));
                    }
                }
            }
            let g = *index.entry(format!("{at:?}{cells:?}")).or_insert_with(|| {
                groups.push(Group {
                    at,
                    cells,
                    sums: vec![vec![0.0; a.columns.len()]; years],
                });
                groups.len() - 1
            });
            let y = ((year - first_year).max(0) as usize).min(years - 1);
            for (k, (_, c)) in a.columns.iter().enumerate() {
                let n = self.amount(a.actual, *c, row);
                groups[g].sums[y][k] += n;
                if k == 0 && (year < this_year || this_month == 12) {
                    season[month as usize - 1] += n;
                }
            }
        }
        if groups.is_empty() {
            return None;
        }
        let whole: f64 = season.iter().sum();
        for s in &mut season {
            // Never a month without any.
            *s = if whole > 0.0 {
                0.9 * *s / whole + 0.1 / 12.0
            } else {
                1.0 / 12.0
            };
        }
        let gone: f64 = season[..this_month as usize].iter().sum();
        // Plans are made before the year is known: sales begin ahead of this one and end
        // behind it, so that a report of the way there has something to show.
        for (m, s) in season.iter_mut().enumerate() {
            *s *= 1.0 - 0.10 * ((m as f64 + 0.5) / 12.0 * std::f64::consts::TAU).cos();
        }
        let sum: f64 = season.iter().sum();
        season.iter_mut().for_each(|s| *s /= sum);
        // Fewer periods, then only the largest groups, where there isn't room for all.
        let steps = [
            (Grain::Month, 12),
            (Grain::Quarter, 4),
            (Grain::Year, 1),
            (Grain::Whole, 1),
        ];
        let from = steps.iter().position(|s| s.0 == a.grain).unwrap_or(0);
        let rows_of = |per: usize, grain| {
            if grain == Grain::Whole {
                1
            } else {
                per * years
            }
        };
        let (grain, per) = (steps[from..].iter().copied())
            .find(|(g, per)| {
                *g == a.grain && *g == Grain::Whole || {
                    *g != Grain::Whole && groups.len() * rows_of(*per, *g) <= most
                }
            })
            .unwrap_or(if a.grain == Grain::Whole {
                (Grain::Whole, 1)
            } else {
                (Grain::Year, 1)
            });
        let room = (most / rows_of(per, grain)).max(1);
        let total = |g: &[Group]| -> f64 { g.iter().flat_map(|g| &g.sums).map(|s| s[0]).sum() };
        let all = total(&groups);
        if groups.len() > room {
            let of = |g: &Group| g.sums.iter().map(|s| s[0]).sum::<f64>();
            groups.sort_by(|a, b| of(b).total_cmp(&of(a)));
            groups.truncate(room);
        }
        let kept = total(&groups);
        let scale = if kept > 0.0 { all / kept } else { 1.0 };

        let spread = self.rng.random::<f64>();
        let biases: Vec<f64> = (groups.iter().enumerate())
            .map(|(i, g)| {
                // Some set themselves too much, some too little: each department as a whole,
                // and each kind of cost in it.
                let tilt = (g.at.first())
                    .and_then(|(c, i)| {
                        let to = self.links[t].iter().find(|l| l.column == *c)?.to;
                        self.tilts[to].get(*i).copied()
                    })
                    .or_else(|| match g.cells.first() {
                        Some((_, Cell::Text(x))) => Some(tilt_of(x)),
                        _ => None,
                    })
                    .unwrap_or(0.0);
                1.0 - 0.07 * tilt + 0.10 * spread_out(spread, i)
            })
            .collect();
        // Together they are a little above what was done.
        let sum = |g: &Group| g.sums.iter().map(|s| s[0]).sum::<f64>();
        let meant: f64 = groups.iter().zip(&biases).map(|(g, b)| sum(g) * b).sum();
        let level = if meant > 0.0 {
            1.01 * kept / meant
        } else {
            1.0
        };
        let mut out = Vec::new();
        for (g, bias) in groups.iter().zip(&biases) {
            let bias = bias * level;
            let amounts = |sums: &[f64], part: f64| -> HashMap<usize, Cell> {
                (a.columns.iter().zip(sums))
                    .map(|((c, _), n)| {
                        let column = &self.schema.tables[t].columns[*c];
                        let limit = sqltypes::number_limit(&column.sql_type).unwrap_or(f64::MAX);
                        let n = tidy(n * part * scale * bias).min(limit.floor());
                        let whole = column.data_type == DataType::Int64;
                        (
                            *c,
                            if whole {
                                Cell::Int(n as i64)
                            } else {
                                Cell::Num(n)
                            },
                        )
                    })
                    .chain(g.cells.iter().cloned())
                    .collect()
            };
            let at: HashMap<usize, usize> = g.at.iter().copied().collect();
            if grain == Grain::Whole {
                let mut sums = vec![0.0; a.columns.len()];
                for year in &g.sums {
                    for (s, n) in sums.iter_mut().zip(year) {
                        *s += n;
                    }
                }
                out.push(Planned {
                    when: self.today,
                    at,
                    cells: amounts(&sums, 1.0),
                });
                continue;
            }
            for (y, sums) in g.sums.iter().enumerate() {
                if sums.iter().all(|n| *n <= 0.0) {
                    continue;
                }
                let year = first_year + y as i32;
                let done = if year == this_year { gone } else { 1.0 };
                let months = 12 / per;
                for p in 0..per {
                    let part: f64 = season[p * months..(p + 1) * months].iter().sum();
                    out.push(Planned {
                        when: days_from_civil(year, (p * months + 1) as _, 1),
                        at: at.clone(),
                        cells: amounts(sums, part / done),
                    });
                }
            }
        }
        out.sort_by_key(|p| p.when);
        (!out.is_empty()).then_some(out)
    }

    /// Plans on what the actual rows refer to: a project's budget is about what was spent
    /// on it, a yearly quota about what is sold in a year.
    pub(super) fn settle_quotas(&mut self) {
        let tables = self.schema.tables.len();
        let years = (self.today - self.first + 1) as f64 / 365.25;
        for t in 0..tables {
            if self.dates[t] || self.against[t].is_some() {
                continue;
            }
            let plans = self.plans(t);
            if plans.is_empty() {
                continue;
            }
            let names = self.words_of(t);
            // Itself, or the one that each of its rows is about.
            let own = (self.links[t].iter())
                .find(|l| self.single(t, l.column))
                .map(|l| (l.to, l.column));
            for c in plans {
                let mut found = None;
                for actual in (0..tables).filter(|x| *x != t && !self.dates[*x]) {
                    if is_plan(&words::about(&self.schema.tables[actual].name)) {
                        continue;
                    }
                    let Some(of) = self.actual_for(actual, &names[c], &self.words_of(actual))
                    else {
                        continue;
                    };
                    let reach = self.reach(actual);
                    let to = |x: usize| reach.iter().find(|(r, _)| *r == x);
                    let way = match (to(t), own) {
                        (Some((_, path)), _) => Some((path.clone(), None, t)),
                        (None, Some((x, column))) => {
                            to(x).map(|(_, path)| (path.clone(), Some(column), x))
                        }
                        _ => None,
                    };
                    // The nearest.
                    if let Some((path, through, end)) = way
                        && found
                            .as_ref()
                            .is_none_or(|(_, _, p, _, _): &(_, _, Vec<_>, _, _)| {
                                path.len() < p.len()
                            })
                    {
                        found = Some((actual, of, path, through, end));
                    }
                }
                let Some((actual, of, path, through, end)) = found else {
                    continue;
                };
                let mut sums = vec![0.0; self.counts[end]];
                for row in 0..self.counts[actual] {
                    if let Some(s) = self.follow(&path, row).and_then(|i| sums.get_mut(i)) {
                        *s += self.amount(actual, of, row);
                    }
                }
                let some: Vec<f64> = sums.iter().copied().filter(|s| *s > 0.0).collect();
                if some.is_empty() {
                    continue;
                }
                let usual = some.iter().sum::<f64>() / some.len() as f64;
                let share = if any(&names[c], &["month", "monthly"]) {
                    1.0 / (years * 12.0)
                } else if any(&names[c], &["quarter", "quarterly"]) {
                    1.0 / (years * 4.0)
                } else if any(&names[c], &["year", "yearly", "annual"]) {
                    1.0 / years
                } else {
                    1.0
                };
                let spread = self.rng.random::<f64>();
                let column = &self.schema.tables[t].columns[c];
                let limit = sqltypes::number_limit(&column.sql_type).unwrap_or(f64::MAX);
                let cells = (0..self.counts[t])
                    .map(|row| {
                        let i = match through {
                            Some(l) => self.at[t].get(&l).and_then(|v| v.get(row)).copied(),
                            None => Some(row),
                        };
                        let sum = i.and_then(|i| sums.get(i)).copied().unwrap_or(0.0);
                        let sum = if sum > 0.0 { sum } else { usual / 2.0 };
                        let bias = 0.90 + 0.22 * spread_out(spread, row);
                        let n = tidy(sum * share * bias).min(limit.floor());
                        if column.data_type == DataType::Int64 {
                            Cell::Int(n as i64)
                        } else {
                            Cell::Num(n)
                        }
                    })
                    .collect();
                self.made[t][c] = Some(cells);
            }
        }
    }

    /// A number near another one of its row. `tilt` is that of what the row is about.
    pub(super) fn near(&mut self, l: Like, of: &Cell, tilt: f64, c: &SchemaColumn) -> Cell {
        let noise = self.rng.random::<f64>() - 0.5;
        let by = if l.before {
            1.0 / (1.07 + 0.08 * tilt + 0.2 * noise)
        } else {
            1.02 - 0.09 * tilt + 0.12 * noise
        };
        let n = match of {
            Cell::Int(n) => *n as f64,
            Cell::Num(n) => *n,
            _ => return Cell::Null,
        };
        let limit = sqltypes::number_limit(&c.sql_type).unwrap_or(f64::MAX);
        let n = (n * by).clamp(-limit, limit);
        if c.data_type == DataType::Int64 {
            Cell::Int(n.round() as i64)
        } else {
            Cell::Num((n * 100.0).round() / 100.0)
        }
    }
}

/// Between 0 and 1, far from its neighbours: few of something still differ.
pub(super) fn spread_out(from: f64, i: usize) -> f64 {
    (from + i as f64 * 0.618_033_988_749_895).fract()
}

/// A number somebody would set: 1,240 and not 1,237.61.
fn tidy(n: f64) -> f64 {
    let step = match n.abs() {
        n if n >= 100_000.0 => 1_000.0,
        n if n >= 10_000.0 => 100.0,
        n if n >= 1_000.0 => 10.0,
        n if n >= 200.0 => 5.0,
        _ => 1.0,
    };
    (n / step).round() * step
}
