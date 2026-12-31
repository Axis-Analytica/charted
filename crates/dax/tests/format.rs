//! FORMAT's engine, case by case. The expectations follow Power BI Desktop's answers of
//! December 2026 (the golden measures whose names start with *Format*), and Microsoft's
//! FORMAT documentation (the format strings of Visual Basic) where those say nothing.

use charted_dax::format::{FormatValue, MICROS_PER_DAY, format_value};

fn num(x: f64, f: &str) -> String {
    format_value(FormatValue::Number(x), f, "").unwrap()
}

/// A date/time from its parts, as microseconds since 1899-12-30.
fn at(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> FormatValue<'static> {
    // Days from civil (Howard Hinnant's algorithm), then to the 1899-12-30 epoch.
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468 + 25_569;
    FormatValue::DateTime(days * MICROS_PER_DAY + (h * 3600 + mi * 60 + s) * 1_000_000)
}

fn date(v: FormatValue, f: &str) -> String {
    format_value(v, f, "").unwrap()
}

#[test]
fn named_numeric_formats() {
    for (x, f, want) in [
        (12345.67, "General Number", "12345.67"),
        (12345.67, "general number", "12345.67"),
        (12345.67, "Currency", "$12,345.67"),
        (0.5, "Currency", "$0.50"),
        (-12345.678, "Currency", "($12,345.68)"),
        (-0.001, "Currency", "$0.00"),
        (12345.678, "Fixed", "12345.68"),
        (0.5, "Fixed", "0.50"),
        (12345.678, "Standard", "12,345.68"),
        (0.0, "Standard", "0.00"),
        (0.12345, "Percent", "12.35%"),
        (1.0, "Percent", "100.00%"),
        (12345.67, "Scientific", "1.23E+04"),
        (0.00012345, "Scientific", "1.23E-04"),
        (0.0, "Scientific", "0.00E+00"),
        (1.0, "Yes/No", "Yes"),
        (0.0, "Yes/No", "No"),
        (-3.0, "True/False", "True"),
        (0.0, "True/False", "False"),
        (2.0, "On/Off", "On"),
        (0.0, "On/Off", "Off"),
        (-12345.678, "Standard", "-12,345.68"),
        (-0.5, "Percent", "-50.00%"),
        // An empty format is General Number.
        (1.0 / 3.0, "", "0.333333333333333"),
        (1e20, "", "1E+20"),
    ] {
        assert_eq!(num(x, f), want, "FORMAT ( {x}, \"{f}\" )");
    }
}

