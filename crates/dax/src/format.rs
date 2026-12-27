//! FORMAT: one engine for Power BI's format strings. The interpreter calls it
//! directly and the SQL compiler through the `dax_format_*` scalars that
//! `charted_engine::Database::open` registers, so the two can't disagree.
//!
//! It follows the format strings of Visual Basic (OLE Automation), as Microsoft's
//! FORMAT documentation says DAX does: named formats, custom numeric formats with up
//! to four sections, and custom date and time formats.

mod date;
pub mod locale;
mod number;

pub use locale::Locale;

/// A double as DAX writes it as text (`"" & x` when `x` is not an integer, and
/// FORMAT's "General Number"), as the Power BI Service answered: the exact decimal of
/// the double, rounded to 15 significant digits with halves away from zero, in fixed
/// notation unless that needs more than 15 digits before the point or after it, then
/// as `3.33333333333333E-05`. A 64-bit integer is written in full instead
/// (`1000000000000000`, not `1E+15`). DuckDB calls the same function through
/// `dax_general_number`.
pub fn general_number(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    // As the Service writes them (its C runtime's spelling).
    if !x.is_finite() {
        return if x.is_nan() {
            "-nan(ind)"
        } else if x > 0.0 {
            "inf"
        } else {
            "-inf"
        }
        .into();
    }
    // Scaling in f64 (`x * 10^k`, round, `/ 10^k`) lands on the wrong side of a
    // 15-digit boundary: 4010/27 is 148.518518518519 in Power BI and was
    // 148.518518518518 here. Round the exact decimal expansion instead.
    let (digits, exp) = round_15(exact_digits(x.abs()));
    let body = render_general(&digits, exp);
    if x.is_sign_negative() {
        format!("-{body}")
    } else {
        body
    }
}

/// Decimal digits of a finite positive double, with the exponent of the leading
/// digit. `1.25` is `([1, 2, 5], 0)`; `0.0125` is `([1, 2, 5], -2)`.
fn exact_digits(x: f64) -> (Vec<u8>, i32) {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let (mant, exp2) = if biased == 0 {
        (bits & ((1u64 << 52) - 1), -1022 - 52)
    } else {
        (
            (bits & ((1u64 << 52) - 1)) | (1u64 << 52),
            biased - 1023 - 52,
        )
    };
    if exp2 >= 0 {
        let mut limbs = u64_limbs(mant);
        shl_bits(&mut limbs, exp2 as u32);
        let digits = to_dec_digits(limbs);
        let exp = digits.len() as i32 - 1;
        return (digits, exp);
    }
    let shift = (-exp2) as u32;
    let ip = if shift >= 64 { 0 } else { mant >> shift };
    let rem = if shift >= 64 {
        mant
    } else {
        mant & ((1u64 << shift) - 1)
    };
    let mut digits = if ip == 0 {
        Vec::new()
    } else {
        to_dec_digits(u64_limbs(ip))
    };
    let exp = if digits.is_empty() {
        0
    } else {
        digits.len() as i32 - 1
    };
    if rem == 0 {
        return (if digits.is_empty() { vec![0] } else { digits }, exp);
    }
    let mut rem_limbs = u64_limbs(rem);
    let mut sh = shift;
    let mut frac = Vec::new();
    // rem / 2^sh. Each digit is floor(rem * 10 / 2^sh) = floor(rem * 5 / 2^(sh-1)).
    while !is_zero(&rem_limbs) && sh > 0 {
        mul_u32(&mut rem_limbs, 5);
        sh -= 1;
        frac.push(shr_split(&mut rem_limbs, sh) as u8);
    }
    if digits.is_empty() {
        let zeros = frac.iter().take_while(|d| **d == 0).count() as i32;
        let digs: Vec<u8> = frac.into_iter().skip(zeros as usize).collect();
        return (if digs.is_empty() { vec![0] } else { digs }, -(zeros + 1));
    }
    digits.extend(frac);
    (digits, exp)
}

