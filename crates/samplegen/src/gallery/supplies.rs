//! Kestrel Row Supplies: fourteen sales people in four regions, with a target each for
//! every month of 2025 and sales up to the end of September. Together they are a little
//! behind. The East is well behind since a big customer left in May; the West is ahead.

use super::*;

/// Name, region, target for the year, sales against it.
const PEOPLE: [(&str, &str, f64, f64); 14] = [
    ("Ada Lindqvist", "North", 1_020_000.0, 1.02),
    ("Bram Okoye", "North", 840_000.0, 0.99),
    ("Celia Marsh", "North", 780_000.0, 1.04),
    ("Dario Fenn", "North", 600_000.0, 0.95),
    ("Edith Rowe", "East", 1_080_000.0, 0.79),
    ("Farid Nolan", "East", 900_000.0, 0.87),
    ("Greta Holm", "East", 720_000.0, 0.94),
    ("Hector Vane", "South", 960_000.0, 1.00),
    ("Ingrid Soto", "South", 780_000.0, 0.97),
    ("Jules Tamm", "South", 660_000.0, 1.03),
    ("Kira Abbott", "South", 540_000.0, 0.92),
    ("Lars Quigley", "West", 1_020_000.0, 1.11),
    ("Mona Reyes", "West", 840_000.0, 1.06),
    ("Nils Harrow", "West", 660_000.0, 1.03),
];
/// Offices buy most before the summer and in the autumn.
const SEASON: [f64; 12] = [
    0.90, 0.92, 1.04, 1.02, 1.04, 1.00, 0.82, 0.80, 1.10, 1.12, 1.14, 1.10,
];
const PRODUCTS: [(&str, f64); 4] = [
    ("Furniture", 0.38),
    ("Paper and print", 0.27),
    ("Technology", 0.23),
    ("Kitchen and cleaning", 0.12),
];

pub(super) fn files() -> Files {
    let mut rng = seeded(2702);
    let mut people = Csv::new("Sales person,Region");
    let mut targets = Csv::new("Month,Sales person,Target amount");
    let mut sales = Csv::new("Date,Sales person,Product group,Amount");
    for (name, region, ..) in PEOPLE {
        people.row([name.into(), region.into()]);
    }
    for (m, season) in SEASON.iter().enumerate() {
        let month = day(2025, m as u32 + 1, 1);
        for (name, _, target, _) in PEOPLE {
            let target = (target / 12.0 * season / 500.0).round() * 500.0;
            targets.row([iso(month), name.into(), format!("{target:.0}")]);
        }
    }
    for d in day(2025, 1, 1)..=day(2025, 9, 30) {
        if weekday(d) > 5 {
            continue;
        }
        let (_, month, _) = civil_from_days(d);
        for (name, region, target, reached) in PEOPLE {
            // The East's year turned in May; before, it was on its way.
            let reached = match region {
                "East" if month < 5 => reached * 1.17,
                "East" => reached * 0.88,
                _ => reached,
            };
            let mean = target / 261.0 * SEASON[month as usize - 1] * reached;
            // Four orders in five days, of different sizes.
            if rng.random::<f64>() > 0.8 {
                continue;
            }
            let mut x = rng.random::<f64>();
            let product = PRODUCTS.iter().find(|(_, share)| {
                x -= share;
                x <= 0.0
            });
            let (product, _) = product.unwrap_or(&PRODUCTS[0]);
            let size = 0.6 + rng.random::<f64>() * 0.8;
            sales.row([
                iso(d),
                name.into(),
                (*product).into(),
                money(mean / 0.8 * size),
            ]);
        }
    }
    vec![
        ("date.csv", calendar(day(2025, 1, 1), day(2025, 12, 31))),
        ("sales_person.csv", people),
        ("sales.csv", sales),
        ("targets.csv", targets),
    ]
}