#[test]
fn custom_numeric_formats() {
    for (x, f, want) in [
        // Digit placeholders.
        (5.0, "0", "5"),
        (5.4, "0", "5"),
        (5.5, "0", "6"),
        (-5.5, "0", "-6"),
        (5.0, "000", "005"),
        (1234.0, "000", "1234"),
        (5.0, "#", "5"),
        (0.0, "#", ""),
        (0.0, "0", "0"),
        (5.0, "0.00", "5.00"),
        (5.126, "0.00", "5.13"),
        (0.5, "#.00", ".50"),
        (0.5, "0.##", "0.5"),
        (0.125, "0.##", "0.13"),
        (5.0, "0.0#", "5.0"),
        (5.25, "0.0#", "5.25"),
        (1.005, "0.00", "1.01"),
        (0.285, "0.00", "0.29"),
        (2.5, "0", "3"),
        (0.05, "0.0", "0.1"),
        (99.995, "0.00", "100.00"),
        (1e15, "0", "1000000000000000"),
        (123456789.0, "0", "123456789"),
        // Thousands separators.
        (1234567.891, "#,0", "1,234,568"),
        (1234567.891, "#,##0.00", "1,234,567.89"),
        (1234567.891, "#,0.00", "1,234,567.89"),
        (999.0, "#,0", "999"),
        (1000.0, "#,0", "1,000"),
        (0.0, "#,0", "0"),
        (12.0, "#,000", "012"),
        (12.0, "0,000", "0,012"),
        (-1234.5, "#,0.0", "-1,234.5"),
        // Scaling commas.
        (1234567.0, "#,0,", "1,235"),
        (1234567.0, "0,", "1235"),
        (1234567.0, "0,,", "1"),
        (1234567.0, "0,,.0", "1.2"),
        (1234567.0, "#,0,,.0 \"M\"", "1.2 M"),
        // After the point they do nothing.
        (1234567.0, "0.0,,", "1234567.0"),
        (23413.0, "#,0.0,K", "23,413.0K"),
        (1500.0, "0,K", "2K"),
        // Percent.
        (0.256, "0%", "26%"),
        (0.256, "0.0%", "25.6%"),
        (0.256, "0.00 %", "25.60 %"),
        (-0.256, "0.0%", "-25.6%"),
        (12.0, "#,0%", "1,200%"),
        // Scientific.
        (12345.0, "0.00E+00", "1.23E+04"),
        (12345.0, "0.00E-00", "1.23E04"),
        (0.00012345, "0.00E-00", "1.23E-04"),
        (12345.0, "0.00e+0", "1.23e+4"),
        (12345.0, "0.###E+0", "1.235E+4"),
        (12000.0, "0.###E+0", "1.2E+4"),
        (9.999, "0.00E+00", "1.00E+01"),
        (12345.0, "00.0E+00", "12.3E+03"),
        (-12345.0, "0.0E+00", "-1.2E+04"),
        // Literal text.
        (1234.5, "$#,0.00", "$1,234.50"),
        (-1234.5, "$#,0.00", "-$1,234.50"),
        (5.0, "0 \"units\"", "5 units"),
        (5.0, "\"Total: \"0", "Total: 5"),
        (5.0, "\\#0", "#5"),
        (5.0, "0\\%", "5%"),
        (5.0, "0 \"%\"", "5 %"),
        (5.0, "(0)", "(5)"),
        (5.0, "+0", "+5"),
        (5.0, "0 kg", "5 kg"),
        (1234.0, "0-0", "123-4"),
        (5551234.0, "000-0000", "555-1234"),
        (5.0, "\"0\"", "0"),
        (5.0, "\"abc", "abc"),
        // Sections.
        (5.0, "0.0;(0.0)", "5.0"),
        (-5.0, "0.0;(0.0)", "(5.0)"),
        (0.0, "0.0;(0.0)", "0.0"),
        (5.0, "0;-0;\"zero\"", "5"),
        (-5.0, "0;-0;\"zero\"", "-5"),
        (0.0, "0;-0;\"zero\"", "zero"),
        (-5.0, "0;;\"zero\"", "-5"),
        (0.0, "0;-0;", "0"),
        (5.0, "\"up\";\"down\";\"flat\"", "up"),
        (-5.0, "\"up\";\"down\";\"flat\"", "down"),
        (0.0, "\"up\";\"down\";\"flat\"", "flat"),
        (-5.0, "$#,0.00;($#,0.00)", "($5.00)"),
        (5.0, "0\";\"0;0", "0;5"),
        (5.0, "0\\;0;0", "0;5"),
        // A value that rounds to zero is shown as zero, without a sign.
        (-0.001, "0.00", "0.00"),
        // As ui/src/format has it. What Power BI shows for these isn't recorded.
        (-0.0004, "+0.0%;-0.0%", "+0.0%"),
        (-0.0, "+0.0%;-0.0%", "+0.0%"),
        (-0.001, "0.00;(0.00)", "0.00"),
        (0.001, "0.0;-0.0;\"zero\"", "zero"),
        // The decimal separator is there even when no decimal is shown.
        (5.0, "#.##", "5."),
        (5.0, "0.", "5."),
        // No finite digits to place: the general text.
        (f64::INFINITY, "0.00", "inf"),
        (f64::NEG_INFINITY, "#,0", "-inf"),
    ] {
        assert_eq!(num(x, f), want, "FORMAT ( {x}, \"{f}\" )");
    }
}

