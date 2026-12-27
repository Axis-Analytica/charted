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
    let card = card_of(&json, &c);
    let mut say = |at: [&str; 3], name: &str, v: Value| say_in(&mut json, at, name, v);
    say(["*", "*", "background"], "color", fill(&c.card));
    say(["*", "*", "border"], "color", fill(&c.line));
    say(["*", "*", "border"], "radius", json!(RADIUS));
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
    // On a visual's own background, as most are; `format::write` says it on the others.
    for (table, part) in [("tableEx", "total"), ("pivotTable", "rowHeaders")] {
        for name in ["backColorPrimary", "backColorSecondary"] {
            say([table, "*", "values"], name, fill(&card));
        }
        for part in ["columnHeaders", part] {
            say([table, "*", part], "backColor", fill(&card));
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

/// How round charted draws a visual's corners (`--radius-visual`), until told by how much.
const RADIUS: u32 = 12;

/// What a theme says of all visuals of a type, in Power BI's terms.
fn says<'a>(theme: &'a Value, ty: &str, object: &str, name: &str) -> Option<&'a Value> {
    let styles = theme.get("visualStyles")?;
    [power_bi_type(ty), "*"].iter().find_map(|t| {
        let list = styles.get(*t)?.get("*")?.get(object)?.as_array()?;
        list.iter().find_map(|e| e.get(name))
    })
}

/// The colour of a visual's own background when it says none.
fn card_of(theme: &Value, c: &Colors) -> String {
    let own = says(theme, "*", "background", "color");
    let own = own.and_then(|v| v.pointer("/solid/color").unwrap_or(v).as_str());
    own.and_then(hex).unwrap_or(&c.card).to_string()
}

/// How far Power BI keeps a visual's content from its sides for its border: the line, and for
/// round corners about where the curve ends (5 pixels for 12, 2 for 4, measured). It is there
/// beside the visual's padding.
pub(super) fn inset(v: &Visual, theme: &ReportTheme) -> f64 {
    let background = |name: &str| v.objects.get("background").and_then(|b| b.get(name));
    let of_theme = |name: &str| says(&theme.json, &v.visual_type, "border", name);
    let shown = background("border").or_else(|| of_theme("show"));
    if shown == Some(&json!(false)) {
        return 0.0;
    }
    let own = background("radius").and_then(Value::as_f64);
    let own = own.filter(|r| *r > 0.0);
    let radius = own.or_else(|| of_theme("radius")?.as_f64());
    (1.0 + 0.3 * radius.unwrap_or(f64::from(RADIUS))).ceil()
}

/// Whether the rows of a table fit in its visual only without the padding above and below
/// them: a round border takes from the height too. `out` is what [`objects`] gave, and `rows`
/// how many there are (one, when that isn't known).
pub(super) fn tight(v: &Visual, theme: &ReportTheme, out: &Objects, rows: Option<usize>) -> bool {
    let border = inset(v, theme);
    if !made_here(&v.id) || border <= 1.0 {
        return false;
    }
    let get = |o: &str, p: &str| out.get(o).and_then(|x| x.get(p));
    let default = |o: &str, p: &str| Some(&catalog::visual(&v.visual_type)?.prop(o, p)?.default);
    let size = |o: &str, p: &str| get(o, p).or_else(|| default(o, p)).and_then(Value::as_f64);
    let line = |o: &str, p: &str| size(o, p).filter(|n| *n > 0.0).map(|n| n * LINE);
    let on = |o: &str, p: &str| get(o, p) == Some(&json!(true));
    let text = line("grid", "fontSize").unwrap_or(16.0);
    let pad = 2.0 * size("grid", "rowPadding").unwrap_or(0.0);
    let row = text + pad + 1.0;
    let mut need = line("headers", "fontSize").unwrap_or(text) + pad + 9.0;
    need += row * rows.unwrap_or(1).max(1) as f64;
    if on("totals", "show") || on("totals", "rows") {
        need += line("totals", "fontSize").unwrap_or(text) + pad + 1.0;
    }
    if on("title", "show") {
        need += line("title", "fontSize").unwrap_or(16.0) + 2.0;
    }
    if on("title", "subtitleShow") {
        need += line("title", "subtitleFontSize").unwrap_or(16.0) + 2.0;
    }
    let room = v.position.height - 2.0 * border;
    // Worked out to within a pixel or two.
    need > room - 2.0 * PADDING - 2.0 && need <= room
}

/// The height of a line of text, by its size (Segoe UI).
const LINE: f64 = 1.33;
/// The padding of a visual, where nothing is said.
const PADDING: f64 = 5.0;

/// What is behind the cells of a table.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Ground {
    /// The background every visual has in this theme.
    Card,
    /// The page, in the theme's colour.
    Page,
    Other(String),
}

/// Whether a column of a table or a matrix has a width: it doesn't fill its visual then.
pub(super) fn sized(v: &Visual) -> bool {
    let columns = v.objects.get("columnFormats").and_then(Value::as_object);
    let mut columns = columns.into_iter().flat_map(|c| c.values());
    columns.any(|c| c.get("width").and_then(Value::as_f64).is_some())
}

