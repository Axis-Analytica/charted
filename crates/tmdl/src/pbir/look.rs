//! How a Power BI report looks where nothing is said: its custom theme, the base theme
//! under it, and Power BI's own defaults of that time. Theme colours are worked out here.
use super::*;

/// Power BI's defaults changed twice. The base theme's name tells which hold.
#[derive(Clone, Copy, PartialEq, Default)]
enum Era {
    /// Before 2019 (and reports that name no base theme): the old palette, no axis titles.
    #[default]
    Old,
    /// From 2019: today's palette, axis titles on.
    Recent,
    /// Fluent 2 (2026): borders with round corners, no axis titles.
    Fluent,
}

/// Published by Microsoft: powerbi-visuals-utils-testutils, src/mocks/mockIColorPalette.ts.
const OLD_COLORS: &[&str] = &[
    "#01B8AA", "#374649", "#FD625E", "#F2C80F", "#5F6B6D", "#8AD4EB", "#FE9666", "#A66999",
    "#3599B8", "#DFBFBF",
];
/// In the base theme of every report saved as a project, such as microsoft/finops-toolkit's
/// (BaseThemes/CY24SU10.json).
const COLORS: &[&str] = &[
    "#118DFF", "#12239E", "#E66C37", "#6B007B", "#E044A7", "#744EC2", "#D9B300", "#D64550",
    "#197278", "#1AAB40",
];

impl Era {
    fn of(name: Option<&str>) -> Era {
        let Some(name) = name else { return Era::Old };
        if name.starts_with("Fluent") {
            return Era::Fluent;
        }
        match name
            .strip_prefix("CY")
            .and_then(|n| n.get(..2))
            .and_then(|y| y.parse::<u32>().ok())
        {
            Some(y) if y < 19 => Era::Old,
            _ => Era::Recent,
        }
    }

    /// The colours of its base themes that a report's own theme needn't have.
    fn color(self, name: &str) -> Option<&'static str> {
        let fluent = self == Era::Fluent;
        Some(match name {
            "minimum" if fluent => "#FCE4D6",
            "center" if fluent => "#FAFAFA",
            "maximum" if fluent => "#D4EDFC",
            "backgroundLight" if fluent => "#C8C6C4",
            "minimum" => "#DEEFFF",
            "center" => "#D9B300",
            "maximum" => "#118DFF",
            "backgroundLight" => "#F3F2F1",
            _ => return None,
        })
    }

    fn theme(self) -> Value {
        let (name, colors, ink) = match self {
            Era::Old => ("Power BI (before 2019)", OLD_COLORS, "#333333"),
            Era::Recent => ("Power BI", COLORS, "#252423"),
            Era::Fluent => ("Power BI (Fluent 2)", COLORS, "#242424"),
        };
        json!({ "name": name, "dataColors": colors, "background": "#FFFFFF", "foreground": ink, "tableAccent": colors[0] })
    }
}

#[derive(Default)]
pub(super) struct Look {
    custom: Option<ReportTheme>,
    /// The base theme's file, when the report has it.
    base: Value,
    /// Its name.
    name: Option<String>,
    era: Era,
}

