//! What an export can't take to Power BI as it is in charted, before anything is written:
//! the export report. Each setting charted offers is either written in Power BI's own
//! terms or named here; `tests/export_check.rs` tries every one of them, by the UI's
//! registry, so a new setting that nobody handled fails it. A new part of a page or a
//! visual doesn't compile until it is taken up here: nothing is taken with `..`.
use super::drawn::made_here;
use super::*;
use crate::catalog;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use ts_rs::TS;

/// What an export report says of one thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportNote {
    pub level: ExportLevel,
    /// The page it is on. None for the model and for the whole report.
    pub page: Option<String>,
    /// The visual, by its type and title.
    pub visual: Option<ExportedVisual>,
    /// What it is about, in English (the UI translates it, with the next two).
    pub what: String,
    /// The names it is about: a field, a measure, fonts. Never translated.
    pub names: Vec<String>,
    /// What Power BI does.
    pub happens: String,
    /// What to do about it.
    pub advice: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportedVisual {
    pub id: Id,
    /// Its type's name, in English.
    pub label: String,
    /// Its title, or the name of its first field.
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ExportLevel {
    /// Power BI refuses the model until it is changed.
    Refused,
    /// What someone who gets the export should know of its data.
    Data,
    /// Something looks or works differently, or isn't there.
    Different,
}

/// When a setting that isn't carried makes a difference.
enum When {
    /// It isn't at charted's default.
    Changed,
    /// It has one of these values.
    Is(&'static [&'static str]),
    On,
    Off,
}

/// What a note says: what, what Power BI does, and what to do.
type Text = (&'static str, &'static str, &'static str);

struct Lost {
    types: &'static [&'static str],
    object: &'static str,
    names: &'static [&'static str],
    when: When,
    /// A setting that must be on, or a role that must have a field, for it to be seen.
    only: Only,
    text: Text,
}

