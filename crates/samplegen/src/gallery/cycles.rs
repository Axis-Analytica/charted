//! Alder Lane Cycles: eight bicycle shops over 2024 and 2025. Revenue grows, because of
//! e-bikes. Gross profit falls: from July 2025 road bikes are sold at a discount, as many
//! as before at about half the margin.

use super::*;

/// Name, revenue in 2024, gross margin, revenue in 2025 against 2024.
const LINES: [(&str, f64, f64, f64); 6] = [
    ("Road bikes", 6_000_000.0, 0.34, 1.00),
    ("E-bikes", 4_200_000.0, 0.30, 1.19),
    ("City bikes", 3_000_000.0, 0.31, 1.03),
    ("Parts and clothing", 2_400_000.0, 0.47, 1.05),
    ("Workshop", 1_600_000.0, 0.62, 0.95),
    ("Kids' bikes", 1_200_000.0, 0.33, 1.06),
];
/// Name, region, share of the revenue.
const SHOPS: [(&str, &str, f64); 8] = [
    ("Alder Lane", "Central", 0.20),
    ("Market Hall", "Central", 0.16),
    ("Canal Street", "North", 0.14),
    ("Hillgate", "North", 0.11),
    ("Old Dock", "Coast", 0.13),
    ("Lighthouse", "Coast", 0.08),
    ("Mill Yard", "South", 0.11),
    ("Station Road", "South", 0.07),
];
/// A bicycle shop's year, by month.
const SEASON: [f64; 12] = [
    0.62, 0.68, 0.95, 1.18, 1.32, 1.34, 1.22, 1.12, 1.02, 0.86, 0.79, 0.90,
];

pub(super) fn files() -> Files {
    let mut rng = seeded(2701);
    let (first, last) = (day(2024, 1, 1), day(2025, 12, 31));
    let mut lines = Csv::new("Product line");
    for (name, ..) in LINES {
        lines.row([name.into()]);
    }
    let mut shops = Csv::new("Shop,Region");
    for (name, region, _) in SHOPS {
        shops.row([name.into(), region.into()]);
    }
    let mut sales = Csv::new("Date,Shop,Product line,Orders,Revenue,Cost");
    for d in first..=last {
        let (year, month, _) = civil_from_days(d);
        // Closed on Mondays; Saturdays are the busiest.
        let week = [0.0, 0.85, 0.85, 0.95, 1.15, 1.85, 1.35][weekday(d) as usize - 1];
        if week == 0.0 {
            continue;
        }
        for (shop, _, share) in SHOPS {
            for (line, revenue, margin, growth) in LINES {
                let late = year == 2025 && month >= 7;
                let year = if year == 2025 { growth } else { 1.0 };
                let sold = revenue / 365.0 * SEASON[month as usize - 1] * week * share * year;
                let sold = sold * about(&mut rng, 0.45);
                let margin = if late && line == "Road bikes" {
                    // The sale: deeper as the autumn goes on.
                    0.185 - 0.012 * f64::from(month - 7)
                } else {
                    margin
                };
                let cost = sold * (1.0 - margin * about(&mut rng, 0.05));
                let basket = if line.ends_with("bikes") { 900.0 } else { 74.0 };
                let orders = (sold / basket / about(&mut rng, 0.2)).round().max(1.0);
                sales.row([
                    iso(d),
                    shop.into(),
                    line.into(),
                    format!("{orders:.0}"),
                    money(sold),
                    money(cost),
                ]);
            }
        }
    }
    vec![
        ("date.csv", calendar(first, last)),
        ("product_line.csv", lines),
        ("shop.csv", shops),
        ("sales.csv", sales),
    ]
}
