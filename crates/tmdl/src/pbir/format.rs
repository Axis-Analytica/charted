//! Formatting, between Power BI's objects and charted's settings.
//!
//! [`ROWS`] is the one table that says which Power BI property is which charted setting.
//! Import and export both read it, and both of Power BI's formats go through it (the older
//! one is put in PBIR's shape first, `legacy_visual`). To bring another setting across, add
//! a row; a value of a new kind also needs a [`Kind`]. What no row covers is counted for
//! the import report ([`Notes`]), by the kinds [`kind_of`] knows.
//!
//! Pages go through the same table, as the type [`PAGE`]: their background and wallpaper.
//!
//! Three things aren't one property for one setting and have code of their own: a text
//! box's paragraphs, a picture, and what Power BI draws where a file says nothing
//! ([`defaults`]).
use super::fields::Found;
use super::look::Look;
pub(super) use super::look::hex;
use super::text::{BODY, HEADING, loses, paragraphs, text_box, written_paragraphs};
use super::*;
use std::collections::BTreeSet;

// --- The table ----------------------------------------------------------------------

/// Where a property is: with the visual's own objects, its container's (`vcObjects` in
/// the older format), or a page's. Power BI keeps a button's looks by state, each in an
/// entry of its own; what holds for all of them, such as `show`, is in one without.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Visual,
    Normal,
    Hover,
    Pressed,
    /// A matrix's subtotals of rows.
    Subtotals,
    Container,
    Page,
}

impl At {
    fn key(self) -> &'static str {
        match self {
            At::Container => "visualContainerObjects",
            _ => "objects",
        }
    }

    /// The names of its state in Power BI, the one written first.
    fn states(self) -> &'static [&'static str] {
        match self {
            At::Normal => &["default", "normal"],
            At::Hover => &["hover"],
            At::Pressed => &["selected", "pressed"],
            At::Subtotals => &["Row"],
            _ => &[],
        }
    }

    /// Whether an entry of an object is the one for this.
    fn holds(self, entry: &Value) -> bool {
        match self {
            At::Hover | At::Pressed | At::Subtotals => {
                state_of(entry).is_some_and(|id| self.states().contains(&id))
            }
            _ => is_plain(entry),
        }
    }
}

/// How a value reads on each side.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Bool,
    Text,
    Font,
    Color,
    /// Text sizes: points in Power BI, pixels in charted.
    Size,
    /// A number, the same on both sides, kept within these.
    Number(f64, f64),
    /// A choice that charted has as a switch: Power BI's words for on and off.
    Either(&'static str, &'static str),
    /// One of a set, as (Power BI's, charted's). The first of a pair is what the other
    /// side's value is written as.
    Choice(&'static [(&'static str, &'static str)]),
    /// The same with numbers on Power BI's side.
    Units(&'static [(&'static str, &'static str)]),
    /// A number within these that charted keeps as text, empty when there is none, and the
    /// letter Power BI writes such a number with.
    Maybe(f64, f64, &'static str),
    /// A whole number within these.
    Whole(f64, f64),
    /// A switch that says the opposite on each side.
    Not,
}

struct Row {
    /// charted visual types, or all when empty.
    types: &'static [&'static str],
    at: At,
    /// Power BI's object and property.
    theirs: (&'static str, &'static str),
    /// charted's object and setting.
    ours: (&'static str, &'static str),
    kind: Kind,
    /// An older or alternative name: read, never written.
    read_only: bool,
}

const fn row(
    types: &'static [&'static str],
    at: At,
    theirs: (&'static str, &'static str),
    ours: (&'static str, &'static str),
    kind: Kind,
) -> Row {
    Row {
        types,
        at,
        theirs,
        ours,
        kind,
        read_only: false,
    }
}

const fn older(r: Row) -> Row {
    Row {
        read_only: true,
        ..r
    }
}

const ALL: &[&str] = &[];
/// Visuals with a category and a value axis.
pub(super) const AXES: &[&str] = &[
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
    "lineClusteredColumnComboChart",
    "lineStackedColumnComboChart",
    "waterfallChart",
];
/// The same but the waterfall, whose category axis has no gridlines in Power BI.
const GRIDDED: &[&str] = &[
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
    "lineClusteredColumnComboChart",
    "lineStackedColumnComboChart",
];
/// Charts that can be split into small multiples.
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
const COMBO: &[&str] = &[
    "lineClusteredColumnComboChart",
    "lineStackedColumnComboChart",
];
/// Charts whose axis can be a scale of numbers or dates.
const SCALED: &[&str] = LINES_ONLY;
/// Charts of lines and nothing else.
pub(super) const LINES_ONLY: &[&str] = &[
    "lineChart",
    "areaChart",
    "stackedAreaChart",
    "hundredPercentStackedAreaChart",
];
const SCATTER: &[&str] = &["scatterChart"];
const PIES: &[&str] = &["pieChart", "donutChart"];
const FUNNEL: &[&str] = &["funnel"];
const TREEMAP: &[&str] = &["treemap"];
/// Charts with a legend.
const LEGENDS: &[&str] = &[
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
    "lineClusteredColumnComboChart",
    "lineStackedColumnComboChart",
    "waterfallChart",
    "scatterChart",
    "pieChart",
    "donutChart",
];
const SLICER: &[&str] = &["slicer"];
const TABLES: &[&str] = &["table", "matrix"];
const TABLE: &[&str] = &["table"];
const MATRIX: &[&str] = &["matrix"];
const CARD: &[&str] = &["card"];
const CARDS: &[&str] = &["multiRowCard"];
/// Charts with one colour for all, or one by series.
const FILLED: &[&str] = &[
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
    "lineClusteredColumnComboChart",
    "lineStackedColumnComboChart",
    "funnel",
    "gauge",
];
/// Charts with lines.
const LINED: &[&str] = &[
    "lineChart",
    "areaChart",
    "stackedAreaChart",
    "hundredPercentStackedAreaChart",
    "lineClusteredColumnComboChart",
    "lineStackedColumnComboChart",
];
/// The same with the space under them filled.
const AREAS: &[&str] = &[
    "areaChart",
    "stackedAreaChart",
    "hundredPercentStackedAreaChart",
];
const GAUGE: &[&str] = &["gauge"];
const KPI: &[&str] = &["kpi"];
const NAVIGATOR: &[&str] = &["pageNavigator"];
const WATERFALL: &[&str] = &["waterfallChart"];
const BUTTON: &[&str] = &["actionButton"];
const IMAGE: &[&str] = &["image"];
const SHAPE: &[&str] = &["shape"];

/// Not a visual: a page's own settings.
const PAGE: &[&str] = &["page"];

pub(super) const ALIGN: Kind =
    Kind::Choice(&[("left", "left"), ("center", "center"), ("right", "right")]);
/// The same in tables, where Power BI's words have capitals.
pub(super) const ALIGN_CELLS: Kind = Kind::Choice(&[
    ("Auto", "auto"),
    ("Left", "left"),
    ("Center", "center"),
    ("Right", "right"),
]);
/// Power BI has no icons for going to a page and drilling through.
const ICONS: Kind = Kind::Choice(&[
    ("bookmarks", "bookmark"),
    ("rightArrow", "rightArrow"),
    ("rightArrow", "pageNavigation"),
    ("rightArrow", "drillthrough"),
    ("blank", "blank"),
    ("back", "back"),
    ("bookmark", "bookmark"),
    ("pageNavigation", "pageNavigation"),
    ("drillthrough", "drillthrough"),
    ("information", "information"),
    ("leftArrow", "leftArrow"),
    ("help", "help"),
    ("reset", "reset"),
    ("qna", "qna"),
]);
const VALIGN: Kind = Kind::Choice(&[("top", "top"), ("middle", "middle"), ("bottom", "bottom")]);
const SHAPES: Kind = Kind::Choice(&[
    ("rectangle", "rectangle"),
    ("rectangleRounded", "roundedRectangle"),
    ("oval", "ellipse"),
    ("line", "line"),
    ("arrow", "arrow"),
]);
/// Where an axis starts and ends; empty for where the values do.
const RANGE: Kind = Kind::Maybe(-1e15, 1e15, "D");
const AXIS_TYPE: Kind = Kind::Choice(&[("Scalar", "continuous"), ("Categorical", "categorical")]);
const SIDE: Kind = Kind::Choice(&[("Left", "left"), ("Right", "right")]);
const LINES: Kind = Kind::Choice(&[
    ("solid", "solid"),
    ("dashed", "dashed"),
    ("dotted", "dotted"),
]);
const DISTANCE: Kind = Kind::Choice(&[
    ("Percent", "percent"),
    ("Value", "value"),
    ("Value, percent", "both"),
]);
const PLACE: Kind = Kind::Choice(&[
    ("Top", "top"),
    ("TopCenter", "topCenter"),
    ("TopRight", "topRight"),
    ("Bottom", "bottom"),
    ("BottomCenter", "bottomCenter"),
    ("BottomRight", "bottomRight"),
    ("Left", "left"),
    ("LeftCenter", "leftCenter"),
    ("Right", "right"),
    ("RightCenter", "rightCenter"),
]);
const LABEL_AT: Kind = Kind::Choice(&[
    ("Auto", "auto"),
    ("InsideEnd", "insideEnd"),
    ("OutsideEnd", "outsideEnd"),
    ("InsideCenter", "insideCenter"),
    ("InsideBase", "insideBase"),
    ("Above", "above"),
    ("Under", "under"),
]);
/// What a pie's labels say.
const DETAIL: Kind = Kind::Choice(&[
    ("Category, percent of total", "category"),
    ("Percent of total", "percent"),
    ("Data", "value"),
    ("Category", "name"),
    ("Both", "categoryValue"),
    ("Data value, percent of total", "valuePercent"),
    ("Category, data value, percent of total", "all"),
    // As Power BI's own menu has them.
    ("Data value", "value"),
    ("Category, data value", "categoryValue"),
    ("All detail labels", "all"),
]);
const DETAIL_AT: Kind = Kind::Choice(&[
    ("outside", "outside"),
    ("preferOutside", "outside"),
    ("inside", "inside"),
    ("preferInside", "inside"),
]);
const MODE: Kind = Kind::Choice(&[
    ("Basic", "list"),
    ("Dropdown", "dropdown"),
    ("Between", "between"),
    ("Relative", "relative"),
    // The newer one, with a box to pick a period in.
    ("RelativeDatePicker", "relative"),
]);
const PERCENT: Kind = Kind::Number(0.0, 100.0);
pub(super) const UNITS: Kind = Kind::Units(&[
    ("0", "auto"),
    ("1", "none"),
    ("1000", "K"),
    ("1000000", "M"),
    ("1000000000", "B"),
]);
/// Decimal places. charted's setting is empty for as many as fit.
pub(super) const PLACES: Kind = Kind::Maybe(0.0, 10.0, "L");
/// Widths of lines, and corners.
const PIXELS: Kind = Kind::Number(0.0, 100.0);
/// How round a button's or a shape's corners are: a whole number there.
const ROUND: Kind = Kind::Whole(0.0, 100.0);
/// How a picture fits. Its words aren't those of Power BI's menu, where `Normal` is "Fit"
/// and `Fit` is "Stretch" (Microsoft's theme schema has both).
const SCALING: Kind = Kind::Choice(&[("Normal", "contain"), ("Fit", "fill"), ("Fill", "cover")]);
/// The same of the newer image visual, which says what its menu does.
const IMAGE_FIT: Kind = Kind::Choice(&[
    ("Fit", "contain"),
    ("Stretch", "fill"),
    ("Fill", "cover"),
    ("Normal", "contain"),
]);

use At::{Container, Hover, Normal, Page as OfPage, Pressed, Subtotals, Visual as Own};

