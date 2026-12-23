//! Custom date and time formats, in the codes of Visual Basic's Format that DAX
//! follows: `d dd ddd dddd ddddd dddddd w ww m mm mmm mmmm q y yy yyyy h hh n nn s ss
//! ttttt c AM/PM am/pm A/P a/p AMPM`, with `/` and `:` as the culture's separators.
//! Codes are read without regard to case, so `MM` is a month and `HH` an hour too.

use super::MICROS_PER_DAY;
use super::locale::Locale;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Tok {
    Lit(String),
    Day,
    Day2,
    DayAbbr,
    DayName,
    ShortDate,
    LongDate,
    /// `w`: the day of the week, Sunday 1.
    Weekday,
    /// `ww`: the week of the year, the first being the one with January 1.
    Week,
    Month,
    Month2,
    MonthAbbr,
    MonthName,
    Quarter,
    DayOfYear,
    Year2,
    Year4,
    Hour,
    Hour2,
    Minute,
    Minute2,
    Second,
    Second2,
    LongTime,
    /// `AM/PM` (capitals true) or `am/pm`.
    AmPm(bool),
    /// `A/P` or `a/p`.
    AP(bool),
    /// `AMPM` or `tt`: the culture's own designators.
    AmPmLocale,
    DateSep,
    TimeSep,
    /// `c`: the date, the time, or both, whichever the value has.
    General,
}

/// Whether text at `i` starts with `word`, ignoring case.
fn starts(chars: &[char], i: usize, word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    chars.len() >= i + w.len()
        && chars[i..i + w.len()]
            .iter()
            .zip(&w)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

pub(super) fn parse(format: &str) -> Vec<Tok> {
    let chars: Vec<char> = format.chars().collect();
    let mut toks: Vec<Tok> = Vec::new();
    let lit = |toks: &mut Vec<Tok>, text: &str| match toks.last_mut() {
        Some(Tok::Lit(l)) => l.push_str(text),
        _ => toks.push(Tok::Lit(text.to_string())),
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            if let Some(n) = chars.get(i + 1) {
                lit(&mut toks, &n.to_string());
            }
            i += 2;
            continue;
        }
        if c == '"' {
            let end = chars[i + 1..]
                .iter()
                .position(|x| *x == '"')
                .map(|p| i + 1 + p)
                .unwrap_or(chars.len());
            let text: String = chars[i + 1..end].iter().collect();
            lit(&mut toks, &text);
            i = end + 1;
            continue;
        }
        if starts(&chars, i, "am/pm") {
            toks.push(Tok::AmPm(chars[i].is_ascii_uppercase()));
            i += 5;
            continue;
        }
        if starts(&chars, i, "ampm") {
            toks.push(Tok::AmPmLocale);
            i += 4;
            continue;
        }
        if starts(&chars, i, "a/p") {
            toks.push(Tok::AP(chars[i].is_ascii_uppercase()));
            i += 3;
            continue;
        }
        let run = chars[i..]
            .iter()
            .take_while(|x| x.eq_ignore_ascii_case(&c))
            .count();
        let tok = match (c.to_ascii_lowercase(), run) {
            ('d', 1) => Some(Tok::Day),
            ('d', 2) => Some(Tok::Day2),
            ('d', 3) => Some(Tok::DayAbbr),
            ('d', 4) => Some(Tok::DayName),
            ('d', 5) => Some(Tok::ShortDate),
            ('d', _) => Some(Tok::LongDate),
            ('w', 1) => Some(Tok::Weekday),
            ('w', _) => Some(Tok::Week),
            ('m', 1) => Some(Tok::Month),
            ('m', 2) => Some(Tok::Month2),
            ('m', 3) => Some(Tok::MonthAbbr),
            ('m', _) => Some(Tok::MonthName),
            ('y', 1) => Some(Tok::DayOfYear),
            ('y', 2) => Some(Tok::Year2),
            ('y', _) => Some(Tok::Year4),
            ('h', 1) => Some(Tok::Hour),
            ('h', _) => Some(Tok::Hour2),
            ('n', 1) => Some(Tok::Minute),
            ('n', _) => Some(Tok::Minute2),
            ('s', 1) => Some(Tok::Second),
            ('s', _) => Some(Tok::Second2),
            ('t', 5) => Some(Tok::LongTime),
            ('t', 2) => Some(Tok::AmPmLocale),
            _ => None,
        };
        if let Some(t) = tok {
            toks.push(t);
            i += run;
            continue;
        }
        match c.to_ascii_lowercase() {
            // One code each, however many are written together.
            'q' => toks.push(Tok::Quarter),
            'c' => toks.push(Tok::General),
            '/' => toks.push(Tok::DateSep),
            ':' => toks.push(Tok::TimeSep),
            _ => lit(&mut toks, &c.to_string()),
        }
        i += 1;
    }
    // `m` and `mm` are minutes right after hours or right before seconds.
    let code = |t: &Tok| !matches!(t, Tok::Lit(_) | Tok::DateSep | Tok::TimeSep);
    for i in 0..toks.len() {
        if !matches!(toks[i], Tok::Month | Tok::Month2) {
            continue;
        }
        let after_hours = toks[..i]
            .iter()
            .rev()
            .find(|t| code(t))
            .is_some_and(|t| matches!(t, Tok::Hour | Tok::Hour2));
        let before_seconds = toks[i + 1..]
            .iter()
            .find(|t| code(t))
            .is_some_and(|t| matches!(t, Tok::Second | Tok::Second2));
        if after_hours || before_seconds {
            toks[i] = if toks[i] == Tok::Month {
                Tok::Minute
            } else {
                Tok::Minute2
            };
        }
    }
    toks
}