/// The name of a base theme, which becomes part of a path.
pub(super) fn theme_name(s: &str) -> Option<String> {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (!s.is_empty() && s.len() <= 60 && s.bytes().all(ok)).then(|| s.to_string())
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`: the only colours taken from a file.
pub(super) fn hex(s: &str) -> Option<&str> {
    let h = s.strip_prefix('#')?;
    (matches!(h.len(), 3 | 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit())).then_some(s)
}

impl Look {
    /// `config` holds the report's `themeCollection` (or, before there was one, `theme`).
    pub(super) fn new(
        config: &Value,
        packages: Option<&Value>,
        files: &BTreeMap<String, String>,
    ) -> Look {
        let collection = config.get("themeCollection");
        let custom = parts::custom_theme(collection, packages, files).or_else(|| {
            let name = config.get("theme")?.as_str()?;
            // Before theme collections, one key named the file, a registered one or one
            // of Power BI's own.
            parts::theme_file(name, false, packages, files)
                .or_else(|| parts::theme_file(name, true, packages, files))
        });
        let name = collection
            .and_then(|c| c.pointer("/baseTheme/name"))
            .and_then(Value::as_str)
            .or_else(|| config.get("baseTheme")?.as_str())
            .map(str::to_string)
            .or_else(|| parts::base_theme_name(packages));
        let base = name
            .as_deref()
            .and_then(|n| parts::theme_file(n, true, packages, files))
            .map(|t| t.json);
        Look {
            custom,
            base: base.unwrap_or_default(),
            era: Era::of(name.as_deref()),
            name: name.as_deref().and_then(theme_name),
        }
    }

    /// The base theme the report names.
    pub(super) fn base_theme(&self) -> Option<String> {
        self.name.clone()
    }

    /// The theme the report comes in with: its custom one, else the base theme it names,
    /// else Power BI's own colours of that time.
    pub(super) fn report_theme(&self) -> ReportTheme {
        let base = || match colors_of(&self.base).is_empty() {
            false => self.base.clone(),
            true => self.era.theme(),
        };
        let mut out = self.custom.clone().unwrap_or_else(|| {
            let json = base();
            let name = json.get("name").and_then(Value::as_str);
            ReportTheme {
                name: name.unwrap_or("Power BI").to_string(),
                json,
            }
        });
        // A theme without colours of its own changes only styles: the colours are the
        // base theme's.
        if colors_of(&out.json).is_empty()
            && let Some(json) = out.json.as_object_mut()
        {
            let base = base();
            for k in ["dataColors", "background", "foreground", "tableAccent"] {
                if let Some(v) = base.get(k)
                    && !json.contains_key(k)
                {
                    json.insert(k.into(), v.clone());
                }
            }
        }
        // A visual's background is the page's colour in Power BI unless a theme says
        // otherwise; charted's own is a shade of it.
        let background = self
            .style("*", "background", "color")
            .and_then(|c| self.color(c))
            .or_else(|| self.named("background"));
        if let (Some(json), Some(c)) = (out.json.as_object_mut(), background) {
            let mut at = json.entry("visualStyles").or_insert_with(|| json!({}));
            for k in ["*", "*"] {
                let Some(o) = at.as_object_mut() else {
                    return out;
                };
                at = o.entry(k).or_insert_with(|| json!({}));
            }
            if let Some(o) = at.as_object_mut() {
                let list = o.entry("background").or_insert_with(|| json!([{}]));
                if let Some(first) = list.get_mut(0).and_then(Value::as_object_mut) {
                    first.insert("color".into(), json!({ "solid": { "color": c } }));
                }
            }
        }
        out
    }

    fn themes(&self) -> impl Iterator<Item = &Value> {
        self.custom
            .iter()
            .map(|t| &t.json)
            .chain(std::iter::once(&self.base))
    }

    /// What the themes say of a visual type's property.
    pub(super) fn style(&self, pbi_type: &str, object: &str, property: &str) -> Option<&Value> {
        self.themes().find_map(|t| {
            let styles = t.get("visualStyles")?;
            [pbi_type, "*"].iter().find_map(|ty| {
                // A list has an entry for each state, or one for all.
                let list = styles.get(*ty)?.get("*")?.get(object)?.as_array()?;
                list.iter()
                    .filter(|e| e.get("$id").is_none_or(|id| id == "default"))
                    .find_map(|e| e.get(property))
            })
        })
    }

    /// What the themes say of a page's background or wallpaper (`outspace`).
    pub(super) fn page_style(&self, object: &str, property: &str) -> Option<&Value> {
        self.themes().find_map(|t| {
            t.pointer("/visualStyles/page/*")?
                .get(object)?
                .get(0)?
                .get(property)
        })
    }

    /// How transparent a page's background is where the page doesn't say.
    pub(super) fn page_transparency(&self) -> f64 {
        self.page_style("background", "transparency")
            .and_then(Value::as_f64)
            .unwrap_or(match self.era {
                Era::Old => 0.0,
                Era::Recent => 100.0,
                Era::Fluent => 14.0,
            })
            .clamp(0.0, 100.0)
    }

    /// The colour charted gives a page of this theme.
    pub(super) fn page_color(&self) -> Option<String> {
        self.named("background")
    }

    /// Whether Power BI writes an axis' title where the visual doesn't say.
    pub(super) fn axis_title(&self, pbi_type: &str, object: &str) -> bool {
        self.style(pbi_type, object, "showAxisTitle")
            .and_then(Value::as_bool)
            .unwrap_or(self.era == Era::Recent)
    }

    /// Whether visuals have a background where nothing is said: the base themes turn it on
    /// since 2019.
    pub(super) fn background(&self, pbi_type: &str) -> bool {
        self.style(pbi_type, "background", "show")
            .and_then(Value::as_bool)
            .unwrap_or(self.era != Era::Old)
    }

    /// Whether Power BI draws a border where the visual doesn't say. `data` is false for
    /// text boxes, pictures, buttons, shapes and slicers.
    pub(super) fn border(&self, pbi_type: &str, data: bool) -> bool {
        self.style(pbi_type, "border", "show")
            .and_then(Value::as_bool)
            .unwrap_or(self.era == Era::Fluent && data)
    }

    /// That border's colour and corners.
    pub(super) fn border_style(&self, pbi_type: &str) -> (Option<String>, Option<f64>) {
        let fluent = self.era == Era::Fluent;
        (
            self.style(pbi_type, "border", "color")
                .and_then(|c| self.color(c))
                .or(fluent.then(|| "#E6E6E6".to_string())),
            self.style(pbi_type, "border", "radius")
                .and_then(Value::as_f64)
                .or(fluent.then_some(8.0))
                .map(|r| r.clamp(0.0, 100.0)),
        )
    }

    /// One of a theme's named colours (`foreground`, `backgroundLight`).
    fn named(&self, name: &str) -> Option<String> {
        if name.len() > 40 {
            return None;
        }
        // The ends of a scale have other names in a theme's file.
        let name = match name {
            "minColor" => "minimum",
            "midColor" => "center",
            "maxColor" => "maximum",
            n => n,
        };
        let own = self
            .themes()
            .find_map(|t| hex(t.get(name)?.as_str()?).map(str::to_string));
        own.or_else(|| hex(self.era.theme().get(name)?.as_str()?).map(str::to_string))
            .or_else(|| self.era.color(name).map(str::to_string))
    }

    /// The data colours a visual's colour can point to.
    fn data_color(&self, i: usize) -> Option<String> {
        self.themes()
            .map(colors_of)
            .find(|c| !c.is_empty())
            .unwrap_or_else(|| colors_of(&self.era.theme()))
            .get(i)
            .cloned()
    }

    /// The one place a colour in a file is read: a literal, or a colour of the theme
    /// (0 its background, 1 its foreground, then its data colours) with how much lighter
    /// or darker, worked out here because charted's settings hold no theme references.
    pub(super) fn color(&self, v: &Value) -> Option<String> {
        if let Some(s) = v.as_str() {
            return hex(s).map(str::to_string).or_else(|| self.named(s));
        }
        if let Some(c) = v.pointer("/solid/color") {
            // Once: a file could nest these without end.
            return match c.pointer("/solid") {
                Some(_) => None,
                None => self.color(c),
            };
        }
        let e = v.get("expr")?;
        if let Some(t) = e.get("ThemeDataColor") {
            let percent = t.get("Percent").and_then(Value::as_f64).unwrap_or(0.0);
            let c = match t.get("ColorId")?.as_u64()? {
                0 => self.named("background")?,
                1 => self.named("foreground")?,
                n => self.data_color(usize::try_from(n).ok()? - 2)?,
            };
            return Some(shade(&c, percent));
        }
        // A colour, or the theme's word for one: what Desktop writes until someone picks
        // another (`minColor` for the bars of numbers below zero).
        let text = literal_text(e)??;
        let text = text.trim().trim_matches('\'');
        hex(text).map(str::to_string).or_else(|| self.named(text))
    }
}

fn colors_of(theme: &Value) -> Vec<String> {
    theme
        .get("dataColors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| hex(c.as_str()?).map(str::to_string))
        .collect()
}

/// A colour that much of the way to white (above 0) or black (below).
fn shade(color: &str, percent: f64) -> String {
    let h = &color[1..];
    let full = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect()
    } else {
        h.to_string()
    };
    if percent == 0.0 || !percent.is_finite() {
        return color.to_string();
    }
    let p = percent.clamp(-1.0, 1.0);
    let to = if p > 0.0 { 255.0 } else { 0.0 };
    let mut out = String::from("#");
    for i in 0..3 {
        let c = u8::from_str_radix(&full[i * 2..i * 2 + 2], 16).unwrap_or(0) as f64;
        let c = (c + (to - c) * p.abs()).round() as u8;
        out.push_str(&format!("{c:02X}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(custom: Value, base: &str) -> Look {
        Look {
            custom: custom.is_object().then(|| ReportTheme {
                name: "T".into(),
                json: custom,
            }),
            base: Value::Null,
            name: None,
            era: Era::of(Some(base)),
        }
    }

    fn theme_color(id: u64, percent: f64) -> Value {
        json!({ "solid": { "color": { "expr": { "ThemeDataColor": { "ColorId": id, "Percent": percent } } } } })
    }

    #[test]
    fn theme_colors_become_literals() {
        let l = look(
            json!({ "dataColors": ["#336699", "#abc"], "background": "#101010" }),
            "CY19SU06",
        );
        assert_eq!(l.color(&theme_color(2, 0.0)).as_deref(), Some("#336699"));
        assert_eq!(l.color(&theme_color(2, 0.5)).as_deref(), Some("#99B3CC"));
        assert_eq!(l.color(&theme_color(2, -0.5)).as_deref(), Some("#1A334D"));
        assert_eq!(l.color(&theme_color(3, 1.0)).as_deref(), Some("#FFFFFF"));
        assert_eq!(l.color(&theme_color(0, 0.0)).as_deref(), Some("#101010"));
        // The theme says no foreground: Power BI's own.
        assert_eq!(l.color(&theme_color(1, 0.0)).as_deref(), Some("#252423"));
        assert_eq!(l.color(&theme_color(99, 0.0)), None);
        assert_eq!(l.color(&theme_color(u64::MAX, 0.0)), None);
    }

    #[test]
    fn only_hex_is_a_color() {
        let l = look(Value::Null, "CY19SU06");
        let lit =
            |s: &str| json!({ "solid": { "color": { "expr": { "Literal": { "Value": s } } } } });
        assert_eq!(l.color(&lit("'#A66999'")).as_deref(), Some("#A66999"));
        for bad in [
            "'red;background:url(//evil)'",
            "'#12'",
            "'url(#a)'",
            "'#ééé'",
            "null",
            "",
        ] {
            assert_eq!(l.color(&lit(bad)), None, "{bad}");
        }
        assert_eq!(
            l.color(&json!({ "solid": { "color": { "solid": {} } } })),
            None
        );
    }

    #[test]
    fn defaults_follow_the_base_theme() {
        for (name, axis, border) in [
            ("CY17SU12", false, false),
            ("CY19SU06", true, false),
            ("CY26SU05", true, false),
            ("Fluent2-CY26SU08", false, true),
        ] {
            let l = look(Value::Null, name);
            assert_eq!(l.axis_title("lineChart", "valueAxis"), axis, "{name}");
            assert_eq!(l.border("lineChart", true), border, "{name}");
            assert!(!l.border("textbox", false));
        }
        assert_eq!(
            look(Value::Null, "CY18SU07").data_color(0).as_deref(),
            Some("#01B8AA")
        );
    }
}