#[rustfmt::skip]
const ROWS: &[Row] = &[
    row(ALL, Container, ("title", "show"), ("title", "show"), Kind::Bool),
    row(ALL, Container, ("title", "text"), ("title", "text"), Kind::Text),
    row(ALL, Container, ("title", "fontSize"), ("title", "fontSize"), Kind::Size),
    row(ALL, Container, ("title", "fontFamily"), ("title", "fontFamily"), Kind::Font),
    row(ALL, Container, ("title", "fontColor"), ("title", "color"), Kind::Color),
    row(ALL, Container, ("title", "bold"), ("title", "bold"), Kind::Bool),
    row(ALL, Container, ("title", "italic"), ("title", "italic"), Kind::Bool),
    row(ALL, Container, ("title", "alignment"), ("title", "align"), ALIGN),
    row(ALL, Container, ("title", "background"), ("title", "background"), Kind::Color),
    row(ALL, Container, ("subTitle", "show"), ("title", "subtitleShow"), Kind::Bool),
    row(ALL, Container, ("subTitle", "text"), ("title", "subtitle"), Kind::Text),
    row(ALL, Container, ("subTitle", "fontSize"), ("title", "subtitleFontSize"), Kind::Size),
    row(ALL, Container, ("subTitle", "fontFamily"), ("title", "subtitleFontFamily"), Kind::Font),
    row(ALL, Container, ("subTitle", "fontColor"), ("title", "subtitleColor"), Kind::Color),
    row(ALL, Container, ("background", "show"), ("background", "show"), Kind::Bool),
    row(ALL, Container, ("background", "color"), ("background", "color"), Kind::Color),
    row(ALL, Container, ("background", "transparency"), ("background", "transparency"), PERCENT),
    row(ALL, Container, ("border", "show"), ("background", "border"), Kind::Bool),
    row(ALL, Container, ("border", "color"), ("background", "borderColor"), Kind::Color),
    row(ALL, Container, ("border", "radius"), ("background", "radius"), PIXELS),
    row(AXES, Own, ("categoryAxis", "showAxisTitle"), ("categoryAxis", "title"), Kind::Bool),
    row(AXES, Own, ("valueAxis", "showAxisTitle"), ("valueAxis", "title"), Kind::Bool),
    row(AXES, Own, ("categoryAxis", "show"), ("categoryAxis", "show"), Kind::Bool),
    row(SCALED, Own, ("categoryAxis", "axisType"), ("categoryAxis", "type"), AXIS_TYPE),
    row(GRIDDED, Own, ("categoryAxis", "gridlineShow"), ("categoryAxis", "gridlines"), Kind::Bool),
    row(AXES, Own, ("categoryAxis", "labelColor"), ("categoryAxis", "color"), Kind::Color),
    row(AXES, Own, ("categoryAxis", "fontSize"), ("categoryAxis", "fontSize"), Kind::Size),
    row(AXES, Own, ("categoryAxis", "fontFamily"), ("categoryAxis", "fontFamily"), Kind::Font),
    row(AXES, Own, ("categoryAxis", "titleText"), ("categoryAxis", "titleText"), Kind::Text),
    row(AXES, Own, ("categoryAxis", "titleColor"), ("categoryAxis", "titleColor"), Kind::Color),
    row(AXES, Own, ("categoryAxis", "titleFontSize"), ("categoryAxis", "titleFontSize"), Kind::Size),
    row(AXES, Own, ("categoryAxis", "titleFontFamily"), ("categoryAxis", "titleFontFamily"), Kind::Font),
    row(GRIDDED, Own, ("categoryAxis", "gridlineColor"), ("categoryAxis", "gridlineColor"), Kind::Color),
    row(GRIDDED, Own, ("categoryAxis", "gridlineThickness"), ("categoryAxis", "gridlineWidth"), PIXELS),
    row(GRIDDED, Own, ("categoryAxis", "gridlineStyle"), ("categoryAxis", "gridlineStyle"), LINES),
    row(AXES, Own, ("valueAxis", "show"), ("valueAxis", "show"), Kind::Bool),
    row(AXES, Own, ("valueAxis", "gridlineShow"), ("valueAxis", "gridlines"), Kind::Bool),
    row(AXES, Own, ("valueAxis", "labelColor"), ("valueAxis", "color"), Kind::Color),
    row(AXES, Own, ("valueAxis", "fontSize"), ("valueAxis", "fontSize"), Kind::Size),
    row(AXES, Own, ("valueAxis", "fontFamily"), ("valueAxis", "fontFamily"), Kind::Font),
    row(AXES, Own, ("valueAxis", "titleText"), ("valueAxis", "titleText"), Kind::Text),
    row(AXES, Own, ("valueAxis", "titleColor"), ("valueAxis", "titleColor"), Kind::Color),
    row(AXES, Own, ("valueAxis", "titleFontSize"), ("valueAxis", "titleFontSize"), Kind::Size),
    row(AXES, Own, ("valueAxis", "titleFontFamily"), ("valueAxis", "titleFontFamily"), Kind::Font),
    row(AXES, Own, ("valueAxis", "gridlineColor"), ("valueAxis", "gridlineColor"), Kind::Color),
    row(AXES, Own, ("valueAxis", "gridlineThickness"), ("valueAxis", "gridlineWidth"), PIXELS),
    row(AXES, Own, ("valueAxis", "gridlineStyle"), ("valueAxis", "gridlineStyle"), LINES),
    row(AXES, Own, ("valueAxis", "start"), ("valueAxis", "min"), RANGE),
    row(AXES, Own, ("valueAxis", "end"), ("valueAxis", "max"), RANGE),
    row(AXES, Own, ("valueAxis", "labelDisplayUnits"), ("valueAxis", "displayUnits"), UNITS),
    row(AXES, Own, ("valueAxis", "labelPrecision"), ("valueAxis", "decimals"), PLACES),
    // One switch for both axes.
    row(SCATTER, Own, ("categoryAxis", "showAxisTitle"), ("axes", "titles"), Kind::Bool),
    row(SCATTER, Own, ("valueAxis", "showAxisTitle"), ("axes", "titles"), Kind::Bool),
    row(SCATTER, Own, ("categoryAxis", "gridlineShow"), ("axes", "gridlines"), Kind::Bool),
    row(SCATTER, Own, ("valueAxis", "gridlineShow"), ("axes", "gridlines"), Kind::Bool),
    row(SCATTER, Own, ("categoryAxis", "labelColor"), ("categoryAxis", "color"), Kind::Color),
    row(SCATTER, Own, ("categoryAxis", "fontSize"), ("categoryAxis", "fontSize"), Kind::Size),
    row(SCATTER, Own, ("categoryAxis", "fontFamily"), ("categoryAxis", "fontFamily"), Kind::Font),
    row(SCATTER, Own, ("categoryAxis", "titleText"), ("categoryAxis", "titleText"), Kind::Text),
    row(SCATTER, Own, ("categoryAxis", "titleColor"), ("categoryAxis", "titleColor"), Kind::Color),
    row(SCATTER, Own, ("categoryAxis", "titleFontSize"), ("categoryAxis", "titleFontSize"), Kind::Size),
    row(SCATTER, Own, ("categoryAxis", "titleFontFamily"), ("categoryAxis", "titleFontFamily"), Kind::Font),
    row(SCATTER, Own, ("categoryAxis", "gridlineColor"), ("categoryAxis", "gridlineColor"), Kind::Color),
    row(SCATTER, Own, ("categoryAxis", "gridlineThickness"), ("categoryAxis", "gridlineWidth"), PIXELS),
    row(SCATTER, Own, ("categoryAxis", "gridlineStyle"), ("categoryAxis", "gridlineStyle"), LINES),
    row(SCATTER, Own, ("categoryAxis", "start"), ("categoryAxis", "min"), RANGE),
    row(SCATTER, Own, ("categoryAxis", "end"), ("categoryAxis", "max"), RANGE),
    row(SCATTER, Own, ("categoryAxis", "labelDisplayUnits"), ("categoryAxis", "displayUnits"), UNITS),
    row(SCATTER, Own, ("categoryAxis", "labelPrecision"), ("categoryAxis", "decimals"), PLACES),
    row(SCATTER, Own, ("valueAxis", "labelColor"), ("valueAxis", "color"), Kind::Color),
    row(SCATTER, Own, ("valueAxis", "fontSize"), ("valueAxis", "fontSize"), Kind::Size),
    row(SCATTER, Own, ("valueAxis", "fontFamily"), ("valueAxis", "fontFamily"), Kind::Font),
    row(SCATTER, Own, ("valueAxis", "titleText"), ("valueAxis", "titleText"), Kind::Text),
    row(SCATTER, Own, ("valueAxis", "titleColor"), ("valueAxis", "titleColor"), Kind::Color),
    row(SCATTER, Own, ("valueAxis", "titleFontSize"), ("valueAxis", "titleFontSize"), Kind::Size),
    row(SCATTER, Own, ("valueAxis", "titleFontFamily"), ("valueAxis", "titleFontFamily"), Kind::Font),
    row(SCATTER, Own, ("valueAxis", "gridlineColor"), ("valueAxis", "gridlineColor"), Kind::Color),
    row(SCATTER, Own, ("valueAxis", "gridlineThickness"), ("valueAxis", "gridlineWidth"), PIXELS),
    row(SCATTER, Own, ("valueAxis", "gridlineStyle"), ("valueAxis", "gridlineStyle"), LINES),
    row(SCATTER, Own, ("valueAxis", "start"), ("valueAxis", "min"), RANGE),
    row(SCATTER, Own, ("valueAxis", "end"), ("valueAxis", "max"), RANGE),
    row(SCATTER, Own, ("valueAxis", "labelDisplayUnits"), ("valueAxis", "displayUnits"), UNITS),
    row(SCATTER, Own, ("valueAxis", "labelPrecision"), ("valueAxis", "decimals"), PLACES),
    row(LINED, Own, ("lineStyles", "strokeWidth"), ("lines", "width"), PIXELS),
    row(LINED, Own, ("lineStyles", "showMarker"), ("lines", "markers"), Kind::Bool),
    row(LINED, Own, ("lineStyles", "lineStyle"), ("lines", "style"), LINES),
    row(LINED, Own, ("lineStyles", "lineChartType"), ("lines", "smooth"), Kind::Either("smooth", "linear")),
    row(COMBO, Own, ("valueAxis", "secShow"), ("secondaryAxis", "show"), Kind::Bool),
    row(COMBO, Own, ("valueAxis", "secShowAxisTitle"), ("secondaryAxis", "title"), Kind::Bool),
    row(COMBO, Own, ("valueAxis", "secStart"), ("secondaryAxis", "min"), RANGE),
    row(COMBO, Own, ("valueAxis", "secEnd"), ("secondaryAxis", "max"), RANGE),
    row(COMBO, Own, ("valueAxis", "secLabelColor"), ("secondaryAxis", "color"), Kind::Color),
    row(COMBO, Own, ("valueAxis", "secFontSize"), ("secondaryAxis", "fontSize"), Kind::Size),
    row(COMBO, Own, ("valueAxis", "secFontFamily"), ("secondaryAxis", "fontFamily"), Kind::Font),
    row(COMBO, Own, ("valueAxis", "secTitleText"), ("secondaryAxis", "titleText"), Kind::Text),
    row(COMBO, Own, ("valueAxis", "secTitleColor"), ("secondaryAxis", "titleColor"), Kind::Color),
    row(COMBO, Own, ("valueAxis", "secTitleFontSize"), ("secondaryAxis", "titleFontSize"), Kind::Size),
    row(COMBO, Own, ("valueAxis", "secTitleFontFamily"), ("secondaryAxis", "titleFontFamily"), Kind::Font),
    row(COMBO, Own, ("valueAxis", "secLabelDisplayUnits"), ("secondaryAxis", "displayUnits"), UNITS),
    row(COMBO, Own, ("valueAxis", "secLabelPrecision"), ("secondaryAxis", "decimals"), PLACES),
    row(LEGENDS, Own, ("legend", "show"), ("legend", "show"), Kind::Bool),
    row(LEGENDS, Own, ("legend", "position"), ("legend", "position"), PLACE),
    row(LEGENDS, Own, ("legend", "fontSize"), ("legend", "fontSize"), Kind::Size),
    row(LEGENDS, Own, ("legend", "labelColor"), ("legend", "color"), Kind::Color),
    row(LEGENDS, Own, ("legend", "fontFamily"), ("legend", "fontFamily"), Kind::Font),
    row(AXES, Own, ("labels", "show"), ("dataLabels", "show"), Kind::Bool),
    row(AXES, Own, ("labels", "color"), ("dataLabels", "color"), Kind::Color),
    row(AXES, Own, ("labels", "fontSize"), ("dataLabels", "fontSize"), Kind::Size),
    row(AXES, Own, ("labels", "fontFamily"), ("dataLabels", "fontFamily"), Kind::Font),
    row(AXES, Own, ("labels", "labelDisplayUnits"), ("dataLabels", "displayUnits"), UNITS),
    row(AXES, Own, ("labels", "labelPrecision"), ("dataLabels", "decimals"), PLACES),
    row(AXES, Own, ("labels", "labelPosition"), ("dataLabels", "position"), LABEL_AT),
    row(PIES, Own, ("labels", "show"), ("dataLabels", "show"), Kind::Bool),
    row(PIES, Own, ("labels", "color"), ("dataLabels", "color"), Kind::Color),
    row(PIES, Own, ("labels", "fontSize"), ("dataLabels", "fontSize"), Kind::Size),
    row(PIES, Own, ("labels", "fontFamily"), ("dataLabels", "fontFamily"), Kind::Font),
    row(PIES, Own, ("labels", "labelDisplayUnits"), ("dataLabels", "displayUnits"), UNITS),
    row(PIES, Own, ("labels", "labelPrecision"), ("dataLabels", "decimals"), PLACES),
    row(PIES, Own, ("labels", "labelStyle"), ("dataLabels", "content"), DETAIL),
    row(PIES, Own, ("labels", "position"), ("dataLabels", "position"), DETAIL_AT),
    row(FUNNEL, Own, ("labels", "show"), ("dataLabels", "show"), Kind::Bool),
    row(FUNNEL, Own, ("labels", "color"), ("dataLabels", "color"), Kind::Color),
    row(FUNNEL, Own, ("labels", "fontSize"), ("dataLabels", "fontSize"), Kind::Size),
    row(FUNNEL, Own, ("labels", "fontFamily"), ("dataLabels", "fontFamily"), Kind::Font),
    row(FUNNEL, Own, ("percentBarLabel", "show"), ("dataLabels", "percent"), Kind::Bool),
    row(TREEMAP, Own, ("labels", "show"), ("dataLabels", "values"), Kind::Bool),
    row(TREEMAP, Own, ("categoryLabels", "show"), ("dataLabels", "show"), Kind::Bool),
    row(TREEMAP, Own, ("categoryLabels", "color"), ("dataLabels", "color"), Kind::Color),
    row(TREEMAP, Own, ("categoryLabels", "fontSize"), ("dataLabels", "fontSize"), Kind::Size),
    row(TREEMAP, Own, ("categoryLabels", "fontFamily"), ("dataLabels", "fontFamily"), Kind::Font),
    row(SLICER, Own, ("data", "mode"), ("slicer", "style"), MODE),
    row(SLICER, Own, ("general", "orientation"), ("slicer", "style"), Kind::Units(&[("1", "tiles")])),
    row(SLICER, Own, ("header", "fontColor"), ("header", "color"), Kind::Color),
    row(SLICER, Own, ("header", "background"), ("header", "background"), Kind::Color),
    // The two boxes of a range; charted's values have one look, whatever the style.
    older(row(SLICER, Own, ("numericInputStyle", "fontColor"), ("items", "color"), Kind::Color)),
    older(row(SLICER, Own, ("numericInputStyle", "background"), ("items", "background"), Kind::Color)),
    older(row(SLICER, Own, ("numericInputStyle", "textSize"), ("items", "fontSize"), Kind::Size)),
    older(row(SLICER, Own, ("date", "textSize"), ("items", "fontSize"), Kind::Size)),
    row(SLICER, Own, ("items", "fontColor"), ("items", "color"), Kind::Color),
    row(SLICER, Own, ("items", "background"), ("items", "background"), Kind::Color),
    row(SLICER, Own, ("items", "textSize"), ("items", "fontSize"), Kind::Size),
    row(SLICER, Own, ("items", "fontFamily"), ("items", "fontFamily"), Kind::Font),
    row(SLICER, Own, ("selection", "selectAllCheckboxEnabled"), ("selection", "selectAll"), Kind::Bool),
    // "Multi-select with Ctrl".
    row(SLICER, Own, ("selection", "singleSelect"), ("selection", "multi"), Kind::Not),
    row(SLICER, Own, ("general", "selfFilterEnabled"), ("selection", "search"), Kind::Bool),
    older(row(FILLED, Own, ("dataPoint", "defaultColor"), ("colors", "fill"), Kind::Color)),
    older(row(FILLED, Own, ("dataPoint", "defaultCategoryColor"), ("colors", "fill"), Kind::Color)),
    row(FILLED, Own, ("dataPoint", "fill"), ("colors", "fill"), Kind::Color),
    row(AREAS, Own, ("dataPoint", "transparency"), ("area", "transparency"), PERCENT),
    row(GAUGE, Own, ("dataPoint", "target"), ("colors", "target"), Kind::Color),
    row(GAUGE, Own, ("calloutValue", "show"), ("callout", "show"), Kind::Bool),
    row(GAUGE, Own, ("calloutValue", "color"), ("callout", "color"), Kind::Color),
    // Power BI fits it to the gauge now, and has no such setting.
    older(row(GAUGE, Own, ("calloutValue", "fontSize"), ("callout", "fontSize"), Kind::Size)),
    row(GAUGE, Own, ("axis", "min"), ("gaugeAxis", "min"), RANGE),
    row(GAUGE, Own, ("axis", "max"), ("gaugeAxis", "max"), RANGE),
    row(GAUGE, Own, ("axis", "target"), ("gaugeAxis", "target"), RANGE),
    row(GAUGE, Own, ("calloutValue", "fontFamily"), ("callout", "fontFamily"), Kind::Font),
    row(GAUGE, Own, ("calloutValue", "bold"), ("callout", "bold"), Kind::Bool),
    row(GAUGE, Own, ("calloutValue", "italic"), ("callout", "italic"), Kind::Bool),
    row(GAUGE, Own, ("calloutValue", "labelDisplayUnits"), ("callout", "displayUnits"), UNITS),
    row(GAUGE, Own, ("calloutValue", "labelPrecision"), ("callout", "decimals"), PLACES),
    row(GAUGE, Own, ("labels", "color"), ("gaugeAxis", "color"), Kind::Color),
    row(GAUGE, Own, ("labels", "fontSize"), ("gaugeAxis", "fontSize"), Kind::Size),
    row(WATERFALL, Own, ("sentimentColors", "increaseFill"), ("sentimentColors", "increase"), Kind::Color),
    row(WATERFALL, Own, ("sentimentColors", "decreaseFill"), ("sentimentColors", "decrease"), Kind::Color),
    row(WATERFALL, Own, ("sentimentColors", "totalFill"), ("sentimentColors", "total"), Kind::Color),
    row(WATERFALL, Own, ("breakdown", "maxBreakdowns"), ("breakdown", "max"), Kind::Whole(1.0, 100.0)),
    row(MULTIPLES, Own, ("smallMultiplesLayout", "columnCount"), ("smallMultiples", "columns"), Kind::Whole(1.0, 6.0)),
    row(KPI, Own, ("indicator", "fontColor"), ("callout", "color"), Kind::Color),
    row(KPI, Own, ("indicator", "fontSize"), ("callout", "fontSize"), Kind::Size),
    row(KPI, Own, ("indicator", "fontFamily"), ("callout", "fontFamily"), Kind::Font),
    row(KPI, Own, ("indicator", "indicatorDisplayUnits"), ("callout", "displayUnits"), UNITS),
    row(KPI, Own, ("indicator", "indicatorPrecision"), ("callout", "decimals"), PLACES),
    row(KPI, Own, ("trendline", "show"), ("trendline", "show"), Kind::Bool),
    row(KPI, Own, ("goals", "showGoal"), ("goals", "show"), Kind::Bool),
    row(KPI, Own, ("goals", "distanceLabel"), ("goals", "distance"), DISTANCE),
    row(KPI, Own, ("goals", "direction"), ("status", "direction"), Kind::Choice(&[("High is good", "high"), ("Low is good", "low")])),
    row(KPI, Own, ("status", "direction"), ("status", "direction"), Kind::Choice(&[("Positive", "high"), ("Negative", "low")])),
    row(NAVIGATOR, Own, ("layout", "orientation"), ("navigator", "orientation"), Kind::Units(&[("2", "horizontal"), ("1", "vertical")])),
    row(NAVIGATOR, Own, ("pages", "showHiddenPages"), ("navigator", "showHidden"), Kind::Bool),
    row(NAVIGATOR, Normal, ("text", "fontSize"), ("navigator", "fontSize"), Kind::Size),
    row(NAVIGATOR, Normal, ("text", "fontColor"), ("navigator", "color"), Kind::Color),
    row(NAVIGATOR, Normal, ("fill", "fillColor"), ("navigator", "fill"), Kind::Color),
    row(NAVIGATOR, Pressed, ("fill", "fillColor"), ("navigator", "selectedFill"), Kind::Color),
    row(CARD, Own, ("labels", "color"), ("callout", "color"), Kind::Color),
    row(CARD, Own, ("labels", "fontSize"), ("callout", "fontSize"), Kind::Size),
    row(CARD, Own, ("labels", "fontFamily"), ("callout", "fontFamily"), Kind::Font),
    row(CARD, Own, ("labels", "labelDisplayUnits"), ("callout", "displayUnits"), UNITS),
    row(CARD, Own, ("labels", "labelPrecision"), ("callout", "decimals"), PLACES),
    row(CARD, Own, ("categoryLabels", "show"), ("label", "show"), Kind::Bool),
    row(CARD, Own, ("categoryLabels", "color"), ("label", "color"), Kind::Color),
    row(CARD, Own, ("categoryLabels", "fontSize"), ("label", "fontSize"), Kind::Size),
    row(CARD, Own, ("categoryLabels", "fontFamily"), ("label", "fontFamily"), Kind::Font),
    // The new card, shown as a multi-row card, first.
    older(row(CARDS, Normal, ("value", "fontColor"), ("callout", "color"), Kind::Color)),
    older(row(CARDS, Normal, ("value", "fontSize"), ("callout", "fontSize"), Kind::Size)),
    older(row(CARDS, Normal, ("value", "fontFamily"), ("callout", "fontFamily"), Kind::Font)),
    older(row(CARDS, Normal, ("value", "labelDisplayUnits"), ("callout", "displayUnits"), UNITS)),
    older(row(CARDS, Normal, ("value", "labelPrecision"), ("callout", "decimals"), PLACES)),
    older(row(CARDS, Normal, ("label", "show"), ("label", "show"), Kind::Bool)),
    older(row(CARDS, Normal, ("label", "fontColor"), ("label", "color"), Kind::Color)),
    older(row(CARDS, Normal, ("label", "fontSize"), ("label", "fontSize"), Kind::Size)),
    older(row(CARDS, Normal, ("label", "fontFamily"), ("label", "fontFamily"), Kind::Font)),
    older(row(CARDS, Normal, ("accentBar", "show"), ("layout", "accent"), Kind::Bool)),
    older(row(CARDS, Normal, ("accentBar", "color"), ("layout", "accentColor"), Kind::Color)),
    older(row(CARDS, Normal, ("accentBar", "width"), ("layout", "accentWidth"), PIXELS)),
    older(row(CARDS, Normal, ("accentBar", "position"), ("layout", "accentAt"), SIDE)),
    row(CARDS, Own, ("dataLabels", "color"), ("callout", "color"), Kind::Color),
    row(CARDS, Own, ("dataLabels", "fontSize"), ("callout", "fontSize"), Kind::Size),
    row(CARDS, Own, ("dataLabels", "fontFamily"), ("callout", "fontFamily"), Kind::Font),
    row(CARDS, Own, ("categoryLabels", "show"), ("label", "show"), Kind::Bool),
    row(CARDS, Own, ("categoryLabels", "color"), ("label", "color"), Kind::Color),
    row(CARDS, Own, ("categoryLabels", "fontSize"), ("label", "fontSize"), Kind::Size),
    row(CARDS, Own, ("categoryLabels", "fontFamily"), ("label", "fontFamily"), Kind::Font),
    row(CARDS, Own, ("card", "barShow"), ("layout", "accent"), Kind::Bool),
    row(CARDS, Own, ("card", "barColor"), ("layout", "accentColor"), Kind::Color),
    row(CARDS, Own, ("card", "barWeight"), ("layout", "accentWidth"), PIXELS),
    older(row(TABLES, Own, ("grid", "textSize"), ("grid", "fontSize"), Kind::Size)),
    row(TABLES, Own, ("values", "fontSize"), ("grid", "fontSize"), Kind::Size),
    row(TABLES, Own, ("grid", "gridHorizontal"), ("grid", "rowLines"), Kind::Bool),
    row(TABLES, Own, ("grid", "gridHorizontalColor"), ("grid", "rowLineColor"), Kind::Color),
    row(TABLES, Own, ("grid", "gridHorizontalWeight"), ("grid", "rowLineWidth"), PIXELS),
    row(TABLES, Own, ("grid", "gridVertical"), ("grid", "columnLines"), Kind::Bool),
    row(TABLES, Own, ("grid", "gridVerticalColor"), ("grid", "columnLineColor"), Kind::Color),
    row(TABLES, Own, ("grid", "gridVerticalWeight"), ("grid", "columnLineWidth"), PIXELS),
    row(TABLES, Own, ("grid", "outlineColor"), ("grid", "outlineColor"), Kind::Color),
    row(TABLES, Own, ("grid", "outlineWeight"), ("grid", "outlineWidth"), PIXELS),
    row(TABLES, Own, ("grid", "rowPadding"), ("grid", "rowPadding"), PIXELS),
    row(TABLES, Own, ("grid", "imageHeight"), ("grid", "imageHeight"), Kind::Number(8.0, 500.0)),
    row(TABLES, Own, ("columnHeaders", "fontColor"), ("headers", "color"), Kind::Color),
    row(TABLES, Own, ("columnHeaders", "backColor"), ("headers", "background"), Kind::Color),
    row(TABLES, Own, ("columnHeaders", "fontSize"), ("headers", "fontSize"), Kind::Size),
    row(TABLES, Own, ("columnHeaders", "fontFamily"), ("headers", "fontFamily"), Kind::Font),
    row(TABLES, Own, ("columnHeaders", "alignment"), ("headers", "align"), ALIGN_CELLS),
    row(TABLES, Own, ("columnHeaders", "wordWrap"), ("headers", "wrap"), Kind::Bool),
    row(MATRIX, Own, ("columnHeaders", "columnAdjustment"), ("grid", "columns"), Kind::Choice(&[("fixedWidth", "fixed"), ("growToFit", "auto")])),
    row(MATRIX, Own, ("columnHeaders", "defaultColumnWidth"), ("grid", "columnWidth"), Kind::Number(0.0, 2000.0)),
    row(MATRIX, Own, ("rowHeaders", "showExpandCollapseButtons"), ("rowHeaders", "buttons"), Kind::Bool),
    row(MATRIX, Own, ("rowHeaders", "expandCollapseButtonsColor"), ("rowHeaders", "buttonColor"), Kind::Color),
    row(MATRIX, Own, ("rowHeaders", "expandCollapseButtonsSize"), ("rowHeaders", "buttonSize"), Kind::Size),
    row(MATRIX, Own, ("rowHeaders", "fontColor"), ("rowHeaders", "color"), Kind::Color),
    row(MATRIX, Own, ("rowHeaders", "backColor"), ("rowHeaders", "background"), Kind::Color),
    row(MATRIX, Own, ("rowHeaders", "fontSize"), ("rowHeaders", "fontSize"), Kind::Size),
    row(MATRIX, Own, ("rowHeaders", "fontFamily"), ("rowHeaders", "fontFamily"), Kind::Font),
    row(MATRIX, Own, ("rowHeaders", "alignment"), ("rowHeaders", "align"), ALIGN_CELLS),
    row(MATRIX, Own, ("rowHeaders", "wordWrap"), ("rowHeaders", "wrap"), Kind::Bool),
    row(MATRIX, Own, ("rowHeaders", "steppedLayoutIndentation"), ("rowHeaders", "indent"), PIXELS),
    row(TABLES, Own, ("values", "fontColorPrimary"), ("cells", "color"), Kind::Color),
    row(TABLES, Own, ("values", "backColorPrimary"), ("cells", "background"), Kind::Color),
    row(TABLES, Own, ("values", "fontColorSecondary"), ("cells", "altColor"), Kind::Color),
    row(TABLES, Own, ("values", "backColorSecondary"), ("cells", "altBackground"), Kind::Color),
    row(TABLES, Own, ("values", "fontFamily"), ("cells", "fontFamily"), Kind::Font),
    row(TABLE, Own, ("total", "totals"), ("totals", "show"), Kind::Bool),
    row(TABLE, Own, ("total", "fontColor"), ("totals", "color"), Kind::Color),
    row(TABLE, Own, ("total", "backColor"), ("totals", "background"), Kind::Color),
    row(TABLE, Own, ("total", "fontSize"), ("totals", "fontSize"), Kind::Size),
    // One switch in Power BI; the last of the two is what is written.
    row(MATRIX, Own, ("subTotals", "rowSubtotals"), ("totals", "subtotals"), Kind::Bool),
    row(MATRIX, Own, ("subTotals", "rowSubtotals"), ("totals", "rows"), Kind::Bool),
    row(MATRIX, Own, ("subTotals", "columnSubtotals"), ("totals", "columns"), Kind::Bool),
    row(MATRIX, Own, ("rowTotal", "fontColor"), ("totals", "color"), Kind::Color),
    row(MATRIX, Own, ("rowTotal", "backColor"), ("totals", "background"), Kind::Color),
    row(MATRIX, Own, ("rowTotal", "fontSize"), ("totals", "fontSize"), Kind::Size),
    row(MATRIX, Own, ("columnTotal", "fontColor"), ("columnTotals", "color"), Kind::Color),
    row(MATRIX, Own, ("columnTotal", "backColor"), ("columnTotals", "background"), Kind::Color),
    row(MATRIX, Own, ("columnTotal", "fontSize"), ("columnTotals", "fontSize"), Kind::Size),
    row(MATRIX, Subtotals, ("subTotals", "fontColor"), ("subtotals", "color"), Kind::Color),
    row(MATRIX, Subtotals, ("subTotals", "backColor"), ("subtotals", "background"), Kind::Color),
    row(MATRIX, Subtotals, ("subTotals", "fontSize"), ("subtotals", "fontSize"), Kind::Size),
    row(SLICER, Own, ("header", "show"), ("header", "show"), Kind::Bool),
    row(SLICER, Own, ("header", "text"), ("header", "text"), Kind::Text),
    row(SLICER, Own, ("header", "fontFamily"), ("header", "fontFamily"), Kind::Font),
    older(row(SLICER, Own, ("header", "fontSize"), ("header", "fontSize"), Kind::Size)),
    row(SLICER, Own, ("header", "textSize"), ("header", "fontSize"), Kind::Size),
    row(BUTTON, Normal, ("icon", "shapeType"), ("button", "kind"), ICONS),
    row(BUTTON, Normal, ("icon", "lineColor"), ("button", "iconColor"), Kind::Color),
    row(BUTTON, Normal, ("text", "text"), ("button", "text"), Kind::Text),
    row(BUTTON, Normal, ("text", "fontColor"), ("button", "color"), Kind::Color),
    row(BUTTON, Normal, ("text", "fontSize"), ("button", "fontSize"), Kind::Size),
    row(BUTTON, Normal, ("text", "fontFamily"), ("button", "fontFamily"), Kind::Font),
    row(BUTTON, Normal, ("text", "bold"), ("button", "bold"), Kind::Bool),
    row(BUTTON, Normal, ("text", "horizontalAlignment"), ("button", "align"), ALIGN),
    row(BUTTON, Normal, ("text", "verticalAlignment"), ("button", "valign"), VALIGN),
    row(BUTTON, Own, ("fill", "show"), ("button", "fillShow"), Kind::Bool),
    row(BUTTON, Normal, ("fill", "fillColor"), ("button", "fill"), Kind::Color),
    row(BUTTON, Normal, ("fill", "transparency"), ("button", "transparency"), PERCENT),
    row(BUTTON, Own, ("outline", "show"), ("button", "border"), Kind::Bool),
    row(BUTTON, Normal, ("outline", "lineColor"), ("button", "borderColor"), Kind::Color),
    row(BUTTON, Normal, ("outline", "weight"), ("button", "borderWidth"), PIXELS),
    row(BUTTON, Normal, ("outline", "transparency"), ("button", "borderTransparency"), PERCENT),
    older(row(BUTTON, Normal, ("outline", "roundEdge"), ("button", "radius"), PIXELS)),
    row(BUTTON, Normal, ("shape", "roundEdge"), ("button", "radius"), ROUND),
    row(BUTTON, Hover, ("fill", "fillColor"), ("hover", "fill"), Kind::Color),
    row(BUTTON, Hover, ("fill", "transparency"), ("hover", "transparency"), PERCENT),
    row(BUTTON, Hover, ("text", "fontColor"), ("hover", "color"), Kind::Color),
    row(BUTTON, Pressed, ("fill", "fillColor"), ("pressed", "fill"), Kind::Color),
    row(BUTTON, Pressed, ("fill", "transparency"), ("pressed", "transparency"), PERCENT),
    row(BUTTON, Pressed, ("text", "fontColor"), ("pressed", "color"), Kind::Color),
    older(row(SHAPE, Own, ("general", "shapeType"), ("shape", "kind"), SHAPES)),
    row(SHAPE, Own, ("shape", "tileShape"), ("shape", "kind"), SHAPES),
    row(SHAPE, Own, ("fill", "show"), ("shape", "fillShow"), Kind::Bool),
    row(SHAPE, Normal, ("fill", "fillColor"), ("shape", "fill"), Kind::Color),
    row(SHAPE, Normal, ("fill", "transparency"), ("shape", "transparency"), PERCENT),
    older(row(SHAPE, Own, ("line", "show"), ("shape", "outlineShow"), Kind::Bool)),
    row(SHAPE, Own, ("outline", "show"), ("shape", "outlineShow"), Kind::Bool),
    older(row(SHAPE, Own, ("line", "lineColor"), ("shape", "outline"), Kind::Color)),
    row(SHAPE, Normal, ("outline", "lineColor"), ("shape", "outline"), Kind::Color),
    older(row(SHAPE, Own, ("line", "weight"), ("shape", "weight"), PIXELS)),
    row(SHAPE, Normal, ("outline", "weight"), ("shape", "weight"), PIXELS),
    older(row(SHAPE, Own, ("line", "transparency"), ("shape", "outlineTransparency"), PERCENT)),
    row(SHAPE, Normal, ("outline", "transparency"), ("shape", "outlineTransparency"), PERCENT),
    older(row(SHAPE, Own, ("line", "roundEdge"), ("shape", "radius"), PIXELS)),
    // A shape has one outline whatever its state, beside `tileShape`; a button one for each.
    row(SHAPE, Own, ("shape", "roundEdge"), ("shape", "radius"), ROUND),
    row(IMAGE, Container, ("general", "altText"), ("image", "alt"), Kind::Text),
    older(row(IMAGE, Own, ("image", "fit"), ("image", "fit"), IMAGE_FIT)),
    row(IMAGE, Own, ("imageScaling", "imageScalingType"), ("image", "fit"), SCALING),
    row(PAGE, OfPage, ("background", "color"), ("background", "color"), Kind::Color),
    row(PAGE, OfPage, ("background", "transparency"), ("background", "transparency"), PERCENT),
    row(PAGE, OfPage, ("outspace", "color"), ("wallpaper", "color"), Kind::Color),
    row(PAGE, OfPage, ("outspace", "transparency"), ("wallpaper", "transparency"), PERCENT),
];