#[derive(Clone, Copy)]
enum Only {
    Always,
    With(&'static str, &'static str),
    Role(&'static str),
    /// On a map with bubbles.
    Bubbles,
    /// Not on visuals that came from Power BI.
    Here,
}

const DELTA: Text = (
    "The change next to the value",
    "Power BI's card shows the value alone.",
    "Put the change in a card of its own.",
);
const REFERENCE: Text = (
    "The values under each value",
    "Power BI's multi-row card leaves them out.",
    "Add them as values, or put them in a card of their own.",
);
const GRIDLINES: Text = (
    "Gridlines of the category axis",
    "A waterfall chart has none in Power BI.",
    "Turn them off to see the chart as it will be.",
);
const MULTIPLES: &[&str] = &[
    "columnChart",
    "barChart",
    "stackedColumnChart",
    "stackedBarChart",
    "hundredPercentStackedColumnChart",
    "hundredPercentStackedBarChart",
    "lineChart",
    "areaChart",
    "stackedAreaChart",
    "hundredPercentStackedAreaChart",
];

const LOST: &[Lost] = &[
    Lost {
        types: &["card"],
        object: "callout",
        names: &["align"],
        when: When::Is(&["left"]),
        only: Only::Always,
        text: (
            "The value's alignment",
            "Power BI's card has its value in the middle.",
            "Set it to center to see the card as it will be.",
        ),
    },
    Lost {
        types: &["card"],
        object: "label",
        names: &["position"],
        when: When::Is(&["above"]),
        only: Only::With("label", "show"),
        text: (
            "The label above the value",
            "Power BI's card has its label below the value.",
            "Use the visual's title instead of the label.",
        ),
    },
    Lost {
        types: &["card"],
        object: "delta",
        names: &["label", "direction"],
        when: When::Changed,
        only: Only::Role("delta"),
        text: DELTA,
    },
    Lost {
        types: &["multiRowCard"],
        object: "callout",
        names: &["displayUnits", "decimals"],
        when: When::Changed,
        only: Only::Always,
        text: (
            "Display units and decimals of the values",
            "Power BI's multi-row card writes values as the measure's format has them.",
            "Set the measure's format instead.",
        ),
    },
    Lost {
        types: &["multiRowCard"],
        object: "layout",
        names: &["columns"],
        when: When::Changed,
        only: Only::Always,
        text: (
            "The number of columns",
            "Power BI puts as many values side by side as fit.",
            "Make the visual as wide as the values need.",
        ),
    },
    Lost {
        types: &["multiRowCard"],
        object: "layout",
        names: &["accentAt"],
        when: When::Is(&["right"]),
        only: Only::With("layout", "accent"),
        text: (
            "The bar at the right",
            "Power BI's multi-row card has its bar at the left.",
            "Put the bar at the left to see the card as it will be.",
        ),
    },
    Lost {
        types: &["multiRowCard"],
        object: "reference",
        names: &["displayUnits", "color", "fontSize", "fontFamily"],
        when: When::Changed,
        only: Only::Role("reference"),
        text: REFERENCE,
    },
    Lost {
        types: &["gauge"],
        object: "callout",
        names: &["fontSize"],
        when: When::Changed,
        only: Only::With("callout", "show"),
        text: (
            "The value's text size",
            "Power BI fits the value to the gauge.",
            "Change the size of the visual instead.",
        ),
    },
    Lost {
        types: &["waterfallChart"],
        object: "categoryAxis",
        names: &["gridlines"],
        when: When::On,
        only: Only::Always,
        text: GRIDLINES,
    },
    Lost {
        types: &["waterfallChart"],
        object: "categoryAxis",
        names: &["gridlineColor", "gridlineWidth", "gridlineStyle"],
        when: When::Changed,
        only: Only::With("categoryAxis", "gridlines"),
        text: GRIDLINES,
    },
    Lost {
        types: &["waterfallChart"],
        object: "breakdown",
        names: &["total"],
        when: When::Off,
        only: Only::Always,
        text: (
            "The total column that is off",
            "Power BI always draws the total of a waterfall chart.",
            "Turn it on to see the chart as it will be.",
        ),
    },
    Lost {
        types: MULTIPLES,
        object: "smallMultiples",
        names: &["sharedY"],
        when: When::Off,
        only: Only::Role("smallMultiples"),
        text: (
            "An axis of its own for each small chart",
            "The small charts share one axis in Power BI.",
            "In Power BI, turn off the shared y-axis in the visual's format settings.",
        ),
    },
    Lost {
        types: &["map"],
        object: "map",
        names: &["area", "zoom"],
        when: When::Changed,
        only: Only::Always,
        text: (
            "The area the map shows",
            "Power BI's map goes to where its places are by itself.",
            "Move and zoom the map in Power BI, if you want another view.",
        ),
    },
    Lost {
        types: &["map"],
        object: "map",
        names: &["bubbleSize"],
        when: When::Changed,
        only: Only::Always,
        text: (
            "The size of the bubbles",
            "Power BI uses its own size: it counts in other units.",
            "Set it in Power BI, under Bubble layer.",
        ),
    },
    Lost {
        types: &["map"],
        object: "fill",
        names: &["legend"],
        when: When::Changed,
        only: Only::Always,
        text: (
            "The map's color scale",
            "Power BI has its own.",
            "Turn it on or off in Power BI, under Legend.",
        ),
    },
    Lost {
        types: &["map"],
        object: "fill",
        names: &["low"],
        when: When::Changed,
        only: Only::Bubbles,
        text: (
            "The color of the lowest value",
            "On a map with bubbles, they all have one color.",
            "Show the places as filled shapes to see both colors.",
        ),
    },
    Lost {
        types: &["map"],
        object: "dataLabels",
        names: &["show", "values", "fontSize", "color", "fontFamily"],
        when: When::Changed,
        only: Only::With("dataLabels", "show"),
        text: (
            "The labels of the places",
            "Power BI's map has the names of places in the map under it.",
            "Turn them on in Power BI, under Category labels.",
        ),
    },
    Lost {
        types: &["scatterChart"],
        object: "markers",
        names: &["size"],
        when: When::Changed,
        only: Only::Always,
        text: (
            "The size of the points",
            "Power BI uses its own size: it counts in other units.",
            "Set it in Power BI, under Markers.",
        ),
    },
    Lost {
        types: &["textbox"],
        object: "text",
        names: &["fit"],
        when: When::On,
        only: Only::Here,
        text: (
            "Text that shrinks to fit",
            "Power BI doesn't shrink text: what doesn't fit is scrolled to.",
            "Make the box as large as its text, or the text smaller.",
        ),
    },
    Lost {
        types: &["actionButton"],
        object: "button",
        names: &["kind"],
        when: When::Is(&["pageNavigation", "drillthrough"]),
        only: Only::Always,
        text: (
            "The button's icon",
            "Power BI has no such icon and shows a right arrow.",
            "Pick an icon that both have, such as an arrow.",
        ),
    },
    Lost {
        types: &["actionButton"],
        object: "button",
        names: &["fit"],
        when: When::Is(&["none"]),
        only: Only::With("button", "image"),
        text: OWN_SIZE,
    },
];

const OWN_SIZE: Text = (
    "A picture at its own size",
    "Power BI fits the picture to where it is.",
    "Set the picture to fit or to fill.",
);
const TALL_TEXT: Text = (
    "Text higher than its box",
    "Power BI shows a scroll bar beside it.",
    "Make the box higher, or the text smaller.",
);
const LINE_OF_VALUES: Text = (
    "The average, min or max line",
    "Power BI has no such line for each series, nor on stacked and combined charts.",
    "Leave the series out, or show the number in a card.",
);
const TREND: Text = (
    "The trend line",
    "Power BI draws one only over dates or numbers.",
    "Put a date or a number on the axis.",
);
const NO_TREND: Text = (
    "The trend line of a combined chart",
    "Power BI has none on lines over stacked columns.",
    "Use columns side by side with the lines.",
);
const ICONS: Text = (
    "Icons in cells",
    "The export leaves them out.",
    "Use background colors or data bars, or add the icons in Power BI.",
);
const RULE: Text = (
    "A color rule",
    "The export leaves it out: a rule in percent, or one without a number for its middle.",
    "Give the rule's limits as numbers.",
);
const FILTER: Text = (
    "A filter",
    "The filter is there and filters nothing, so numbers can differ.",
    "Set the filter again in Power BI, or use a condition that both have.",
);
const CHOICE: Text = (
    "What the slicer has chosen",
    "The slicer starts without a choice, so numbers can differ.",
    "Choose it again in Power BI.",
);
const DRILLED: Text = (
    "What the visual is drilled into",
    "Power BI shows that level for everything, not for the one value.",
    "Drill up before exporting, or drill down again in Power BI.",
);
const TIP: Text = (
    "The page shown as its tooltip",
    "That page isn't a tooltip page, so Power BI shows its usual tooltip.",
    "Turn on \"Use as a tooltip\" in that page's settings.",
);
const BOTH_TOTALS: Text = (
    "Subtotals and the grand total",
    "Power BI shows both or neither.",
    "Turn both on or both off.",
);
const NO_TYPE: Text = (
    "The visual",
    "Power BI has no visual of this type.",
    "Use another visual.",
);
const NO_FIELD: Text = (
    "A field",
    "The field isn't in the model any more, so the visual lacks it.",
    "Put another field in its place.",
);
const UNKNOWN: Text = (
    "A setting this version doesn't export",
    "Power BI uses its own.",
    "Check the visual in Power BI.",
);
const DRILL_AND_TIP: Text = (
    "The page as a tooltip",
    "In Power BI a page is for drill-through or a tooltip, not both. It is a drill-through page there.",
    "Make a copy of the page for the tooltip.",
);
const NO_THEME: Text = (
    "The report's colors",
    "The report has no theme of its own, and follows charted's. It is exported in the colors of the theme named here.",
    "Pick a theme for the report to choose its colors.",
);
const FONTS: Text = (
    "Fonts Power BI doesn't come with",
    "Power BI uses another font where these aren't installed.",
    "Install them where the report is read, or pick a font such as Segoe UI or Arial.",
);
const BOOKMARK_DRILL: Text = (
    "How far a bookmark has drilled down",
    "The bookmark leaves it as it is in Power BI.",
    "Update the bookmark in Power BI after drilling down.",
);
const BOOKMARK_FILTER: Text = (
    "A bookmark's filter or slicer choice",
    "The bookmark doesn't set it in Power BI, so numbers can differ.",
    "Set it in Power BI and update the bookmark there.",
);
const MADE_UP: Text = (
    "Tables with made-up rows",
    "Power BI shows made-up rows like any others: nothing in the export marks them.",
    "Tell whoever gets the export, or load the real data first.",
);
const VARIABLE: Text = (
    "Variable names Power BI doesn't accept",
    "The formula gives an error in Power BI, and so does every visual that uses it.",
    "Rename the variables in the formula: put _ before the name, and use only the letters a to z, digits and _.",
);
const LIKE_A_COLUMN: Text = (
    "A measure with the name of a column",
    "Power BI doesn't open a model where a table has a measure and a column of one name, in capitals or not.",
    "Rename the measure or the column.",
);
const SAME_MEASURE: Text = (
    "Measures with one name",
    "Power BI doesn't open a model where two measures have one name, in any tables, in capitals or not.",
    "Rename one of them.",
);
const SAME_COLUMN: Text = (
    "Columns with one name",
    "Power BI doesn't open a model where two columns of a table have one name, in capitals or not.",
    "Rename one of them.",
);
const SAME_TABLE: Text = (
    "Tables with one name",
    "Power BI doesn't open a model where two tables have one name, in capitals or not.",
    "Rename one of them.",
);
const TWO_ACTIVE: Text = (
    "Active relationships between the same tables",
    "Power BI allows one active relationship between two tables.",
    "Make the others inactive.",
);

const OTHERS: &[Text] = &[
    OWN_SIZE,
    TALL_TEXT,
    LINE_OF_VALUES,
    TREND,
    NO_TREND,
    ICONS,
    RULE,
    FILTER,
    CHOICE,
    DRILLED,
    TIP,
    BOTH_TOTALS,
    NO_TYPE,
    NO_FIELD,
    UNKNOWN,
    DRILL_AND_TIP,
    NO_THEME,
    FONTS,
    BOOKMARK_DRILL,
    BOOKMARK_FILTER,
    MADE_UP,
    VARIABLE,
    LIKE_A_COLUMN,
    SAME_MEASURE,
    SAME_COLUMN,
    SAME_TABLE,
    TWO_ACTIVE,
];

/// Every sentence a report can have, for the check that all are translated.
pub fn texts() -> BTreeSet<&'static str> {
    let all = LOST.iter().map(|l| l.text).chain(OTHERS.iter().copied());
    all.flat_map(|(a, b, c)| [a, b, c]).collect()
}