/// 15 significant digits, halves away from zero. An all-nines carry grows the exponent.
fn round_15((mut digits, mut exp): (Vec<u8>, i32)) -> (Vec<u8>, i32) {
    if digits.len() <= 15 {
        return strip_trailing_zeros(digits, exp);
    }
    if digits[15] >= 5 {
        let mut i = 14;
        loop {
            if digits[i] < 9 {
                digits[i] += 1;
                break;
            }
            digits[i] = 0;
            if i == 0 {
                digits[0] = 1;
                exp += 1;
                break;
            }
            i -= 1;
        }
    }
    digits.truncate(15);
    strip_trailing_zeros(digits, exp)
}

fn strip_trailing_zeros(mut digits: Vec<u8>, exp: i32) -> (Vec<u8>, i32) {
    while digits.len() > 1 && digits.last() == Some(&0) {
        digits.pop();
    }
    if digits.is_empty() {
        (vec![0], 0)
    } else {
        (digits, exp)
    }
}

fn render_general(digits: &[u8], e: i32) -> String {
    let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
    let k = text.len() as i32;
    if e < 15 && (e >= 0 || -e - 1 + k <= 15) {
        if e >= 0 {
            let int = (e + 1) as usize;
            if text.len() <= int {
                format!("{text}{}", "0".repeat(int - text.len()))
            } else {
                format!("{}.{}", &text[..int], &text[int..])
            }
        } else {
            format!("0.{}{text}", "0".repeat((-e - 1) as usize))
        }
    } else {
        let rest = if k > 1 {
            format!(".{}", &text[1..])
        } else {
            String::new()
        };
        let sign = if e < 0 { '-' } else { '+' };
        format!("{}{rest}E{sign}{:02}", &text[..1], e.abs())
    }
}

// Little-endian base-2^32 limbs. The mantissa fits in a u64; the exponent does not.
fn u64_limbs(mut n: u64) -> Vec<u32> {
    if n == 0 {
        return vec![0];
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(n as u32);
        n >>= 32;
    }
    out
}

fn is_zero(a: &[u32]) -> bool {
    a.iter().all(|d| *d == 0)
}

fn trim(a: &mut Vec<u32>) {
    while a.len() > 1 && a.last() == Some(&0) {
        a.pop();
    }
    if a.is_empty() {
        a.push(0);
    }
}

fn mul_u32(a: &mut Vec<u32>, m: u32) {
    let mut carry = 0u64;
    for d in a.iter_mut() {
        let t = *d as u64 * m as u64 + carry;
        *d = t as u32;
        carry = t >> 32;
    }
    if carry > 0 {
        a.push(carry as u32);
    }
}

fn shl_bits(a: &mut Vec<u32>, bits: u32) {
    if bits == 0 || is_zero(a) {
        return;
    }
    let extra = (bits / 32) as usize;
    let bit = bits % 32;
    if bit != 0 {
        let mut carry = 0u32;
        for d in a.iter_mut() {
            let cur = *d;
            *d = (cur << bit) | carry;
            carry = cur >> (32 - bit);
        }
        if carry > 0 {
            a.push(carry);
        }
    }
    if extra > 0 {
        let mut n = vec![0; extra];
        n.append(a);
        *a = n;
    }
}

/// Split `a` into `a >> bits` (returned; a single decimal digit here) and
/// `a mod 2^bits` (left in `a`).
fn shr_split(a: &mut Vec<u32>, bits: u32) -> u32 {
    if bits == 0 {
        let q = a.first().copied().unwrap_or(0);
        debug_assert!(a.iter().skip(1).all(|d| *d == 0) && q < 10);
        a.clear();
        a.push(0);
        return q;
    }
    let mut shifted = a.clone();
    shr_bits(&mut shifted, bits);
    mask_low(a, bits);
    debug_assert!(shifted.len() <= 1 && shifted.first().copied().unwrap_or(0) < 10);
    shifted.first().copied().unwrap_or(0)
}