fn rows(ours: &str) -> impl Iterator<Item = &'static Row> {
    let page = PAGE.contains(&ours);
    ROWS.iter()
        .filter(move |r| (r.types.is_empty() && !page) || r.types.contains(&ours))
}

// --- Values -------------------------------------------------------------------------

/// Longest text, and longest list of fonts, taken into a setting.
const MAX_TEXT: usize = 4_000;
const MAX_FONT: usize = 200;

fn cut(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// A literal as text, whatever its type.
pub(super) fn literal(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => v.get("expr").and_then(literal_text).flatten(),
    }
}

pub(super) fn round(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

/// A text size in pixels: points unless it says otherwise ("12", "12pt", "24px").
pub(super) fn pixels(s: &str) -> Option<f64> {
    let s = s.trim();
    let (n, by) = match (s.strip_suffix("px"), s.strip_suffix("pt")) {
        (Some(n), _) => (n, 1.0),
        (_, Some(n)) => (n, 4.0 / 3.0),
        _ => (s, 4.0 / 3.0),
    };
    let n = n.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
    (n > 0.0).then(|| round((n * by).clamp(4.0, 400.0)))
}

pub(super) fn font(s: &str) -> Option<String> {
    let clean: String = cut(s, MAX_FONT)
        .chars()
        .filter(|c| !matches!(c, ';' | '{' | '}' | '<' | '>' | '\\'))
        .collect();
    let name = clean.trim();
    // Words for the theme's own fonts, not names of any.
    let theme = ["inherit", HEADING, BODY];
    (!name.is_empty() && !theme.iter().any(|t| t.eq_ignore_ascii_case(name)))
        .then(|| name.to_string())
}

impl Kind {
    /// Power BI's value as charted's, or None for one charted has no word for.
    pub(super) fn read(self, v: &Value, look: &Look) -> Option<Value> {
        if let Kind::Color = self {
            return look.color(v).map(|c| json!(c));
        }
        let text = literal(v)?;
        match self {
            Kind::Bool => match text.to_ascii_lowercase().as_str() {
                "true" => Some(json!(true)),
                "false" => Some(json!(false)),
                _ => None,
            },
            Kind::Not => match text.to_ascii_lowercase().as_str() {
                "true" => Some(json!(false)),
                "false" => Some(json!(true)),
                _ => None,
            },
            Kind::Whole(min, max) => {
                let n = text.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
                Some(json!(n.clamp(min, max).round() as i64))
            }
            Kind::Either(on, off) => match text.trim() {
                t if t.eq_ignore_ascii_case(on) => Some(json!(true)),
                t if t.eq_ignore_ascii_case(off) => Some(json!(false)),
                _ => None,
            },
            Kind::Text => Some(json!(cut(&text, MAX_TEXT))),
            Kind::Font => font(&text).map(|f| json!(f)),
            Kind::Size => pixels(&text).map(|n| json!(n)),
            Kind::Number(min, max) => {
                let n = text.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
                Some(json!(round(n.clamp(min, max))))
            }
            Kind::Maybe(min, max, _) => {
                let n = text.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
                Some(json!(n.clamp(min, max).to_string()))
            }
            Kind::Choice(all) | Kind::Units(all) => all
                .iter()
                .find(|(t, _)| t.eq_ignore_ascii_case(text.trim()))
                .map(|(_, o)| json!(o)),
            Kind::Color => None,
        }
    }

    /// charted's value as Power BI's.
    pub(super) fn write(self, v: &Value) -> Option<Value> {
        let lit = |s: String| Some(json!({ "expr": { "Literal": { "Value": s } } }));
        match self {
            Kind::Bool => lit(v.as_bool()?.to_string()),
            Kind::Not => lit((!v.as_bool()?).to_string()),
            Kind::Whole(min, max) => lit(format!("{}L", v.as_f64()?.clamp(min, max).round())),
            Kind::Either(on, off) => {
                let word = if v.as_bool()? { on } else { off };
                Some(json!({ "expr": text_literal(word) }))
            }
            Kind::Text | Kind::Font => {
                let s = v.as_str().filter(|s| !s.trim().is_empty())?;
                Some(json!({ "expr": text_literal(s) }))
            }
            Kind::Color => {
                let c = hex(v.as_str()?)?;
                Some(json!({ "solid": { "color": { "expr": text_literal(c) } } }))
            }
            // None (0) is the size of what it is in.
            Kind::Size => {
                let n = v.as_f64().filter(|n| *n > 0.0)?;
                lit(format!("{}D", round(n * 0.75)))
            }
            Kind::Number(min, max) => lit(format!("{}D", round(v.as_f64()?.clamp(min, max)))),
            Kind::Maybe(min, max, letter) => {
                let n = match v {
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    v => v.as_f64(),
                };
                let n = n.filter(|n| n.is_finite())?.clamp(min, max);
                lit(format!("{n}{letter}"))
            }
            Kind::Units(all) => {
                let s = v.as_str()?;
                let (theirs, _) = all.iter().find(|(_, o)| *o == s)?;
                lit(format!("{theirs}D"))
            }
            Kind::Choice(all) => {
                let s = v.as_str()?;
                let (theirs, _) = all.iter().find(|(_, o)| *o == s)?;
                Some(json!({ "expr": text_literal(theirs) }))
            }
        }
    }
}

// --- Reading and writing an object's properties --------------------------------------

/// Whether an entry of an object holds for the visual as it is: not for one series or
/// value, and not for a state such as hovered or pressed.
fn is_plain(entry: &Value) -> bool {
    match entry.get("selector") {
        None | Some(Value::Null) => true,
        Some(s) => s.as_object().is_some_and(|s| {
            s.len() == 1
                && s.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id == "default" || id == "normal")
        }),
    }
}