/// The fonts in Power BI Desktop's font menu. Others publish nearly the same list, such as
/// github.com/AnttiRask/ThemeALot (R/mod_theme_creator.R).
const FONT_LIST: &[&str] = &[
    "Arial",
    "Arial Black",
    "Arial Unicode MS",
    "Calibri",
    "Cambria",
    "Cambria Math",
    "Candara",
    "Comic Sans MS",
    "Consolas",
    "Constantia",
    "Corbel",
    "Courier New",
    "DIN",
    "Georgia",
    "Lucida Sans Unicode",
    "Segoe UI",
    "Segoe UI Bold",
    "Segoe UI Light",
    "Segoe UI Semibold",
    "Segoe UI Symbol",
    "Symbol",
    "Tahoma",
    "Times New Roman",
    "Trebuchet MS",
    "Verdana",
    "Wingdings",
    // How theme files name some of them.
    "wf_standard-font",
    "wf_segoe-ui_normal",
];

/// What a visual keeps beside the settings of the registry.
const BESIDE: &[&str] = &[
    "columnFormats",
    "conditionalFormatting",
    "pointColors",
    "expansion",
    "syncGroup",
    "tooltip",
];

struct Notes(Vec<ExportNote>);

impl Notes {
    fn add(
        &mut self,
        page: Option<&str>,
        visual: Option<&ExportedVisual>,
        (what, happens, advice): Text,
        names: impl IntoIterator<Item = String>,
    ) {
        let page = page.map(str::to_string);
        // One line for each thing, however many settings it has.
        let same =
            |n: &&mut ExportNote| n.what == what && n.page == page && n.visual.as_ref() == visual;
        if let Some(n) = self.0.iter_mut().find(same) {
            for x in names {
                if !n.names.contains(&x) {
                    n.names.push(x);
                }
            }
            return;
        }
        self.0.push(ExportNote {
            level: ExportLevel::Different,
            page,
            visual: visual.cloned(),
            what: what.into(),
            names: names.into_iter().collect(),
            happens: happens.into(),
            advice: advice.into(),
        });
    }

