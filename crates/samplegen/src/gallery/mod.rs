//! The data of the sample gallery's reports: four made-up companies, each with a pattern
//! its report is about. Every file is the same on every machine and in every run (ChaCha8
//! with a fixed seed), synthetic, and released under CC0. They are small enough to be
//! written when a sample is opened, so none of them is in the repository or the installer.

mod cycles;
mod foods;
mod supplies;
mod support;

use std::path::Path;

use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::SampleError;
use crate::calendar::{civil_from_days, days_from_civil, weekday};

/// The gallery's made-up companies. Harbor & Pine, the first sample, is
/// [`crate::generate`]'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Company {
    /// Bicycle shops: more revenue than the year before, and less gross profit.
    AlderLane,
    /// An office supplier in the third quarter of its year, a little behind its target.
    KestrelRow,
    /// A food maker whose logistics cost more than was budgeted.
    Quillmere,
    /// A software company's helpdesk, with one team that can't keep up.
    Wrenfield,
}

/// Writes a company's tables into `dir` (created if needed), a CSV file each.
pub fn write(dir: &Path, company: Company) -> Result<(), SampleError> {
    let failed = |path: &Path| {
        let path = path.to_path_buf();
        move |source| SampleError::Io { path, source }
    };
    std::fs::create_dir_all(dir).map_err(failed(dir))?;
    let files = match company {
        Company::AlderLane => cycles::files(),
        Company::KestrelRow => supplies::files(),
        Company::Quillmere => foods::files(),
        Company::Wrenfield => support::files(),
    };
    for (name, csv) in files {
        let path = dir.join(name);
        std::fs::write(&path, csv.0).map_err(failed(&path))?;
    }
    Ok(())
}

type Files = Vec<(&'static str, Csv)>;

/// The text of a CSV file.
struct Csv(String);

impl Csv {
    fn new(header: &str) -> Self {
        Csv(format!("{header}\n"))
    }

    /// None of the values has a comma, a quote or a line's end in it.
    fn row<const N: usize>(&mut self, values: [String; N]) {
        self.0.push_str(&values.join(","));
        self.0.push('\n');
    }
}

fn seeded(seed: u64) -> ChaCha8Rng {
    ChaCha8Rng::seed_from_u64(seed)
}

fn day(y: i32, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d)
}

fn iso(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

fn money(x: f64) -> String {
    format!("{x:.2}")
}

/// Around 1, by at most `by` either way.
fn about(rng: &mut ChaCha8Rng, by: f64) -> f64 {
    1.0 + (rng.random::<f64>() * 2.0 - 1.0) * by
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A calendar: every day from `first` to `last`, with its month, quarter and year, and the
/// Monday its week starts on.
fn calendar(first: i64, last: i64) -> Csv {
    let mut csv = Csv::new("Date,Year,Quarter,Month,Month number,Week start");
    for d in first..=last {
        let (y, m, _) = civil_from_days(d);
        csv.row([
            iso(d),
            y.to_string(),
            format!("Q{}", (m - 1) / 3 + 1),
            MONTHS[m as usize - 1].to_string(),
            m.to_string(),
            iso(d - i64::from(weekday(d)) + 1),
        ]);
    }
    csv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_company_writes_the_same_small_files_each_time() {
        for company in [
            cycles::files as fn() -> Files,
            supplies::files,
            foods::files,
            support::files,
        ] {
            let (a, b) = (company(), company());
            let size: usize = a.iter().map(|(_, csv)| csv.0.len()).sum();
            assert!(size < 3_000_000, "{size} bytes");
            for ((name, a), (_, b)) in a.iter().zip(&b) {
                assert_eq!(a.0, b.0, "{name}");
                let columns = a.0.lines().next().unwrap().matches(',').count();
                assert!(a.0.lines().all(|l| l.matches(',').count() == columns));
            }
        }
    }
}