/// Days since 1970-01-01 as (year, month, day).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A moment taken apart. Fractions of a second are dropped.
struct Parts {
    year: i64,
    month: u32,
    day: u32,
    /// Sunday 0.
    weekday: usize,
    day_of_year: i64,
    hour: i64,
    minute: i64,
    second: i64,
    has_date: bool,
    has_time: bool,
}

/// Microseconds since 1899-12-30 as a date FORMAT can write (years 1 to 9999).
fn parts(micros: i64) -> Result<Parts, String> {
    let day = micros.div_euclid(MICROS_PER_DAY);
    let seconds = micros.rem_euclid(MICROS_PER_DAY) / 1_000_000;
    let z = day - 25_569;
    let (year, month, d) = civil(z);
    if !(1..=9999).contains(&year) {
        return Err(
            "FORMAT can't write this value as a date: it is outside the years 1 to 9999".into(),
        );
    }
    Ok(Parts {
        year,
        month,
        day: d,
        weekday: (z + 4).rem_euclid(7) as usize,
        day_of_year: z - days(year, 1, 1) + 1,
        hour: seconds / 3600,
        minute: seconds / 60 % 60,
        second: seconds % 60,
        has_date: day != 0,
        has_time: seconds != 0,
    })
}

pub(super) fn format(micros: i64, toks: &[Tok], loc: &Locale) -> Result<String, String> {
    let p = parts(micros)?;
    let mut out = String::new();
    write(&p, toks, loc, &mut out);
    Ok(out)
}

/// "General Date": the short date, the long time, or both, whichever the value has.
pub(super) fn general(micros: i64, loc: &Locale) -> Result<String, String> {
    format(micros, &[Tok::General], loc)
}

fn write(p: &Parts, toks: &[Tok], loc: &Locale, out: &mut String) {
    // With an AM/PM code anywhere in the format, hours run 1 to 12.
    let twelve = toks
        .iter()
        .any(|t| matches!(t, Tok::AmPm(_) | Tok::AP(_) | Tok::AmPmLocale));
    let hour = if twelve {
        (p.hour + 11) % 12 + 1
    } else {
        p.hour
    };
    let morning = p.hour < 12;
    let cased = |s: &str, upper: bool| {
        if upper {
            s.to_string()
        } else {
            s.to_lowercase()
        }
    };
    for t in toks {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Day => out.push_str(&p.day.to_string()),
            Tok::Day2 => out.push_str(&format!("{:02}", p.day)),
            Tok::DayAbbr => out.push_str(loc.days_abbr[p.weekday]),
            Tok::DayName => out.push_str(loc.days[p.weekday]),
            Tok::ShortDate => write(p, &parse(loc.short_date), loc, out),
            Tok::LongDate => write(p, &parse(loc.long_date), loc, out),
            Tok::Weekday => out.push_str(&(p.weekday + 1).to_string()),
            Tok::Week => {
                let jan1 = (p.weekday as i64 - (p.day_of_year - 1)).rem_euclid(7);
                out.push_str(&((p.day_of_year - 1 + jan1) / 7 + 1).to_string());
            }
            Tok::Month => out.push_str(&p.month.to_string()),
            Tok::Month2 => out.push_str(&format!("{:02}", p.month)),
            Tok::MonthAbbr => out.push_str(loc.months_abbr[p.month as usize - 1]),
            Tok::MonthName => out.push_str(loc.months[p.month as usize - 1]),
            Tok::Quarter => out.push_str(&((p.month - 1) / 3 + 1).to_string()),
            Tok::DayOfYear => out.push_str(&p.day_of_year.to_string()),
            Tok::Year2 => out.push_str(&format!("{:02}", p.year % 100)),
            Tok::Year4 => out.push_str(&format!("{:04}", p.year)),
            Tok::Hour => out.push_str(&hour.to_string()),
            Tok::Hour2 => out.push_str(&format!("{hour:02}")),
            Tok::Minute => out.push_str(&p.minute.to_string()),
            Tok::Minute2 => out.push_str(&format!("{:02}", p.minute)),
            Tok::Second => out.push_str(&p.second.to_string()),
            Tok::Second2 => out.push_str(&format!("{:02}", p.second)),
            Tok::LongTime => write(p, &parse(loc.long_time), loc, out),
            Tok::AmPm(upper) => out.push_str(&cased(if morning { "AM" } else { "PM" }, *upper)),
            Tok::AP(upper) => out.push_str(&cased(if morning { "A" } else { "P" }, *upper)),
            Tok::AmPmLocale => out.push_str(if morning { loc.am } else { loc.pm }),
            Tok::DateSep => out.push_str(loc.date_sep),
            Tok::TimeSep => out.push_str(loc.time_sep),
            Tok::General => {
                if p.has_date || !p.has_time {
                    write(p, &parse(loc.short_date), loc, out);
                }
                if p.has_date && p.has_time {
                    out.push(' ');
                }
                if p.has_time {
                    write(p, &parse(loc.long_time), loc, out);
                }
            }
        }
    }
}
