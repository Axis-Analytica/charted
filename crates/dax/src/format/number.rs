//! Custom numeric formats: `0 # . , %`, `E+` and `E-`, literal text, and up to four
//! sections separated by `;`.

use super::locale::Locale;

/// One `;`-separated part of a numeric format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Section {
    toks: Vec<Tok>,
    /// Digit placeholders before the decimal point, and after it.
    int_ph: usize,
    frac_ph: usize,
    grouping: bool,
    /// Divide by 1000 this many times (commas after the last integer placeholder).
    scale: i32,
    percent: bool,
    exponent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Lit(String),
    /// A digit placeholder before the point: `0` (true) or `#`.
    Int(bool),
    /// A digit placeholder after the point.
    Frac(bool),
    Point,
    Percent,
    /// `E+00`: the letter as written, whether a plus sign is shown, the least digits.
    Exp {
        letter: char,
        plus: bool,
        digits: usize,
    },
}

impl Section {
    pub(super) fn is_empty(&self) -> bool {
        self.toks.is_empty()
    }

    fn has_digits(&self) -> bool {
        self.int_ph + self.frac_ph > 0
    }
}

/// Splits a format on the semicolons that aren't quoted or escaped.
pub(super) fn split_sections(format: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut chars = format.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' if !quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(&format[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&format[start..]);
    out
}

pub(super) fn parse_section(s: &str) -> Section {
    let chars: Vec<char> = s.chars().collect();
    let mut sec = Section {
        toks: Vec::new(),
        int_ph: 0,
        frac_ph: 0,
        grouping: false,
        scale: 0,
        percent: false,
        exponent: false,
    };
    let mut point = false;
    let lit = |toks: &mut Vec<Tok>, text: &str| match toks.last_mut() {
        Some(Tok::Lit(l)) => l.push_str(text),
        _ => toks.push(Tok::Lit(text.to_string())),
    };
    let placeholder = |c: Option<&char>| matches!(c, Some('0' | '#'));
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                if let Some(n) = chars.get(i + 1) {
                    lit(&mut sec.toks, &n.to_string());
                }
                i += 2;
                continue;
            }
            '"' => {
                let end = chars[i + 1..]
                    .iter()
                    .position(|x| *x == '"')
                    .map(|p| i + 1 + p)
                    .unwrap_or(chars.len());
                let text: String = chars[i + 1..end].iter().collect();
                lit(&mut sec.toks, &text);
                i = end + 1;
                continue;
            }
            '0' | '#' if !sec.exponent => {
                if point {
                    sec.frac_ph += 1;
                    sec.toks.push(Tok::Frac(c == '0'));
                } else {
                    sec.int_ph += 1;
                    sec.toks.push(Tok::Int(c == '0'));
                }
            }
            '.' if !point && !sec.exponent => {
                point = true;
                sec.toks.push(Tok::Point);
            }
            ',' if !sec.exponent => {
                let run = chars[i..].iter().take_while(|x| **x == ',').count();
                let next = chars.get(i + run);
                if sec.has_digits() && !point && placeholder(next) {
                    // Between digit placeholders: thousands separators.
                    sec.grouping = true;
                } else if sec.has_digits() && !placeholder(next) {
                    // After the last digit placeholder: each comma divides by 1000.
                    sec.scale += run as i32;
                } else {
                    lit(&mut sec.toks, &",".repeat(run));
                }
                i += run;
                continue;
            }
            '%' => {
                sec.percent = true;
                sec.toks.push(Tok::Percent);
            }
            'E' | 'e'
                if sec.has_digits()
                    && !sec.exponent
                    && matches!(chars.get(i + 1), Some('+' | '-'))
                    && placeholder(chars.get(i + 2)) =>
            {
                let run = chars[i + 2..]
                    .iter()
                    .take_while(|x| matches!(x, '0' | '#'))
                    .count();
                let digits = chars[i + 2..i + 2 + run]
                    .iter()
                    .filter(|x| **x == '0')
                    .count();
                sec.exponent = true;
                sec.toks.push(Tok::Exp {
                    letter: c,
                    plus: chars[i + 1] == '+',
                    digits: digits.max(1),
                });
                i += 2 + run;
                continue;
            }
            _ => lit(&mut sec.toks, &c.to_string()),
        }
        i += 1;
    }
    sec
}

