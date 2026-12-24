//! Quillmere Foods: operating costs of eight departments in 2025, by month and kind of
//! cost, with their budget. The company ends over its budget. Freight makes Logistics the
//! largest part of that, from April on; energy in Production adds to it; Marketing spent
//! less than it was given.

use super::*;

/// Department, kind of cost, budget for the year, spent against it, the same from April.
#[rustfmt::skip]
const COSTS: [(&str, &str, f64, f64, f64); 27] = [
    ("Production", "Salaries", 3_420_000.0, 1.004, 1.006),
    ("Production", "Energy", 1_140_000.0, 1.02, 1.11),
    ("Production", "Maintenance", 640_000.0, 0.99, 1.01),
    ("Logistics", "Salaries", 1_180_000.0, 1.01, 1.02),
    ("Logistics", "Freight", 2_060_000.0, 1.01, 1.185),
    ("Logistics", "Rent", 420_000.0, 1.0, 1.0),
    ("Sales", "Salaries", 1_460_000.0, 0.99, 0.985),
    ("Sales", "Travel", 260_000.0, 1.05, 1.13),
    ("Sales", "Software", 120_000.0, 1.0, 1.02),
    ("Marketing", "Salaries", 640_000.0, 0.97, 0.94),
    ("Marketing", "Advertising", 1_240_000.0, 0.95, 0.865),
    ("Marketing", "Software", 90_000.0, 1.0, 1.0),
    ("Research", "Salaries", 880_000.0, 0.98, 0.96),
    ("Research", "Contractors", 310_000.0, 0.97, 0.99),
    ("Research", "Software", 80_000.0, 1.0, 1.03),
    ("IT", "Salaries", 560_000.0, 1.0, 1.0),
    ("IT", "Software", 470_000.0, 1.02, 1.07),
    ("IT", "Contractors", 180_000.0, 1.05, 1.24),
    ("Facilities", "Salaries", 280_000.0, 1.0, 1.0),
    ("Facilities", "Rent", 760_000.0, 1.0, 1.0),
    ("Facilities", "Maintenance", 230_000.0, 0.97, 1.02),
    ("Facilities", "Energy", 190_000.0, 1.01, 1.08),
    ("Finance", "Salaries", 940_000.0, 0.99, 0.99),
    ("Finance", "Contractors", 150_000.0, 0.95, 0.93),
    ("Finance", "Software", 170_000.0, 1.0, 1.01),
    ("Finance", "Travel", 40_000.0, 0.9, 0.95),
    ("Logistics", "Maintenance", 240_000.0, 1.0, 1.04),
];

pub(super) fn files() -> Files {
    let mut rng = seeded(2703);
    let mut departments: Vec<&str> = Vec::new();
    let mut kinds: Vec<&str> = Vec::new();
    for (department, kind, ..) in COSTS {
        if !departments.contains(&department) {
            departments.push(department);
        }
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let list = |header: &str, names: Vec<&str>| {
        let mut csv = Csv::new(header);
        names.into_iter().for_each(|n| csv.row([n.into()]));
        csv
    };
    let mut budget = Csv::new("Month,Department,Cost type,Amount");
    let mut spent = Csv::new("Month,Department,Cost type,Amount");
    for m in 1..=12u32 {
        let month = iso(day(2025, m, 1));
        for (department, kind, year, early, late) in COSTS {
            let season = match kind {
                "Energy" => 1.0 + 0.16 * (f64::from(m) * std::f64::consts::TAU / 12.0).cos(),
                "Advertising" if matches!(m, 3 | 9 | 10 | 11) => 1.3,
                "Advertising" => 0.85,
                _ => 1.0,
            };
            let planned = (year / 12.0 * season / 100.0).round() * 100.0;
            // Rent is what the lease says; everything else moves a little.
            let moves = match kind {
                "Rent" => 0.0,
                "Salaries" => 0.008,
                _ => 0.05,
            };
            let real = planned * if m < 4 { early } else { late } * about(&mut rng, moves);
            budget.row([
                month.clone(),
                department.into(),
                kind.into(),
                format!("{planned:.0}"),
            ]);
            spent.row([month.clone(), department.into(), kind.into(), money(real)]);
        }
    }
    vec![
        ("date.csv", calendar(day(2025, 1, 1), day(2025, 12, 31))),
        ("department.csv", list("Department", departments)),
        ("cost_type.csv", list("Cost type", kinds)),
        ("costs.csv", spent),
        ("budget.csv", budget),
    ]
}