fn shr_bits(a: &mut Vec<u32>, bits: u32) {
    let limb = (bits / 32) as usize;
    let bit = bits % 32;
    if limb >= a.len() {
        a.clear();
        a.push(0);
        return;
    }
    a.drain(..limb);
    if bit == 0 {
        trim(a);
        return;
    }
    let mut carry = 0u32;
    for d in a.iter_mut().rev() {
        let cur = *d;
        *d = (cur >> bit) | carry;
        carry = cur << (32 - bit);
    }
    trim(a);
}

fn mask_low(a: &mut Vec<u32>, bits: u32) {
    let limb = (bits / 32) as usize;
    let bit = bits % 32;
    if bit == 0 {
        a.truncate(limb);
    } else if limb >= a.len() {
        return;
    } else {
        a.truncate(limb + 1);
        a[limb] &= (1u32 << bit) - 1;
    }
    trim(a);
}

fn to_dec_digits(mut a: Vec<u32>) -> Vec<u8> {
    if is_zero(&a) {
        return vec![0];
    }
    let mut rev = Vec::new();
    while !is_zero(&a) {
        rev.push(divmod10(&mut a));
    }
    rev.reverse();
    rev
}

fn divmod10(a: &mut Vec<u32>) -> u8 {
    let mut rem = 0u64;
    for d in a.iter_mut().rev() {
        let cur = (rem << 32) | *d as u64;
        *d = (cur / 10) as u32;
        rem = cur % 10;
    }
    trim(a);
    rem as u8
}

pub const MICROS_PER_DAY: i64 = 86_400_000_000;

/// What FORMAT is given to write.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FormatValue<'a> {
    Blank,
    Number(f64),
    /// A date or date/time, in microseconds since 1899-12-30 (day 0 of DAX's serial
    /// numbers).
    DateTime(i64),
    Text(&'a str),
    Bool(bool),
}

/// A format string and culture, read once and applied to many values.
#[derive(Debug, Clone)]
pub struct Formatter {
    kind: Kind,
    locale: &'static Locale,
}

#[derive(Debug, Clone)]
enum Kind {
    /// An empty format string: "General Number" or "General Date", by the value's type.
    General,
    GeneralNumber,
    GeneralDate,
    /// "Yes/No", "True/False", "On/Off": the text for a value that isn't zero, and
    /// for zero.
    Flag(&'static str, &'static str),
    Number(Vec<number::Section>),
    Date(Vec<date::Tok>),
}

/// Whether a custom format is a date format: it has date or time codes and no digit
/// placeholder. Quoted and escaped text doesn't count.
fn is_date_format(format: &str) -> bool {
    let mut date = false;
    let mut quoted = false;
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\\' => {
                chars.next();
            }
            '0' | '#' => return false,
            _ if "dmyhnsqwct".contains(c.to_ascii_lowercase()) => date = true,
            _ => {}
        }
    }
    date
}

impl Formatter {
    /// Reads a format string. `locale` is FORMAT's third argument (`"de-DE"`), empty
    /// for the default, en-US. The only error is a culture charted has no table for.
    pub fn new(format: &str, locale: &str) -> Result<Formatter, String> {
        let locale = locale::find(locale).ok_or_else(|| {
            format!(
                "FORMAT doesn't know the locale \"{locale}\"; charted has {}",
                locale::names().join(", ")
            )
        })?;
        let sections = |f: &str| {
            Kind::Number(
                number::split_sections(f)
                    .into_iter()
                    .take(4)
                    .map(number::parse_section)
                    .collect(),
            )
        };
        let kind = match format.trim().to_ascii_lowercase().as_str() {
            "" => Kind::General,
            "general number" => Kind::GeneralNumber,
            "currency" => sections(locale.currency),
            "fixed" => sections("0.00"),
            "standard" => sections("#,0.00"),
            "percent" => sections("0.00%"),
            "scientific" => sections("0.00E+00"),
            "yes/no" => Kind::Flag("Yes", "No"),
            "true/false" => Kind::Flag("True", "False"),
            "on/off" => Kind::Flag("On", "Off"),
            "general date" => Kind::GeneralDate,
            "long date" => Kind::Date(date::parse("dddddd")),
            "medium date" => Kind::Date(date::parse("dd-mmm-yy")),
            "short date" => Kind::Date(date::parse("ddddd")),
            "long time" => Kind::Date(date::parse("ttttt")),
            "medium time" => Kind::Date(date::parse("hh:nn AM/PM")),
            "short time" => Kind::Date(date::parse("hh:nn")),
            _ if is_date_format(format) => Kind::Date(date::parse(format)),
            _ => sections(format),
        };
        Ok(Formatter { kind, locale })
    }