    fn refused(&mut self, text: Text, names: Vec<String>) {
        self.at(ExportLevel::Refused, text, names);
    }

    /// Something of the model, at another level than most.
    fn at(&mut self, level: ExportLevel, text: Text, names: Vec<String>) {
        self.add(None, None, text, names);
        if let Some(n) = self.0.iter_mut().find(|n| n.what == text.0) {
            n.level = level;
        }
    }
}

/// What Power BI will show differently, leave out or refuse of a model and its report.
/// `made_up` are the tables whose rows charted made up, all or some of them. `themed` says whether the app's theme goes along for a report that has none.
pub fn check(model: &Model, made_up: Vec<String>, themed: bool) -> Vec<ExportNote> {
    let mut notes = Notes(Vec::new());
    names(model, &mut notes);
    variables(model, &mut notes);
    if !made_up.is_empty() {
        notes.at(ExportLevel::Data, MADE_UP, made_up);
    }
    let Report {
        pages,
        filters,
        // Where charted's model view has the tables: Power BI lays out its own.
        diagram: _,
        theme,
        // Named again in the export.
        base_theme: _,
        bookmarks,
    } = &model.report;
    let follows = theme
        .as_ref()
        .is_none_or(|t| t.json.get("followDesktop") == Some(&json!(true)));
    if follows && !themed && pages.iter().any(|p| !p.visuals.is_empty()) {
        let shown = drawn::shown_theme(theme.as_ref(), None).name;
        notes.add(None, None, NO_THEME, [shown]);
    }
    unsaid(model, filters, On::Page, None, None, &mut notes);
    let mut fonts = BTreeSet::new();
    for p in pages {
        page(model, p, &mut notes);
        for v in &p.visuals {
            visual(model, p, v, &mut notes);
            fonts_of(&Value::Object(v.objects.clone()), &mut fonts);
        }
    }
    if let Some(t) = theme {
        let classes = t.json.get("textClasses").and_then(Value::as_object);
        let faces = classes.into_iter().flat_map(|c| c.values());
        fonts.extend(faces.filter_map(|c| foreign(c.get("fontFace")?.as_str()?)));
    }
    if !fonts.is_empty() {
        notes.add(None, None, FONTS, fonts);
    }
    for b in bookmarks {
        bookmark(model, b, &mut notes);
    }
    // What stops everything comes first.
    notes.0.sort_by_key(|n| n.level as u8);
    notes.0
}

