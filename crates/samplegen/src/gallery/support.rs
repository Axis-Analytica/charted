//! Wrenfield Software's helpdesk: the tickets of the second half of 2025, for five teams.
//! Each priority has a time within which the first reply is due. In October a new way of
//! invoicing brings Billing far more tickets than it can answer: its replies come late and
//! its queue grows, while the other teams go on as before.

use super::*;

/// Team, tickets a working day, share answered in time.
const TEAMS: [(&str, f64, f64); 5] = [
    ("Billing", 9.0, 0.94),
    ("Accounts", 12.0, 0.95),
    ("Setup", 8.0, 0.93),
    ("Integrations", 6.0, 0.91),
    ("Bugs", 10.0, 0.92),
];
/// Priority, share, hours within which the first reply is due.
const PRIORITIES: [(&str, f64, f64); 3] = [
    ("High", 0.18, 2.0),
    ("Normal", 0.60, 8.0),
    ("Low", 0.22, 24.0),
];
const CHANNELS: [&str; 3] = ["Email", "Chat", "Phone"];

pub(super) fn files() -> Files {
    let mut rng = seeded(2704);
    // Twenty-six whole weeks.
    let (first, last) = (day(2025, 6, 30), day(2025, 12, 28));
    let mut teams = Csv::new("Team");
    for (team, ..) in TEAMS {
        teams.row([team.into()]);
    }
    let mut tickets =
        Csv::new("Ticket,Opened,Solved,Team,Channel,Priority,First reply hours,Reply due hours");
    let mut number = 41_000;
    for d in first..=last {
        let week = [1.25, 1.1, 1.0, 1.0, 0.9, 0.2, 0.15][weekday(d) as usize - 1];
        let (_, month, dom) = civil_from_days(d);
        // Quiet days at the end of the year.
        let quiet = if month == 12 && dom >= 22 { 0.45 } else { 1.0 };
        for (team, a_day, in_time) in TEAMS {
            // Weeks since invoicing changed, on 6 October.
            let since = (d - day(2025, 10, 6)).div_euclid(7) + 1;
            let late = team == "Billing" && since > 0;
            let busier = if late {
                (1.0 + 0.16 * since as f64).min(1.75)
            } else {
                1.0
            };
            let mean = a_day * week * quiet * busier;
            let count = (mean * about(&mut rng, 0.25)).round() as i32;
            for _ in 0..count {
                number += 1;
                let mut x = rng.random::<f64>();
                let priority = PRIORITIES.iter().find(|(_, share, _)| {
                    x -= share;
                    x <= 0.0
                });
                let (priority, _, due) = priority.unwrap_or(&PRIORITIES[1]);
                let in_time = if late {
                    (in_time - 0.05 * since as f64).max(0.52)
                } else {
                    in_time
                };
                let reply = if rng.random::<f64>() < in_time {
                    due * (0.08 + 0.8 * rng.random::<f64>())
                } else {
                    due * (1.1 + 2.2 * rng.random::<f64>().powi(2))
                };
                // Most are solved within the week. Billing falls behind.
                let mut takes = (rng.random::<f64>().powi(3) * 11.0).floor() as i64;
                if late && rng.random::<f64>() < 0.10 + 0.022 * since as f64 {
                    takes += 24 + rng.random_range(0..40);
                }
                let mut solved = d + takes;
                if weekday(solved) > 5 {
                    solved += 2;
                }
                tickets.row([
                    number.to_string(),
                    iso(d),
                    if solved > last {
                        String::new()
                    } else {
                        iso(solved)
                    },
                    team.into(),
                    CHANNELS[rng.random_range(0..3)].into(),
                    (*priority).into(),
                    format!("{reply:.1}"),
                    format!("{due:.0}"),
                ]);
            }
        }
    }
    vec![
        ("date.csv", calendar(first, last)),
        ("team.csv", teams),
        ("tickets.csv", tickets),
    ]
}