/// The state an entry is for.
fn state_of(entry: &Value) -> Option<&str> {
    entry.pointer("/selector/id")?.as_str()
}

/// A property of an object. The default state's word goes before that of an entry
/// without one, which often only says `show`.
fn property<'a>(vis: &'a Value, at: At, object: &str, property: &str) -> Option<&'a Value> {
    let entries = vis.get(at.key())?.get(object)?.as_array()?;
    let find = |state: bool| {
        entries
            .iter()
            .filter(|e| at.holds(e) && e.get("selector").is_some_and(Value::is_object) == state)
            .find_map(|e| e.get("properties")?.get(property))
    };
    find(true).or_else(|| find(false))
}

/// A row's value in a file, as charted's.
fn native(vis: &Value, r: &Row, look: &Look) -> Option<Value> {
    let (object, name) = r.theirs;
    let v = property(vis, r.at, object, name);
    if r.theirs == ("general", "orientation") {
        // Side by side, which a list is but a dropdown isn't.
        let mode = property(vis, At::Visual, "data", "mode").and_then(literal);
        if mode.is_some_and(|m| !m.eq_ignore_ascii_case("Basic")) {
            return None;
        }
    }
    if r.types == BUTTON && r.theirs.1 != "show" {
        // What is off isn't shown, whatever it is.
        let off = property(vis, At::Visual, object, "show").and_then(literal);
        if v.is_some() && off.is_some_and(|s| s.eq_ignore_ascii_case("false")) {
            match r.ours {
                ("button", "text") => return Some(json!("")),
                ("button", "kind") => return Some(json!("blank")),
                ("hover" | "pressed", _) => return None,
                _ => {}
            }
        }
    }
    let got = r.kind.read(v?, look);
    // An icon charted doesn't have.
    match r.ours {
        ("button", "kind") => got.or(Some(json!("blank"))),
        _ => got,
    }
}