/// Names Power BI doesn't take: it compares them without regard to case.
fn names(model: &Model, notes: &mut Notes) {
    let key = |s: &str| s.to_lowercase();
    let mut tables = BTreeSet::new();
    let mut measures: BTreeMap<String, String> = BTreeMap::new();
    for t in &model.tables {
        if !tables.insert(key(&t.name)) {
            notes.refused(SAME_TABLE, vec![t.name.clone()]);
        }
        let mut columns = BTreeSet::new();
        for c in &t.columns {
            if !columns.insert(key(&c.name)) {
                notes.refused(SAME_COLUMN, vec![format!("{}[{}]", t.name, c.name)]);
            }
        }
        for m in &t.measures {
            let name = format!("{}[{}]", t.name, m.name);
            if columns.contains(&key(&m.name)) {
                notes.refused(LIKE_A_COLUMN, vec![name.clone()]);
            }
            if let Some(first) = measures.insert(key(&m.name), name.clone()) {
                notes.refused(SAME_MEASURE, vec![first, name]);
            }
        }
    }
    let mut active = BTreeSet::new();
    for r in model.relationships.iter().filter(|r| r.active) {
        let mut ends = [r.from_table.as_str(), r.to_table.as_str()];
        ends.sort_unstable();
        if !active.insert(ends) {
            let name = |id: &str| table_name(model, id);
            let both = format!("{} – {}", name(&r.from_table), name(&r.to_table));
            notes.refused(TWO_ACTIVE, vec![both]);
        }
    }
}