#[test]
fn named_date_formats() {
    let dt = at(2008, 3, 12, 11, 7, 31);
    let d = at(2008, 3, 12, 0, 0, 0);
    let pm = at(2008, 3, 12, 17, 7, 31);
    for (v, f, want) in [
        (dt, "General Date", "3/12/2008 11:07:31 AM"),
        (d, "General Date", "3/12/2008"),
        (dt, "", "3/12/2008 11:07:31 AM"),
        (d, "", "3/12/2008"),
        (dt, "Long Date", "Wednesday, March 12, 2008"),
        (dt, "Medium Date", "12-Mar-08"),
        (at(2025, 1, 5, 0, 0, 0), "medium date", "05-Jan-25"),
        (dt, "Short Date", "3/12/2008"),
        (dt, "Long Time", "11:07:31 AM"),
        (pm, "Long Time", "5:07:31 PM"),
        (dt, "Medium Time", "11:07 AM"),
        (pm, "Medium Time", "05:07 PM"),
        (dt, "Short Time", "11:07"),
        (pm, "Short Time", "17:07"),
        (pm, "short time", "17:07"),
    ] {
        assert_eq!(date(v, f), want, "\"{f}\"");
    }
    // A time alone (day 0) is written without a date.
    assert_eq!(
        format_value(
            FormatValue::DateTime(MICROS_PER_DAY / 4),
            "General Date",
            ""
        )
        .unwrap(),
        "6:00:00 AM"
    );
}

#[test]
fn custom_date_formats() {
    // A Sunday afternoon in the first week of the year.
    let v = at(2025, 1, 5, 15, 4, 9);
    for (f, want) in [
        ("d", "5"),
        ("dd", "05"),
        ("ddd", "Sun"),
        ("dddd", "Sunday"),
        ("ddddd", "1/5/2025"),
        ("dddddd", "Sunday, January 5, 2025"),
        ("m", "1"),
        ("mm", "01"),
        ("mmm", "Jan"),
        ("mmmm", "January"),
        ("yy", "25"),
        ("yyyy", "2025"),
        ("y", "5"),
        ("q", "1"),
        ("w", "1"),
        ("ww", "2"),
        ("h", "15"),
        ("hh", "15"),
        ("n", "4"),
        ("nn", "04"),
        ("s", "9"),
        ("ss", "09"),
        ("ttttt", "3:04:09 PM"),
        ("c", "1/5/2025 3:04:09 PM"),
        ("h AM/PM", "3 PM"),
        ("hh am/pm", "03 pm"),
        ("h A/P", "3 P"),
        ("h a/p", "3 p"),
        ("h AMPM", "3 PM"),
        ("hh:nn:ss", "15:04:09"),
        // m after h is minutes; before s alone it is the month.
        ("hh:mm:ss", "15:04:09"),
        ("h:m", "15:4"),
        ("mm:ss", "01:09"),
        ("nn:ss", "04:09"),
        ("hh:mm", "15:04"),
        ("mm/dd hh:mm", "01/05 15:04"),
        ("yyyy-mm-dd", "2025-01-05"),
        ("yyyy-mm-dd hh:mm:ss", "2025-01-05 15:04:09"),
        ("dd/mm/yyyy", "05/01/2025"),
        ("dddd d mmmm yyyy", "Sunday 5 January 2025"),
        // Case doesn't matter: MM is a month, HH an hour.
        ("yyyy-MM-dd", "2025-01-05"),
        ("MMM yyyy", "Jan 2025"),
        ("MMMM D, YYYY", "January 5, 2025"),
        ("HH:mm", "15:04"),
        ("hh:mm tt", "15:04 tt"),
        // Literal text.
        ("\"Week\" ww", "Week 2"),
        ("yyyy\\qq", "2025q1"),
        ("\"Q\"q yyyy", "Q1 2025"),
        ("d.m.yy", "5.1.25"),
        ("yyyy, mmm d", "2025, Jan 5"),
    ] {
        assert_eq!(date(v, f), want, "\"{f}\"");
    }
    for (v, f, want) in [
        (at(2024, 12, 31, 0, 0, 0), "y", "366"),
        (at(2024, 12, 31, 0, 0, 0), "ww", "53"),
        (at(2024, 12, 31, 0, 0, 0), "q", "4"),
        (at(2024, 12, 31, 0, 0, 0), "w dddd", "3 Tuesday"),
        (at(2024, 1, 1, 0, 0, 0), "ww", "1"),
        (at(2024, 1, 7, 0, 0, 0), "ww", "2"),
        (at(2025, 6, 1, 0, 0, 0), "h:nn AM/PM", "12:00 AM"),
        (at(2025, 6, 1, 12, 30, 0), "h:nn AM/PM", "12:30 PM"),
        (at(2025, 6, 1, 0, 0, 0), "hh", "00"),
        (at(1900, 3, 1, 0, 0, 0), "yyyy-mm-dd", "1900-03-01"),
        (at(1850, 7, 4, 0, 0, 0), "d mmm yyyy", "4 Jul 1850"),
    ] {
        assert_eq!(date(v, f), want, "\"{f}\"");
    }
}