pub(super) type Objects = serde_json::Map<String, Value>;

pub(super) fn set(objects: &mut Objects, (object, name): (&str, &str), v: Value) {
    let o = objects.entry(object).or_insert_with(|| json!({}));
    if let Some(o) = o.as_object_mut() {
        o.insert(name.into(), v);
    }
}

pub(super) fn unset(objects: &mut Objects, (object, name): (&str, &str)) {
    if let Some(o) = objects.get_mut(object).and_then(Value::as_object_mut) {
        o.remove(name);
        if o.is_empty() {
            objects.remove(object);
        }
    }
}

/// Reads a visual's formatting into charted's objects.
pub(super) fn read(vis: &Value, ours: &str, look: &Look, objects: &mut Objects) {
    for r in rows(ours) {
        if let Some(v) = native(vis, r, look) {
            set(objects, r.ours, v);
        }
    }
    if FILLED.contains(&ours) && point_rule(vis) {
        // The rule colours every point, so the one colour under it is seen nowhere: the
        // theme's colours say more.
        unset(objects, ("colors", "fill"));
    }
    if ours == "textbox"
        && let Some(ps) = paragraphs(vis)
    {
        let mut t = text_box(ps, look);
        if let Some(o) = t.as_object_mut() {
            o.retain(|_, v| !v.is_null());
        }
        objects.insert("text".into(), t);
    }
}

/// Whether every bar, column or point has its colour from a rule on the data.
fn point_rule(vis: &Value) -> bool {
    let entries = vis.pointer("/objects/dataPoint").and_then(Value::as_array);
    entries.into_iter().flatten().any(|e| {
        let one = e.pointer("/selector/metadata").is_some();
        !one && e
            .pointer("/properties/fill/solid/color/expr")
            .is_some_and(by_rule)
    })
}

/// A colour that is worked out from the data.
fn by_rule(color: &Value) -> bool {
    color.get("Literal").is_none() && color.get("ThemeDataColor").is_none()
}

/// What Power BI draws where the file says nothing and charted would draw something else:
/// set on the visual, so that charted's own defaults for new visuals stay as they are.
pub(super) fn defaults(vis: &Value, pbi: &str, ours: &str, look: &Look, objects: &mut Objects) {
    let has = |objects: &Objects, (o, p): (&str, &str)| {
        objects.get(o).is_some_and(|x| x.get(p).is_some())
    };
    let data = !roles_of(ours).is_empty() && ours != "slicer";
    let drawn = !roles_of(ours).is_empty();
    if drawn && !has(objects, ("background", "show")) && !look.background(pbi) {
        set(objects, ("background", "show"), json!(false));
    }
    if !has(objects, ("background", "border")) {
        let on = look.border(pbi, data);
        // charted draws none on text boxes, pictures, shapes and buttons either.
        if on || !roles_of(ours).is_empty() {
            set(objects, ("background", "border"), json!(on));
        }
    }
    let on = objects.get("background").and_then(|b| b.get("border"));
    if on == Some(&json!(true)) {
        let (color, radius) = look.border_style(pbi);
        for (name, v) in [
            ("borderColor", color.map(|c| json!(c))),
            ("radius", radius.map(|r| json!(r))),
        ] {
            if let Some(v) = v
                && !has(objects, ("background", name))
            {
                set(objects, ("background", name), v);
            }
        }
    }
    if TABLES.contains(&ours) && property(vis, At::Container, "title", "text").is_none() {
        // It gives a table no title of its own making, so without a text there is nothing to
        // show, also where the theme has titles on.
        set(objects, ("title", "show"), json!(false));
    }
    // A setting the themes may say, and what Power BI does when they don't.
    let mut unsaid = |ours: (&str, &str), theirs: (&str, &str), kind: Kind, own: Value| {
        if !has(objects, ours) {
            let theme = look.style(pbi, theirs.0, theirs.1);
            let v = theme.and_then(|v| kind.read(v, look)).unwrap_or(own);
            if !v.is_null() {
                set(objects, ours, v);
            }
        }
    };
    let none = || Value::Null;
    if property(vis, At::Container, "subTitle", "text").is_some() {
        let (show, size) = (("title", "subtitleShow"), ("title", "subtitleFontSize"));
        // Given a text, and nothing says it is off.
        unsaid(show, ("subTitle", "show"), Kind::Bool, json!(true));
        unsaid(size, ("subTitle", "fontSize"), Kind::Size, none());
        let color = ("title", "subtitleColor");
        unsaid(color, ("subTitle", "fontColor"), Kind::Color, none());
    }
    if pbi == "cardVisual" && property(vis, At::Container, "title", "text").is_some() {
        unsaid(
            ("title", "show"),
            ("title", "show"),
            Kind::Bool,
            json!(true),
        );
    }
    if LINED.contains(&ours) {
        for r in rows(ours).filter(|r| r.theirs.0 == "lineStyles") {
            if r.ours.1 != "markers" {
                unsaid(r.ours, r.theirs, r.kind, none());
            }
        }
    }
    if COMBO.contains(&ours) {
        let markers = ("lines", "markers");
        unsaid(
            markers,
            ("lineStyles", "showMarker"),
            Kind::Bool,
            json!(false),
        );
    }
    if pbi == "advancedSlicerVisual" {
        unsaid(("slicer", "style"), ("data", "mode"), MODE, json!("tiles"));
    }
    if BUTTON.contains(&ours) {
        unsaid(
            ("button", "fillShow"),
            ("fill", "show"),
            Kind::Bool,
            json!(false),
        );
        unsaid(
            ("button", "fill"),
            ("fill", "fillColor"),
            Kind::Color,
            none(),
        );
        unsaid(
            ("button", "border"),
            ("outline", "show"),
            Kind::Bool,
            json!(true),
        );
        unsaid(
            ("button", "borderColor"),
            ("outline", "lineColor"),
            Kind::Color,
            none(),
        );
        unsaid(("button", "radius"), ("shape", "roundEdge"), PIXELS, none());
        unsaid(
            ("button", "color"),
            ("text", "fontColor"),
            Kind::Color,
            none(),
        );
        unsaid(
            ("button", "bold"),
            ("text", "bold"),
            Kind::Bool,
            json!(false),
        );
    }
    if pbi == "basicShape" {
        // What this older visual is drawn with, as far as is known (not checked).
        let line = look.color(&theme_color(2));
        unsaid(
            ("shape", "kind"),
            ("general", "shapeType"),
            SHAPES,
            json!("rectangle"),
        );
        unsaid(
            ("shape", "fill"),
            ("fill", "fillColor"),
            Kind::Color,
            json!("#E6E6E6"),
        );
        unsaid(
            ("shape", "outline"),
            ("line", "lineColor"),
            Kind::Color,
            json!(line),
        );
        unsaid(("shape", "weight"), ("line", "weight"), PIXELS, json!(3));
    }
    // A slicer from one value to another often says so only by its two ends.
    if ours == "slicer"
        && !has(objects, ("slicer", "style"))
        && property(vis, At::Visual, "data", "mode").is_none()
    {
        let ends = ["numericStart", "numericEnd", "startDate", "endDate"];
        if ends
            .iter()
            .any(|n| property(vis, At::Visual, "data", n).is_some())
        {
            set(objects, ("slicer", "style"), json!("between"));
        }
    }
    if AXES.contains(&ours) {
        for axis in ["categoryAxis", "valueAxis"] {
            // A title from a measure or the like is still a title.
            let said = property(vis, At::Visual, axis, "showAxisTitle").is_some();
            if !has(objects, (axis, "title")) && !said {
                set(objects, (axis, "title"), json!(look.axis_title(pbi, axis)));
            }
        }
    }
}

