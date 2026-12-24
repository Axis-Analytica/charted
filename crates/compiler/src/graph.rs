//! Which tables filter which: paths along active relationships from a table on the
//! many side to the tables on the one side (one-to-one relationships work both ways).
//! Filters on a reachable table restrict rows of the starting table, as in Power BI's
//! single-direction cross-filtering.
//!
//! A many-to-many relationship passes filters on from its `to` table to its `from` table
//! (and back when it goes both ways): a row is kept when some related row passes, and
//! counts once. It is limited, as Power BI has it: rows that match nothing are left out of
//! any filter through it, no table gets a blank row for them, and nothing is looked up
//! along it (RELATED, the expanded table).

use charted_model::{Cardinality, CrossFilter, Id, Model, Relationship};
use std::collections::{BTreeMap, VecDeque};

/// One hop: join `to` from `from` on `from_column = to_column`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hop {
    pub from: Id,
    pub from_column: Id,
    pub to: Id,
    pub to_column: Id,
    /// A row can have many related rows: from the one side to the many side (a
    /// both-directions relationship), or many-to-many.
    pub expands: bool,
    /// Many-to-many: a row without related rows passes no filter through it.
    pub limited: bool,
    /// Only there because the relationship filters both ways. Row-level security doesn't
    /// go this way.
    pub reverse: bool,
    pub relationship: Id,
}

#[derive(Debug, Clone, Default)]
pub struct Reach {
    /// For each reachable table (not the start), the hop that reaches it.
    via: BTreeMap<Id, Hop>,
    /// Tables reachable along more than one path.
    ambiguous: Vec<Id>,
}

fn hops(r: &Relationship) -> Vec<Hop> {
    let limited = (r.from_cardinality, r.to_cardinality) == (Cardinality::Many, Cardinality::Many);
    let forward = Hop {
        from: r.from_table.clone(),
        from_column: r.from_column.clone(),
        to: r.to_table.clone(),
        to_column: r.to_column.clone(),
        expands: limited,
        limited,
        reverse: false,
        relationship: r.id.clone(),
    };
    let backward = Hop {
        from: r.to_table.clone(),
        from_column: r.to_column.clone(),
        to: r.from_table.clone(),
        to_column: r.from_column.clone(),
        ..forward.clone()
    };
    let (natural, back) = match (r.from_cardinality, r.to_cardinality) {
        (Cardinality::One, Cardinality::One) => return vec![forward, backward],
        (Cardinality::One, Cardinality::Many) => (backward, forward),
        // Power BI's single direction: the `to` table filters the `from` table.
        _ => (forward, backward),
    };
    if r.cross_filter == CrossFilter::Both {
        let reverse = Hop {
            expands: true,
            reverse: true,
            ..back
        };
        vec![natural, reverse]
    } else {
        vec![natural]
    }
}

/// Pairs of tables with more than one active filter path between them: (from, to)
/// where `to`'s filters reach `from` two ways.
pub fn ambiguities(model: &Model) -> Vec<(Id, Id)> {
    let mut out = Vec::new();
    for t in &model.tables {
        let r = Reach::from(model, &t.id);
        for a in &r.ambiguous {
            out.push((t.id.clone(), a.clone()));
        }
    }
    out
}

impl Reach {
    /// Breadth-first from `start` along active relationships.
    pub fn from(model: &Model, start: &str) -> Self {
        Self::with(model, start, &[])
    }

    /// Like `from`, with relationships switched on by USERELATIONSHIP: each replaces the
    /// active relationship between the same two tables.
    pub fn with(model: &Model, start: &str, use_rels: &[Id]) -> Self {
        Self::along(model, start, use_rels, |_| true)
    }

    /// The tables whose row-level security also filters `start`.
    pub fn secured(model: &Model, start: &str) -> Self {
        Self::along(model, start, &[], |h| !h.reverse)
    }

    /// The expanded table of `start`: the tables each of its rows has one row of.
    pub fn expanded(model: &Model, start: &str, use_rels: &[Id]) -> Self {
        Self::along(model, start, use_rels, |h| !h.expands)
    }

    fn along(model: &Model, start: &str, use_rels: &[Id], keep: fn(&Hop) -> bool) -> Self {
        let on = |r: &Relationship| {
            if use_rels.contains(&r.id) {
                return true;
            }
            let overridden = use_rels.iter().any(|u| {
                u != &r.id
                    && model.relationship(u).is_some_and(|o| {
                        (o.from_table == r.from_table && o.to_table == r.to_table)
                            || (o.from_table == r.to_table && o.to_table == r.from_table)
                    })
            });
            r.active && !overridden
        };
        let edges: Vec<Hop> = model
            .relationships
            .iter()
            .filter(|r| on(r))
            .flat_map(hops)
            .filter(keep)
            .collect();
        let mut reach = Reach::default();
        let mut queue = VecDeque::from([start.to_string()]);
        while let Some(t) = queue.pop_front() {
            for h in edges.iter().filter(|h| h.from == t) {
                // The way back along the relationship that led here isn't another path.
                let came_by = reach.via.get(&t).map(|v| &v.relationship);
                if h.to == start || came_by == Some(&h.relationship) {
                    continue;
                }
                if reach.via.contains_key(&h.to) {
                    if reach.via[&h.to] != *h && !reach.ambiguous.contains(&h.to) {
                        reach.ambiguous.push(h.to.clone());
                    }
                    continue;
                }
                reach.via.insert(h.to.clone(), h.clone());
                queue.push_back(h.to.clone());
            }
        }
        reach
    }

    pub fn reaches(&self, start: &str, table: &str) -> bool {
        table == start || self.via.contains_key(table)
    }

    /// Whether `table`, or a table on the way to it, can be reached in two ways.
    pub fn is_ambiguous(&self, table: &str) -> bool {
        let two_ways = |t: &str| self.ambiguous.iter().any(|x| x == t);
        two_ways(table) || self.path(table).iter().any(|h| two_ways(&h.from))
    }

    /// The hops from the start to `table`, in join order.
    pub fn path(&self, table: &str) -> Vec<Hop> {
        let mut out = Vec::new();
        let mut t = table.to_string();
        while let Some(h) = self.via.get(&t) {
            out.push(h.clone());
            t = h.from.clone();
        }
        out.reverse();
        out
    }
}