#[test]
fn numbers_and_dates_cross_over() {
    // A number under a date format is a serial number: days since 1899-12-30.
    assert_eq!(num(45000.0, "yyyy-mm-dd"), "2023-03-15");
    assert_eq!(num(45000.75, "yyyy-mm-dd hh:nn"), "2023-03-15 18:00");
    assert_eq!(num(1.0, "Short Date"), "12/31/1899");
    assert_eq!(num(0.5, "Long Time"), "12:00:00 PM");
    // A date under a number format is its serial number.
    assert_eq!(date(at(2023, 3, 15, 0, 0, 0), "0"), "45000");
    assert_eq!(date(at(2023, 3, 15, 18, 0, 0), "0.00"), "45000.75");
    assert_eq!(date(at(2023, 3, 15, 0, 0, 0), "General Number"), "45000");
    assert_eq!(date(at(2023, 3, 15, 0, 0, 0), "#,0"), "45,000");
    // Past the year 9999 there is no date to write.
    assert!(format_value(FormatValue::Number(1e9), "yyyy", "").is_err());
    // Infinity has no date either, and is written as it is without a format.
    assert_eq!(num(f64::INFINITY, "yyyy"), "inf");
    assert_eq!(num(f64::NEG_INFINITY, "Long Date"), "-inf");
}

#[test]
fn blank_text_and_logical_values() {
    let f = |v, f: &str| format_value(v, f, "").unwrap();
    // Blank is empty text, whatever the format.
    for format in [
        "",
        "0.00",
        "General Number",
        "yyyy-mm-dd",
        "Yes/No",
        "0;-0;0",
        // A fourth section isn't the text for blank, as it is in Visual Basic.
        "0;-0;0;\"none\"",
    ] {
        assert_eq!(f(FormatValue::Blank, format), "", "\"{format}\"");
    }
    assert_eq!(f(FormatValue::Number(0.0), "0;-0;\"z\";\"none\""), "z");
    // Text passes through unchanged.
    assert_eq!(f(FormatValue::Text("abc"), "0.00"), "abc");
    assert_eq!(f(FormatValue::Text("12"), "000"), "12");
    assert_eq!(f(FormatValue::Text("2024-01-31"), "yyyy"), "2024-01-31");
    assert_eq!(f(FormatValue::Text(""), "0"), "");
    // Logical values: TRUE is -1 as a number.
    assert_eq!(f(FormatValue::Bool(true), ""), "True");
    assert_eq!(f(FormatValue::Bool(false), ""), "False");
    assert_eq!(f(FormatValue::Bool(false), "General Number"), "0");
    assert_eq!(f(FormatValue::Bool(true), "General Number"), "-1");
    assert_eq!(f(FormatValue::Bool(true), "Yes/No"), "Yes");
    assert_eq!(f(FormatValue::Bool(false), "On/Off"), "Off");
    assert_eq!(f(FormatValue::Bool(true), "0.0"), "-1.0");
}