/// A non-negative number as decimal digits: `digits` without leading or trailing
/// zeros, the first worth `10^exp`. Zero has no digits.
#[derive(Debug, Clone)]
struct Dec {
    digits: Vec<u8>,
    exp: i32,
}

impl Dec {
    /// The 15 significant digits DAX keeps of a double (see `general_number`).
    fn of(x: f64) -> Dec {
        if x == 0.0 {
            return Dec {
                digits: Vec::new(),
                exp: 0,
            };
        }
        let (digits, exp) = super::round_15(super::exact_digits(x.abs()));
        if digits.iter().all(|d| *d == 0) {
            return Dec {
                digits: Vec::new(),
                exp: 0,
            };
        }
        Dec { digits, exp }
    }

    fn times_ten_to(&self, shift: i32) -> Dec {
        Dec {
            digits: self.digits.clone(),
            exp: self.exp + shift,
        }
    }

    /// The integer digits (no leading zeros) and exactly `frac` decimals, halves
    /// rounded away from zero.
    fn fixed(&self, frac: usize) -> (Vec<u8>, Vec<u8>) {
        let n = self.digits.len();
        let int_len = self.exp + 1;
        let (mut buf, rest): (Vec<u8>, Vec<u8>) = if self.digits.is_empty() {
            (Vec::new(), Vec::new())
        } else if int_len <= 0 {
            let mut all = vec![0; (-int_len) as usize];
            all.extend(&self.digits);
            (Vec::new(), all)
        } else {
            let k = int_len as usize;
            let mut int: Vec<u8> = self.digits[..k.min(n)].to_vec();
            int.resize(k, 0);
            (int, self.digits.get(k..).unwrap_or(&[]).to_vec())
        };
        let int_digits = buf.len();
        buf.extend(rest.iter().take(frac));
        buf.resize(int_digits + frac, 0);
        if rest.get(frac).is_some_and(|d| *d >= 5) {
            let mut i = buf.len();
            loop {
                if i == 0 {
                    buf.insert(0, 1);
                    break;
                }
                i -= 1;
                if buf[i] < 9 {
                    buf[i] += 1;
                    break;
                }
                buf[i] = 0;
            }
        }
        let split = buf.len() - frac;
        let frac_digits = buf.split_off(split);
        let lead = buf.iter().take_while(|d| **d == 0).count();
        (buf[lead..].to_vec(), frac_digits)
    }

    /// Scientific notation with `int` digits before the point and `frac` after: the
    /// digits and the exponent to show.
    fn scientific(&self, int: usize, frac: usize) -> (Vec<u8>, Vec<u8>, i32) {
        let sig = int + frac;
        if self.digits.is_empty() {
            return (Vec::new(), vec![0; frac], 0);
        }
        let mut exp = self.exp;
        let mut d: Vec<u8> = self.digits.iter().copied().take(sig).collect();
        d.resize(sig, 0);
        if self.digits.get(sig).is_some_and(|x| *x >= 5) {
            let mut i = sig;
            loop {
                if i == 0 {
                    // All nines: 9.99 becomes 10.0, shown as 1.00 with the next exponent.
                    d.insert(0, 1);
                    d.truncate(sig);
                    exp += 1;
                    break;
                }
                i -= 1;
                if d[i] < 9 {
                    d[i] += 1;
                    break;
                }
                d[i] = 0;
            }
        }
        let frac_digits = d.split_off(int);
        (d, frac_digits, exp - (int as i32 - 1))
    }
}