    /// The value as text. An error is a number too large to be a date under a date
    /// format.
    pub fn format(&self, value: FormatValue) -> Result<String, String> {
        let loc = self.locale;
        let general = |x: f64| general_number(x).replace('.', loc.decimal);
        let moment =
            |x: f64| {
                let us = x * MICROS_PER_DAY as f64;
                if us.is_finite() && us.abs() < 4e18 {
                    Ok(us.round() as i64)
                } else {
                    Err("FORMAT can't write this value as a date: it is outside the years 1 to 9999"
                    .to_string())
                }
            };
        let serial = |us: i64| us as f64 / MICROS_PER_DAY as f64;
        Ok(match value {
            // Whatever the format: a fourth section isn't for blanks, as it is elsewhere.
            FormatValue::Blank => String::new(),
            FormatValue::Text(s) => s.to_string(),
            FormatValue::Bool(b) => match &self.kind {
                Kind::General => if b { "True" } else { "False" }.into(),
                Kind::Flag(yes, no) => if b { *yes } else { *no }.into(),
                // As a number TRUE is -1 here, as in Visual Basic.
                _ => return self.format(FormatValue::Number(if b { -1.0 } else { 0.0 })),
            },
            FormatValue::Number(x) => match &self.kind {
                Kind::General | Kind::GeneralNumber => general(x),
                Kind::Flag(yes, no) => if x != 0.0 { *yes } else { *no }.into(),
                // Infinity and NaN have no digits to place.
                Kind::Number(_) | Kind::GeneralDate | Kind::Date(_) if !x.is_finite() => general(x),
                Kind::Number(secs) => number::format(x, secs, loc),
                Kind::GeneralDate => date::general(moment(x)?, loc)?,
                Kind::Date(toks) => date::format(moment(x)?, toks, loc)?,
            },
            FormatValue::DateTime(us) => match &self.kind {
                Kind::General | Kind::GeneralDate => date::general(us, loc)?,
                Kind::Date(toks) => date::format(us, toks, loc)?,
                Kind::GeneralNumber => general(serial(us)),
                Kind::Flag(yes, no) => if us != 0 { *yes } else { *no }.into(),
                Kind::Number(secs) => number::format(serial(us), secs, loc),
            },
        })
    }
}

