//! Power BI's automatic date tables: the hidden calendar Desktop makes for each date
//! column (`LocalDateTable_…`), its shape in an export, and the template it makes them
//! from (`DateTableTemplate_…`), which charted has no use for and writes anew.

use charted_model::{Column, ColumnKind, Model, Table};

pub const LOCAL: &str = "LocalDateTable_";
pub const TEMPLATE: &str = "DateTableTemplate_";
pub const IS_LOCAL: &str = "__PBI_LocalDateTable";
pub const IS_TEMPLATE: &str = "__PBI_TemplateDateTable";

/// More date columns than any real model has; the rest go without their date table.
pub const MOST: usize = 300;

/// The template's rows: Desktop never loads it.
const TEMPLATE_ROWS: &str = "Calendar(Date(2015,1,1), Date(2015,1,1))";

/// Whether a table's formula is the calendar Desktop writes, not some other one, which
/// could make any number of rows.
pub fn is_calendar(expression: &str) -> bool {
    let e = expression.trim_start().to_lowercase();
    e.strip_prefix("calendar")
        .is_some_and(|r| r.trim_start().starts_with('('))
}

/// `FORMAT([Date], "MMMM")` gives month names in the model's language, which charted
/// has only in the formula itself. `None` for English, another formula, or a language
/// charted has no names for.
pub fn in_language(expression: &str, culture: Option<&str>) -> Option<String> {
    let culture = culture.filter(|c| !c.eq_ignore_ascii_case("en-US"))?;
    charted_dax::format::locale::find(culture)?;
    let plain: String = expression.split_whitespace().collect();
    plain
        .eq_ignore_ascii_case("FORMAT([Date],\"MMMM\")")
        .then(|| format!("FORMAT([Date], \"MMMM\", \"{culture}\")"))
}

/// The hierarchy a date column's fields go through: Desktop makes one per table.
pub fn hierarchy(t: &Table) -> Option<&str> {
    t.hierarchies.first().map(|h| h.name.as_str())
}

/// The template Desktop expects beside its automatic date tables, made from one of them
/// so that its names are in the same language.
pub fn template(model: &Model) -> Option<Table> {
    let from = model.tables.iter().find(|t| t.is_auto_date())?;
    let id = |of: &str| {
        uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_OID,
            format!("template/{of}").as_bytes(),
        )
        .to_string()
    };
    let mut t = from.clone();
    t.id = id(&from.id);
    t.name = format!("{TEMPLATE}{}", t.id);
    if let Some(c) = &mut t.calculated {
        c.expression = TEMPLATE_ROWS.into();
    }
    for c in &mut t.columns {
        c.id = id(&c.id);
        c.sort_by = c.sort_by.as_deref().map(id);
    }
    for h in &mut t.hierarchies {
        h.id = id(&h.id);
        for l in &mut h.levels {
            l.column = id(&l.column);
        }
    }
    Some(t)
}

/// What Desktop notes on each column it made (`TemplateId`), by its data category.
pub fn template_id(c: &Column) -> Option<&'static str> {
    if !matches!(c.kind, ColumnKind::Calculated { .. }) {
        return None;
    }
    Some(match c.data_category.as_deref()? {
        "Years" => "Year",
        "MonthOfYear" => "MonthNumber",
        "Months" => "Month",
        "QuarterOfYear" => "QuarterNumber",
        "Quarters" => "Quarter",
        "DayOfMonth" => "Day",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops_calendar_and_month_names() {
        assert!(is_calendar(" Calendar (Date(2015,1,1), Date(2015,1,1))"));
        assert!(!is_calendar("CALENDARAUTO ()"));
        assert!(!is_calendar("GENERATESERIES ( 1, 10 )"));
        let month = "FORMAT ( [Date], \"MMMM\" )";
        assert_eq!(
            in_language(month, Some("da-DK")).as_deref(),
            Some("FORMAT([Date], \"MMMM\", \"da-DK\")")
        );
        assert_eq!(in_language(month, Some("en-US")), None);
        assert_eq!(in_language(month, Some("no-such")), None);
        assert_eq!(in_language("YEAR ( [Date] )", Some("da-DK")), None);
    }
}