/// A colour of the theme, as files point to one.
pub(super) fn theme_color(id: u64) -> Value {
    json!({ "expr": { "ThemeDataColor": { "ColorId": id, "Percent": 0 } } })
}

/// Puts a property into Power BI's objects, and into the record of what was written.
fn put(target: &mut Value, written: &mut Objects, at: At, p: (&str, &str), x: Value) {
    written.insert(key(at, p), digest(&x));
    if !target[at.key()].is_object() {
        target[at.key()] = json!({});
    }
    let o = &mut target[at.key()][p.0];
    if !o.is_array() {
        *o = json!([]);
    }
    let state = at.states().first().copied();
    if let Some(list) = o.as_array_mut() {
        let i = list.iter().position(|e| state_of(e) == state);
        let i = i.unwrap_or_else(|| {
            list.push(match state {
                Some(id) => json!({ "properties": {}, "selector": { "id": id } }),
                None => json!({ "properties": {} }),
            });
            list.len() - 1
        });
        list[i]["properties"][p.1] = x;
    }
}

fn write_rows(ours: &str, objects: &Objects, target: &mut Value, written: &mut Objects) {
    for r in rows(ours).filter(|r| !r.read_only) {
        let own = objects.get(r.ours.0).and_then(|o| o.get(r.ours.1));
        if let Some(x) = own.and_then(|x| r.kind.write(x)) {
            put(target, written, r.at, r.theirs, x);
        }
    }
}

/// The parts of a table that have a colour of their own in Power BI, always, and none in
/// charted, where what is behind the table shows.
const GROUNDS: &[(&str, &str)] = &[
    ("cells", "background"),
    ("cells", "altBackground"),
    ("headers", "background"),
    ("rowHeaders", "background"),
    ("totals", "background"),
];

/// Gives those parts the colour that is behind the table, where it isn't the one the theme
/// gives all tables. The page's colour stays the theme's, whichever is picked later.
fn write_ground(
    v: &Visual,
    page: &Page,
    theme: &ReportTheme,
    objects: &Objects,
    target: &mut Value,
    written: &mut Objects,
) {
    if !TABLES.contains(&v.visual_type.as_str()) || !drawn::made_here(&v.id) {
        return;
    }
    let color = match drawn::ground(v, page, theme) {
        drawn::Ground::Card => return,
        drawn::Ground::Page => theme_color(0)["expr"].clone(),
        drawn::Ground::Other(c) => text_literal(&c),
    };
    for r in rows(&v.visual_type).filter(|r| !r.read_only && GROUNDS.contains(&r.ours)) {
        let own = objects.get(r.ours.0).and_then(|o| o.get(r.ours.1));
        let own = own.and_then(|x| r.kind.write(x)).is_some();
        if !own && !styled(&v.visual_type, r.ours, &theme.json) {
            let color = json!({ "solid": { "color": { "expr": color } } });
            put(target, written, r.at, r.theirs, color);
        }
    }
}

/// Takes what a table's rows say now where it isn't what charted `wrote`.
fn merge_rows(ours: &str, objects: &mut Objects, wrote: &Objects, theirs: &Value, look: &Look) {
    for r in rows(ours).filter(|r| !r.read_only) {
        let now = native(theirs, r, look);
        let there = property(theirs, r.at, r.theirs.0, r.theirs.1).is_some();
        let before = wrote
            .get(&key(r.at, r.theirs))
            .and_then(|v| r.kind.read(v, look));
        match now {
            Some(v) if before.as_ref() != Some(&v) => set(objects, r.ours, v),
            None if !there && before.is_some() => unset(objects, r.ours),
            _ => {}
        }
    }
}

/// Whether a theme says a setting for all visuals of a type, in Power BI's terms or as a
/// size of its text classes: Power BI reads it there.
pub(super) fn styled(ty: &str, ours: (&str, &str), theme: &Value) -> bool {
    let class = match ours {
        ("title", "fontSize") => "title",
        ("callout", "fontSize") => "callout",
        ("dataLabels" | "grid", "fontSize") => "label",
        _ => "",
    };
    let size = theme.get("textClasses").and_then(|c| c.get(class));
    let styles = |ty: &str| theme.get("visualStyles")?.get(ty)?.get("*");
    size.is_some_and(|c| c.get("fontSize").is_some())
        || rows(ty).filter(|r| r.ours == ours).any(|r| {
            [power_bi_type(ty), "*"].iter().any(|t| {
                let list = styles(t).and_then(|s| s.get(r.theirs.0)?.as_array());
                list.into_iter()
                    .flatten()
                    .any(|e| e.get(r.theirs.1).is_some())
            })
        })
}

/// Whether a setting is one an import brings in, whatever the registry says of it.
pub(super) fn known(ty: &str, ours: (&str, &str)) -> bool {
    rows(ty).any(|r| r.ours == ours)
}

/// Writes a visual's formatting into Power BI's objects. Returns what was written, by
/// property, for [`merge`] to tell whether someone changed it since.
pub(super) fn write(
    v: &Visual,
    page: &Page,
    theme: &ReportTheme,
    shown: Option<&Shown>,
    visual: &mut Value,
    pictures: &mut BTreeMap<String, String>,
) -> Objects {
    let mut written = Objects::new();
    let objects = &drawn::objects(v, page, theme, shown);
    write_rows(&v.visual_type, objects, visual, &mut written);
    write_ground(v, page, theme, objects, visual, &mut written);
    write_pictures(&v.visual_type, objects, visual, &mut written, pictures);
    let mut put = |at: At, p: (&str, &str), x: Value| put(visual, &mut written, at, p, x);
    if TABLES.contains(&v.visual_type.as_str())
        && drawn::tight(v, theme, objects, shown.and_then(|s| s.rows))
    {
        for side in ["top", "bottom"] {
            let none = Kind::Number(0.0, 100.0)
                .write(&json!(0))
                .unwrap_or_default();
            put(At::Container, ("padding", side), none);
        }
    }
    let on = || json!({ "expr": { "Literal": { "Value": "true" } } });
    let text = |o: &str, p: &str| objects.get(o)?.get(p)?.as_str().filter(|s| !s.is_empty());
    match v.visual_type.as_str() {
        "textbox" => {
            if let Some(ps) = objects.get("text").and_then(written_paragraphs) {
                put(At::Visual, PARAGRAPHS, ps);
            }
        }
        "actionButton" => {
            if text("button", "kind").is_none() {
                put(
                    At::Normal,
                    ("icon", "shapeType"),
                    json!({ "expr": text_literal("blank") }),
                );
            }
            if text("button", "text").is_some() {
                put(At::Visual, ("text", "show"), on());
            }
            // Power BI's buttons have no fill until it is turned on.
            let said = objects.get("button").and_then(|b| b.get("fillShow"));
            if said.is_none() && (text("button", "fill").or(text("button", "image"))).is_some() {
                put(At::Visual, ("fill", "show"), on());
            }
        }
        "shape" if text("shape", "kind").is_none() => {
            let kind = json!({ "expr": text_literal("rectangleRounded") });
            put(At::Visual, ("shape", "tileShape"), kind);
        }
        "image" => {
            let field = v.roles.get("picture").is_some_and(|ps| !ps.is_empty());
            if let Some(src) = text("image", "src").filter(|_| !field) {
                put(At::Visual, IMAGE_URL, as_resource(src, pictures));
            }
        }
        _ if objects.contains_key("smallMultiples")
            && MULTIPLES.contains(&v.visual_type.as_str()) =>
        {
            let custom = json!({ "expr": text_literal("custom") });
            put(At::Visual, ("smallMultiplesLayout", "layoutType"), custom);
            // Two when it isn't said, and the second empty for five charts side by side.
            let panels = shown
                .and_then(|s| s.panels)
                .filter(|_| drawn::made_here(&v.id));
            let columns = objects["smallMultiples"]
                .get("columns")
                .and_then(Value::as_f64);
            if let (Some(n), Some(c)) = (panels, columns) {
                let rows = Kind::Whole(1.0, 6.0).write(&json!(seen::grid(n, c).1));
                if let Some(rows) = rows {
                    put(At::Visual, ("smallMultiplesLayout", "rowCount"), rows);
                }
            }
        }
        // charted's table is as wide as its visual until a column has a width. A matrix has
        // a setting for it.
        "table" if drawn::made_here(&v.id) && !drawn::sized(v) => {
            let grow = json!({ "expr": text_literal("growToFit") });
            put(At::Visual, ("columnHeaders", "columnAdjustment"), grow);
        }
        "pieChart" | "donutChart" if drawn::made_here(&v.id) => {
            // As many as charted has; Power BI has two.
            let one = PLACES.write(&json!(1)).unwrap_or_default();
            put(At::Visual, ("labels", "percentageLabelPrecision"), one);
        }
        _ => {}
    }
    written
}

const PARAGRAPHS: (&str, &str) = ("general", "paragraphs");

/// A text box's paragraphs.
/// A setting of the visual itself.
pub(super) fn property_of<'a>(vis: &'a Value, object: &str, name: &str) -> Option<&'a Value> {
    property(vis, At::Visual, object, name)
}

pub(super) fn property_of_text(vis: &Value) -> Option<&Value> {
    property(vis, At::Visual, PARAGRAPHS.0, PARAGRAPHS.1)
}

const IMAGE_URL: (&str, &str) = ("general", "imageUrl");

fn key(at: At, (object, name): (&str, &str)) -> String {
    let at = match at {
        At::Visual | At::Normal => "visual",
        At::Hover => "hover",
        At::Pressed => "pressed",
        At::Subtotals => "subtotals",
        At::Container => "container",
        At::Page => "page",
    };
    format!("{at}.{object}.{name}")
}

/// A value as it is remembered: long ones (a picture) only by a fingerprint.
fn digest(v: &Value) -> Value {
    let text = v.to_string();
    if text.len() <= 2_000 {
        return v.clone();
    }
    json!({ "fingerprint": fingerprint(&text) })
}