/// FORMAT ( value, format, locale ) in one call.
pub fn format_value(value: FormatValue, format: &str, locale: &str) -> Result<String, String> {
    Formatter::new(format, locale)?.format(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_number_matches_power_bi() {
        // Each as the Power BI Service wrote it (November 2026).
        for (x, want) in [
            (1.0 / 3.0, "0.333333333333333"),
            (87.03717472118959, "87.0371747211896"),
            (1234567.891, "1234567.891"),
            (0.000012345, "0.000012345"),
            (1e20 / 3.0, "3.33333333333333E+19"),
            (1e15, "1E+15"),
            (123456789012345.0, "123456789012345"),
            (100000000000000.5, "100000000000001"),
            (0.0001, "0.0001"),
            (1e-10 / 3.0, "3.33333333333333E-11"),
            (-2.5, "-2.5"),
            (1e-5, "0.00001"),
            (0.00001234567, "0.00001234567"),
            (1.0 / 3.0 * 1e-4, "3.33333333333333E-05"),
            (3.33333e-5, "0.0000333333"),
            (1e-5 / 3.0, "3.33333333333333E-06"),
            (1.0 / 3.0 * 1e-3, "3.33333333333333E-04"),
            (0.00012345, "0.00012345"),
            (0.1 + 0.2, "0.3"),
            (123456.5, "123456.5"),
            (0.0, "0"),
            (-0.0, "0"),
            // The last digit sits on a boundary the old f64 scale rounded the wrong way.
            (4010.0 / 27.0, "148.518518518519"),
            (1409.0 / 22.0, "64.0454545454545"),
            (776.0 / 11.0, "70.5454545454545"),
            (-4010.0 / 27.0, "-148.518518518519"),
            (f64::MIN_POSITIVE, "2.2250738585072E-308"),
            (f64::MAX, "1.79769313486232E+308"),
        ] {
            assert_eq!(general_number(x), want, "{x:e}");
        }
    }

    #[test]
    fn general_number_rounds_the_exact_decimal() {
        // Bit patterns, so the literals cannot collapse to a shorter double.
        // Each string is the exact decimal of that double, rounded to 15
        // significant digits, halves away from zero.
        for (bits, want) in [
            (0x0000_0000_0000_0001, "4.94065645841247E-324"),
            (0x0010_0000_0000_0000, "2.2250738585072E-308"),
            (0x7fef_ffff_ffff_ffff, "1.79769313486232E+308"),
            (0x3ff0_0000_0000_0000, "1"),
            (0x4024_0000_0000_0000, "10"),
            (0x3fe0_0000_0000_0000, "0.5"),
            (0x3fb9_9999_9999_999a, "0.1"),
            (0x3f50_0000_0000_0000, "0.0009765625"),
            (0x4163_12cf_f000_0000, "9999999.5"),
            (0x4341_c379_37e0_8000, "1E+16"),
            (0x91b7_584a_2265_b1f5, "-2.52275394624764E-223"),
            (0xcd61_3e30_d8f1_6adf, "-5.67466491813622E+64"),
            (0x1027_c4d1_c386_bbc4, "7.65492713388169E-231"),
            (0x1e2f_eb89_414c_343c, "2.7715077941826E-163"),
            (0xc2ce_6f44_7ed4_d57b, "-66926478731691"),
            (0x78e5_1061_7311_d8a3, "2.27901217086052E+274"),
            (0x612e_7696_a6ce_cc1b, "1.33839329922361E+160"),
            (0x35bf_992d_c9e9_c616, "8.44549679551309E-50"),
            (0x7ce4_2c82_1807_2e8c, "4.02638031361226E+293"),
            (0xe4b0_6ce6_0741_c7a8, "-1.03999924608797E+177"),
            (0x63ca_828d_d5f4_b3b2, "5.1224399926928E+172"),
            (0x9b81_0e76_6ec9_d286, "-3.36730400878008E-176"),
            (0xc464_7159_c324_c985, "-3.01682124348937E+21"),
            (0xb222_1a58_008a_05a6, "-3.35737038523722E-67"),
            (0x442e_3d43_7204_e52d, "2.78908409818195E+20"),
            (0xcd44_7e35_b8b6_d8fe, "-1.68606683915097E+64"),
            (0x9755_d4c1_3a90_2931, "-2.92050481310657E-196"),
            (0x1a2b_8f1f_f1fd_42a2, "1.29717143044098E-182"),
            (0x5143_1193_e6c3_f339, "2.89407019665052E+83"),
            (0x05b6_e6e3_07d4_bedc, "3.94271699589739E-281"),
        ] {
            assert_eq!(general_number(f64::from_bits(bits)), want, "{bits:#x}");
        }
    }
}