/// Formulas with a variable that Power BI won't have, wherever a model has a formula.
fn variables(model: &Model, notes: &mut Notes) {
    let mut formula = |of: String, dax: &str| {
        for r in charted_dax::refused_names(dax) {
            notes.add(None, None, VARIABLE, [format!("{of}: {}", r.name)]);
        }
    };
    for t in &model.tables {
        if let Some(c) = &t.calculated {
            formula(t.name.clone(), &c.expression);
        }
        for c in &t.columns {
            if let ColumnKind::Calculated { expression, .. } = &c.kind {
                formula(format!("{}[{}]", t.name, c.name), expression);
            }
        }
        for m in &t.measures {
            formula(format!("{}[{}]", t.name, m.name), &m.expression);
        }
        for i in t.calculation_group.iter().flat_map(|g| &g.items) {
            let of = format!("{}[{}]", t.name, i.name);
            formula(of.clone(), &i.expression);
            formula(of, i.format_string.as_deref().unwrap_or_default());
        }
    }
    for r in &model.roles {
        for f in &r.filters {
            let of = format!("{} ({})", table_name(model, &f.table), r.name);
            formula(of, &f.expression);
        }
    }
}

/// Filters that say something Power BI's don't.
fn unsaid(
    model: &Model,
    list: &[ReportFilter],
    on: On,
    page: Option<&str>,
    visual: Option<&ExportedVisual>,
    notes: &mut Notes,
) {
    for f in list.iter().filter(|f| !carried(model, f, on)) {
        notes.add(page, visual, FILTER, [field_name(model, &f.field)]);
    }
}

fn carried(model: &Model, f: &ReportFilter, on: On) -> bool {
    let total = f.field.aggregation.is_some();
    let field = conditions::filtered(f, on);
    !f.is_active()
        || conditions::definition(model, &field, &f.filter, on).is_some()
            // A total's filter as one on each row filters something else.
            && (!total || field.aggregation.is_some())
}

fn field_name(model: &Model, p: &Projection) -> String {
    match &p.field {
        FieldRef::Column { table, column } => {
            let t = model.table(table);
            let c = t.and_then(|t| t.column(column));
            c.map_or_else(
                || "?".into(),
                |c| format!("{}[{}]", table_name(model, table), c.name),
            )
        }
        FieldRef::Measure { table, measure } => {
            let t = model.table(table);
            let m = t.and_then(|t| t.measures.iter().find(|m| m.id == *measure));
            m.map_or_else(|| "?".into(), |m| format!("[{}]", m.name))
        }
    }
}

fn page(model: &Model, p: &Page, notes: &mut Notes) {
    let PageSettings {
        name,
        width: _,
        height: _,
        filters,
        interactions: _,
        drillthrough,
        keep_all_filters: _,
        tooltip,
        tooltip_fields: _,
        hidden: _,
        background,
        wallpaper,
    } = &p.settings;
    unsaid(model, filters, On::Page, Some(name), None, notes);
    if *tooltip && !drillthrough.is_empty() {
        notes.add(Some(name), None, DRILL_AND_TIP, []);
    }
    for b in [background, wallpaper].into_iter().flatten() {
        let Backdrop {
            color: _,
            image,
            fit,
            transparency: _,
        } = b;
        if image.is_some() && fit.as_deref() == Some("none") {
            notes.add(Some(name), None, OWN_SIZE, []);
        }
    }
}

