//! What charted draws where nothing is set. charted and Power BI have defaults of their
//! own, so a file that says only what was set looks different in Power BI: other text
//! sizes, no gridlines, axis titles where there were none. An export says what charted
//! draws: sizes and switches on each visual, colours in the report's theme, so that another
//! theme can still be picked in Power BI.
//!
//! Only for visuals made in charted. Those of an imported report are drawn by Power BI's
//! defaults in the file they came from, and go back as they came.
use super::format::Objects;
use super::look::hex;
use super::*;
use crate::catalog;

/// Whether charted made a page or visual. Its ids are UUIDs, and an import keeps the
/// names Power BI gives, which never are.
pub(super) fn made_here(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// The theme a report is drawn with: its own, else the app's (the first of charted's own
/// themes when that isn't known), with the fonts of a theme that has nothing else.
pub(super) fn shown_theme(own: Option<&ReportTheme>, app: Option<&ReportTheme>) -> ReportTheme {
    let follows = |t: &&ReportTheme| t.json.get("followDesktop") == Some(&json!(true));
    if let Some(t) = own.filter(|t| !follows(t)) {
        return t.clone();
    }
    let mut out = app.cloned().unwrap_or_else(|| {
        let json = catalog::catalog().themes[0].clone();
        let name = json.get("name").and_then(Value::as_str);
        ReportTheme {
            name: name.unwrap_or("charted").into(),
            json,
        }
    });
    if let (Some(o), Some(own)) = (
        out.json.as_object_mut(),
        own.and_then(|t| t.json.as_object()),
    ) {
        for (k, v) in own.iter().filter(|(k, _)| *k != "followDesktop") {
            o.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    out
}

/// The colours charted works out from a theme (`themeTokens` in `themes.ts`).
pub(super) struct Colors {
    pub page: String,
    /// What a visual is drawn on.
    pub card: String,
    pub line: String,
    pub ink: String,
    pub accent: String,
    /// The accent, faint: what a shape is filled with.
    pub soft: String,
    /// Text that stands back: the labels of an axis.
    pub muted: String,
    pub dark: bool,
}

impl Colors {
    pub(super) fn of(theme: &ReportTheme) -> Colors {
        let get = |k: &str| {
            let c = theme.json.get(k).and_then(Value::as_str).and_then(hex)?;
            rgb(c).map(|_| c.to_string())
        };
        let page = get("background").unwrap_or_else(|| "#ffffff".into());
        let dark = rgb(&page).is_some_and(|c| luminance(c) <= 0.5);
        let ink = get("foreground")
            .unwrap_or_else(|| if dark { "#f0efec" } else { "#252423" }.to_string());
        let first = theme.json.pointer("/dataColors/0").and_then(Value::as_str);
        let accent = get("tableAccent")
            .or_else(|| first.and_then(hex).map(str::to_string))
            .unwrap_or_else(|| "#118DFF".into());
        Colors {
            card: get("backgroundLight")
                .unwrap_or_else(|| mix(&page, &ink, if dark { 0.05 } else { 0.0 })),
            line: get("backgroundNeutral")
                .unwrap_or_else(|| mix(&page, &ink, if dark { 0.16 } else { 0.14 })),
            muted: get("foregroundNeutralSecondary").unwrap_or_else(|| mix(&ink, &page, 0.36)),
            soft: mix(&page, &accent, if dark { 0.16 } else { 0.14 }),
            page,
            ink,
            accent,
            dark,
        }
    }
}

fn rgb(hex: &str) -> Option<[f64; 3]> {
    let h = hex.strip_prefix('#')?;
    let one = |i: usize, n: usize| {
        let s = h.get(i * n..i * n + n)?;
        let s = if n == 1 { s.repeat(2) } else { s.to_string() };
        u8::from_str_radix(&s, 16)
            .ok()
            .map(|c| f64::from(c) / 255.0)
    };
    let n = if h.len() < 6 { 1 } else { 2 };
    Some([one(0, n)?, one(1, n)?, one(2, n)?])
}

fn linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// As `themes.ts` has it, which decides what is a dark theme.
fn luminance([r, g, b]: [f64; 3]) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Some of the way from one colour to another, in Oklab (`mix` in `color.ts`).
pub(super) fn mix(a: &str, b: &str, t: f64) -> String {
    let (Some(x), Some(y)) = (rgb(a), rgb(b)) else {
        return a.to_string();
    };
    let (x, y) = (oklab(x), oklab(y));
    let at = |i: usize| x[i] + (y[i] - x[i]) * t;
    let (l, m, s) = (
        at(0) + 0.3963377774 * at(1) + 0.2158037573 * at(2),
        at(0) - 0.1055613458 * at(1) - 0.0638541728 * at(2),
        at(0) - 0.0894841775 * at(1) - 1.291485548 * at(2),
    );
    let (l, m, s) = (l.powi(3), m.powi(3), s.powi(3));
    let out = [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ];
    let mut hex = String::from("#");
    for c in out {
        let c = if c <= 0.0031308 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        hex.push_str(&format!(
            "{:02x}",
            (c.clamp(0.0, 1.0) * 255.0).round() as u8
        ));
    }
    hex
}

fn oklab(c: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = c.map(linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}

/// Says a property of a theme's styles where it isn't said, at a visual type, a style and an
/// object.
fn say_in(json: &mut Value, at: [&str; 3], name: &str, v: Value) {
    let mut o = json;
    for k in ["visualStyles", at[0], at[1]] {
        if !o[k].is_object() {
            o[k] = json!({});
        }
        o = &mut o[k];
    }
    let list = &mut o[at[2]];
    if !list.is_array() || list.as_array().is_some_and(Vec::is_empty) {
        *list = json!([{}]);
    }
    if let Some(first) = list[0].as_object_mut() {
        first.entry(name).or_insert(v);
    }
}

/// The theme's file with the colours charted works out from it, where the theme doesn't
/// say them itself.
pub(super) fn themed(theme: &ReportTheme) -> Value {
    let c = Colors::of(theme);
    let mut json = theme.json.clone();
    let fill = |c: &str| json!({ "solid": { "color": c } });
    // What the base theme says, charted draws otherwise and a report's own theme has to say
    // against it. Its text classes have colours of their own, so with `foreground` alone the
    // titles of a dark report are near black.
    let face = json.pointer("/textClasses/label/fontFace").cloned();
    let face = face.unwrap_or(json!("Segoe UI"));
    for class in ["callout", "title", "header", "label"] {
        if !json["textClasses"].is_object() {
            json["textClasses"] = json!({});
        }
        let of = &mut json["textClasses"][class];
        if !of.is_object() {
            *of = json!({});
        }
        if let Some(of) = of.as_object_mut() {
            of.entry("color").or_insert(json!(c.ink));
            of.entry("fontFace").or_insert(face.clone());
        }
    }
    if let Some(top) = json.as_object_mut() {
        for (name, color) in [
            ("foreground", &c.ink),
            ("foregroundNeutralSecondary", &c.muted),
            ("background", &c.page),
            ("backgroundLight", &c.card),
            ("backgroundNeutral", &c.line),
            ("tableAccent", &c.accent),
        ] {
            top.entry(name).or_insert(json!(color));
        }
    }
    let mut say = |at: [&str; 3], name: &str, v: Value| say_in(&mut json, at, name, v);
    say(["*", "*", "background"], "color", fill(&c.card));
    say(["*", "*", "border"], "color", fill(&c.line));
    say(["*", "*", "title"], "titleWrap", json!(false));
    for axis in ["categoryAxis", "valueAxis"] {
        say(["*", "*", axis], "gridlineColor", fill(&c.line));
        say(["*", "*", axis], "labelColor", fill(&c.muted));
    }
    say(["*", "*", "legend"], "labelColor", fill(&c.muted));
    // charted has no name before a legend, no lines between small charts, and no frame round
    // the values of a card.
    say(["*", "*", "legend"], "showTitle", json!(false));
    say(
        ["*", "*", "smallMultiplesLayout"],
        "gridLineShow",
        json!(false),
    );
    say(["multiRowCard", "*", "card"], "outlineStyle", json!(0));
    say(["page", "*", "outspace"], "color", fill(&c.page));
    // A page says neither in Power BI unless told, and is white.
    say(["page", "*", "background"], "color", fill(&c.page));
    say(["page", "*", "background"], "transparency", json!(0));
    for table in ["tableEx", "pivotTable"] {
        for name in ["backColorPrimary", "backColorSecondary"] {
            say([table, "*", "values"], name, fill(&c.card));
        }
        // Beside colours of its own for the rows, Power BI doesn't take the text's from the
        // theme: every other row was dark on dark in a dark report.
        for name in ["fontColorPrimary", "fontColorSecondary"] {
            say([table, "*", "values"], name, fill(&c.ink));
        }
    }
    say(["pivotTable", "*", "rowHeaders"], "fontColor", fill(&c.ink));
    if c.dark {
        // The filter pane is white in Power BI unless told, beside a dark page too. The
        // places are those of `SoftDark`, a dark theme of Power BI's own.
        let look = [
            ("backgroundColor", &c.card),
            ("foregroundColor", &c.ink),
            ("borderColor", &c.line),
            ("inputBoxColor", &c.line),
        ];
        for (name, color) in look {
            say(["page", "*", "outspacePane"], name, fill(color));
        }
        // The bar over a visual, and the values of a slicer.
        for (name, color) in [
            ("background", &c.card),
            ("foreground", &c.ink),
            ("border", &c.line),
        ] {
            say(["*", "*", "visualHeader"], name, fill(color));
        }
        say(["slicer", "*", "items"], "fontColor", fill(&c.ink));
        say(["slicer", "*", "items"], "background", fill(&c.card));
        say(["slicer", "*", "header"], "fontColor", fill(&c.ink));
        let page = &mut json["visualStyles"]["page"]["*"];
        if page.get("filterCard").is_none() {
            let card = |state: &str| {
                let mut out = json!({ "$id": state });
                for (name, color) in look {
                    out[name] = fill(color);
                }
                out
            };
            page["filterCard"] = json!([card("Applied"), card("Available")]);
        }
    }
    json
}

/// Settings that are alike in both when nothing is said, as (object, setting).
const ALIKE: &[(&str, &str)] = &[
    ("title", "italic"),
    ("title", "align"),
    ("title", "subtitleShow"),
    ("background", "transparency"),
    ("background", "radius"),
    ("hover", "transparency"),
    ("pressed", "transparency"),
    ("button", "transparency"),
    ("button", "borderTransparency"),
    ("shape", "transparency"),
    ("shape", "outlineTransparency"),
    // 0 is charted's own rounding, by the shape's size.
    ("shape", "radius"),
];

/// A visual's settings with what charted draws where nothing is set, for [`format::write`].
/// `styles` is the theme's file: what it says for all visuals, Power BI reads there.
pub(super) fn objects(v: &Visual, theme: &ReportTheme) -> Objects {
    let mut out = v.objects.clone();
    let has = |out: &Objects, o: &str, p: &str| out.get(o).is_some_and(|x| x.get(p).is_some());
    let is =
        |out: &Objects, o: &str, p: &str, v: Value| out.get(o).and_then(|x| x.get(p)) == Some(&v);
    let ty = v.visual_type.as_str();
    let here = made_here(&v.id);
    if let Some(def) = catalog::visual(ty).filter(|_| here) {
        for o in &def.objects {
            // The two are one switch in Power BI: what is said of one goes for both.
            let one_switch = o.name == "totals" && ty == "matrix";
            let said = |p: &str| has(&v.objects, "totals", p);
            for p in &o.props {
                let empty = p.default.is_null() || p.default == json!("");
                let other = one_switch
                    && match p.name.as_str() {
                        "rows" => said("subtotals"),
                        "subtotals" => said("rows"),
                        _ => false,
                    };
                if empty
                    || other
                    || has(&out, &o.name, &p.name)
                    || ALIKE.contains(&(o.name.as_str(), p.name.as_str()))
                    || (o.name == "smallMultiples" && !v.roles.contains_key("smallMultiples"))
                    || format::styled(ty, (&o.name, &p.name), &theme.json)
                {
                    continue;
                }
                format::set(&mut out, (&o.name, &p.name), p.default.clone());
            }
        }
    }
    let colors = Colors::of(theme);
    let fill = |out: &mut Objects, o: &str, p: &str, c: &str| {
        let empty = out.get(o).and_then(|x| x.get(p)).and_then(Value::as_str);
        if here && empty.is_none_or(str::is_empty) {
            format::set(out, (o, p), json!(c));
        }
    };
    match ty {
        "shape" => {
            fill(&mut out, "shape", "fill", &colors.soft);
            fill(&mut out, "shape", "outline", &colors.accent);
        }
        "actionButton" => {
            let image = out.get("button").and_then(|b| b.get("image"));
            if image.and_then(Value::as_str).is_none_or(str::is_empty) {
                fill(&mut out, "button", "fill", &colors.card);
            }
            fill(&mut out, "button", "color", &colors.ink);
            fill(&mut out, "button", "borderColor", &colors.line);
            if is(&out, "button", "rounded", json!(false)) {
                format::set(&mut out, ("button", "radius"), json!(0));
            }
        }
        "pieChart" | "donutChart" if is(&out, "dataLabels", "content", json!("none")) => {
            format::set(&mut out, ("dataLabels", "show"), json!(false));
        }
        "table" | "matrix" => {
            if is(&out, "grid", "banded", json!(true)) {
                fill(
                    &mut out,
                    "cells",
                    "altBackground",
                    &mix(&colors.card, &colors.ink, 0.04),
                );
            }
            // Parts without a size have that of the values, which isn't so in Power BI.
            let size = out.get("grid").and_then(|g| g.get("fontSize")).cloned();
            for o in [
                "headers",
                "rowHeaders",
                "totals",
                "subtotals",
                "columnTotals",
            ] {
                let zero = out.get(o).and_then(|x| x.get("fontSize"));
                let zero = zero.and_then(Value::as_f64) == Some(0.0);
                if let Some(s) = size.clone().filter(|_| zero) {
                    format::set(&mut out, (o, "fontSize"), s);
                }
            }
        }
        _ => {}
    }
    out
}
