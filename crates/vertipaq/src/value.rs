//! From a stored number to the value it stands for.

use crate::{Error, Result};

/// Days from 1899-12-30, day 0 of the stored dates, to 1970-01-01.
const EPOCH_DAYS: i64 = 25_569;
const DAY_MS: i64 = 86_400_000;
/// Years 100 to 9999, the range of an OLE Automation date.
const DATE_RANGE: std::ops::Range<f64> = -657_435.0..2_958_466.0;

/// Microseconds since 1970-01-01 of a stored date, or `None` if it's no date.
///
/// The column's type is DBTYPE_DATE, an OLE Automation date: a 64-bit float whose whole
/// part counts days from 1899-12-30 and whose fraction is the time of day, forwards also
/// when the days are negative (-1.25 is 1899-12-29 06:00).
///
/// A float has no exact form for most times. .NET, which Power BI is built on, reads one
/// back to the nearest millisecond. So does this, when a whole millisecond is as near as
/// the float can tell; otherwise the time keeps its microseconds.
pub(crate) fn micros(date: f64) -> Option<i64> {
    if !DATE_RANGE.contains(&date) {
        return None;
    }
    let size = date.abs();
    let days = size.trunc();
    let time = size - days; // exact
    let ms = (time * DAY_MS as f64).round() as i64;
    let whole_ms = (days as i64 * DAY_MS + ms) as f64 / DAY_MS as f64;
    let time = if (whole_ms - size).abs() <= size * f64::EPSILON {
        ms * 1000
    } else {
        (time * DAY_MS as f64 * 1000.0).round() as i64
    };
    let days = if date < 0.0 { -days } else { days } as i64;
    Some((days - EPOCH_DAYS) * DAY_MS * 1000 + time)
}

/// `XMValueDataDictionary`: the value is `(id + base) / magnitude`.
///
/// [MS-XLDM] 2.5.2.18.1 says to multiply by the magnitude. Real files show it divides:
/// columns with two decimals have magnitude 100, whole amounts of currency (stored in
/// ten-thousandths) have 0.0001, and only dividing puts latitudes and probabilities where
/// they can be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Linear {
    base: i64,
    scale: Scale,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Scale {
    /// A magnitude of 1 or less: multiply by the whole number it is one over.
    Times(i64),
    Over(f64),
}

impl Linear {
    pub fn new(base: i64, magnitude: f64) -> Result<Self> {
        const ODD: Error = Error::Unsupported("its magnitude is no power the engine uses");
        if !(magnitude.is_finite() && magnitude > 0.0) {
            return Err(ODD);
        }
        let scale = if magnitude > 1.0 {
            Scale::Over(magnitude)
        } else {
            // 0.0001 isn't exactly a ten-thousandth, so dividing by it would.
            let times = (1.0 / magnitude).round();
            if times > 1e15 || (times * magnitude - 1.0).abs() > 1e-9 {
                return Err(ODD);
            }
            Scale::Times(times as i64)
        };
        Ok(Self { base, scale })
    }

    pub fn long(&self, id: u32) -> Result<i64> {
        const BIG: Error = Error::Corrupt("a number is out of range");
        let sum = self.base.checked_add(id.into()).ok_or(BIG)?;
        match self.scale {
            Scale::Times(n) => sum.checked_mul(n).ok_or(BIG),
            // An integer column has only whole values, so the division has no rest.
            Scale::Over(n) if n.fract() == 0.0 && n < 1e18 && sum % n as i64 == 0 => {
                Ok(sum / n as i64)
            }
            Scale::Over(_) => Err(Error::Corrupt("a whole number has a fraction")),
        }
    }

    pub fn real(&self, id: u32) -> Result<f64> {
        match self.scale {
            Scale::Times(_) => self.long(id).map(|v| v as f64),
            Scale::Over(n) => {
                let sum = self
                    .base
                    .checked_add(id.into())
                    .ok_or(Error::Corrupt("a number is out of range"))?;
                Ok(sum as f64 / n)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000_000;

    #[test]
    fn dates_count_from_1899_12_30() {
        assert_eq!(micros(0.0), Some(-25_569 * DAY));
        assert_eq!(micros(25_569.0), Some(0));
        // 2024-02-29 12:00
        assert_eq!(micros(45_351.5), Some(1_709_208_000_000_000));
        assert_eq!(micros(2_958_465.0), Some(253_402_214_400_000_000));
        // Negative days still run forwards within the day.
        assert_eq!(micros(-1.25), Some((-25_570) * DAY + DAY / 4));
        assert_eq!(micros(-0.5), micros(0.5));
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::MIN,
            f64::MAX,
            2_958_466.0,
            -657_435.5,
        ] {
            assert_eq!(micros(bad), None, "{bad}");
        }
    }

    #[test]
    fn every_second_of_a_day_is_exact() {
        for day in [1i64, 2, 30_000, 45_351, 65_535, 65_536, 80_000, 2_958_465] {
            for second in 0..86_400i64 {
                let ms = second * 1000;
                let want = Some((day - EPOCH_DAYS) * DAY + ms * 1000);
                // As .NET writes one, and as a sum of days and a fraction.
                let net = (day * DAY_MS + ms) as f64 / DAY_MS as f64;
                assert_eq!(micros(net), want, "{day} {second}");
                let sum = day as f64 + second as f64 / 86_400.0;
                assert_eq!(micros(sum), want, "{day} {second}");
            }
        }
    }

    #[test]
    fn microseconds_survive_where_the_float_has_them() {
        for us in [1i64, 10, 123_457, 86_399_999_999] {
            let date = 100.0 + us as f64 / DAY as f64;
            assert_eq!(micros(date), Some((100 - EPOCH_DAYS) * DAY + us));
        }
    }

    #[test]
    fn linear_values() {
        let v = Linear::new(4937, 0.0001).unwrap();
        assert_eq!(v.long(3), Ok(49_400_000));
        let v = Linear::new(-10_849, 100.0).unwrap();
        assert_eq!(v.real(3), Ok(-108.46));
        assert!(v.long(3).is_err());
        assert_eq!(v.long(10_849 + 200), Ok(2));
        assert_eq!(Linear::new(-3, 1.0).unwrap().long(3), Ok(0));
        assert!(Linear::new(i64::MAX, 1.0).unwrap().long(3).is_err());
        assert!(Linear::new(i64::MAX - 9, 0.1).unwrap().long(3).is_err());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-300, 0.3] {
            assert!(Linear::new(0, bad).is_err(), "{bad}");
        }
    }
}
