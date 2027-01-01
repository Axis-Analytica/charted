//! Changes to queries that were made on a copy (the query editor's draft, an agent's) meet
//! the project's queries, which may have changed since the copy was taken.

use crate::session::CoreError;
use charted_compiler::steps::Query;
use std::collections::HashSet;

/// Why a draft can't be applied: a query that both sides changed, each its own way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// The query's name, as the draft has it.
    pub query: String,
    pub kind: Clash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clash {
    /// Changed in the draft and in the project.
    Changed,
    /// Changed in the draft, gone from the project.
    Gone,
    /// Deleted in the draft, changed in the project.
    Deleted,
    /// Deleted in the draft, and read by a query (this one) of the project.
    Read(String),
    /// New or changed in the draft, and reads a query (this one) gone from the project.
    Reads(String),
}

impl From<Conflict> for CoreError {
    fn from(c: Conflict) -> Self {
        let q = &c.query;
        let why = match &c.kind {
            Clash::Changed => format!("\"{q}\" was also changed outside Transform data"),
            Clash::Gone => format!("\"{q}\" was changed here and deleted outside Transform data"),
            Clash::Deleted => {
                format!("\"{q}\" was deleted here and changed outside Transform data")
            }
            Clash::Read(by) => {
                format!(
                    "\"{q}\" was deleted here and \"{by}\" was made to read it outside Transform data"
                )
            }
            Clash::Reads(gone) => {
                format!("\"{q}\" reads \"{gone}\" here, which was deleted outside Transform data")
            }
        };
        CoreError::Invalid(format!(
            "{why} since these changes were begun. Nothing was applied, and both are still there. To go on, undo what you did to \"{q}\" in Transform data, or discard your changes there"
        ))
    }
}