/// FNV-1a: the same in every version, unlike the standard library's hash.
fn fingerprint(text: &str) -> String {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

/// Takes changes made in Power BI into a visual charted exported. The visual's own
/// annotation holds all its formatting, more than Power BI's objects do; what is in those
/// objects wins where it isn't what charted `wrote`: set, changed or taken away since.
pub(super) fn merge<'a>(
    own: &mut Visual,
    wrote: &Objects,
    vis: &'a Value,
    look: &Look,
    mut fetch: impl FnMut(Option<Picture<'a>>) -> Option<String>,
) {
    let ours = own.visual_type.clone();
    let objects = &mut own.objects;
    merge_rows(&ours, objects, wrote, vis, look);
    merge_pictures(&ours, objects, wrote, vis, look, &mut fetch);
    let changed = |p: (&str, &str)| {
        let now = property(vis, At::Visual, p.0, p.1).map(digest);
        now.is_some() && now.as_ref() != wrote.get(&key(At::Visual, p))
    };
    if ours == "textbox"
        && changed(PARAGRAPHS)
        && let Some(ps) = paragraphs(vis)
        && let Value::Object(t) = text_box(ps, look)
    {
        for (name, v) in t {
            match v {
                Value::Null => unset(objects, ("text", &name)),
                v => set(objects, ("text", &name), v),
            }
        }
        // Emphasis is in the text itself now.
        unset(objects, ("text", "bold"));
    }
    if ours == "image"
        && (changed(IMAGE_URL) || property(vis, At::Visual, "image", "sourceFile").is_some())
        && let Some(src) = fetch(picture(vis))
    {
        set(objects, ("image", "src"), json!(src));
    }
}

// --- Pictures -------------------------------------------------------------------------

/// Where a visual's picture is.
pub(super) enum Picture<'a> {
    /// A resource of the report, by name, and whether it is one of Power BI's own.
    Resource(&'a str, bool),
    /// A picture in the address itself, or one at an address.
    Address(String),
    /// From a field or a measure.
    Field,
}

/// Says that an image shows the picture in a field's value. The names are those of
/// Microsoft's published theme schema; no file with them was seen yet.
pub(super) fn write_picture_field(visual: &mut Value, written: &mut Objects, expr: Value) {
    let of_data = json!({ "expr": text_literal("imageData") });
    put(visual, written, At::Visual, SOURCE_TYPE, of_data);
    put(
        visual,
        written,
        At::Visual,
        SOURCE_FIELD,
        json!({ "expr": expr }),
    );
}

const SOURCE_TYPE: (&str, &str) = ("image", "sourceType");
const SOURCE_FIELD: (&str, &str) = ("image", "sourceField");

/// The field an image visual takes its picture from: as its source, or in place of an
/// address.
pub(super) fn picture_field(vis: &Value) -> Option<&Value> {
    let own = |(o, p): (&str, &str)| property(vis, At::Visual, o, p);
    let kind = own(SOURCE_TYPE).and_then(literal);
    let from = match kind.as_deref() {
        Some("imageData") => own(SOURCE_FIELD),
        Some("image") => None,
        _ => own(IMAGE_URL).or_else(|| own(("image", "sourceUrl"))),
    };
    let expr = from?.get("expr")?;
    (expr.get("Literal").is_none() && expr.get("ResourcePackageItem").is_none()).then_some(expr)
}

/// The picture an image visual shows, if it says one.
pub(super) fn picture(vis: &Value) -> Option<Picture<'_>> {
    if picture_field(vis).is_some() {
        return Some(Picture::Field);
    }
    let url = match property(vis, At::Visual, "image", "sourceFile") {
        Some(f) => f.pointer("/image/url")?,
        None => property(vis, At::Visual, IMAGE_URL.0, IMAGE_URL.1)
            .or_else(|| property(vis, At::Visual, "image", "sourceUrl"))?,
    };
    picture_at(url)
}

/// The picture an address, a resource or a field stands for.
fn picture_at(url: &Value) -> Option<Picture<'_>> {
    if let Some(item) = url.pointer("/expr/ResourcePackageItem") {
        let shared = match item.get("PackageType") {
            Some(Value::String(s)) => s == "SharedResources",
            Some(n) => n.as_u64() == Some(2),
            None => false,
        };
        return Some(Picture::Resource(item.get("ItemName")?.as_str()?, shared));
    }
    Some(match literal(url) {
        Some(s) if s.trim().is_empty() => return None,
        Some(s) => Picture::Address(s),
        None => Picture::Field,
    })
}

/// The pictures something is filled with: the type, where, Power BI's object (its property
/// is `image`) and charted's (`image` and `fit`).
const FILLS: &[(&str, At, &str, &str)] = &[
    ("page", At::Page, "background", "background"),
    ("page", At::Page, "outspace", "wallpaper"),
    ("actionButton", At::Normal, "fill", "button"),
];

fn fills(
    ours: &str,
) -> impl Iterator<Item = &'static (&'static str, At, &'static str, &'static str)> {
    FILLS.iter().filter(move |f| f.0 == ours)
}

/// How such a picture fits, in the words of [`SCALING`]. Power BI can't leave it at its own
/// size, and charted doesn't stretch it.
const FILL_FIT: Kind = Kind::Choice(&[
    ("Normal", "contain"),
    ("Fill", "cover"),
    ("Fit", "contain"),
    ("Normal", "none"),
]);

/// Reads the pictures something is filled with, those `changed` picks. Returns how many
/// couldn't be read.
fn read_pictures<'a>(
    ours: &str,
    from: &'a Value,
    objects: &mut Objects,
    changed: impl Fn(&str, &Value) -> bool,
    fetch: &mut impl FnMut(Option<Picture<'a>>) -> Option<String>,
    look: &Look,
) -> usize {
    let mut lost = 0;
    for &(_, at, theirs, ours) in fills(ours) {
        let Some(v) = property(from, at, theirs, "image") else {
            continue;
        };
        let image = v.get("image").unwrap_or(v);
        let (Some(url), true) = (image.get("url"), changed(&key(at, (theirs, "image")), v)) else {
            continue;
        };
        match fetch(picture_at(url)) {
            Some(src) => {
                set(objects, (ours, "image"), json!(src));
                let fit = image.get("scaling").and_then(|s| FILL_FIT.read(s, look));
                set(objects, (ours, "fit"), fit.unwrap_or(json!("contain")));
            }
            None => lost += 1,
        }
    }
    lost
}

/// A visual's pictures of this kind, for [`read`].
pub(super) fn read_fills<'a>(
    vis: &'a Value,
    ours: &str,
    look: &Look,
    objects: &mut Objects,
    mut fetch: impl FnMut(Option<Picture<'a>>) -> Option<String>,
) -> usize {
    read_pictures(ours, vis, objects, |_, _| true, &mut fetch, look)
}

/// The name of the resource a picture is to be: the same picture has the same one.
fn resource_name(src: &str) -> Option<String> {
    let ext = match src.split_once(';')? {
        ("data:image/svg+xml", _) => "svg",
        (kind, _) => kind.trim_start_matches("data:image/"),
    };
    Some(format!("image{}.{ext}", fingerprint(src)))
}

fn resource(name: &str) -> Value {
    json!({ "expr": { "ResourcePackageItem": { "PackageName": "RegisteredResources", "PackageType": 1, "ItemName": name } } })
}

/// An image visual's picture: a resource of the report, which is where Power BI has them.
/// An address stays one.
fn as_resource(src: &str, pictures: &mut BTreeMap<String, String>) -> Value {
    let picture = crate::images::checked_data_url(src);
    match picture.and_then(|p| Some((resource_name(&p)?, p))) {
        Some((name, p)) => {
            let at = resource(&name);
            pictures.insert(name, p);
            at
        }
        None => json!({ "expr": text_literal(src) }),
    }
}

/// Writes them. The pictures go into `pictures`, by the name of the resource they are to
/// be: the same picture in several places is one.
fn write_pictures(
    ours: &str,
    objects: &Objects,
    target: &mut Value,
    written: &mut Objects,
    pictures: &mut BTreeMap<String, String>,
) {
    for &(_, at, theirs, ours) in fills(ours) {
        let get = |name: &str| objects.get(ours)?.get(name)?.as_str();
        let Some(src) = get("image").and_then(crate::images::checked_data_url) else {
            continue;
        };
        let Some(name) = resource_name(&src) else {
            continue;
        };
        let image = json!({ "image": {
            "name": { "expr": text_literal(&name) },
            "url": resource(&name),
            "scaling": FILL_FIT.write(&json!(get("fit").unwrap_or("contain"))),
        } });
        put(target, written, at, (theirs, "image"), image);
        pictures.insert(name, src);
    }
}

fn merge_pictures<'a>(
    ty: &str,
    objects: &mut Objects,
    wrote: &Objects,
    from: &'a Value,
    look: &Look,
    fetch: &mut impl FnMut(Option<Picture<'a>>) -> Option<String>,
) {
    let changed = |k: &str, v: &Value| wrote.get(k) != Some(&digest(v));
    read_pictures(ty, from, objects, changed, fetch, look);
    for &(_, at, theirs, ours) in fills(ty) {
        let p = (theirs, "image");
        if wrote.contains_key(&key(at, p)) && property(from, at, p.0, p.1).is_none() {
            unset(objects, (ours, "image"));
            unset(objects, (ours, "fit"));
        }
    }
}

// --- Pages ----------------------------------------------------------------------------

fn backdrops(s: &PageSettings) -> Objects {
    let mut out = Objects::new();
    for (name, b) in [("background", &s.background), ("wallpaper", &s.wallpaper)] {
        if let Some(Ok(v)) = b.as_ref().map(serde_json::to_value) {
            out.insert(name.into(), v);
        }
    }
    out
}

fn set_backdrops(s: &mut PageSettings, mut objects: Objects) {
    let mut take = |name: &str| -> Option<Backdrop> {
        let b: Backdrop = serde_json::from_value(objects.remove(name)?).ok()?;
        (b != Backdrop::default()).then_some(b)
    };
    s.background = take("background");
    s.wallpaper = take("wallpaper");
}

/// Reads a page's background and wallpaper, with what the themes say of them where the
/// page doesn't. Returns how many settings couldn't be read.
pub(super) fn read_page<'a>(
    page: &'a Value,
    look: &Look,
    s: &mut PageSettings,
    fetch: impl FnMut(Option<Picture<'a>>) -> Option<String>,
) -> usize {
    let mut objects = Objects::new();
    let mut lost = 0;
    for r in rows("page") {
        match native(page, r, look) {
            Some(v) => set(&mut objects, r.ours, v),
            None => lost += usize::from(property(page, r.at, r.theirs.0, r.theirs.1).is_some()),
        }
    }
    lost += read_fills(page, "page", look, &mut objects, fetch);
    let theme = |object: &str| look.page_style(object, "color").and_then(|c| look.color(c));
    let has = |objects: &Objects, o: &str| {
        let o = objects.get(o);
        o.is_some_and(|o| o.get("color").is_some() || o.get("image").is_some())
    };
    let clear = look.page_transparency();
    if !has(&objects, "background")
        && clear < 100.0
        && let Some(c) = theme("background")
    {
        set(&mut objects, ("background", "color"), json!(c));
    }
    see_through(&mut objects, clear);
    // The theme's page colour is what charted draws anyway.
    if !has(&objects, "wallpaper")
        && let Some(c) = theme("outspace")
        && look
            .page_color()
            .is_none_or(|p| !p.eq_ignore_ascii_case(&c))
    {
        set(&mut objects, ("wallpaper", "color"), json!(c));
    }
    set_backdrops(s, objects);
    lost
}

/// A page's background that says a colour or a picture but not how transparent it is has
/// Power BI's own transparency, which often leaves nothing of it to see.
fn see_through(objects: &mut Objects, clear: f64) {
    if clear > 0.0
        && let Some(b) = objects.get("background")
        && b.get("transparency").is_none()
    {
        set(objects, ("background", "transparency"), json!(clear));
    }
}