fn exported(model: &Model, v: &Visual) -> ExportedVisual {
    let title = v.objects.get("title").and_then(|t| t.get("text"));
    let title = title
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty());
    let text = v.objects.get("text").and_then(|t| t.get("content"));
    let def = catalog::visual(&v.visual_type);
    let roles = def.into_iter().flat_map(|d| &d.roles);
    let first = || {
        let mut fields = roles.filter_map(|r| v.roles.get(&r.name)?.first());
        let p = fields.next()?;
        p.display_name
            .clone()
            .or_else(|| Some(field_expr(model, p)?.2))
    };
    let title = title.or(text.and_then(Value::as_str));
    let title = title.map(str::to_string).or_else(first).unwrap_or_default();
    let line = title.lines().next().unwrap_or_default();
    ExportedVisual {
        id: v.id.clone(),
        label: def.map_or(&v.visual_type, |d| &d.label).clone(),
        title: line
            .trim_start_matches('#')
            .trim()
            .chars()
            .take(80)
            .collect(),
    }
}

fn visual(model: &Model, p: &Page, v: &Visual, notes: &mut Notes) {
    let Visual {
        id,
        visual_type,
        position,
        roles,
        filters,
        sort: _,
        objects,
        selection,
        drill,
        hidden: _,
    } = v;
    let is = exported(model, v);
    let page = p.settings.name.as_str();
    let mut say = |text: Text, names: Vec<String>| notes.add(Some(page), Some(&is), text, names);
    let (Some(def), Some((_, _, theirs))) = (
        catalog::visual(visual_type),
        TYPES.iter().find(|(t, _, _)| t == visual_type),
    ) else {
        say(NO_TYPE, vec![]);
        return;
    };
    let get = |o: &str, name: &str| {
        let own = objects.get(o).and_then(|x| x.get(name));
        own.or_else(|| def.prop(o, name).map(|p| &p.default))
    };
    let truth = |v: Option<&Value>| match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        _ => false,
    };
    // Roles Power BI's visual doesn't have.
    for (role, fields) in roles.iter().filter(|(_, f)| !f.is_empty()) {
        // Power BI has an image's picture as a setting of it.
        let set = (visual_type.as_str(), role.as_str()) == ("image", "picture");
        if !set && !theirs.iter().any(|(r, _)| r == role) {
            let names = fields.iter().map(|f| field_name(model, f)).collect();
            match (visual_type.as_str(), role.as_str()) {
                ("card", "delta") => say(DELTA, names),
                ("multiRowCard", "reference") => say(REFERENCE, names),
                _ => say(UNKNOWN, names),
            }
        } else if fields.iter().any(|f| field_expr(model, f).is_none()) {
            say(NO_FIELD, vec![]);
        }
    }
    for l in LOST
        .iter()
        .filter(|l| l.types.contains(&visual_type.as_str()))
    {
        let seen = match l.only {
            Only::Always => true,
            Only::With(o, name) => truth(get(o, name)),
            Only::Role(r) => roles.get(r).is_some_and(|r| !r.is_empty()),
            Only::Bubbles => !super::maps::filled(v),
            Only::Here => made_here(id),
        };
        let differs = |name: &&&str| {
            let now = get(l.object, name);
            match l.when {
                When::Changed => now != def.prop(l.object, name).map(|p| &p.default),
                When::Is(of) => now.and_then(Value::as_str).is_some_and(|s| of.contains(&s)),
                When::On => truth(now),
                When::Off => !truth(now),
            }
        };
        if seen && l.names.iter().any(|n| differs(&n)) {
            say(l.text, vec![]);
        }
    }
    // Settings the registry doesn't have: from another version of charted.
    for (o, props) in objects {
        if BESIDE.contains(&o.as_str()) {
            continue;
        }
        for name in props.as_object().into_iter().flatten().map(|(k, _)| k) {
            let known = def.prop(o, name).is_some()
                || (visual_type == "image" && (o.as_str(), name.as_str()) == ("image", "src"))
                || format::known(visual_type, (o, name));
            if !known {
                say(UNKNOWN, vec![format!("{o}.{name}")]);
            }
        }
    }
    let lines = lines::lines(model, v).lost;
    for l in lines {
        say(
            match l {
                "trend" => TREND,
                "trends" => NO_TREND,
                _ => LINE_OF_VALUES,
            },
            vec![],
        );
    }
    for (field, kind) in fields::unwritten(model, v) {
        say(if kind == "icons" { ICONS } else { RULE }, vec![field]);
    }
    if visual_type == "textbox" && made_here(id) && !truth(get("text", "fit")) {
        let size = get("text", "fontSize").and_then(Value::as_f64);
        let least = objects
            .get("text")
            .map(|t| text::least_height(t, size.unwrap_or(16.0)));
        if least.is_some_and(|h| h > position.height + 1.0) {
            say(TALL_TEXT, vec![]);
        }
    }
    if visual_type == "matrix" {
        let on = |name: &str| truth(get("totals", name));
        if on("rows") != on("subtotals") {
            // Only when both were said: one that wasn't goes along with the other.
            let said = objects.get("totals");
            let said = |k: &str| said.is_some_and(|t| t.get(k).is_some());
            if said("rows") && said("subtotals") {
                say(BOTH_TOTALS, vec![]);
            }
        }
    }
    if let Some(chosen) = selection.as_ref().filter(|_| v.is_slicer()) {
        let active = !matches!(chosen, FilterKind::All);
        if active && conditions::choice(model, v, Some(chosen)).is_none() {
            say(CHOICE, vec![]);
        }
    }
    if drill.iter().any(|d| matches!(d, DrillStep::Into { .. })) {
        say(DRILLED, vec![]);
    }
    if let Some(tip) = get("tooltip", "page").and_then(Value::as_str)
        && !matches!(tip, "auto" | "default" | "")
    {
        let mut pages = model.report.pages.iter();
        if !pages.any(|x| x.id == tip && x.settings.tooltip && x.id != p.id) {
            say(TIP, vec![]);
        }
    }
    unsaid(model, filters, On::Visual, Some(page), Some(&is), notes);
}