/// The project's queries `now` with what the draft changed since `base`, the queries it
/// began from. Whatever only one side changed, added or deleted is kept as that side has
/// it; what both changed is a conflict, unless they came to the same. `sources` are the
/// tables the model reads: a query the draft adds loads into one of its own.
pub fn reconcile(
    base: &[Query],
    draft: &[Query],
    now: &[Query],
    sources: &[String],
) -> Result<Vec<Query>, Conflict> {
    let find = |all: &'_ [Query], id: &str| all.iter().position(|q| q.id == id);
    let clash = |q: &Query, kind| Conflict {
        query: q.name.clone(),
        kind,
    };
    let mut out = now.to_vec();
    let mut added = Vec::new();
    for d in draft {
        let was = find(base, &d.id).map(|i| &base[i]);
        if was == Some(d) {
            continue;
        }
        match (was, find(&out, &d.id)) {
            (_, Some(i)) if out[i] == *d => {}
            (Some(was), Some(i)) if out[i] == *was => out[i] = d.clone(),
            (_, Some(_)) => return Err(clash(d, Clash::Changed)),
            (Some(_), None) => return Err(clash(d, Clash::Gone)),
            (None, None) => added.push(d.clone()),
        }
    }
    // Deleted is what the draft began with and has no more: what it never had is new.
    let mut freed = HashSet::new();
    for was in base.iter().filter(|b| find(draft, &b.id).is_none()) {
        match find(&out, &was.id) {
            Some(i) if out[i] == *was => {
                freed.insert(out.remove(i).table.to_lowercase());
            }
            Some(_) => return Err(clash(was, Clash::Deleted)),
            None => {}
        }
    }
    // The draft's order, if that is among its changes.
    let order = |all: &[Query], other: &[Query]| -> Vec<String> {
        (all.iter())
            .filter(|q| find(other, &q.id).is_some())
            .map(|q| q.id.clone())
            .collect()
    };
    if order(base, draft) != order(draft, base) {
        out.sort_by_key(|q| find(draft, &q.id).unwrap_or(usize::MAX));
    }
    // A table made meanwhile keeps its rows: a new query doesn't load over them. One that
    // takes the place of a query deleted in the draft does load into its table.
    for mut q in added {
        let taken = |t: &str| {
            let t = t.to_lowercase();
            out.iter().any(|x| x.table.to_lowercase() == t)
                || !freed.contains(&t) && sources.iter().any(|s| s.to_lowercase() == t)
        };
        if taken(&q.table) {
            let free = (2..)
                .map(|i| format!("{}_{i}", q.table))
                .find(|t| !taken(t));
            q.table = free.expect("one is free");
        }
        out.push(q);
    }
    // What either side deleted isn't read by what the other side has.
    for q in &out {
        for r in q.references() {
            if find(&out, r).is_some() {
                continue;
            }
            let Some(gone) = base.iter().chain(draft).chain(now).find(|x| x.id == r) else {
                continue;
            };
            return Err(if find(now, r).is_some() {
                clash(gone, Clash::Read(q.name.clone()))
            } else {
                clash(q, Clash::Reads(gone.name.clone()))
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use charted_compiler::steps::{Source, Step};

    /// A query with `n` steps.
    fn q(id: &str, n: usize) -> Query {
        let step = Step::KeepTopRows { count: 5 };
        Query {
            id: id.into(),
            name: id.to_uppercase(),
            table: id.into(),
            source: Source::Reference { query: "x".into() },
            steps: vec![step; n],
            step_names: Default::default(),
            no_load: false,
            power_bi: None,
        }
    }
    fn ids(all: &[Query]) -> Vec<String> {
        all.iter()
            .map(|q| format!("{}{}", q.id, q.steps.len()))
            .collect()
    }
    fn go(base: &[Query], draft: &[Query], now: &[Query]) -> Result<Vec<String>, Clash> {
        let sources: Vec<String> = now.iter().map(|q| q.table.clone()).collect();
        reconcile(base, draft, now, &sources)
            .map(|q| ids(&q))
            .map_err(|c| c.kind)
    }

    #[test]
    fn each_side_keeps_what_only_it_changed() {
        let base = [q("a", 0), q("b", 0), q("c", 0)];
        // The draft changed a, added d and deleted c; the project changed b and got e.
        let draft = [q("a", 1), q("b", 0), q("d", 0)];
        let now = [q("a", 0), q("b", 2), q("c", 0), q("e", 0)];
        assert_eq!(go(&base, &draft, &now).unwrap(), ["a1", "b2", "e0", "d0"]);
        // Deleted in the project and untouched in the draft: it stays deleted.
        assert_eq!(go(&base, &base, &now[..2]).unwrap(), ["a0", "b2"]);
        // Nothing drafted: the project's.
        assert_eq!(go(&base, &base, &now).unwrap(), ids(&now));
        // Nothing else happened: the draft's.
        assert_eq!(go(&base, &draft, &base).unwrap(), ids(&draft));
    }

    #[test]
    fn what_both_changed_is_a_conflict() {
        let base = [q("a", 0), q("b", 0)];
        let changed = [q("a", 1), q("b", 0)];
        assert_eq!(
            go(&base, &changed, &[q("a", 2), q("b", 0)]),
            Err(Clash::Changed)
        );
        assert_eq!(go(&base, &changed, &[q("b", 0)]), Err(Clash::Gone));
        assert_eq!(go(&base, &[q("b", 0)], &changed), Err(Clash::Deleted));
        // The same change on both sides, or both deleted it, is none.
        assert_eq!(go(&base, &changed, &changed).unwrap(), ["a1", "b0"]);
        assert_eq!(go(&base, &[q("b", 0)], &[q("b", 0)]).unwrap(), ["b0"]);
        // A renamed query is a changed one.
        let mut renamed = base.clone();
        renamed[0].name = "Other".into();
        assert_eq!(
            go(&base, &renamed, &[q("a", 2), q("b", 0)]),
            Err(Clash::Changed)
        );
        assert_eq!(
            reconcile(&base, &renamed, &base, &[]).unwrap()[0].name,
            "Other"
        );
    }

    #[test]
    fn a_query_the_other_side_reads_is_a_conflict() {
        let reads = |id: &str, what: &str| {
            let mut q = q(id, 0);
            q.source = Source::Reference { query: what.into() };
            q
        };
        let base = [q("a", 0), q("b", 0)];
        // Deleted in the draft, read in the project by a new query or a changed one.
        for by in [reads("c", "b"), reads("a", "b")] {
            let mut now = base.to_vec();
            now.retain(|q| q.id != by.id);
            now.push(by.clone());
            assert_eq!(
                go(&base, &[q("a", 0)], &now),
                Err(Clash::Read(by.name.clone()))
            );
        }
        // The other way round.
        assert_eq!(
            go(
                &base,
                &[q("a", 0), q("b", 0), reads("c", "b")],
                &[q("a", 0)]
            ),
            Err(Clash::Reads("B".into()))
        );
        // Gone with what read it.
        let base = [q("a", 0), q("b", 0), reads("c", "b")];
        assert_eq!(go(&base, &[q("a", 0)], &base).unwrap(), ["a0"]);
        // A reference that was broken all along is nobody's doing ("x", in every query here).
        assert_eq!(go(&base, &base, &base).unwrap().len(), 3);
    }

    #[test]
    fn a_new_query_never_loads_over_a_table_made_meanwhile() {
        let base = [q("a", 0)];
        let mut mine = q("n1", 0);
        mine.table = "Calendar".into();
        let mut theirs = q("n2", 0);
        theirs.table = "calendar".into();
        let draft = [q("a", 0), mine.clone()];
        let now = [q("a", 0), theirs];
        let got = reconcile(&base, &draft, &now, &[]).unwrap();
        assert_eq!(got[1].table, "calendar");
        assert_eq!(got[2].table, "Calendar_2");
        // Nor over one the model has without a query.
        let got = reconcile(&base, &draft, &base, &["calendar".into()]).unwrap();
        assert_eq!(got[1].table, "Calendar_2");
        // In place of one that was deleted, it does take its table (and so its measures).
        let mut instead = q("n3", 0);
        instead.table = "a".into();
        let got = reconcile(&base, &[instead], &base, &["a".into()]).unwrap();
        assert_eq!((got.len(), got[0].table.as_str()), (1, "a"));
    }

    #[test]
    fn the_drafts_order_is_kept_when_it_is_a_change() {
        let base = [q("a", 0), q("b", 0)];
        let now = [q("a", 0), q("b", 0), q("c", 0)];
        assert_eq!(
            go(&base, &[q("b", 0), q("a", 0)], &now).unwrap(),
            ["b0", "a0", "c0"]
        );
    }
}