#[test]
fn locales() {
    let f = |v, f: &str, l: &str| format_value(v, f, l).unwrap();
    let x = FormatValue::Number(1234567.891);
    let d = at(2008, 3, 12, 17, 7, 31);
    for (v, format, locale, want) in [
        (x, "#,0.00", "en-US", "1,234,567.89"),
        (x, "#,0.00", "EN-us", "1,234,567.89"),
        (x, "#,0.00", "de-DE", "1.234.567,89"),
        (x, "#,0.00", "de", "1.234.567,89"),
        (x, "#,0.00", "fr-FR", "1\u{a0}234\u{a0}567,89"),
        (x, "Currency", "en-GB", "£1,234,567.89"),
        (x, "Currency", "de-DE", "1.234.567,89 €"),
        (x, "Currency", "nl-NL", "€ 1.234.567,89"),
        (x, "Currency", "da-DK", "1.234.567,89 kr."),
        (x, "General Number", "de-DE", "1234567,891"),
        (x, "0.0", "it-IT", "1234567,9"),
        (d, "Short Date", "en-GB", "12/03/2008"),
        (d, "Short Date", "en-AU", "12/03/2008"),
        (d, "Short Date", "de-DE", "12.03.2008"),
        (d, "Short Date", "nl-NL", "12-3-2008"),
        (d, "Long Date", "de-DE", "Mittwoch, 12. März 2008"),
        (d, "Long Date", "fr-FR", "mercredi 12 mars 2008"),
        (d, "Long Date", "es-ES", "miércoles, 12 de marzo de 2008"),
        (d, "Long Date", "en-AU", "Wednesday, 12 March 2008"),
        (d, "Long Time", "de-DE", "17:07:31"),
        (d, "Long Time", "en-AU", "5:07:31 PM"),
        (d, "General Date", "en-GB", "12/03/2008 17:07:31"),
        (d, "mmmm", "it-IT", "marzo"),
        (d, "ddd d mmm", "pt-BR", "qua 12 mar"),
        (d, "ddd d mmm", "es-ES", "mi. 12 mar"),
        (d, "Medium Date", "da-DK", "12-mar-08"),
        (d, "dd/mm/yyyy", "de-DE", "12.03.2008"),
        (d, "dd\\/mm\\/yyyy", "de-DE", "12/03/2008"),
    ] {
        assert_eq!(f(v, format, locale), want, "\"{format}\" in {locale}");
    }
    let err = format_value(x, "0", "xx-XX").unwrap_err();
    assert!(err.contains("xx-XX") && err.contains("en-US"), "{err}");
}

/// The cases the UI's display formatter is held to as well
/// (ui/src/format/format.test.ts reads the same file).
#[test]
fn shared_vectors() {
    let doc: serde_json::Value = serde_json::from_str(include_str!("format_vectors.json")).unwrap();
    for case in doc["numbers"].as_array().unwrap() {
        let (x, f, want) = (
            case[0].as_f64().unwrap(),
            case[1].as_str().unwrap(),
            case[2].as_str().unwrap(),
        );
        assert_eq!(num(x, f), want, "FORMAT ( {x}, \"{f}\" )");
    }
    assert_eq!(doc["moment"], "2025-03-07 14:05:09");
    let moment = at(2025, 3, 7, 14, 5, 9);
    for case in doc["dates"].as_array().unwrap() {
        let (f, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(date(moment, f), want, "\"{f}\"");
    }
}