/// Writes a page's background and wallpaper.
pub(super) fn write_page(
    s: &PageSettings,
    page: &mut Value,
    pictures: &mut BTreeMap<String, String>,
) -> Objects {
    let mut written = Objects::new();
    let mut objects = backdrops(s);
    for b in objects.values_mut().filter_map(Value::as_object_mut) {
        // Not said, Power BI may take it as wholly transparent.
        b.entry("transparency").or_insert(json!(0));
    }
    write_rows("page", &objects, page, &mut written);
    write_pictures("page", &objects, page, &mut written, pictures);
    written
}

/// Takes changes made in Power BI into a page charted exported, as [`merge`] does for a
/// visual.
pub(super) fn merge_page<'a>(
    s: &mut PageSettings,
    wrote: &Objects,
    page: &'a Value,
    look: &Look,
    mut fetch: impl FnMut(Option<Picture<'a>>) -> Option<String>,
) {
    let mut objects = backdrops(s);
    let had = objects.contains_key("background");
    merge_rows("page", &mut objects, wrote, page, look);
    merge_pictures("page", &mut objects, wrote, page, look, &mut fetch);
    if !had {
        see_through(&mut objects, look.page_transparency());
    }
    set_backdrops(s, objects);
}

// --- What isn't brought in --------------------------------------------------------------

/// Settings no row covers, by kind, for the import report.
#[derive(Default)]
pub(super) struct Notes {
    /// Kind → how many settings, and on how many visuals (or pages).
    kinds: BTreeMap<&'static str, (usize, usize)>,
}

impl Notes {
    fn add(&mut self, kind: &'static str, settings: usize) {
        let n = self.kinds.entry(kind).or_default();
        n.0 += settings;
        n.1 += 1;
    }

    /// Counts what a visual says and charted leaves out. What is off, equal to what Power
    /// BI draws anyway, or not about looks isn't counted; a setting is counted once,
    /// however many series it is said for.
    pub(super) fn visual(&mut self, vis: &Value, pbi: &str, ours: &str, by: &Found, look: &Look) {
        let mut found: BTreeMap<&'static str, BTreeSet<(&str, &str)>> = BTreeMap::new();
        for at in [At::Container, At::Visual] {
            let objects = vis.get(at.key()).and_then(Value::as_object);
            for (object, entries) in objects.into_iter().flatten() {
                let entries = entries.as_array().map(Vec::as_slice).unwrap_or(&[]);
                // Being off where Power BI has it on is a setting itself.
                let off = is_off(entries, at, pbi, object, look);
                for (i, e) in entries.iter().enumerate() {
                    let props = e.get("properties").and_then(Value::as_object);
                    for (name, v) in props.into_iter().flatten() {
                        if (off && name != "show")
                            || (at == At::Visual && by.has(object, i, name))
                            || covered(e, at, ours, (object, name), v, look)
                            || (at == At::Visual
                                && ours == "map"
                                && super::maps::carried(vis, pbi, e, (object, name)))
                            || is_default(e, at, pbi, (object, name), v, look)
                        {
                            continue;
                        }
                        if let Some(kind) = kind_of(e, at, ours, object, name, v) {
                            found.entry(kind).or_default().insert((object, name));
                        }
                    }
                }
            }
        }
        if ours == "textbox" && paragraphs(vis).is_some_and(|ps| loses(ps, look)) {
            found.entry("Text box text").or_default().insert(PARAGRAPHS);
        }
        for (kind, settings) in found {
            self.add(kind, settings.len());
        }
    }

    /// Counts pictures a button is filled with that couldn't be read.
    pub(super) fn fills(&mut self, lost: usize) {
        if lost > 0 {
            self.add("Images", lost);
        }
    }

    /// Counts what of a page's background couldn't be read.
    pub(super) fn page(&mut self, lost: usize) {
        if lost > 0 {
            self.add(PAGE_BACKGROUND, lost);
        }
    }

    /// Counts the background of a group of visuals.
    pub(super) fn group(&mut self, objects: &Value) {
        let entries = objects.get("background").and_then(Value::as_array);
        let n: usize = entries
            .into_iter()
            .flatten()
            .filter_map(|e| e.get("properties"))
            .filter(|p| {
                let says =
                    |k: &str, want: &str| p.get(k).and_then(literal).as_deref() == Some(want);
                !says("show", "false") && !says("transparency", "100")
            })
            .map(|p| usize::from(p.get("color").is_some()) + usize::from(p.get("image").is_some()))
            .sum();
        if n > 0 {
            self.add(VISUAL_BACKGROUND, n);
        }
    }

    pub(super) fn report(self, skipped: &mut Vec<Skipped>) {
        let many = |n: usize, one: &str| match n {
            1 => format!("1 {one}"),
            n => format!("{n} {one}s"),
        };
        for (kind, (settings, on)) in self.kinds {
            let place = if kind == PAGE_BACKGROUND {
                "page"
            } else {
                "visual"
            };
            skipped.push(Skipped {
                kind: "formatting".into(),
                name: kind.into(),
                reason: format!(
                    "{} on {} not brought in",
                    many(settings, "setting"),
                    many(on, place)
                ),
                code: SkipCode::Formatting,
            });
        }
    }
}

const PAGE_BACKGROUND: &str = "Page background";
const VISUAL_BACKGROUND: &str = "Visual background";

/// Whether a setting is brought in: a row has it (or code of its own), and its value is
/// one charted has.
fn covered(entry: &Value, at: At, ours: &str, p: (&str, &str), v: &Value, look: &Look) -> bool {
    let own = match (at, ours) {
        (At::Visual, "textbox") => p == PARAGRAPHS,
        // A picture that can't be brought in has a line of its own.
        (At::Visual, "image") => {
            p == IMAGE_URL
                || matches!(
                    p,
                    (
                        "image",
                        "sourceFile" | "sourceUrl" | "sourceType" | "sourceField"
                    )
                )
        }
        (At::Visual, "actionButton") => p == ("text", "show") || p == ("icon", "show"),
        // Drawn so always: a total's look is its header's too, and a row's its header's.
        (At::Visual, "matrix") => {
            let on = literal(v).is_some_and(|s| s.eq_ignore_ascii_case("true"));
            on && matches!(
                p,
                ("rowTotal" | "subTotals" | "columnTotal", "applyToHeaders")
                    | ("values", "bandedRowHeaders")
            )
        }
        _ => false,
    };
    let filled = |f: &(&str, At, &str, &str)| p == (f.2, "image") && f.1.holds(entry);
    (own && (is_plain(entry) || At::Subtotals.holds(entry)))
        || fills(ours).any(filled)
        || rows(ours).any(|r| {
            r.at.key() == at.key()
                && r.theirs == p
                && r.at.holds(entry)
                && r.kind.read(v, look).is_some()
        })
}

/// Whether an object is switched off, so that nothing else it says can be seen.
fn is_off(entries: &[Value], at: At, pbi: &str, object: &str, look: &Look) -> bool {
    let mut said = entries
        .iter()
        .filter_map(|e| e.get("properties")?.get("show"))
        .filter_map(literal)
        .map(|s| s.eq_ignore_ascii_case("true"))
        .peekable();
    if said.peek().is_some() {
        return !said.any(|on| on);
    }
    default_of(at, pbi, object, "show", look) == Some(json!(false))
}

/// What Power BI has where nothing is said: from the themes, else what it is known to do.
/// None when that isn't known, so that the setting is counted.
fn default_of(at: At, pbi: &str, object: &str, name: &str, look: &Look) -> Option<Value> {
    if let Some(v) = look.style(pbi, object, name) {
        return Some(v.clone());
    }
    let decor = matches!(
        pbi,
        "textbox" | "image" | "shape" | "basicShape" | "actionButton"
    );
    Some(match (at, object, name) {
        (At::Container, "title", "show") => {
            json!(
                !decor
                    && !matches!(
                        pbi,
                        "tableEx"
                            | "pivotTable"
                            | "slicer"
                            | "card"
                            | "cardVisual"
                            | "multiRowCard"
                    )
            )
        }
        (At::Container, "background", "show") => json!(!decor && look.background(pbi)),
        (At::Container, "border" | "dropShadow" | "subTitle" | "divider", "show") => json!(false),
        (_, _, "transparency") => json!(0),
        (_, _, "alignment") if object == "title" => json!("left"),
        (_, "legend", "position") => json!("Top"),
        (_, "legend", "show" | "showTitle") => json!(true),
        (_, "categoryAxis" | "valueAxis", "show") => json!(true),
        (_, "header" | "icon", "show") => json!(true),
        (_, "total", "totals") => json!(true),
        (_, "subTotals", "rowSubtotals" | "columnSubtotals") => json!(true),
        (_, "columnHeaders", "autoSizeColumnWidth") => json!(true),
        (_, _, "labelDisplayUnits") => json!(0),
        (_, _, "labelPosition") => json!("Auto"),
        _ => return None,
    })
}

fn is_default(
    entry: &Value,
    at: At,
    pbi: &str,
    (object, name): (&str, &str),
    v: &Value,
    look: &Look,
) -> bool {
    let (Some(d), true) = (default_of(at, pbi, object, name, look), is_plain(entry)) else {
        return false;
    };
    if let (Some(a), Some(b)) = (look.color(v), look.color(&d)) {
        return a.eq_ignore_ascii_case(&b);
    }
    match (literal(v), literal(&d)) {
        (Some(a), Some(b)) => match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(a), Ok(b)) => a == b,
            _ => a.eq_ignore_ascii_case(&b),
        },
        _ => false,
    }
}

/// The kind of a setting, as the import report names it. None for what isn't about looks:
/// links, tooltips, header icons, filters, what a slicer or a table does.
fn kind_of(
    entry: &Value,
    at: At,
    ours: &str,
    object: &str,
    name: &str,
    v: &Value,
) -> Option<&'static str> {
    // A colour or a text worked out from the data.
    let by_rule = name == "fillRule"
        || name == "dataBars"
        || v.pointer("/solid/color/expr").is_some_and(by_rule);
    if at == At::Container {
        return match object {
            "background" | "border" | "dropShadow" if by_rule => Some("Conditional formatting"),
            "background" => Some(VISUAL_BACKGROUND),
            "border" => Some("Visual border"),
            "title" => Some("Title"),
            "subTitle" | "divider" => Some("Subtitle and divider"),
            "dropShadow" => Some("Shadow"),
            "padding" | "spacing" => Some("Padding and spacing"),
            _ => None,
        };
    }
    let not_looks = match object {
        "general" => !matches!(
            name,
            "outlineColor" | "outlineWeight" | "shapeType" | "outlineStyle"
        ),
        "selection" | "sync" | "syncGroup" | "pagination" => true,
        "data" => name != "mode",
        _ => false,
    };
    if not_looks {
        return None;
    }
    let state = state_of(entry)
        .is_some_and(|id| matches!(id, "hover" | "pressed" | "selected" | "disabled"));
    Some(match ours {
        "textbox" => "Text box text",
        "image" => "Images",
        "shape" | "actionButton" | "pageNavigator" | "slicer" if state => {
            "Hover and pressed styles"
        }
        "shape" | "actionButton" | "pageNavigator" => "Shape and button style",
        "slicer" => "Slicer style",
        _ if by_rule => "Conditional formatting",
        "card" | "multiRowCard" | "kpi" => "Card style",
        "table" | "matrix" if object == "columnWidth" => "Table column widths",
        "table" | "matrix" => "Table and matrix style",
        _ => match object {
            "categoryAxis" | "valueAxis" | "y1Axis" | "y2Axis" => "Axes",
            "labels" | "categoryLabels" | "labelDensity" | "percentBarLabel" => "Data labels",
            "legend" => "Legend",
            "dataPoint" | "sentimentColors" | "fill" | "target" | "colorBorder"
            | "colorByCategory" => "Series and point colors",
            "lineStyles" | "shapes" | "markers" | "bubbles" | "fillPoint" => "Lines and markers",
            "trend" | "referenceLine" | "forecast" | "error" | "anomalyDetection"
            | "symmetryShading" | "ratioLine" => "Analytics lines",
            o if o.ends_with("Line") => "Analytics lines",
            "plotArea" | "layout" => "Plot area and small multiples",
            o if o.starts_with("smallMultiples") => "Plot area and small multiples",
            _ => "Other chart settings",
        },
    })
}