fn bookmark(model: &Model, b: &Bookmark, notes: &mut Notes) {
    let Bookmark {
        id: _,
        name,
        page,
        report_filters,
        page_filters,
        visuals,
    } = b;
    let all = report_filters.iter().chain(page_filters);
    let mut lost = all.clone().any(|f| !carried(model, f, On::Page));
    let mut drilled = false;
    let of = model.report.pages.iter().find(|p| p.id == *page);
    for v in of.into_iter().flat_map(|p| &p.visuals) {
        let Some(state) = visuals.get(&v.id) else {
            continue;
        };
        let VisualState {
            filters,
            selection,
            sort: _,
            drill,
        } = state;
        lost |= filters.iter().any(|f| !carried(model, f, On::Visual));
        if let Some(s) = selection.as_ref().filter(|_| v.is_slicer()) {
            let active = !matches!(s, FilterKind::All);
            lost |= active && conditions::choice(model, v, Some(s)).is_none();
        }
        drilled |= *drill != v.drill;
    }
    if lost {
        notes.add(None, None, BOOKMARK_FILTER, [name.clone()]);
    }
    if drilled {
        notes.add(None, None, BOOKMARK_DRILL, [name.clone()]);
    }
}

/// A font Power BI doesn't offer, by the first name of a list of them.
fn foreign(list: &str) -> Option<String> {
    let first = list.split(',').next()?.trim().trim_matches(['\'', '"']);
    let ours = first.is_empty()
        || FONT_LIST.iter().any(|f| f.eq_ignore_ascii_case(first))
        || first.to_ascii_lowercase().starts_with("segoe");
    (!ours).then(|| first.to_string())
}

/// The fonts a visual's settings name, in text with a look of its own too.
fn fonts_of(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                match (k.to_ascii_lowercase().ends_with("fontfamily"), v.as_str()) {
                    (true, Some(s)) => out.extend(foreign(s)),
                    _ => fonts_of(v, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|v| fonts_of(v, out)),
        Value::String(s) => {
            for part in s.split("font=\"").skip(1) {
                out.extend(part.split('"').next().and_then(foreign));
            }
        }
        _ => {}
    }
}