/// The section's text for a non-negative number, and whether every digit shown is
/// zero.
fn render(sec: &Section, value: &Dec, loc: &Locale) -> (String, bool) {
    let mut scaled = value.times_ten_to(-3 * sec.scale);
    if sec.percent {
        scaled = scaled.times_ten_to(2);
    }
    let (int, frac, exp) = if sec.exponent {
        let (i, f, e) = scaled.scientific(sec.int_ph.max(1), sec.frac_ph);
        (i, f, Some(e))
    } else {
        let (i, f) = scaled.fixed(sec.frac_ph);
        (i, f, None)
    };
    let zero = int.iter().chain(&frac).all(|d| *d == 0);
    // Decimals shown: up to the last `0` placeholder or the last digit that isn't zero.
    let frac_phs: Vec<bool> = sec
        .toks
        .iter()
        .filter_map(|t| match t {
            Tok::Frac(z) => Some(*z),
            _ => None,
        })
        .collect();
    let last_zero_ph = frac_phs.iter().rposition(|z| *z).map_or(0, |p| p + 1);
    let last_digit = frac.iter().rposition(|d| *d != 0).map_or(0, |p| p + 1);
    let shown_frac = last_zero_ph.max(last_digit);

    let mut out = String::new();
    let digit = |out: &mut String, d: u8, right: usize| {
        out.push(char::from(b'0' + d));
        if sec.grouping && right > 0 && right.is_multiple_of(3) {
            out.push_str(loc.group);
        }
    };
    // Digits the placeholders have no room for go before the first of them.
    let overflow = |out: &mut String, upto: usize| {
        for (j, d) in int.iter().enumerate().take(upto) {
            digit(out, *d, int.len() - 1 - j);
        }
    };
    let (mut seen_int, mut seen_frac, mut zero_ph) = (0usize, 0usize, false);
    for t in &sec.toks {
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Int(z) => {
                if seen_int == 0 && int.len() > sec.int_ph {
                    overflow(&mut out, int.len() - sec.int_ph);
                }
                zero_ph |= *z;
                let right = sec.int_ph - 1 - seen_int;
                seen_int += 1;
                if right < int.len() {
                    digit(&mut out, int[int.len() - 1 - right], right);
                } else if zero_ph {
                    digit(&mut out, 0, right);
                }
            }
            Tok::Point => {
                if sec.int_ph == 0 {
                    overflow(&mut out, int.len());
                }
                if shown_frac > 0 {
                    out.push_str(loc.decimal);
                }
            }
            Tok::Frac(_) => {
                if seen_frac < shown_frac {
                    out.push(char::from(b'0' + frac[seen_frac]));
                }
                seen_frac += 1;
            }
            Tok::Percent => out.push('%'),
            Tok::Exp {
                letter,
                plus,
                digits,
            } => {
                let e = exp.unwrap_or(0);
                out.push(*letter);
                if e < 0 {
                    out.push('-');
                } else if *plus {
                    out.push('+');
                }
                out.push_str(&format!("{:0digits$}", e.abs()));
            }
        }
    }
    (out, zero && sec.has_digits())
}

/// The fourth section's text, shown for a blank value.
pub(super) fn blank_text(sec: &Section, loc: &Locale) -> String {
    render(sec, &Dec::of(0.0), loc).0
}

/// A finite number through the sections: positive; negative; zero. A missing or empty
/// negative section is the first with a minus sign, a missing zero section the first.
pub(super) fn format(x: f64, secs: &[Section], loc: &Locale) -> String {
    let first = &secs[0];
    let section = |i: usize| secs.get(i).filter(|s| !s.is_empty());
    let zero_section = section(2).unwrap_or(first);
    if x == 0.0 {
        return render(zero_section, &Dec::of(0.0), loc).0;
    }
    let value = Dec::of(x);
    let (sec, minus) = match section(1) {
        Some(negative) if x < 0.0 => (negative, false),
        _ => (first, x < 0.0),
    };
    let (text, zero) = render(sec, &value, loc);
    if zero {
        // A value that rounds to zero is shown as zero, without a sign.
        return render(zero_section, &Dec::of(0.0), loc).0;
    }
    if minus { format!("-{text}") } else { text }
}