/// What is drawn behind a visual's content: its own background, what it lies on (a shape, or
/// another visual with a background), or the page. A picture is taken for the page.
pub(super) fn ground(v: &Visual, page: &Page, theme: &ReportTheme) -> Ground {
    let c = Colors::of(theme);
    let setting = |v: &Visual, o: &str, p: &str| {
        let own = v.objects.get(o).and_then(|x| x.get(p)).cloned();
        let of_theme = || says(&theme.json, &v.visual_type, o, p).cloned();
        let default = || Some(catalog::visual(&v.visual_type)?.prop(o, p)?.default.clone());
        own.or_else(of_theme).or_else(default)
    };
    let on = |v: &Visual, o: &str, p: &str| setting(v, o, p) == Some(json!(true));
    // What a visual is filled with, and how much of it shows.
    let fill = |v: &Visual| -> Option<(Ground, f64)> {
        let (o, name, show, none) = match v.visual_type.as_str() {
            "shape" => ("shape", "fill", "fillShow", Ground::Other(c.soft.clone())),
            _ => ("background", "color", "show", Ground::Card),
        };
        let own = v.objects.get(o).and_then(|x| x.get(name));
        let color = own.and_then(Value::as_str).and_then(hex);
        let clear = setting(v, o, "transparency").and_then(|t| t.as_f64());
        let seen = 1.0 - clear.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
        let color = color.map_or(none, |c| Ground::Other(c.to_string()));
        (on(v, o, show) && seen > 0.0).then_some((color, seen))
    };
    let mut layers = Vec::new();
    layers.extend(fill(v));
    let at = page.visuals.iter().position(|x| x.id == v.id).unwrap_or(0);
    let holds = |x: &Visual| {
        let (a, b) = (&x.position, &v.position);
        a.x <= b.x + 1.0
            && a.y <= b.y + 1.0
            && a.x + a.width >= b.x + b.width - 1.0
            && a.y + a.height >= b.y + b.height - 1.0
    };
    let mut under: Vec<(i32, usize, &Visual)> = (page.visuals.iter().enumerate())
        .map(|(i, x)| (x.position.z, i, x))
        .filter(|(z, i, x)| (*z, *i) < (v.position.z, at) && !x.hidden && holds(x))
        .collect();
    under.sort_by_key(|(z, i, _)| std::cmp::Reverse((*z, *i)));
    layers.extend(under.into_iter().filter_map(|(_, _, x)| fill(x)));
    for b in [&page.settings.background, &page.settings.wallpaper] {
        let color = b.as_ref().and_then(|b| hex(b.color.as_deref()?));
        let clear = b.as_ref().and_then(|b| b.transparency);
        let seen = 1.0 - clear.map_or(0.0, f64::from).clamp(0.0, 100.0) / 100.0;
        layers.extend(color.map(|c| (Ground::Other(c.to_string()), seen)));
    }
    layers.push((Ground::Page, 1.0));
    let last = layers.iter().position(|(_, seen)| *seen >= 1.0);
    layers.truncate(last.map_or(layers.len(), |i| i + 1));
    let card = card_of(&theme.json, &c);
    let mut out = layers.pop().map_or(Ground::Page, |(g, _)| g);
    for (top, seen) in layers.into_iter().rev() {
        out = Ground::Other(over(
            &color_of(&top, &c, &card),
            &color_of(&out, &c, &card),
            seen,
        ));
    }
    out
}

fn color_of(g: &Ground, c: &Colors, card: &str) -> String {
    match g {
        Ground::Card => card.to_string(),
        Ground::Page => c.page.clone(),
        Ground::Other(x) => x.clone(),
    }
}

/// A colour seen through another, `seen` of which is there.
fn over(top: &str, under: &str, seen: f64) -> String {
    let (Some(a), Some(b)) = (rgb(top), rgb(under)) else {
        return top.to_string();
    };
    let mut hex = String::from("#");
    for (a, b) in a.iter().zip(b) {
        let c = a * seen + b * (1.0 - seen);
        hex.push_str(&format!("{:02x}", (c * 255.0).round() as u8));
    }
    hex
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
/// `theme` is the report's: what its file says for all visuals, Power BI reads there. `shown` is
/// what the data says.
pub(super) fn objects(
    v: &Visual,
    page: &Page,
    theme: &ReportTheme,
    shown: Option<&Shown>,
) -> Objects {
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
    if here {
        if is(&out, "background", "radius", json!(0)) {
            // charted's own rounding, which the theme says.
            format::unset(&mut out, ("background", "radius"));
        }
        if let Some(shown) = shown {
            seen::numbers(ty, &mut out, shown);
            let own = out.get("smallMultiples").and_then(|m| m.get("columns"));
            if let (Some(n), Some(c)) = (shown.panels, own.and_then(Value::as_f64)) {
                let columns = seen::grid(n, c).0;
                format::set(&mut out, ("smallMultiples", "columns"), json!(columns));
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
            // Every other row is as the others are, unless said.
            for (one, other) in [("color", "altColor"), ("background", "altBackground")] {
                let own = out.get("cells").and_then(|x| x.get(one)).cloned();
                if let Some(c) = own.as_ref().and_then(Value::as_str) {
                    fill(&mut out, "cells", other, c);
                }
            }
            if is(&out, "grid", "banded", json!(true)) {
                let card = card_of(&theme.json, &colors);
                let under = color_of(&ground(v, page, theme), &colors, &card);
                let band = mix(&under, &colors.ink, 0.04);
                fill(&mut out, "cells", "altBackground", &band);
            }
            let own = v.objects.get("grid").and_then(|g| g.get("columnWidth"));
            if here && own.is_none() && is(&out, "grid", "columns", json!("auto")) {
                // For columns of one width, which these aren't.
                format::unset(&mut out, ("grid", "columnWidth"));
            }
            if here && sized(v) && is(&out, "grid", "columns", json!("auto")) {
                // It fills its visual only while no column has a width.
                format::unset(&mut out, ("grid", "columns"));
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
