//! Formatting between Power BI's objects and charted's settings: every mapped property in
//! both directions and from both of Power BI's formats, what Power BI draws unsaid,
//! pictures, changes made in Power BI to charted's own export, what the import report
//! says of the rest, and files that mean harm.
use std::collections::BTreeMap;

use charted_model::*;
use charted_tmdl::read::{SkipCode, Skipped};
use serde_json::{Value, json};

type Files = BTreeMap<String, String>;

fn lit(v: &str) -> Value {
    json!({ "expr": { "Literal": { "Value": v } } })
}

fn color(v: &str) -> Value {
    json!({ "solid": { "color": lit(&format!("'{v}'")) } })
}

fn theme_color(id: u64, percent: f64) -> Value {
    json!({ "solid": { "color": { "expr": { "ThemeDataColor": { "ColorId": id, "Percent": percent } } } } })
}

/// An object with one entry.
fn props(p: Value) -> Value {
    json!([{ "properties": p }])
}

/// One property of one object.
fn one(object: &str, name: &str, v: Value) -> Value {
    json!({ object: [{ "properties": { name: v } }] })
}

/// What a report is read from: its visuals as (type, objects, container objects), the
/// theme collection, and its resources as (package, name, path, text).
#[derive(Default)]
struct Given {
    visuals: Vec<(&'static str, Value, Value)>,
    themes: Value,
    /// The page's own objects.
    page: Value,
    resources: Vec<(&'static str, &'static str, &'static str, String)>,
}

fn visuals(v: Vec<(&'static str, Value, Value)>) -> Given {
    Given {
        visuals: v,
        themes: json!({ "baseTheme": { "name": "CY19SU06" } }),
        ..Default::default()
    }
}

impl Given {
    fn files(&self) -> Files {
        let path =
            |(package, _, path, _): &(_, _, _, String)| format!("StaticResources/{package}/{path}");
        self.resources
            .iter()
            .map(|r| (path(r), r.3.clone()))
            .collect()
    }

    fn packages(&self) -> Value {
        let items: Vec<Value> = self
            .resources
            .iter()
            .map(|(p, name, path, _)| json!({ "name": p, "type": p, "items": [{ "name": name, "path": path, "type": "Image" }] }))
            .collect();
        json!(items)
    }

    fn pbir(&self) -> (Report, Vec<Skipped>) {
        let mut files = self.files();
        files.insert(
            "definition/report.json".into(),
            json!({ "themeCollection": self.themes, "resourcePackages": self.packages() })
                .to_string(),
        );
        files.insert(
            "definition/pages/p/page.json".into(),
            json!({ "objects": self.page }).to_string(),
        );
        for (i, (ty, objects, container)) in self.visuals.iter().enumerate() {
            files.insert(
                format!("definition/pages/p/visuals/v{i}/visual.json"),
                json!({
                    "name": format!("v{i}"), "position": { "z": i, "width": 100, "height": 100 },
                    "visual": { "visualType": ty, "objects": objects, "visualContainerObjects": container },
                })
                .to_string(),
            );
        }
        let mut skipped = Vec::new();
        let r = charted_tmdl::pbir::read_pbir(&Model::default(), &files, &mut skipped);
        (r.unwrap(), skipped)
    }

    fn legacy(&self) -> (Report, Vec<Skipped>) {
        let visuals: Vec<Value> = self.visuals.iter().enumerate().map(|(i, (ty, objects, container))| {
            let config = json!({
                "name": format!("v{i}"),
                "layouts": [{ "id": 0, "position": { "x": 0, "y": 0, "z": i, "width": 100, "height": 100 } }],
                "singleVisual": { "visualType": ty, "objects": objects, "vcObjects": container },
            });
            json!({ "config": config.to_string() })
        }).collect();
        // Numbers for the kinds of resources, as that format has them.
        let packages: Vec<Value> = self
            .packages()
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let mut p = p.clone();
                p["type"] = json!(if p["type"] == "SharedResources" { 2 } else { 1 });
                json!({ "resourcePackage": p })
            })
            .collect();
        let report = json!({
            "config": json!({ "themeCollection": self.themes }).to_string(),
            "resourcePackages": packages,
            "sections": [{ "name": "p", "visualContainers": visuals, "config": json!({ "objects": self.page }).to_string() }],
        });
        let mut skipped = Vec::new();
        let r = charted_tmdl::pbir::read_legacy(
            &Model::default(),
            &report.to_string(),
            &self.files(),
            &mut skipped,
        );
        (r.unwrap(), skipped)
    }

    /// The visuals' objects, the same from both formats.
    fn read(&self) -> (Vec<Value>, Vec<Skipped>) {
        let objects = |r: &Report| -> Vec<Value> {
            let v = r.pages[0].visuals.iter();
            v.map(|v| Value::Object(v.objects.clone())).collect()
        };
        let ((a, sa), (b, sb)) = (self.pbir(), self.legacy());
        assert_eq!(objects(&a), objects(&b));
        assert_eq!(a.theme, b.theme);
        assert_eq!(
            a.pages[0].settings.background,
            b.pages[0].settings.background
        );
        assert_eq!(a.pages[0].settings.wallpaper, b.pages[0].settings.wallpaper);
        let lines = |s: &[Skipped]| -> Vec<(String, String)> {
            let pages = |t: &str| t.replace("p: ", "");
            s.iter()
                .map(|s| (pages(&s.name), s.reason.clone()))
                .collect()
        };
        assert_eq!(lines(&sa), lines(&sb));
        (objects(&a), sa)
    }
}

/// The one visual's objects.
fn read_one(ty: &'static str, objects: Value, container: Value) -> Value {
    visuals(vec![(ty, objects, container)]).read().0.remove(0)
}

fn formatting(skipped: &[Skipped]) -> Vec<(&str, &str)> {
    skipped
        .iter()
        .filter(|s| s.code == SkipCode::Formatting)
        .map(|s| (s.name.as_str(), s.reason.as_str()))
        .collect()
}

fn model(ty: &str, objects: Value) -> Model {
    let mut m = Model::default();
    m.report.pages = vec![Page {
        id: "p".into(),
        settings: PageSettings::named("One"),
        visuals: vec![Visual {
            id: "v".into(),
            visual_type: ty.into(),
            position: Position {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
                z: 0,
            },
            roles: Default::default(),
            filters: vec![],
            sort: None,
            objects: serde_json::from_value(objects).unwrap(),
            selection: None,
            drill: vec![],
            hidden: false,
        }],
    }];
    m
}

const VISUAL: &str = "definition/pages/p/visuals/v/visual.json";

/// charted's export of one visual, with the visual changed by `edit` as someone would in
/// Power BI, and read back.
fn exported(ty: &str, objects: Value, edit: impl FnOnce(&mut Value)) -> (Value, Value) {
    let mut files: Files = charted_tmdl::pbir::report_files(&model(ty, objects))
        .into_iter()
        .collect();
    let mut v: Value = serde_json::from_str(&files[VISUAL]).unwrap();
    edit(&mut v);
    files.insert(VISUAL.into(), v.to_string());
    let mut skipped = Vec::new();
    let r = charted_tmdl::pbir::read_pbir(&Model::default(), &files, &mut skipped).unwrap();
    let back = Value::Object(r.pages[0].visuals[0].objects.clone());
    (v["visual"].clone(), back)
}

fn without_annotations(v: &mut Value) {
    v["annotations"] = json!([]);
}

/// A mapped property: the visual's type (`page` for a page), whether the property is the
/// container's, Power BI's object, property and value, and charted's.
struct Mapped(
    &'static str,
    bool,
    [&'static str; 2],
    Value,
    [&'static str; 2],
    Value,
);

/// One of the visual's own objects ...
fn own(
    ty: &'static str,
    theirs: [&'static str; 2],
    a: Value,
    ours: [&'static str; 2],
    b: Value,
) -> Mapped {
    Mapped(ty, false, theirs, a, ours, b)
}

/// ... and one of its container's.
fn boxed(
    ty: &'static str,
    theirs: [&'static str; 2],
    a: Value,
    ours: [&'static str; 2],
    b: Value,
) -> Mapped {
    Mapped(ty, true, theirs, a, ours, b)
}

/// Every mapped property.
fn mapped() -> Vec<Mapped> {
    let on = || lit("true");
    vec![
        boxed(
            "lineChart",
            ["title", "show"],
            lit("false"),
            ["title", "show"],
            json!(false),
        ),
        boxed(
            "lineChart",
            ["title", "text"],
            lit("'It''s up'"),
            ["title", "text"],
            json!("It's up"),
        ),
        boxed(
            "lineChart",
            ["title", "fontSize"],
            lit("12D"),
            ["title", "fontSize"],
            json!(16.0),
        ),
        boxed(
            "lineChart",
            ["title", "fontFamily"],
            lit("'Georgia'"),
            ["title", "fontFamily"],
            json!("Georgia"),
        ),
        boxed(
            "lineChart",
            ["title", "fontColor"],
            color("#A66999"),
            ["title", "color"],
            json!("#A66999"),
        ),
        boxed(
            "lineChart",
            ["title", "bold"],
            lit("false"),
            ["title", "bold"],
            json!(false),
        ),
        boxed(
            "lineChart",
            ["title", "italic"],
            on(),
            ["title", "italic"],
            json!(true),
        ),
        boxed(
            "lineChart",
            ["title", "alignment"],
            lit("'center'"),
            ["title", "align"],
            json!("center"),
        ),
        boxed(
            "lineChart",
            ["title", "background"],
            color("#EEEEEE"),
            ["title", "background"],
            json!("#EEEEEE"),
        ),
        boxed(
            "table",
            ["background", "show"],
            lit("false"),
            ["background", "show"],
            json!(false),
        ),
        boxed(
            "table",
            ["background", "color"],
            color("#123456"),
            ["background", "color"],
            json!("#123456"),
        ),
        boxed(
            "table",
            ["background", "transparency"],
            lit("61D"),
            ["background", "transparency"],
            json!(61.0),
        ),
        boxed(
            "table",
            ["border", "show"],
            on(),
            ["background", "border"],
            json!(true),
        ),
        boxed(
            "table",
            ["border", "color"],
            color("#ABCDEF"),
            ["background", "borderColor"],
            json!("#ABCDEF"),
        ),
        boxed(
            "table",
            ["border", "radius"],
            lit("10D"),
            ["background", "radius"],
            json!(10.0),
        ),
        own(
            "lineChart",
            ["categoryAxis", "showAxisTitle"],
            lit("false"),
            ["categoryAxis", "title"],
            json!(false),
        ),
        own(
            "lineChart",
            ["valueAxis", "showAxisTitle"],
            on(),
            ["valueAxis", "title"],
            json!(true),
        ),
        own(
            "slicer",
            ["header", "show"],
            lit("false"),
            ["header", "show"],
            json!(false),
        ),
        own(
            "slicer",
            ["header", "text"],
            lit("'City'"),
            ["header", "text"],
            json!("City"),
        ),
        own(
            "slicer",
            ["header", "fontFamily"],
            lit("'Arial'"),
            ["header", "fontFamily"],
            json!("Arial"),
        ),
        own(
            "slicer",
            ["header", "textSize"],
            lit("9D"),
            ["header", "fontSize"],
            json!(12.0),
        ),
        own(
            "actionButton",
            ["icon", "shapeType"],
            lit("'information'"),
            ["button", "kind"],
            json!("information"),
        ),
        own(
            "actionButton",
            ["text", "text"],
            lit("'Go'"),
            ["button", "text"],
            json!("Go"),
        ),
        own(
            "image",
            ["imageScaling", "imageScalingType"],
            lit("'Fill'"),
            ["image", "fit"],
            json!("cover"),
        ),
        own(
            "actionButton",
            ["icon", "lineColor"],
            color("#112233"),
            ["button", "iconColor"],
            json!("#112233"),
        ),
        own(
            "actionButton",
            ["text", "fontColor"],
            color("#223344"),
            ["button", "color"],
            json!("#223344"),
        ),
        own(
            "actionButton",
            ["text", "fontSize"],
            lit("12D"),
            ["button", "fontSize"],
            json!(16.0),
        ),
        own(
            "actionButton",
            ["text", "fontFamily"],
            lit("'Georgia'"),
            ["button", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "actionButton",
            ["text", "bold"],
            on(),
            ["button", "bold"],
            json!(true),
        ),
        own(
            "actionButton",
            ["text", "horizontalAlignment"],
            lit("'left'"),
            ["button", "align"],
            json!("left"),
        ),
        own(
            "actionButton",
            ["text", "verticalAlignment"],
            lit("'top'"),
            ["button", "valign"],
            json!("top"),
        ),
        own(
            "actionButton",
            ["fill", "show"],
            lit("false"),
            ["button", "fillShow"],
            json!(false),
        ),
        own(
            "actionButton",
            ["fill", "fillColor"],
            color("#334455"),
            ["button", "fill"],
            json!("#334455"),
        ),
        own(
            "actionButton",
            ["fill", "transparency"],
            lit("30D"),
            ["button", "transparency"],
            json!(30.0),
        ),
        own(
            "actionButton",
            ["outline", "show"],
            lit("false"),
            ["button", "border"],
            json!(false),
        ),
        own(
            "actionButton",
            ["outline", "lineColor"],
            color("#445566"),
            ["button", "borderColor"],
            json!("#445566"),
        ),
        own(
            "actionButton",
            ["outline", "weight"],
            lit("2D"),
            ["button", "borderWidth"],
            json!(2.0),
        ),
        own(
            "actionButton",
            ["outline", "transparency"],
            lit("40D"),
            ["button", "borderTransparency"],
            json!(40.0),
        ),
        own(
            "actionButton",
            ["shape", "roundEdge"],
            lit("30L"),
            ["button", "radius"],
            json!(30),
        ),
        own(
            "shape",
            ["shape", "tileShape"],
            lit("'oval'"),
            ["shape", "kind"],
            json!("ellipse"),
        ),
        own(
            "shape",
            ["fill", "show"],
            lit("false"),
            ["shape", "fillShow"],
            json!(false),
        ),
        own(
            "shape",
            ["fill", "fillColor"],
            color("#334455"),
            ["shape", "fill"],
            json!("#334455"),
        ),
        own(
            "shape",
            ["fill", "transparency"],
            lit("30D"),
            ["shape", "transparency"],
            json!(30.0),
        ),
        own(
            "shape",
            ["outline", "show"],
            lit("false"),
            ["shape", "outlineShow"],
            json!(false),
        ),
        own(
            "shape",
            ["outline", "lineColor"],
            color("#445566"),
            ["shape", "outline"],
            json!("#445566"),
        ),
        own(
            "shape",
            ["outline", "weight"],
            lit("2D"),
            ["shape", "weight"],
            json!(2.0),
        ),
        own(
            "shape",
            ["outline", "transparency"],
            lit("40D"),
            ["shape", "outlineTransparency"],
            json!(40.0),
        ),
        own(
            "shape",
            ["shape", "roundEdge"],
            lit("6L"),
            ["shape", "radius"],
            json!(6),
        ),
        own(
            "areaChart",
            ["dataPoint", "transparency"],
            lit("85D"),
            ["area", "transparency"],
            json!(85.0),
        ),
        own(
            "columnChart",
            ["dataPoint", "fill"],
            color("#334455"),
            ["colors", "fill"],
            json!("#334455"),
        ),
        own(
            "gauge",
            ["dataPoint", "target"],
            color("#334455"),
            ["colors", "target"],
            json!("#334455"),
        ),
        own(
            "waterfallChart",
            ["sentimentColors", "increaseFill"],
            color("#334455"),
            ["sentimentColors", "increase"],
            json!("#334455"),
        ),
        own(
            "waterfallChart",
            ["sentimentColors", "decreaseFill"],
            color("#334455"),
            ["sentimentColors", "decrease"],
            json!("#334455"),
        ),
        own(
            "waterfallChart",
            ["sentimentColors", "totalFill"],
            color("#334455"),
            ["sentimentColors", "total"],
            json!("#334455"),
        ),
        own(
            "card",
            ["labels", "color"],
            color("#445566"),
            ["callout", "color"],
            json!("#445566"),
        ),
        own(
            "card",
            ["labels", "fontSize"],
            lit("15D"),
            ["callout", "fontSize"],
            json!(20.0),
        ),
        own(
            "card",
            ["labels", "fontFamily"],
            lit("'Georgia'"),
            ["callout", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "card",
            ["categoryLabels", "color"],
            color("#445566"),
            ["label", "color"],
            json!("#445566"),
        ),
        own(
            "card",
            ["categoryLabels", "fontSize"],
            lit("15D"),
            ["label", "fontSize"],
            json!(20.0),
        ),
        own(
            "card",
            ["categoryLabels", "fontFamily"],
            lit("'Georgia'"),
            ["label", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "card",
            ["categoryLabels", "show"],
            lit("false"),
            ["label", "show"],
            json!(false),
        ),
        own(
            "multiRowCard",
            ["dataLabels", "color"],
            color("#445566"),
            ["callout", "color"],
            json!("#445566"),
        ),
        own(
            "multiRowCard",
            ["dataLabels", "fontSize"],
            lit("15D"),
            ["callout", "fontSize"],
            json!(20.0),
        ),
        own(
            "multiRowCard",
            ["dataLabels", "fontFamily"],
            lit("'Georgia'"),
            ["callout", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "multiRowCard",
            ["categoryLabels", "color"],
            color("#445566"),
            ["label", "color"],
            json!("#445566"),
        ),
        own(
            "multiRowCard",
            ["categoryLabels", "fontSize"],
            lit("15D"),
            ["label", "fontSize"],
            json!(20.0),
        ),
        own(
            "multiRowCard",
            ["categoryLabels", "fontFamily"],
            lit("'Georgia'"),
            ["label", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "multiRowCard",
            ["categoryLabels", "show"],
            lit("false"),
            ["label", "show"],
            json!(false),
        ),
        own(
            "card",
            ["labels", "labelDisplayUnits"],
            lit("1000D"),
            ["callout", "displayUnits"],
            json!("K"),
        ),
        own(
            "card",
            ["labels", "labelPrecision"],
            lit("1L"),
            ["callout", "decimals"],
            json!("1"),
        ),
        own(
            "multiRowCard",
            ["card", "barShow"],
            lit("false"),
            ["layout", "accent"],
            json!(false),
        ),
        own(
            "table",
            ["values", "fontSize"],
            lit("9D"),
            ["grid", "fontSize"],
            json!(12.0),
        ),
        own(
            "table",
            ["grid", "gridHorizontal"],
            lit("false"),
            ["grid", "rowLines"],
            json!(false),
        ),
        own(
            "table",
            ["grid", "gridVertical"],
            on(),
            ["grid", "columnLines"],
            json!(true),
        ),
        own(
            "table",
            ["grid", "gridHorizontalColor"],
            color("#112233"),
            ["grid", "rowLineColor"],
            json!("#112233"),
        ),
        own(
            "table",
            ["grid", "gridVerticalColor"],
            color("#112233"),
            ["grid", "columnLineColor"],
            json!("#112233"),
        ),
        own(
            "table",
            ["grid", "outlineColor"],
            color("#112233"),
            ["grid", "outlineColor"],
            json!("#112233"),
        ),
        own(
            "table",
            ["grid", "gridHorizontalWeight"],
            lit("3D"),
            ["grid", "rowLineWidth"],
            json!(3.0),
        ),
        own(
            "table",
            ["grid", "gridVerticalWeight"],
            lit("3D"),
            ["grid", "columnLineWidth"],
            json!(3.0),
        ),
        own(
            "table",
            ["grid", "outlineWeight"],
            lit("3D"),
            ["grid", "outlineWidth"],
            json!(3.0),
        ),
        own(
            "table",
            ["grid", "rowPadding"],
            lit("3D"),
            ["grid", "rowPadding"],
            json!(3.0),
        ),
        own(
            "table",
            ["values", "fontColorPrimary"],
            color("#112233"),
            ["cells", "color"],
            json!("#112233"),
        ),
        own(
            "table",
            ["values", "backColorPrimary"],
            color("#112233"),
            ["cells", "background"],
            json!("#112233"),
        ),
        own(
            "table",
            ["values", "fontColorSecondary"],
            color("#112233"),
            ["cells", "altColor"],
            json!("#112233"),
        ),
        own(
            "table",
            ["values", "backColorSecondary"],
            color("#112233"),
            ["cells", "altBackground"],
            json!("#112233"),
        ),
        own(
            "table",
            ["values", "fontFamily"],
            lit("'Georgia'"),
            ["cells", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "table",
            ["columnHeaders", "fontColor"],
            color("#112233"),
            ["headers", "color"],
            json!("#112233"),
        ),
        own(
            "table",
            ["columnHeaders", "backColor"],
            color("#112233"),
            ["headers", "background"],
            json!("#112233"),
        ),
        own(
            "table",
            ["columnHeaders", "fontSize"],
            lit("9D"),
            ["headers", "fontSize"],
            json!(12.0),
        ),
        own(
            "table",
            ["columnHeaders", "fontFamily"],
            lit("'Georgia'"),
            ["headers", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "table",
            ["columnHeaders", "alignment"],
            lit("'Center'"),
            ["headers", "align"],
            json!("center"),
        ),
        own(
            "table",
            ["columnHeaders", "wordWrap"],
            on(),
            ["headers", "wrap"],
            json!(true),
        ),
        own(
            "matrix",
            ["values", "fontSize"],
            lit("9D"),
            ["grid", "fontSize"],
            json!(12.0),
        ),
        own(
            "matrix",
            ["grid", "gridHorizontal"],
            lit("false"),
            ["grid", "rowLines"],
            json!(false),
        ),
        own(
            "matrix",
            ["grid", "gridVertical"],
            on(),
            ["grid", "columnLines"],
            json!(true),
        ),
        own(
            "matrix",
            ["grid", "gridHorizontalColor"],
            color("#112233"),
            ["grid", "rowLineColor"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["grid", "gridVerticalColor"],
            color("#112233"),
            ["grid", "columnLineColor"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["grid", "outlineColor"],
            color("#112233"),
            ["grid", "outlineColor"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["grid", "gridHorizontalWeight"],
            lit("3D"),
            ["grid", "rowLineWidth"],
            json!(3.0),
        ),
        own(
            "matrix",
            ["grid", "gridVerticalWeight"],
            lit("3D"),
            ["grid", "columnLineWidth"],
            json!(3.0),
        ),
        own(
            "matrix",
            ["grid", "outlineWeight"],
            lit("3D"),
            ["grid", "outlineWidth"],
            json!(3.0),
        ),
        own(
            "matrix",
            ["grid", "rowPadding"],
            lit("3D"),
            ["grid", "rowPadding"],
            json!(3.0),
        ),
        own(
            "matrix",
            ["values", "fontColorPrimary"],
            color("#112233"),
            ["cells", "color"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["values", "backColorPrimary"],
            color("#112233"),
            ["cells", "background"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["values", "fontColorSecondary"],
            color("#112233"),
            ["cells", "altColor"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["values", "backColorSecondary"],
            color("#112233"),
            ["cells", "altBackground"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["values", "fontFamily"],
            lit("'Georgia'"),
            ["cells", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "matrix",
            ["columnHeaders", "fontColor"],
            color("#112233"),
            ["headers", "color"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["columnHeaders", "backColor"],
            color("#112233"),
            ["headers", "background"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["columnHeaders", "fontSize"],
            lit("9D"),
            ["headers", "fontSize"],
            json!(12.0),
        ),
        own(
            "matrix",
            ["columnHeaders", "fontFamily"],
            lit("'Georgia'"),
            ["headers", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "matrix",
            ["columnHeaders", "alignment"],
            lit("'Center'"),
            ["headers", "align"],
            json!("center"),
        ),
        own(
            "matrix",
            ["columnHeaders", "wordWrap"],
            on(),
            ["headers", "wrap"],
            json!(true),
        ),
        own(
            "matrix",
            ["rowHeaders", "fontColor"],
            color("#112233"),
            ["rowHeaders", "color"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["rowHeaders", "backColor"],
            color("#112233"),
            ["rowHeaders", "background"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["rowHeaders", "fontSize"],
            lit("9D"),
            ["rowHeaders", "fontSize"],
            json!(12.0),
        ),
        own(
            "matrix",
            ["rowHeaders", "fontFamily"],
            lit("'Georgia'"),
            ["rowHeaders", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "matrix",
            ["rowHeaders", "alignment"],
            lit("'Center'"),
            ["rowHeaders", "align"],
            json!("center"),
        ),
        own(
            "matrix",
            ["rowHeaders", "wordWrap"],
            on(),
            ["rowHeaders", "wrap"],
            json!(true),
        ),
        own(
            "table",
            ["total", "fontColor"],
            color("#112233"),
            ["totals", "color"],
            json!("#112233"),
        ),
        own(
            "table",
            ["total", "backColor"],
            color("#112233"),
            ["totals", "background"],
            json!("#112233"),
        ),
        own(
            "table",
            ["total", "fontSize"],
            lit("9D"),
            ["totals", "fontSize"],
            json!(12.0),
        ),
        own(
            "matrix",
            ["rowTotal", "fontColor"],
            color("#112233"),
            ["totals", "color"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["rowTotal", "backColor"],
            color("#112233"),
            ["totals", "background"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["rowTotal", "fontSize"],
            lit("9D"),
            ["totals", "fontSize"],
            json!(12.0),
        ),
        own(
            "matrix",
            ["columnTotal", "fontColor"],
            color("#112233"),
            ["columnTotals", "color"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["columnTotal", "backColor"],
            color("#112233"),
            ["columnTotals", "background"],
            json!("#112233"),
        ),
        own(
            "matrix",
            ["columnTotal", "fontSize"],
            lit("9D"),
            ["columnTotals", "fontSize"],
            json!(12.0),
        ),
        own(
            "matrix",
            ["rowHeaders", "steppedLayoutIndentation"],
            lit("26D"),
            ["rowHeaders", "indent"],
            json!(26.0),
        ),
        own(
            "table",
            ["total", "totals"],
            lit("false"),
            ["totals", "show"],
            json!(false),
        ),
        own(
            "matrix",
            ["subTotals", "rowSubtotals"],
            lit("false"),
            ["totals", "rows"],
            json!(false),
        ),
        own(
            "matrix",
            ["subTotals", "rowSubtotals"],
            lit("false"),
            ["totals", "subtotals"],
            json!(false),
        ),
        own(
            "matrix",
            ["subTotals", "columnSubtotals"],
            lit("false"),
            ["totals", "columns"],
            json!(false),
        ),
        own(
            "lineChart",
            ["categoryAxis", "show"],
            lit("false"),
            ["categoryAxis", "show"],
            json!(false),
        ),
        own(
            "lineChart",
            ["categoryAxis", "gridlineShow"],
            lit("false"),
            ["categoryAxis", "gridlines"],
            json!(false),
        ),
        own(
            "lineChart",
            ["categoryAxis", "labelColor"],
            color("#112233"),
            ["categoryAxis", "color"],
            json!("#112233"),
        ),
        own(
            "lineChart",
            ["categoryAxis", "fontSize"],
            lit("9D"),
            ["categoryAxis", "fontSize"],
            json!(12.0),
        ),
        own(
            "lineChart",
            ["categoryAxis", "fontFamily"],
            lit("'Georgia'"),
            ["categoryAxis", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "lineChart",
            ["categoryAxis", "titleText"],
            lit("'It''s'"),
            ["categoryAxis", "titleText"],
            json!("It's"),
        ),
        own(
            "lineChart",
            ["categoryAxis", "titleColor"],
            color("#112233"),
            ["categoryAxis", "titleColor"],
            json!("#112233"),
        ),
        own(
            "lineChart",
            ["categoryAxis", "titleFontSize"],
            lit("9D"),
            ["categoryAxis", "titleFontSize"],
            json!(12.0),
        ),
        own(
            "lineChart",
            ["categoryAxis", "titleFontFamily"],
            lit("'Georgia'"),
            ["categoryAxis", "titleFontFamily"],
            json!("Georgia"),
        ),
        own(
            "lineChart",
            ["categoryAxis", "gridlineColor"],
            color("#112233"),
            ["categoryAxis", "gridlineColor"],
            json!("#112233"),
        ),
        own(
            "lineChart",
            ["categoryAxis", "gridlineThickness"],
            lit("3D"),
            ["categoryAxis", "gridlineWidth"],
            json!(3.0),
        ),
        own(
            "lineChart",
            ["categoryAxis", "gridlineStyle"],
            lit("'dotted'"),
            ["categoryAxis", "gridlineStyle"],
            json!("dotted"),
        ),
        own(
            "barChart",
            ["valueAxis", "show"],
            lit("false"),
            ["valueAxis", "show"],
            json!(false),
        ),
        own(
            "barChart",
            ["valueAxis", "gridlineShow"],
            lit("false"),
            ["valueAxis", "gridlines"],
            json!(false),
        ),
        own(
            "barChart",
            ["valueAxis", "labelColor"],
            color("#112233"),
            ["valueAxis", "color"],
            json!("#112233"),
        ),
        own(
            "barChart",
            ["valueAxis", "fontSize"],
            lit("9D"),
            ["valueAxis", "fontSize"],
            json!(12.0),
        ),
        own(
            "barChart",
            ["valueAxis", "fontFamily"],
            lit("'Georgia'"),
            ["valueAxis", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "barChart",
            ["valueAxis", "titleText"],
            lit("'It''s'"),
            ["valueAxis", "titleText"],
            json!("It's"),
        ),
        own(
            "barChart",
            ["valueAxis", "titleColor"],
            color("#112233"),
            ["valueAxis", "titleColor"],
            json!("#112233"),
        ),
        own(
            "barChart",
            ["valueAxis", "titleFontSize"],
            lit("9D"),
            ["valueAxis", "titleFontSize"],
            json!(12.0),
        ),
        own(
            "barChart",
            ["valueAxis", "titleFontFamily"],
            lit("'Georgia'"),
            ["valueAxis", "titleFontFamily"],
            json!("Georgia"),
        ),
        own(
            "barChart",
            ["valueAxis", "gridlineColor"],
            color("#112233"),
            ["valueAxis", "gridlineColor"],
            json!("#112233"),
        ),
        own(
            "barChart",
            ["valueAxis", "gridlineThickness"],
            lit("3D"),
            ["valueAxis", "gridlineWidth"],
            json!(3.0),
        ),
        own(
            "barChart",
            ["valueAxis", "gridlineStyle"],
            lit("'dotted'"),
            ["valueAxis", "gridlineStyle"],
            json!("dotted"),
        ),
        own(
            "barChart",
            ["valueAxis", "start"],
            lit("-2.5D"),
            ["valueAxis", "min"],
            json!("-2.5"),
        ),
        own(
            "barChart",
            ["valueAxis", "end"],
            lit("-2.5D"),
            ["valueAxis", "max"],
            json!("-2.5"),
        ),
        own(
            "barChart",
            ["valueAxis", "labelDisplayUnits"],
            lit("1000D"),
            ["valueAxis", "displayUnits"],
            json!("K"),
        ),
        own(
            "barChart",
            ["valueAxis", "labelPrecision"],
            lit("2L"),
            ["valueAxis", "decimals"],
            json!("2"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "labelColor"],
            color("#112233"),
            ["categoryAxis", "color"],
            json!("#112233"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "fontSize"],
            lit("9D"),
            ["categoryAxis", "fontSize"],
            json!(12.0),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "fontFamily"],
            lit("'Georgia'"),
            ["categoryAxis", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "titleText"],
            lit("'It''s'"),
            ["categoryAxis", "titleText"],
            json!("It's"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "titleColor"],
            color("#112233"),
            ["categoryAxis", "titleColor"],
            json!("#112233"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "titleFontSize"],
            lit("9D"),
            ["categoryAxis", "titleFontSize"],
            json!(12.0),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "titleFontFamily"],
            lit("'Georgia'"),
            ["categoryAxis", "titleFontFamily"],
            json!("Georgia"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "gridlineColor"],
            color("#112233"),
            ["categoryAxis", "gridlineColor"],
            json!("#112233"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "gridlineThickness"],
            lit("3D"),
            ["categoryAxis", "gridlineWidth"],
            json!(3.0),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "gridlineStyle"],
            lit("'dotted'"),
            ["categoryAxis", "gridlineStyle"],
            json!("dotted"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "start"],
            lit("-2.5D"),
            ["categoryAxis", "min"],
            json!("-2.5"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "end"],
            lit("-2.5D"),
            ["categoryAxis", "max"],
            json!("-2.5"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "labelDisplayUnits"],
            lit("1000D"),
            ["categoryAxis", "displayUnits"],
            json!("K"),
        ),
        own(
            "scatterChart",
            ["categoryAxis", "labelPrecision"],
            lit("2L"),
            ["categoryAxis", "decimals"],
            json!("2"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "labelColor"],
            color("#112233"),
            ["valueAxis", "color"],
            json!("#112233"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "fontSize"],
            lit("9D"),
            ["valueAxis", "fontSize"],
            json!(12.0),
        ),
        own(
            "scatterChart",
            ["valueAxis", "fontFamily"],
            lit("'Georgia'"),
            ["valueAxis", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "titleText"],
            lit("'It''s'"),
            ["valueAxis", "titleText"],
            json!("It's"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "titleColor"],
            color("#112233"),
            ["valueAxis", "titleColor"],
            json!("#112233"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "titleFontSize"],
            lit("9D"),
            ["valueAxis", "titleFontSize"],
            json!(12.0),
        ),
        own(
            "scatterChart",
            ["valueAxis", "titleFontFamily"],
            lit("'Georgia'"),
            ["valueAxis", "titleFontFamily"],
            json!("Georgia"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "gridlineColor"],
            color("#112233"),
            ["valueAxis", "gridlineColor"],
            json!("#112233"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "gridlineThickness"],
            lit("3D"),
            ["valueAxis", "gridlineWidth"],
            json!(3.0),
        ),
        own(
            "scatterChart",
            ["valueAxis", "gridlineStyle"],
            lit("'dotted'"),
            ["valueAxis", "gridlineStyle"],
            json!("dotted"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "start"],
            lit("-2.5D"),
            ["valueAxis", "min"],
            json!("-2.5"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "end"],
            lit("-2.5D"),
            ["valueAxis", "max"],
            json!("-2.5"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "labelDisplayUnits"],
            lit("1000D"),
            ["valueAxis", "displayUnits"],
            json!("K"),
        ),
        own(
            "scatterChart",
            ["valueAxis", "labelPrecision"],
            lit("2L"),
            ["valueAxis", "decimals"],
            json!("2"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secShow"],
            lit("false"),
            ["secondaryAxis", "show"],
            json!(false),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secShowAxisTitle"],
            lit("false"),
            ["secondaryAxis", "title"],
            json!(false),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secStart"],
            lit("-2.5D"),
            ["secondaryAxis", "min"],
            json!("-2.5"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secEnd"],
            lit("-2.5D"),
            ["secondaryAxis", "max"],
            json!("-2.5"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secLabelColor"],
            color("#112233"),
            ["secondaryAxis", "color"],
            json!("#112233"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secFontSize"],
            lit("9D"),
            ["secondaryAxis", "fontSize"],
            json!(12.0),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secFontFamily"],
            lit("'Georgia'"),
            ["secondaryAxis", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secTitleText"],
            lit("'It''s'"),
            ["secondaryAxis", "titleText"],
            json!("It's"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secTitleColor"],
            color("#112233"),
            ["secondaryAxis", "titleColor"],
            json!("#112233"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secTitleFontSize"],
            lit("9D"),
            ["secondaryAxis", "titleFontSize"],
            json!(12.0),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secTitleFontFamily"],
            lit("'Georgia'"),
            ["secondaryAxis", "titleFontFamily"],
            json!("Georgia"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secLabelDisplayUnits"],
            lit("1000D"),
            ["secondaryAxis", "displayUnits"],
            json!("K"),
        ),
        own(
            "lineClusteredColumnComboChart",
            ["valueAxis", "secLabelPrecision"],
            lit("2L"),
            ["secondaryAxis", "decimals"],
            json!("2"),
        ),
        own(
            "donutChart",
            ["legend", "show"],
            lit("false"),
            ["legend", "show"],
            json!(false),
        ),
        own(
            "donutChart",
            ["legend", "position"],
            lit("'BottomCenter'"),
            ["legend", "position"],
            json!("bottomCenter"),
        ),
        own(
            "donutChart",
            ["legend", "fontSize"],
            lit("9D"),
            ["legend", "fontSize"],
            json!(12.0),
        ),
        own(
            "donutChart",
            ["legend", "labelColor"],
            color("#112233"),
            ["legend", "color"],
            json!("#112233"),
        ),
        own(
            "donutChart",
            ["legend", "fontFamily"],
            lit("'Georgia'"),
            ["legend", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "barChart",
            ["labels", "show"],
            lit("false"),
            ["dataLabels", "show"],
            json!(false),
        ),
        own(
            "barChart",
            ["labels", "color"],
            color("#112233"),
            ["dataLabels", "color"],
            json!("#112233"),
        ),
        own(
            "barChart",
            ["labels", "fontSize"],
            lit("9D"),
            ["dataLabels", "fontSize"],
            json!(12.0),
        ),
        own(
            "barChart",
            ["labels", "fontFamily"],
            lit("'Georgia'"),
            ["dataLabels", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "barChart",
            ["labels", "labelDisplayUnits"],
            lit("1000D"),
            ["dataLabels", "displayUnits"],
            json!("K"),
        ),
        own(
            "barChart",
            ["labels", "labelPrecision"],
            lit("2L"),
            ["dataLabels", "decimals"],
            json!("2"),
        ),
        own(
            "barChart",
            ["labels", "labelPosition"],
            lit("'InsideBase'"),
            ["dataLabels", "position"],
            json!("insideBase"),
        ),
        own(
            "pieChart",
            ["labels", "show"],
            lit("false"),
            ["dataLabels", "show"],
            json!(false),
        ),
        own(
            "pieChart",
            ["labels", "color"],
            color("#112233"),
            ["dataLabels", "color"],
            json!("#112233"),
        ),
        own(
            "pieChart",
            ["labels", "fontSize"],
            lit("9D"),
            ["dataLabels", "fontSize"],
            json!(12.0),
        ),
        own(
            "pieChart",
            ["labels", "fontFamily"],
            lit("'Georgia'"),
            ["dataLabels", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "pieChart",
            ["labels", "labelDisplayUnits"],
            lit("1000D"),
            ["dataLabels", "displayUnits"],
            json!("K"),
        ),
        own(
            "pieChart",
            ["labels", "labelPrecision"],
            lit("2L"),
            ["dataLabels", "decimals"],
            json!("2"),
        ),
        own(
            "pieChart",
            ["labels", "labelStyle"],
            lit("'Data'"),
            ["dataLabels", "content"],
            json!("value"),
        ),
        own(
            "pieChart",
            ["labels", "position"],
            lit("'inside'"),
            ["dataLabels", "position"],
            json!("inside"),
        ),
        own(
            "funnel",
            ["labels", "show"],
            lit("false"),
            ["dataLabels", "show"],
            json!(false),
        ),
        own(
            "funnel",
            ["labels", "color"],
            color("#112233"),
            ["dataLabels", "color"],
            json!("#112233"),
        ),
        own(
            "funnel",
            ["labels", "fontSize"],
            lit("9D"),
            ["dataLabels", "fontSize"],
            json!(12.0),
        ),
        own(
            "funnel",
            ["labels", "fontFamily"],
            lit("'Georgia'"),
            ["dataLabels", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "funnel",
            ["percentBarLabel", "show"],
            lit("false"),
            ["dataLabels", "percent"],
            json!(false),
        ),
        own(
            "treemap",
            ["labels", "show"],
            lit("false"),
            ["dataLabels", "values"],
            json!(false),
        ),
        own(
            "treemap",
            ["categoryLabels", "show"],
            lit("false"),
            ["dataLabels", "show"],
            json!(false),
        ),
        own(
            "treemap",
            ["categoryLabels", "color"],
            color("#112233"),
            ["dataLabels", "color"],
            json!("#112233"),
        ),
        own(
            "treemap",
            ["categoryLabels", "fontSize"],
            lit("9D"),
            ["dataLabels", "fontSize"],
            json!(12.0),
        ),
        own(
            "treemap",
            ["categoryLabels", "fontFamily"],
            lit("'Georgia'"),
            ["dataLabels", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "slicer",
            ["data", "mode"],
            lit("'Dropdown'"),
            ["slicer", "style"],
            json!("dropdown"),
        ),
        own(
            "slicer",
            ["header", "fontColor"],
            color("#112233"),
            ["header", "color"],
            json!("#112233"),
        ),
        own(
            "slicer",
            ["header", "background"],
            color("#112233"),
            ["header", "background"],
            json!("#112233"),
        ),
        own(
            "slicer",
            ["items", "fontColor"],
            color("#112233"),
            ["items", "color"],
            json!("#112233"),
        ),
        own(
            "slicer",
            ["items", "background"],
            color("#112233"),
            ["items", "background"],
            json!("#112233"),
        ),
        own(
            "slicer",
            ["items", "textSize"],
            lit("9D"),
            ["items", "fontSize"],
            json!(12.0),
        ),
        own(
            "slicer",
            ["items", "fontFamily"],
            lit("'Georgia'"),
            ["items", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "slicer",
            ["selection", "selectAllCheckboxEnabled"],
            lit("false"),
            ["selection", "selectAll"],
            json!(false),
        ),
        own(
            "slicer",
            ["general", "selfFilterEnabled"],
            lit("false"),
            ["selection", "search"],
            json!(false),
        ),
        boxed(
            "lineChart",
            ["subTitle", "show"],
            lit("false"),
            ["title", "subtitleShow"],
            json!(false),
        ),
        boxed(
            "lineChart",
            ["subTitle", "text"],
            lit("'By month'"),
            ["title", "subtitle"],
            json!("By month"),
        ),
        boxed(
            "lineChart",
            ["subTitle", "fontSize"],
            lit("9D"),
            ["title", "subtitleFontSize"],
            json!(12.0),
        ),
        boxed(
            "lineChart",
            ["subTitle", "fontFamily"],
            lit("'Georgia'"),
            ["title", "subtitleFontFamily"],
            json!("Georgia"),
        ),
        boxed(
            "lineChart",
            ["subTitle", "fontColor"],
            color("#A66999"),
            ["title", "subtitleColor"],
            json!("#A66999"),
        ),
        own(
            "lineChart",
            ["lineStyles", "strokeWidth"],
            lit("4D"),
            ["lines", "width"],
            json!(4.0),
        ),
        own(
            "areaChart",
            ["lineStyles", "showMarker"],
            on(),
            ["lines", "markers"],
            json!(true),
        ),
        own(
            "lineChart",
            ["lineStyles", "lineStyle"],
            lit("'dotted'"),
            ["lines", "style"],
            json!("dotted"),
        ),
        own(
            "lineChart",
            ["lineStyles", "lineChartType"],
            lit("'smooth'"),
            ["lines", "smooth"],
            json!(true),
        ),
        own(
            "lineChart",
            ["lineStyles", "lineChartType"],
            lit("'linear'"),
            ["lines", "smooth"],
            json!(false),
        ),
        own(
            "gauge",
            ["calloutValue", "show"],
            lit("false"),
            ["callout", "show"],
            json!(false),
        ),
        own(
            "gauge",
            ["calloutValue", "color"],
            color("#A66999"),
            ["callout", "color"],
            json!("#A66999"),
        ),
        own(
            "gauge",
            ["calloutValue", "fontFamily"],
            lit("'Georgia'"),
            ["callout", "fontFamily"],
            json!("Georgia"),
        ),
        own(
            "gauge",
            ["calloutValue", "bold"],
            lit("false"),
            ["callout", "bold"],
            json!(false),
        ),
        own(
            "gauge",
            ["calloutValue", "italic"],
            on(),
            ["callout", "italic"],
            json!(true),
        ),
        own(
            "gauge",
            ["calloutValue", "labelDisplayUnits"],
            lit("1000D"),
            ["callout", "displayUnits"],
            json!("K"),
        ),
        own(
            "gauge",
            ["calloutValue", "labelPrecision"],
            lit("2L"),
            ["callout", "decimals"],
            json!("2"),
        ),
        own(
            "gauge",
            ["labels", "color"],
            color("#A66999"),
            ["gaugeAxis", "color"],
            json!("#A66999"),
        ),
        own(
            "gauge",
            ["labels", "fontSize"],
            lit("9D"),
            ["gaugeAxis", "fontSize"],
            json!(12.0),
        ),
        own(
            "multiRowCard",
            ["card", "barColor"],
            color("#A66999"),
            ["layout", "accentColor"],
            json!("#A66999"),
        ),
        own(
            "multiRowCard",
            ["card", "barWeight"],
            lit("6D"),
            ["layout", "accentWidth"],
            json!(6.0),
        ),
        own(
            "matrix",
            ["columnHeaders", "columnAdjustment"],
            lit("'fixedWidth'"),
            ["grid", "columns"],
            json!("fixed"),
        ),
        own(
            "matrix",
            ["columnHeaders", "defaultColumnWidth"],
            lit("150D"),
            ["grid", "columnWidth"],
            json!(150.0),
        ),
        own(
            "matrix",
            ["rowHeaders", "showExpandCollapseButtons"],
            lit("false"),
            ["rowHeaders", "buttons"],
            json!(false),
        ),
        own(
            "matrix",
            ["rowHeaders", "expandCollapseButtonsColor"],
            color("#A66999"),
            ["rowHeaders", "buttonColor"],
            json!("#A66999"),
        ),
        own(
            "matrix",
            ["rowHeaders", "expandCollapseButtonsSize"],
            lit("12D"),
            ["rowHeaders", "buttonSize"],
            json!(16.0),
        ),
        own(
            "slicer",
            ["general", "orientation"],
            lit("1D"),
            ["slicer", "style"],
            json!("tiles"),
        ),
    ]
}

#[test]
fn every_mapped_property_goes_both_ways() {
    for Mapped(ty, container, [object, name], theirs, [our_object, our_name], ours) in mapped() {
        let at = format!("{ty} {object}.{name}");
        // From Power BI, in both of its formats.
        let said = one(object, name, theirs.clone());
        let (own, outer) = match container {
            true => (json!({}), said),
            false => (said, json!({})),
        };
        let got = read_one(ty, own, outer);
        assert_eq!(got[our_object][our_name], ours, "{at}");
        // To Power BI, and back from what it is there alone.
        let (visual, back) = exported(ty, one_of(our_object, our_name, &ours), without_annotations);
        let place = match container {
            true => "visualContainerObjects",
            false => "objects",
        };
        let entries = visual[place][object].as_array().unwrap();
        let said = entries.iter().find_map(|e| e["properties"].get(name));
        assert_eq!(said, Some(&theirs), "{at}");
        assert_eq!(back[our_object][our_name], ours, "{at}");
    }
}

#[test]
fn a_buttons_states_go_both_ways() {
    let state = |id: &str, p: Value| json!({ "properties": p, "selector": { "id": id } });
    let theirs = json!({
        "text": [
            { "properties": { "show": lit("true") } },
            state("default", json!({ "text": lit("'Go'"), "fontColor": color("#111111") })),
            state("hover", json!({ "fontColor": color("#222222") })),
            state("selected", json!({ "fontColor": color("#333333") })),
        ],
        "fill": [
            { "properties": { "show": lit("true") } },
            state("default", json!({ "fillColor": color("#444444"), "transparency": lit("10D") })),
            state("hover", json!({ "fillColor": color("#555555"), "transparency": lit("20D") })),
            state("selected", json!({ "fillColor": color("#666666") })),
            state("disabled", json!({ "fillColor": color("#777777") })),
        ],
    });
    let got = read_one("actionButton", theirs.clone(), json!({}));
    assert_eq!(got["button"]["color"], "#111111");
    assert_eq!(got["button"]["fill"], "#444444");
    assert_eq!(got["button"]["transparency"], 10.0);
    assert_eq!(got["button"]["fillShow"], true);
    let hover = json!({ "color": "#222222", "fill": "#555555", "transparency": 20.0 });
    assert_eq!(got["hover"], hover);
    let pressed = json!({ "color": "#333333", "fill": "#666666" });
    assert_eq!(got["pressed"], pressed);
    // Back, each in the entry of its state, and read from there alone.
    let (visual, back) = exported("actionButton", got.clone(), without_annotations);
    assert_eq!(visual["objects"]["fill"].as_array().unwrap().len(), 4);
    let mut want = got["button"].clone();
    // An export always names the icon.
    want["kind"] = json!("blank");
    assert_eq!(back["button"], want);
    assert_eq!([&back["hover"], &back["pressed"]], [&hover, &pressed]);
    // Only one that has no place in charted is told of.
    let (_, skipped) = visuals(vec![("actionButton", theirs, json!({}))]).read();
    assert_eq!(
        formatting(&skipped),
        [(
            "Hover and pressed styles",
            "1 setting on 1 visual not brought in"
        )]
    );
}

#[test]
fn buttons_and_older_shapes_as_power_bi_draws_them_unsaid() {
    let got = read_one("actionButton", json!({}), json!({}));
    assert_eq!(
        got["button"],
        json!({ "fillShow": false, "border": true, "bold": false })
    );
    // A state's fill can't be seen on a button whose fill is off.
    let off = json!({ "fill": [
        { "properties": { "show": lit("false") } },
        { "properties": { "fillColor": color("#555555") }, "selector": { "id": "hover" } },
    ] });
    assert_eq!(read_one("actionButton", off, json!({})).get("hover"), None);
    let shape = json!({
        "general": props(json!({ "shapeType": lit("'rectangle'") })),
        "line": props(json!({ "lineColor": color("#FFFFFF"), "transparency": lit("100D"), "roundEdge": lit("5D") })),
        "fill": props(json!({ "transparency": lit("100D") })),
    });
    assert_eq!(
        read_one("basicShape", shape, json!({}))["shape"],
        json!({ "kind": "rectangle", "fill": "#E6E6E6", "transparency": 100.0, "outline": "#FFFFFF", "outlineTransparency": 100.0, "radius": 5.0, "weight": 3 })
    );
}

#[test]
fn a_picture_on_a_button_goes_both_ways() {
    let mut g = visuals(vec![(
        "actionButton",
        json!({ "fill": [{ "properties": { "image": page_picture("back.gif", "'Fit'") }, "selector": { "id": "default" } }] }),
        json!({}),
    )]);
    g.resources = vec![("RegisteredResources", "back.gif", "back1.gif", GIF.into())];
    let got = g.read().0.remove(0);
    assert_eq!(got["button"]["image"], GIF);
    assert_eq!(got["button"]["fit"], "contain");
    let (_, back) = exported("actionButton", got.clone(), without_annotations);
    assert_eq!(back["button"]["image"], GIF);
    let (_, back) = exported("actionButton", got, |v| {
        let entries = v["visual"]["objects"]["fill"].as_array_mut().unwrap();
        for e in entries {
            e["properties"].as_object_mut().unwrap().remove("image");
        }
    });
    assert_eq!(back["button"].get("image"), None);
    // One that isn't in the file is told of.
    g.resources.clear();
    let line = ("Images", "1 setting on 1 visual not brought in");
    assert_eq!(formatting(&g.read().1), [line]);
}

/// A chart of `T.V` and `T.W` by `T.C`, or by both columns, with these data points.
fn chart(series: bool, points: Value) -> (Model, Files) {
    let (mut m, mut files) = (Model::default(), Files::new());
    m.tables = vec![
        serde_json::from_value(json!({ "id": "t", "name": "T", "source": "t", "columns": [
        { "id": "c", "name": "C", "kind": { "kind": "data", "sourceColumn": "c" }, "dataType": "String" },
        { "id": "s", "name": "S", "kind": { "kind": "data", "sourceColumn": "s" }, "dataType": "Int64" },
        { "id": "v", "name": "V", "kind": { "kind": "data", "sourceColumn": "v" }, "dataType": "Double" },
        { "id": "w", "name": "W", "kind": { "kind": "data", "sourceColumn": "w" }, "dataType": "Double" },
    ] }))
        .unwrap(),
    ];
    let col = |n: &str| json!({ "Column": { "Expression": { "SourceRef": { "Entity": "T" } }, "Property": n } });
    let by =
        |n: &str| json!({ "projections": [{ "field": col(n), "queryRef": format!("T.{n}") }] });
    let sum = |n: &str| json!({ "field": { "Aggregation": { "Expression": col(n), "Function": 0 } }, "queryRef": format!("Sum(T.{n})") });
    let mut state = json!({ "Category": by("C"), "Y": { "projections": [sum("V"), sum("W")] } });
    if series {
        state["Series"] = by("S");
    }
    files.insert("definition/report.json".into(), "{}".into());
    files.insert(
        "definition/pages/p/page.json".into(),
        json!({ "name": "p", "displayName": "One" }).to_string(),
    );
    files.insert(VISUAL.into(), json!({ "name": "v", "visual": {
        "visualType": "clusteredColumnChart", "query": { "queryState": state }, "objects": { "dataPoint": points },
    } }).to_string());
    (m, files)
}

fn scope(column: &str, v: &str) -> Value {
    json!({ "data": [{ "scopeId": { "Comparison": {
        "ComparisonKind": 0,
        "Left": { "Column": { "Expression": { "SourceRef": { "Entity": "T" } }, "Property": column } },
        "Right": { "Literal": { "Value": v } },
    } } }] })
}

#[test]
fn colors_of_series_and_points_go_both_ways() {
    let fill = |c: &str, s: Value| json!({ "properties": { "fill": color(c) }, "selector": s });
    let sum = json!({ "metadata": "Sum(T.V)" });
    for (series, points, want, left) in [
        (
            false,
            json!([
                fill("#111111", sum.clone()),
                fill("#222222", scope("C", "'It''s'")),
                fill("#333333", scope("S", "1L"))
            ]),
            json!({ "c:t:v|sum": "#111111", "=It's": "#222222" }),
            1,
        ),
        (
            true,
            json!([
                fill("#111111", scope("S", "12L")),
                fill("#222222", scope("C", "'x'")),
                fill("bad", scope("S", "3L")),
                fill("#444444", json!({ "metadata": "T.Gone" }))
            ]),
            json!({ "=12": "#111111" }),
            1,
        ),
    ] {
        let (mut m, files) = chart(series, points);
        let mut skipped = Vec::new();
        let r = charted_tmdl::pbir::read_pbir(&m, &files, &mut skipped).unwrap();
        assert_eq!(r.pages[0].visuals[0].objects["pointColors"], want);
        assert_eq!(formatting(&skipped).len(), left, "{skipped:?}");
        // Back, from Power BI's own objects alone, and changed there.
        m.report = r;
        let mut out: Files = charted_tmdl::pbir::report_files(&m).into_iter().collect();
        let mut v: Value = serde_json::from_str(&out[VISUAL]).unwrap();
        let annotated = v.clone();
        without_annotations(&mut v);
        out.insert(VISUAL.into(), v.to_string());
        let back = charted_tmdl::pbir::read_pbir(&m, &out, &mut Vec::new()).unwrap();
        assert_eq!(back.pages[0].visuals[0].objects["pointColors"], want);
        let mut v = annotated;
        let list = v["visual"]["objects"]["dataPoint"].as_array_mut().unwrap();
        list.retain(|e| e["selector"].get("data").is_none());
        list.push(fill(
            "#ABCDEF",
            if series {
                scope("S", "7L")
            } else {
                sum.clone()
            },
        ));
        list.reverse();
        out.insert(VISUAL.into(), v.to_string());
        let back = charted_tmdl::pbir::read_pbir(&m, &out, &mut Vec::new()).unwrap();
        let key = if series { "=7" } else { "c:t:v|sum" };
        let mut changed = want.clone();
        for k in want
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| k.starts_with('='))
        {
            changed.as_object_mut().unwrap().remove(k);
        }
        changed[key] = json!("#ABCDEF");
        assert_eq!(back.pages[0].visuals[0].objects["pointColors"], changed);
    }
}

#[test]
fn visuals_from_before_2019_have_no_background_of_their_own() {
    let mut g = visuals(vec![
        ("card", json!({}), json!({})),
        ("textbox", json!({}), json!({})),
        ("card", json!({}), one("background", "show", lit("true"))),
    ]);
    let shown = |g: &Given| -> Vec<Value> {
        let all = g.read().0;
        all.iter()
            .map(|o| o["background"]["show"].clone())
            .collect()
    };
    assert_eq!(shown(&g), [json!(null), json!(null), json!(true)]);
    g.themes = json!({ "baseTheme": { "name": "CY18SU07" } });
    assert_eq!(shown(&g), [json!(false), json!(null), json!(true)]);
}

/// A table of `T.C` and the sum of `T.V`.
fn table(objects: Value) -> (Model, Files) {
    let (m, mut files) = chart(false, json!([]));
    let mut v: Value = serde_json::from_str(&files[VISUAL]).unwrap();
    let state = &v["visual"]["query"]["queryState"];
    let of = |p: String| state.pointer(&p).unwrap().clone();
    let all = [
        of("/Category/projections/0".into()),
        of("/Y/projections/0".into()),
    ];
    v["visual"] = json!({ "visualType": "tableEx", "query": { "queryState": { "Values": { "projections": all } } }, "objects": objects });
    files.insert(VISUAL.into(), v.to_string());
    (m, files)
}

/// What a table's objects are read as, and as after an export without annotations, and
/// what the report says was left out.
fn read_table(objects: Value) -> (Value, Value, Vec<Skipped>) {
    let (mut m, files) = table(objects);
    let mut skipped = Vec::new();
    m.report = charted_tmdl::pbir::read_pbir(&m, &files, &mut skipped).unwrap();
    let got = json!(m.report.pages[0].visuals[0].objects);
    let mut out: Files = charted_tmdl::pbir::report_files(&m).into_iter().collect();
    let mut v: Value = serde_json::from_str(&out[VISUAL]).unwrap();
    without_annotations(&mut v);
    out.insert(VISUAL.into(), v.to_string());
    let back = charted_tmdl::pbir::read_pbir(&m, &out, &mut Vec::new()).unwrap();
    (got, json!(back.pages[0].visuals[0].objects), skipped)
}

const SUM: &str = "c:t:v|sum";

fn sum_of(column: &str) -> Value {
    json!({ "Aggregation": { "Expression": { "Column": { "Expression": { "SourceRef": { "Entity": "T" } }, "Property": column } }, "Function": 0 } })
}

/// A colour of the cells of the sum, worked out by `expr`.
fn cells(name: &str, expr: Value) -> Value {
    json!({ "properties": { name: { "solid": { "color": { "expr": expr } } } },
        "selector": { "data": [{ "dataViewWildcard": { "matchingOption": 1 } }], "metadata": "Sum(T.V)" } })
}

fn case(column: &str, tests: &[(u8, &str)], c: &str) -> Value {
    let mut is = tests.iter().map(|(kind, n)| {
        json!({ "Comparison": { "ComparisonKind": kind, "Left": sum_of(column), "Right": { "Literal": { "Value": n } } } })
    });
    let first = is.next().unwrap();
    let condition = match is.next() {
        Some(second) => json!({ "And": { "Left": first, "Right": second } }),
        None => first,
    };
    json!({ "Condition": condition, "Value": { "Literal": { "Value": format!("'{c}'") } } })
}

#[test]
fn a_tables_columns_go_both_ways() {
    let of = |r: &str| json!({ "metadata": r });
    let bars = json!({ "positiveColor": color("#112233"), "negativeColor": color("#445566"), "axisColor": color("#FFFFFF"), "reverseDirection": lit("false"), "hideText": lit("true") });
    let (got, back, skipped) = read_table(json!({
        "columnWidth": [
            { "properties": { "value": lit("120.5D") }, "selector": of("T.C") },
            { "properties": { "value": lit("9999999D") }, "selector": of("Sum(T.V)") },
            { "properties": { "value": lit("50D") }, "selector": of("T.Gone") },
        ],
        "columnFormatting": [{ "properties": {
            "alignment": lit("'Center'"), "labelDisplayUnits": lit("1000D"), "labelPrecision": lit("1L"),
            "fontColor": color("#ABCDEF"), "dataBars": bars,
        }, "selector": of("Sum(T.V)") }],
    }));
    assert_eq!(
        got["columnFormats"],
        json!({
            "c:t:c|": { "width": 120.5 },
            SUM: { "width": 2000.0, "align": "center", "displayUnits": "K", "decimals": "1", "color": "#ABCDEF" },
        })
    );
    let rule = &got["conditionalFormatting"][SUM]["dataBars"];
    assert_eq!(
        [&rule["positive"], &rule["negative"], &rule["barOnly"]],
        [&json!("#112233"), &json!("#445566"), &json!(true)]
    );
    for o in ["columnFormats", "conditionalFormatting"] {
        assert_eq!(back[o], got[o], "{o}");
    }
    assert_eq!(
        formatting(&skipped),
        [(
            "Table column widths",
            "1 setting on 1 visual not brought in"
        )]
    );
}

#[test]
fn conditional_colors_of_cells_go_both_ways() {
    let stop = |c: &str, v: Option<&str>| {
        let mut s = json!({ "color": { "Literal": { "Value": format!("'{c}'") } } });
        if let Some(v) = v {
            s["value"] = json!({ "Literal": { "Value": v } });
        }
        s
    };
    let gradient = json!({ "FillRule": { "Input": sum_of("V"), "FillRule": { "linearGradient3": {
        "min": stop("#111111", None), "mid": stop("#222222", Some("5D")), "max": stop("#333333", Some("10D")),
    } } } });
    let cases = json!({ "Conditional": { "Cases": [
        case("W", &[(2, "0D"), (3, "1D")], "#444444"), case("W", &[(1, "0D"), (4, "1D")], "#555555"),
    ] } });
    let (got, back, skipped) =
        read_table(json!({ "values": [cells("backColor", gradient), cells("fontColor", cases)] }));
    let rules = &got["conditionalFormatting"][SUM];
    let b = &rules["background"];
    assert_eq!(b["mode"], "gradient");
    assert_eq!(b["field"], json!(null));
    assert_eq!(
        [&b["minColor"], &b["midColor"], &b["maxColor"]],
        ["#111111", "#222222", "#333333"]
    );
    assert_eq!(b["min"]["kind"], "lowest");
    assert_eq!(b["mid"], json!({ "kind": "number", "value": 5.0 }));
    let f = &rules["fontColor"];
    assert_eq!(f["field"]["field"]["column"], "w");
    assert_eq!(
        f["rules"][0],
        json!({ "from": 0.0, "to": 1.0, "unit": "number", "color": "#444444" })
    );
    // Above 0, and up to 1 itself.
    assert!(
        f["rules"][1]["from"].as_f64().unwrap() > 0.0
            && f["rules"][1]["to"].as_f64().unwrap() > 1.0
    );
    assert_eq!(back["conditionalFormatting"], got["conditionalFormatting"]);
    assert!(formatting(&skipped).is_empty(), "{skipped:?}");
}

#[test]
fn conditional_colors_charted_cannot_say_are_told_of() {
    let gone =
        json!({ "Measure": { "Expression": { "SourceRef": { "Entity": "T" } }, "Property": "M" } });
    let many: Vec<Value> = (0..60)
        .map(|_| case("V", &[(1, "0D")], "#111111"))
        .collect();
    let mixed = [
        case("V", &[(1, "0D")], "#111111"),
        case("W", &[(1, "0D")], "#111111"),
    ];
    for expr in [
        gone.clone(),
        json!({ "Conditional": { "Cases": [] } }),
        json!({ "Conditional": { "Cases": many } }),
        json!({ "Conditional": { "Cases": mixed } }),
        json!({ "Conditional": { "Cases": [case("V", &[(1, "'x'")], "#111111")] } }),
        json!({ "Conditional": { "Cases": [case("V", &[(1, "0D")], "url(x)")] } }),
        json!({ "Conditional": { "Cases": [case("V", &[(9, "0D")], "#111111")] } }),
        json!({ "FillRule": { "Input": gone, "FillRule": { "linearGradient2": {} } } }),
        json!({ "FillRule": { "Input": sum_of("V"), "FillRule": { "linearGradient2": { "min": 1, "max": [] } } } }),
    ] {
        let (got, _, skipped) = read_table(json!({ "values": [cells("backColor", expr.clone())] }));
        assert_eq!(got.get("conditionalFormatting"), None, "{expr}");
        assert_eq!(
            formatting(&skipped),
            [(
                "Conditional formatting",
                "1 setting on 1 visual not brought in"
            )],
            "{expr}"
        );
    }
}

#[test]
fn hostile_axes_legends_and_slicers_are_bounded() {
    let read = |ty, o| read_one(ty, o, json!({}));
    let one = |o: &str, n: &str, v: &str| json!({ o: [{ "properties": { n: lit(v) } }] });
    let axis = read("lineChart", one("valueAxis", "start", "-1e300D"));
    assert_eq!(axis["valueAxis"]["min"], "-1000000000000000");
    for (o, n, v) in [
        ("valueAxis", "end", "NaND"),
        ("valueAxis", "end", "'x'"),
        ("valueAxis", "gridlineStyle", "'url(x)'"),
        ("legend", "position", "'Middle'"),
        ("labels", "labelPosition", "'constructor'"),
        ("valueAxis", "labelColor", "'red;background:url(//x)'"),
    ] {
        let got = read("lineChart", one(o, n, v));
        let ours = if o == "labels" { "dataLabels" } else { o };
        let odd: Vec<_> = got[ours]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| *k != "title")
            .collect();
        assert!(odd.is_empty(), "{o}.{n}: {odd:?}");
    }
    let title = format!("'{}'", "x".repeat(100_000));
    let got = read("lineChart", one("valueAxis", "titleText", &title));
    assert!(got["valueAxis"]["titleText"].as_str().unwrap().len() < 5_000);
    assert_eq!(
        read("slicer", one("data", "mode", "'Tile'")).get("slicer"),
        None
    );
}

/// Desktop writes the theme's word for a colour until someone picks another, so a table
/// whose data bars nobody touched has two of them.
#[test]
fn a_themes_words_are_colors() {
    let word = |w: &str| json!({ "Literal": { "Value": format!("'{w}'") } });
    let solid = |w: &str| json!({ "solid": { "color": { "expr": word(w) } } });
    let bars = json!({ "positiveColor": color("#112233"), "negativeColor": solid("minColor"), "axisColor": solid("foreground"), "reverseDirection": lit("false"), "hideText": lit("false") });
    let gradient = json!({ "FillRule": { "Input": sum_of("V"), "FillRule": { "linearGradient2": {
        "min": { "color": word("minColor") }, "max": { "color": word("maxColor") },
        "nullColoringStrategy": { "strategy": word("asZero") },
    } } } });
    let (got, back, skipped) = read_table(json!({
        "values": [cells("backColor", gradient)],
        "columnFormatting": [{ "properties": { "dataBars": bars }, "selector": { "metadata": "Sum(T.V)" } }],
    }));
    let rules = &got["conditionalFormatting"][SUM];
    assert_eq!(rules["dataBars"]["negative"], "#DEEFFF");
    assert_eq!(rules["background"]["minColor"], "#DEEFFF");
    assert_eq!(rules["background"]["maxColor"], "#118DFF");
    assert_eq!(back["conditionalFormatting"], got["conditionalFormatting"]);
    assert!(formatting(&skipped).is_empty(), "{skipped:?}");

    // The report's own theme has the last word, under the name a theme's file gives it.
    let fill =
        json!({ "fill": props(json!({ "show": lit("true"), "fillColor": solid("maxColor") })) });
    let mut g = visuals(vec![("shape", fill, json!({}))]);
    g.themes = json!({ "customTheme": { "name": "T.json", "type": "RegisteredResources" } });
    g.resources = vec![(
        "RegisteredResources",
        "T.json",
        "T.json",
        json!({ "name": "T", "maximum": "#ABCDEF" }).to_string(),
    )];
    let (r, _) = g.pbir();
    assert_eq!(r.pages[0].visuals[0].objects["shape"]["fill"], "#ABCDEF");
}

#[test]
fn a_relative_date_picker_is_a_relative_slicer() {
    let mode = |m: &str| json!({ "data": props(json!({ "mode": lit(m) })) });
    for m in ["'Relative'", "'RelativeDatePicker'"] {
        let got = read_one("slicer", mode(m), json!({}));
        assert_eq!(got["slicer"]["style"], "relative", "{m}");
    }
}

#[test]
fn a_slicer_with_ends_is_a_range() {
    let got = read_one(
        "slicer",
        json!({
            "data": props(json!({ "numericStart": lit("25D") })),
            "numericInputStyle": props(json!({ "fontColor": color("#FFFFFF"), "textSize": lit("9D") })),
        }),
        json!({}),
    );
    assert_eq!(got["slicer"]["style"], "between");
    assert_eq!(
        got["items"],
        json!({ "color": "#FFFFFF", "fontSize": 12.0 })
    );
    let list =
        json!({ "data": props(json!({ "mode": lit("'Basic'"), "numericStart": lit("25D") })) });
    assert_eq!(
        read_one("slicer", list, json!({}))["slicer"]["style"],
        "list"
    );
}

#[test]
fn a_matrix_subtotals_have_a_look_of_their_own() {
    let row = json!({ "subTotals": [{ "properties": { "backColor": color("#112233"), "fontSize": lit("9D") }, "selector": { "id": "Row" } }] });
    let got = read_one("pivotTable", row, json!({}));
    assert_eq!(
        got["subtotals"],
        json!({ "background": "#112233", "fontSize": 12.0 })
    );
    let (_, back) = exported("matrix", got.clone(), without_annotations);
    assert_eq!(back["subtotals"], got["subtotals"]);
}

fn one_of(object: &str, name: &str, v: &Value) -> Value {
    json!({ object: { name: v } })
}

#[test]
fn sizes_and_older_names_as_files_have_them() {
    // Text sizes come as numbers, as numbers in quotes, and with the older name.
    for (v, px) in [
        ("12D", 16.0),
        ("'12'", 16.0),
        ("10.5D", 14.0),
        ("8L", 10.67),
    ] {
        let got = read_one("card", json!({}), one("title", "fontSize", lit(v)));
        assert_eq!(got["title"]["fontSize"], json!(px), "{v}");
    }
    let got = read_one("slicer", one("header", "fontSize", lit("12D")), json!({}));
    assert_eq!(got["header"]["fontSize"], json!(16.0));
    let got = read_one("image", one("image", "fit", lit("'Fill'")), json!({}));
    assert_eq!(got["image"]["fit"], json!("cover"));
}

#[test]
fn the_default_state_is_the_one_shown() {
    // As Power BI writes a button: `show` alone first, then an entry for each state.
    let state = |id: &str, p: Value| json!({ "selector": { "id": id }, "properties": p });
    let text = json!({ "text": [
        { "properties": { "show": lit("true") } },
        state("hover", json!({ "text": lit("'Over'") })),
        state("default", json!({ "text": lit("'Start'") })),
    ] });
    let got = read_one("actionButton", text.clone(), json!({}));
    assert_eq!(got["button"]["text"], json!("Start"));
    // Text that is switched off isn't shown.
    let mut off = text;
    off["text"][0]["properties"]["show"] = lit("false");
    let got = read_one("actionButton", off, json!({}));
    assert_eq!(got["button"]["text"], json!(""));
    // For one series, or on hover only: not the visual's own.
    let title = json!({ "title": [
        { "selector": { "id": "selected" }, "properties": { "text": lit("'No'") } },
        { "selector": { "metadata": "Sales.City" }, "properties": { "text": lit("'No'") } },
    ] });
    let got = read_one("card", json!({}), title);
    assert_eq!(got.get("title"), None);
}

#[test]
fn borders_and_axis_titles_as_power_bi_draws_them() {
    let read = |base: Value, objects: Value, container: Value| {
        let mut g = visuals(vec![("areaChart", objects, container)]);
        g.themes = base;
        g.read().0.remove(0)
    };
    let base = |name: &str| json!({ "baseTheme": { "name": name } });
    // (border, axis titles) by the time of the report.
    for (themes, border, titles) in [
        (json!(null), false, false),
        (base("CY17SU12"), false, false),
        (base("CY24SU10"), false, true),
        (base("Fluent2-CY26SU08"), true, false),
    ] {
        let o = read(themes.clone(), json!({}), json!({}));
        assert_eq!(o["background"]["border"], json!(border), "{themes}");
        assert_eq!(o["categoryAxis"]["title"], json!(titles), "{themes}");
        assert_eq!(o["valueAxis"]["title"], json!(titles), "{themes}");
    }
    let fluent = read(base("Fluent2-CY26SU08"), json!({}), json!({}));
    assert_eq!(fluent["background"]["radius"], json!(8.0));
    // What the visual says goes first.
    let o = read(
        base("CY24SU10"),
        one("valueAxis", "showAxisTitle", lit("false")),
        one("border", "show", lit("true")),
    );
    assert_eq!(o["valueAxis"]["title"], json!(false));
    assert_eq!(o["background"]["border"], json!(true));
    // A theme's own style goes before Power BI's defaults.
    let mut g = visuals(vec![("areaChart", json!({}), json!({}))]);
    g.themes = json!({ "baseTheme": { "name": "CY24SU10" }, "customTheme": { "name": "T.json", "type": "RegisteredResources" } });
    g.resources = vec![(
        "RegisteredResources",
        "T.json",
        "T.json",
        json!({ "name": "T", "visualStyles": { "*": { "*": { "border": [{ "show": true, "color": { "solid": { "color": "#010203" } } }] } }, "areaChart": { "*": { "valueAxis": [{ "showAxisTitle": false }] } } } }).to_string(),
    )];
    let (r, _) = g.pbir();
    let o = &r.pages[0].visuals[0].objects;
    assert_eq!(
        o["background"],
        json!({ "border": true, "borderColor": "#010203" })
    );
    assert_eq!(o["categoryAxis"]["title"], json!(true));
    assert_eq!(o["valueAxis"]["title"], json!(false));
    // A theme of only styles takes its colours from the base theme.
    let theme = r.theme.unwrap();
    assert_eq!(theme.name, "T");
    assert_eq!(theme.json["dataColors"][0], json!("#118DFF"));
}

#[test]
fn the_palette_is_the_one_the_report_was_drawn_in() {
    let first = |themes: Value| {
        let g = Given {
            themes,
            ..Default::default()
        };
        g.pbir().0.theme.unwrap().json["dataColors"][0].clone()
    };
    assert_eq!(first(json!({})), json!("#01B8AA"));
    assert_eq!(
        first(json!({ "baseTheme": { "name": "CY23SU04" } })),
        json!("#118DFF")
    );
    // A base theme that is in the file.
    let g = Given {
        themes: json!({ "baseTheme": { "name": "CY19SU06" } }),
        resources: vec![(
            "SharedResources",
            "CY19SU06",
            "BaseThemes/CY19SU06.json",
            json!({ "name": "CY19SU06", "dataColors": ["#010101"] }).to_string(),
        )],
        ..Default::default()
    };
    assert_eq!(g.read_theme(), ("CY19SU06".to_string(), json!(["#010101"])));
    // Before theme collections, one key named the file.
    let text = json!({ "name": "Dusk", "dataColors": ["#020202"] }).to_string();
    let files: Files = [(
        "StaticResources/RegisteredResources/Dusk1.json".into(),
        text,
    )]
    .into();
    let report = json!({
        "theme": "Dusk1.json",
        "config": json!({ "baseTheme": "CY17SU12" }).to_string(),
        "resourcePackages": [{ "resourcePackage": { "type": 1, "items": [{ "type": 100, "name": "Dusk1.json", "path": "Dusk1.json" }] } }],
    });
    let r = charted_tmdl::pbir::read_legacy(
        &Model::default(),
        &report.to_string(),
        &files,
        &mut Vec::new(),
    );
    assert_eq!(r.unwrap().theme.unwrap().name, "Dusk");
}

impl Given {
    fn read_theme(&self) -> (String, Value) {
        let ((a, _), (b, _)) = (self.pbir(), self.legacy());
        assert_eq!(a.theme, b.theme);
        let t = a.theme.unwrap();
        (t.name, t.json["dataColors"].clone())
    }
}

#[test]
fn theme_colors_are_worked_out_from_the_reports_theme() {
    let mut g = visuals(vec![(
        "card",
        json!({}),
        json!({
            "background": props(json!({ "color": theme_color(2, 0.6), "show": lit("true") })),
            "title": props(json!({ "fontColor": theme_color(1, 0.0) })),
        }),
    )]);
    g.themes = json!({ "customTheme": { "name": "T.json", "type": "RegisteredResources" } });
    g.resources = vec![(
        "RegisteredResources",
        "T.json",
        "T.json",
        json!({ "dataColors": ["#000000"], "foreground": "#334455" }).to_string(),
    )];
    let o = g.pbir().0.pages[0].visuals[0].objects.clone();
    assert_eq!(o["background"]["color"], json!("#999999"));
    assert_eq!(o["title"]["color"], json!("#334455"));
}

fn run(text: &str, style: Value) -> Value {
    json!({ "value": text, "textStyle": style })
}

fn text_of(paragraphs: Value) -> Value {
    one("general", "paragraphs", paragraphs)
}

#[test]
fn a_text_box_takes_the_style_of_most_of_its_text() {
    let big = json!({ "fontSize": "24px", "color": "#112233", "fontFamily": "Georgia" });
    let small = json!({ "fontSize": "9pt", "color": "#999999", "fontFamily": "inherit", "fontWeight": "bold" });
    let boxed = text_of(json!([
        { "horizontalTextAlignment": "center", "textRuns": [run("A long line of text", big.clone())] },
        { "textRuns": [run("note", small)] },
    ]));
    let g = visuals(vec![
        ("textbox", boxed, json!({})),
        (
            "textbox",
            text_of(
                json!([{ "textRuns": [run("Same", big.clone()), run(" ", json!({})), run("all over", big)] }]),
            ),
            json!({}),
        ),
    ]);
    let (o, skipped) = g.read();
    assert_eq!(
        o[0]["text"],
        json!({ "content": "A long line of text\n[**note**]{color=#999999 size=12 font=\"Body\"}", "fontSize": 24.0, "color": "#112233", "fontFamily": "Georgia", "align": "center", "fit": true })
    );
    assert_eq!(
        o[1]["text"],
        json!({ "content": "Same all over", "fontSize": 24.0, "color": "#112233", "fontFamily": "Georgia", "fit": true })
    );
    // Two alignments are one too many for a box, which is told; the other is whole.
    assert_eq!(
        formatting(&skipped),
        [("Text box text", "1 setting on 1 visual not brought in")]
    );
}

#[test]
fn a_text_box_goes_to_power_bi_and_back() {
    let text = json!({ "content": "Up **12%**\nnow", "fontSize": 24.0, "color": "#112233", "fontFamily": "Lora", "align": "right", "fit": true });
    let (visual, back) = exported(
        "textbox",
        json!({ "text": text.clone() }),
        without_annotations,
    );
    let first = &visual["objects"]["general"][0]["properties"]["paragraphs"][0];
    assert_eq!(first["horizontalTextAlignment"], json!("right"));
    assert_eq!(
        first["textRuns"][1],
        json!({ "value": "12%", "textStyle": { "fontWeight": "bold", "fontFamily": "Lora", "color": "#112233", "fontSize": "18pt" } })
    );
    assert_eq!(back["text"], text);
}

const GIF: &str = "data:image/gif;base64,R0lGODdhAQ==";

#[test]
fn pictures_come_from_the_files_own_resources() {
    let item = |package: &str, name: &str| json!({ "expr": { "ResourcePackageItem": { "PackageName": package, "PackageType": if package == "SharedResources" { 2 } else { 1 }, "ItemName": name } } });
    let mut g = visuals(vec![
        (
            "image",
            one(
                "general",
                "imageUrl",
                item("RegisteredResources", "logo.gif"),
            ),
            json!({}),
        ),
        (
            "image",
            json!({ "image": props(json!({ "sourceFile": { "image": { "name": lit("'x'"), "url": item("SharedResources", "own.gif") } } })) }),
            json!({}),
        ),
        (
            "image",
            one("general", "imageUrl", lit(&format!("'{GIF}'"))),
            json!({}),
        ),
        (
            "image",
            one("general", "imageUrl", lit("'https://example.com/a.png'")),
            json!({}),
        ),
        (
            "image",
            one("general", "imageUrl", lit("'\\\\\\\\server\\\\a.png'")),
            json!({}),
        ),
        (
            "image",
            one(
                "general",
                "imageUrl",
                item("RegisteredResources", "not.gif"),
            ),
            json!({}),
        ),
        (
            "image",
            one(
                "general",
                "imageUrl",
                item("RegisteredResources", "../../gone.gif"),
            ),
            json!({}),
        ),
        ("image", json!({}), json!({})),
    ]);
    g.resources = vec![
        ("RegisteredResources", "logo.gif", "logo1.gif", GIF.into()),
        ("SharedResources", "own.gif", "own.gif", GIF.into()),
        (
            "RegisteredResources",
            "not.gif",
            "not.gif",
            "data:image/gif;base64,PGh0bWw+".into(),
        ),
    ];
    let (o, skipped) = g.read();
    let src = |i: usize| o[i].pointer("/image/src").and_then(Value::as_str);
    assert_eq!([src(0), src(1), src(2)], [Some(GIF); 3]);
    assert!((3..8).all(|i| src(i).is_none()));
    let told: Vec<&str> = skipped
        .iter()
        .filter(|s| s.code == SkipCode::ImageNotRead)
        .map(|s| s.reason.as_str())
        .collect();
    assert_eq!(told.len(), 4, "{told:?}");
    assert!(told[0].ends_with("https://example.com/a.png"));
    // Nothing else is said of pictures.
    assert_eq!(skipped.len(), 4, "{skipped:?}");
}

#[test]
fn one_picture_on_many_visuals_has_a_limit() {
    let item =
        json!({ "expr": { "ResourcePackageItem": { "PackageType": 1, "ItemName": "big.gif" } } });
    let big = charted_tmdl::images::data_url(&[&b"GIF87a"[..], &[0; 4 << 20]].concat()).unwrap();
    let mut g = visuals(
        (0..40)
            .map(|_| ("image", one("general", "imageUrl", item.clone()), json!({})))
            .collect(),
    );
    g.resources = vec![("RegisteredResources", "big.gif", "big.gif", big.clone())];
    let (r, skipped) = g.pbir();
    let taken = r.pages[0]
        .visuals
        .iter()
        .filter(|v| v.objects.contains_key("image"))
        .count();
    assert_eq!(taken, (96 << 20) / big.len());
    assert_eq!(skipped.len(), 40 - taken);
}

#[test]
fn a_picture_goes_to_power_bi_and_back() {
    let (visual, back) = exported(
        "image",
        json!({ "image": { "src": GIF, "fit": "cover" } }),
        without_annotations,
    );
    // A resource of the report, as Power BI keeps its pictures.
    let url = &visual["objects"]["general"][0]["properties"]["imageUrl"]["expr"];
    let name = url["ResourcePackageItem"]["ItemName"].as_str().unwrap();
    assert!(name.ends_with(".gif"), "{url}");
    assert_eq!(back["image"], json!({ "src": GIF, "fit": "cover" }));
}

/// A map's fields, settings and colours are in Power BI's own words, and come back.
#[test]
fn a_map_goes_to_power_bi_and_back() {
    let field = |c: &str, a: Value| -> Projection {
        serde_json::from_value(
            json!({ "field": { "kind": "column", "table": "t", "column": c }, "aggregation": a }),
        )
        .unwrap()
    };
    let column = |id: &str, name: &str, ty: &str| json!({ "id": id, "name": name, "dataType": ty, "kind": { "kind": "data", "sourceColumn": name } });
    let map = |objects: Value, roles: &[(&str, Projection)]| {
        let mut m = model("map", objects);
        m.tables = serde_json::from_value(json!([{ "id": "t", "name": "Shops", "source": "shops", "measures": [], "columns": [
            column("c", "Country", "String"), column("a", "Lat", "Double"), column("o", "Long", "Double"), column("u", "Units", "Int64"),
        ] }]))
        .unwrap();
        for (r, p) in roles {
            m.report.pages[0].visuals[0]
                .roles
                .insert((*r).into(), vec![p.clone()]);
        }
        m
    };
    let through = |m: &Model| {
        let mut files: Files = charted_tmdl::pbir::report_files(m).into_iter().collect();
        let mut v: Value = serde_json::from_str(&files[VISUAL]).unwrap();
        without_annotations(&mut v);
        files.insert(VISUAL.into(), v.to_string());
        let mut skipped = Vec::new();
        let r = charted_tmdl::pbir::read_pbir(m, &files, &mut skipped).unwrap();
        (v["visual"].clone(), r.pages[0].visuals[0].clone(), skipped)
    };
    let units = || field("u", json!("sum"));
    let country = || field("c", Value::Null);

    // Filled: the value is among the tooltips and says the colour.
    let roles = [("location", country()), ("values", units())];
    let (vis, back, skipped) = through(&map(
        json!({ "fill": { "low": "#eeeeee", "high": "#112233" } }),
        &roles,
    ));
    assert_eq!(vis["visualType"], "azureMap");
    let wells = vis["query"]["queryState"].as_object().unwrap();
    assert_eq!(wells.keys().collect::<Vec<_>>(), ["Category", "Tooltips"]);
    let shown = |v: &Value, o: &str| v["objects"][o][0]["properties"]["show"].clone();
    assert_eq!(shown(&vis, "filledMap"), lit("true"));
    assert_eq!(shown(&vis, "bubbleLayer"), lit("false"));
    let rule =
        &vis["objects"]["dataPoint"][0]["properties"]["fill"]["solid"]["color"]["expr"]["FillRule"];
    assert_eq!(
        rule["FillRule"]["linearGradient2"]["max"]["color"]["Literal"]["Value"],
        "'#112233'"
    );
    assert!(rule["Input"]["Aggregation"].is_object());
    assert_eq!(back.visual_type, "map");
    for (r, p) in &roles {
        assert_eq!(back.roles[*r], vec![p.clone()], "{r}");
    }
    let (fill, show) = (&back.objects["fill"], &back.objects["map"]["show"]);
    assert_eq!(
        (&fill["low"], &fill["high"]),
        (&json!("#eeeeee"), &json!("#112233"))
    );
    assert_eq!(show, "filled");
    // Only that it isn't quite Power BI's map.
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0].name, "Azure map");

    // Places with coordinates: bubbles, by size.
    let roles = [
        ("latitude", field("a", Value::Null)),
        ("location", country()),
        ("longitude", field("o", Value::Null)),
        ("values", units()),
    ];
    let (vis, back, _) = through(&map(json!({ "fill": { "high": "#112233" } }), &roles));
    let wells = vis["query"]["queryState"].as_object().unwrap();
    assert_eq!(wells.len(), 4);
    let of = |w: &str| wells[w]["projections"][0]["queryRef"].clone();
    assert_eq!(
        (of("X"), of("Y"), of("Size")),
        (
            json!("Shops.Long"),
            json!("Shops.Lat"),
            json!("Sum(Shops.Units)")
        )
    );
    assert_eq!(shown(&vis, "bubbleLayer"), lit("true"));
    // One colour for every bubble, and no rule.
    let fill = &vis["objects"]["dataPoint"][0]["properties"]["fill"]["solid"]["color"];
    assert_eq!(*fill, lit("'#112233'"));
    assert_eq!(back.objects["fill"], json!({ "high": "#112233" }));
    for (r, p) in &roles {
        assert_eq!(back.roles[*r], vec![p.clone()], "{r}");
    }
    assert_eq!(back.objects["map"]["show"], "bubbles");

    // The older maps, with their value where each has it.
    let m = map(json!({}), &[]);
    let proj = |p: &str| json!({ "projections": [{ "field": { "Column": { "Expression": { "SourceRef": { "Entity": "Shops" } }, "Property": p } } }] });
    let sum = json!({ "projections": [{ "field": { "Aggregation": { "Expression": { "Column": { "Expression": { "SourceRef": { "Entity": "Shops" } }, "Property": "Units" } }, "Function": 0 } } }] });
    for (pbi, well, show) in [
        ("map", "Size", "bubbles"),
        ("filledMap", "Tooltips", "filled"),
        ("shapeMap", "Value", "filled"),
    ] {
        let mut files: Files = charted_tmdl::pbir::report_files(&m).into_iter().collect();
        let mut v: Value = serde_json::from_str(&files[VISUAL]).unwrap();
        without_annotations(&mut v);
        v["visual"] = json!({ "visualType": pbi, "query": { "queryState": { "Category": proj("Country"), well: sum } } });
        files.insert(VISUAL.into(), v.to_string());
        let r = charted_tmdl::pbir::read_pbir(&m, &files, &mut Vec::new()).unwrap();
        let back = &r.pages[0].visuals[0];
        assert_eq!(back.visual_type, "map", "{pbi}");
        assert_eq!(back.roles["values"], vec![units()], "{pbi}");
        assert_eq!(back.objects["map"]["show"], show, "{pbi}");
    }
}

/// An image that shows a measure's picture says so in Power BI's own words, and comes back.
#[test]
fn a_picture_from_a_measure_goes_to_power_bi_and_back() {
    const SVG: &str = "\"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg'/>\"";
    let mut m = model("image", json!({ "image": { "src": GIF, "fit": "cover" } }));
    m.tables = serde_json::from_value(
        json!([{ "id": "t", "name": "Sales", "source": "sales", "columns": [],
        "measures": [{ "id": "pic", "name": "Drawn", "expression": SVG,
            "extras": { "powerbi": { "dataCategory": "ImageUrl" } } }] }]),
    )
    .unwrap();
    let field: Projection = serde_json::from_value(
        json!({ "field": { "kind": "measure", "table": "t", "measure": "pic" } }),
    )
    .unwrap();
    m.report.pages[0].visuals[0]
        .roles
        .insert("picture".into(), vec![field.clone()]);
    let mut files: Files = charted_tmdl::pbir::report_files(&m).into_iter().collect();
    let mut v: Value = serde_json::from_str(&files[VISUAL]).unwrap();
    let objects = &v["visual"]["objects"];
    let source = &objects["image"][0]["properties"];
    assert_eq!(source["sourceType"], lit("'imageData'"));
    let of = source["sourceField"]["expr"]["Measure"].clone();
    assert_eq!(of["Property"], "Drawn");
    assert_eq!(of["Expression"]["SourceRef"]["Entity"], "Sales");
    // The chosen file it is drawn in place of doesn't compete with it.
    assert!(objects["general"][0]["properties"]["imageUrl"].is_null());

    let read = |files: &Files, m: &Model| {
        let mut skipped = Vec::new();
        let r = charted_tmdl::pbir::read_pbir(m, files, &mut skipped).unwrap();
        (r.pages[0].visuals[0].clone(), skipped)
    };
    without_annotations(&mut v);
    files.insert(VISUAL.into(), v.to_string());
    let (back, skipped) = read(&files, &m);
    assert_eq!(back.roles["picture"], vec![field.clone()]);
    assert!(skipped.is_empty(), "{skipped:?}");

    // Bound in place of an address, as older images are, it is the same picture.
    v["visual"]["objects"] =
        json!({ "general": props(json!({ "imageUrl": { "expr": { "Measure": of } } })) });
    files.insert(VISUAL.into(), v.to_string());
    assert_eq!(read(&files, &m).0.roles["picture"], vec![field]);

    // A field that isn't there is said, and the image comes in empty.
    let (none, skipped) = read(&files, &Model::default());
    assert!(none.roles.is_empty());
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(
        skipped[0].reason.contains("isn't in the model"),
        "{skipped:?}"
    );
}

#[test]
fn changes_made_in_power_bi_win() {
    let own = json!({
        "title": { "show": true, "text": "Sales", "color": "#111111", "fontSize": 13 },
        "background": { "show": true, "border": false },
        // charted's alone: Power BI's file has it only in the annotation.
        "legend": { "position": "bottom" },
    });
    // Untouched: exactly as it was, whole pixels too.
    let (_, back) = exported("lineChart", own.clone(), |_| {});
    assert_eq!(back, own);
    let (_, back) = exported("lineChart", own.clone(), |v| {
        let c = &mut v["visual"]["visualContainerObjects"];
        // Changed, added and taken away.
        c["title"][0]["properties"]["text"] = lit("'Turnover'");
        c["title"][0]["properties"]["bold"] = lit("false");
        c["title"][0]["properties"]
            .as_object_mut()
            .unwrap()
            .remove("fontColor");
        c["border"][0]["properties"]["show"] = lit("true");
    });
    assert_eq!(
        back,
        json!({
            "title": { "show": true, "text": "Turnover", "bold": false, "fontSize": 13 },
            "background": { "show": true, "border": true },
            "legend": { "position": "bottom" },
        })
    );
    // A title Power BI now works out from a measure: charted can't, and keeps its own.
    let (_, back) = exported("lineChart", own.clone(), |v| {
        v["visual"]["visualContainerObjects"]["title"][0]["properties"]["text"] =
            json!({ "expr": { "Measure": { "Property": "Title" } } });
    });
    assert_eq!(back["title"]["text"], json!("Sales"));
    // An export from before this was written natively: its annotation is all there is.
    let (_, back) = exported("lineChart", own.clone(), |v| {
        v["annotations"]
            .as_array_mut()
            .unwrap()
            .retain(|a| a["name"] != "chartedFormat");
        v["visual"]["visualContainerObjects"]["title"][0]["properties"]["text"] = lit("'X'");
    });
    assert_eq!(back, own);
}

#[test]
fn text_and_pictures_changed_in_power_bi_win() {
    let text = json!({ "text": { "content": "# Hi", "bold": true, "color": "#111111" } });
    let (_, back) = exported("textbox", text.clone(), |_| {});
    assert_eq!(back, text);
    let (_, back) = exported("textbox", text, |v| {
        v["visual"]["objects"]["general"][0]["properties"]["paragraphs"] =
            json!([{ "textRuns": [run("New", json!({ "fontSize": "12pt" }))] }]);
    });
    assert_eq!(
        back,
        json!({ "text": { "content": "New", "fontSize": 16.0 } })
    );
    let image = json!({ "image": { "src": GIF, "alt": "Logo" } });
    let (_, back) = exported("image", image.clone(), |_| {});
    assert_eq!(back, image);
    let other = "data:image/gif;base64,R0lGODlhAg==";
    let (_, back) = exported("image", image, |v| {
        v["visual"]["objects"]["general"][0]["properties"]["imageUrl"] = lit(&format!("'{other}'"));
    });
    assert_eq!(back, json!({ "image": { "src": other, "alt": "Logo" } }));
}

#[test]
fn what_is_left_out_is_told_by_kind() {
    let axis = |v: Value| one("valueAxis", "logAxisColor", v);
    let measure = json!({ "expr": { "Measure": { "Property": "Title" } } });
    let g = visuals(vec![
        (
            "lineChart",
            axis(color("#111111")),
            one("title", "text", measure),
        ),
        (
            "columnChart",
            json!({
                "valueAxis": props(json!({ "logAxisColor": color("#222222"), "alignZeros": lit("true") })),
                // One setting, said for two series.
                "dataPoint": [
                    { "selector": { "metadata": "a" }, "properties": { "fill": color("#1") } },
                    { "selector": { "metadata": "b" }, "properties": { "fill": color("#2") } },
                ],
                // Off, so nothing it says is seen.
                "legend": props(json!({ "show": lit("false"), "titleText": lit("'T'") })),
                // As Power BI has it anyway.
                "categoryAxis": props(json!({ "show": lit("true") })),
            }),
            json!({
                "dropShadow": props(json!({ "show": lit("false"), "color": color("#444444") })),
                // Not about looks.
                "visualLink": props(json!({ "show": lit("true") })),
                "visualHeader": props(json!({ "show": lit("false") })),
                // Brought in.
                "background": props(json!({ "color": color("#555555") })),
            }),
        ),
        ("cardVisual", json!({}), json!({})),
        ("cardVisual", json!({}), json!({})),
        // charted has none of these: only its own line.
        ("ribbonChart", axis(color("#666666")), json!({})),
    ]);
    let (_, skipped) = g.read();
    assert_eq!(
        formatting(&skipped),
        [
            ("Axes", "3 settings on 2 visuals not brought in"),
            (
                "Series and point colors",
                "1 setting on 1 visual not brought in"
            ),
            ("Title", "1 setting on 1 visual not brought in"),
        ]
    );
    let cards = skipped
        .iter()
        .find(|s| s.code == SkipCode::VisualShownAs)
        .unwrap();
    assert_eq!(cards.reason, "2 of them come in as multi-row cards");
}

#[test]
fn group_backgrounds_are_told_of() {
    let mut files: Files = BTreeMap::new();
    files.insert("definition/report.json".into(), "{}".into());
    files.insert("definition/pages/p/page.json".into(), "{}".into());
    files.insert(
        "definition/pages/p/visuals/g/visual.json".into(),
        json!({ "name": "g", "visualGroup": { "objects": one("background", "color", color("#111111")) } })
            .to_string(),
    );
    let mut skipped = Vec::new();
    charted_tmdl::pbir::read_pbir(&Model::default(), &files, &mut skipped).unwrap();
    assert_eq!(
        formatting(&skipped),
        [("Visual background", "1 setting on 1 visual not brought in")]
    );
}

/// A page's background and wallpaper from both formats, under a base theme.
fn page_of(base: &str, page: Value) -> ([Option<Backdrop>; 2], Vec<Skipped>) {
    let g = Given {
        page,
        themes: json!({ "baseTheme": { "name": base } }),
        resources: vec![(
            "RegisteredResources",
            "back.gif",
            "back1.gif",
            GIF.to_string(),
        )],
        ..Default::default()
    };
    let (_, skipped) = g.read();
    let s = g.pbir().0.pages.remove(0).settings;
    ([s.background, s.wallpaper], skipped)
}

fn page_picture(name: &str, scaling: &str) -> Value {
    json!({ "image": {
        "name": lit("'back'"),
        "url": { "expr": { "ResourcePackageItem": { "PackageName": "RegisteredResources", "PackageType": 1, "ItemName": name } } },
        "scaling": lit(scaling),
    } })
}

fn backdrop(v: Value) -> Option<Backdrop> {
    Some(serde_json::from_value(v).unwrap())
}

#[test]
fn page_backgrounds_come_across() {
    let (got, skipped) = page_of(
        "CY19SU06",
        json!({
            "background": props(json!({ "color": color("#102030"), "transparency": lit("21D"), "image": page_picture("back.gif", "'Fill'") })),
            "outspace": props(json!({ "color": theme_color(0, -0.1), "transparency": lit("12D") })),
        }),
    );
    assert_eq!(
        got,
        [
            backdrop(
                json!({ "color": "#102030", "transparency": 21.0, "image": GIF, "fit": "cover" })
            ),
            backdrop(json!({ "color": "#E6E6E6", "transparency": 12.0 })),
        ]
    );
    assert_eq!(formatting(&skipped), []);
    // Saying nothing, nothing is set and charted's own page stays.
    assert_eq!(page_of("CY19SU06", json!({})).0, [None, None]);
}

#[test]
fn a_page_background_is_as_see_through_as_power_bi_has_it() {
    // From 2018 a chosen colour stays unseen until its transparency is lowered.
    let said = json!({ "background": props(json!({ "color": color("#102030") })) });
    for (base, clear) in [
        ("CY17SU12", None),
        ("CY19SU06", Some(100.0)),
        ("Fluent2-CY26SU08", Some(14.0)),
    ] {
        let [page, _] = page_of(base, said.clone()).0;
        assert_eq!(page.unwrap().transparency, clear, "{base}");
    }
}

#[test]
fn hostile_page_backgrounds_are_left_out() {
    for (page, lost) in [
        (json!({ "color": color("red;background:url(//evil)") }), 1),
        (
            json!({ "image": page_picture("../../etc/passwd", "'Fit'") }),
            1,
        ),
        (
            json!({ "image": { "image": { "url": lit("'https://example.com/a.png'") } } }),
            1,
        ),
        (
            json!({ "image": { "image": { "url": lit("'//host/share/a.png'") } } }),
            1,
        ),
        (json!({ "image": [] }), 0),
        (json!({ "transparency": lit("'NaN'") }), 1),
    ] {
        let (got, skipped) = page_of("CY17SU12", json!({ "background": props(page.clone()) }));
        assert_eq!(got, [None, None], "{page}");
        let line = ("Page background", "1 setting on 1 page not brought in");
        assert_eq!(formatting(&skipped), vec![line; lost], "{page}");
    }
    let far = json!({ "background": props(json!({ "color": color("#111111"), "transparency": lit("-1e9D") })) });
    let [page, _] = page_of("CY17SU12", far).0;
    assert_eq!(page.unwrap().transparency, Some(0.0));
}

/// charted's export of a page with these backgrounds, changed by `edit`, and read back.
fn exported_page(
    background: Value,
    wallpaper: Value,
    edit: impl FnOnce(&mut Value),
) -> [Option<Backdrop>; 2] {
    let mut m = model("shape", json!({}));
    let s = &mut m.report.pages[0].settings;
    s.background = serde_json::from_value(background).unwrap();
    s.wallpaper = serde_json::from_value(wallpaper).unwrap();
    let mut files: Files = charted_tmdl::pbir::report_files(&m).into_iter().collect();
    const PAGE: &str = "definition/pages/p/page.json";
    let mut p: Value = serde_json::from_str(&files[PAGE]).unwrap();
    edit(&mut p);
    files.insert(PAGE.into(), p.to_string());
    let mut skipped = Vec::new();
    let r = charted_tmdl::pbir::read_pbir(&Model::default(), &files, &mut skipped).unwrap();
    let s = r.pages[0].settings.clone();
    [s.background, s.wallpaper]
}

#[test]
fn a_page_background_goes_to_power_bi_and_back() {
    let back = json!({ "color": "#102030", "transparency": 20.0, "image": GIF, "fit": "cover" });
    let wall = json!({ "color": "#CECEDB", "transparency": 0.0, "image": GIF, "fit": "contain" });
    let both = [backdrop(back.clone()), backdrop(wall.clone())];
    // From its own annotation, and from Power BI's objects alone.
    let same = exported_page(back.clone(), wall.clone(), |p| {
        let image = &p["objects"]["background"][0]["properties"]["image"]["image"];
        let item = &image["url"]["expr"]["ResourcePackageItem"]["ItemName"];
        assert!(item.as_str().unwrap().ends_with(".gif"), "{item}");
    });
    assert_eq!(same, both);
    assert_eq!(
        exported_page(back.clone(), wall.clone(), without_annotations),
        both
    );
    // Changed there, the change wins; what wasn't touched stays.
    let [page, around] = exported_page(back, wall, |p| {
        p["objects"]["background"][0]["properties"]["color"] = color("#FFFFFF");
        let around = p["objects"]["outspace"][0]["properties"].as_object_mut();
        around.unwrap().remove("image");
    });
    assert_eq!(
        page,
        backdrop(json!({ "color": "#FFFFFF", "transparency": 20.0, "image": GIF, "fit": "cover" }))
    );
    assert_eq!(
        around,
        backdrop(json!({ "color": "#CECEDB", "transparency": 0.0 }))
    );
}

#[test]
fn hostile_values_are_left_out_or_kept_within_bounds() {
    let long = "x".repeat(1_000_000);
    let o = read_one(
        "card",
        json!({}),
        json!({
            "title": props(json!({
                "text": lit(&format!("'{long}\u{7}'")),
                "fontSize": lit("1e308D"),
                "fontFamily": lit("'a;}</style><script>x</script>'"),
                "fontColor": color("red;background:url(https://example.com/x)"),
                "alignment": lit("'center;position:fixed'"),
                "bold": lit("'yes'"),
            })),
            "background": props(json!({ "transparency": lit("-5D"), "color": json!({ "solid": { "color": { "solid": { "color": {} } } } }) })),
            "border": props(json!({ "show": lit("true"), "radius": lit("9999999D"), "color": theme_color(u64::MAX, 1e300) })),
        }),
    );
    let title = o["title"].as_object().unwrap();
    assert_eq!(title["text"].as_str().unwrap().len(), 4_000);
    assert_eq!(title["fontSize"], json!(400.0));
    let font = title["fontFamily"].as_str().unwrap();
    assert!(!font.contains([';', '}', '<', '>']), "{font}");
    assert_eq!(title.len(), 3, "{title:?}");
    assert_eq!(
        o["background"],
        json!({ "transparency": 0.0, "border": true, "radius": 100.0 })
    );
    for size in ["NaND", "infD", "-3D", "0D", "''", "null"] {
        let o = read_one("card", json!({}), one("title", "fontSize", lit(size)));
        assert_eq!(o.get("title"), None, "{size}");
    }
    // The wrong shapes, wherever a file can have them.
    for bad in [
        json!(null),
        json!([]),
        json!("x"),
        json!([1, null, "x", {}]),
        json!([{ "properties": [] }]),
        json!([{ "selector": 1, "properties": { "show": lit("true") } }]),
        json!({ "properties": {} }),
    ] {
        for ty in ["textbox", "image", "actionButton", "slicer", "lineChart"] {
            let own = json!({ "general": bad, "text": bad, "image": bad, "header": bad });
            read_one(ty, own, json!({ "title": bad, "border": bad }));
        }
        read_one("textbox", text_of(bad.clone()), json!({}));
        read_one("textbox", text_of(json!([{ "textRuns": bad }])), json!({}));
    }
    // A text box with more text, and more styles, than anyone wrote.
    let many: Vec<Value> = (0..5_000)
        .map(|i| {
            run(
                "some text here ",
                json!({ "fontSize": format!("{}px", 5 + i % 300) }),
            )
        })
        .collect();
    let o = read_one(
        "textbox",
        text_of(json!([{ "textRuns": many }, { "textRuns": [run(&long, json!({}))] }])),
        json!({}),
    );
    assert!(o["text"]["content"].as_str().unwrap().len() <= 100_000);
}

/// Bold runs that touch were `**a****b**`, whose marks showed in the text.
#[test]
fn neighbouring_runs_of_one_emphasis_are_joined() {
    let run = |text: &str, style: Value| json!({ "value": text, "textStyle": style });
    let bold = |color: &str| json!({ "fontWeight": "bold", "color": color });
    let o = read_one(
        "textbox",
        json!({ "general": props(json!({ "paragraphs": [{ "textRuns": [
            run("Sa", bold("#ffffff")),
            run("les ", bold("#ffffff")),
            run("fell", bold("#ff0000")),
            run(", then rose.", bold("#ffffff")),
            run(" See ", json!({})),
            run("why", json!({ "fontStyle": "italic" })),
        ] }] })) }),
        json!({}),
    );
    assert_eq!(
        o["text"]["content"],
        json!("**Sales** [**fell**]{color=#ff0000}**, then rose.** [See *why*]{color=#252423}")
    );
}

/// A heading beside smaller text of another colour: each keeps its own.
#[test]
fn a_text_box_keeps_each_runs_color_size_and_font() {
    let g = visuals(vec![(
        "textbox",
        json!({ "general": props(json!({ "paragraphs": [
            { "textRuns": [
                run("Spend [2026] ", json!({ "fontSize": "24pt", "fontWeight": "bold", "fontFamily": "Segoe (Bold)" })),
                run("by area", json!({ "fontSize": "12pt", "color": { "expr": { "ThemeDataColor": { "ColorId": 0, "Percent": -0.5 } } } })),
            ] },
            { "textRuns": [run("Everything else on the page is written like this", json!({}))] },
            { "textRuns": [json!({ "value": "the notes", "url": "https://x.org", "textStyle": { "color": "#0000ff" } })] },
        ] })) }),
        json!({}),
    )]);
    let want = concat!(
        "[**Spend \\[2026\\]**]{size=32 font=\"Segoe (Bold)\"} [by area]{color=#808080}\n",
        "Everything else on the page is written like this\n",
        "[[the notes](https://x.org)]{color=#0000ff}",
    );
    let (o, skipped) = g.read();
    assert_eq!(o[0]["text"], json!({ "content": want, "fit": true }));
    assert_eq!(formatting(&skipped), []);
    // To Power BI and back, as another program would have written it.
    let (visual, back) = exported("textbox", o[0].clone(), without_annotations);
    let runs = &visual["objects"]["general"][0]["properties"]["paragraphs"][0]["textRuns"];
    assert_eq!(
        runs[0],
        run(
            "Spend [2026]",
            json!({ "fontWeight": "bold", "fontFamily": "Segoe (Bold)", "fontSize": "24pt" })
        )
    );
    assert_eq!(runs[2], run("by area", json!({ "color": "#808080" })));
    assert_eq!(back["text"]["content"], json!(want));
}

/// Power BI has no headings, so one is larger there, as it is in charted.
#[test]
fn a_heading_keeps_its_size_in_power_bi() {
    let text = json!({ "text": { "content": "# Sales\n## By store\n### Notes\nplain and [big]{size=40}", "fontSize": 20.0 } });
    let (visual, back) = exported("textbox", text, without_annotations);
    let ps = &visual["objects"]["general"][0]["properties"]["paragraphs"];
    let size = |p: usize, r: usize| ps[p]["textRuns"][r]["textStyle"]["fontSize"].clone();
    assert_eq!(
        [size(0, 0), size(1, 0), size(2, 0), size(3, 0), size(3, 1)],
        ["26.25pt", "21pt", "17.25pt", "15pt", "30pt"].map(|s| json!(s))
    );
    let again = json!({ "text": back["text"].clone() });
    assert_eq!(
        back["text"]["content"],
        json!(
            "[**Sales**]{size=35}\n[**By store**]{size=28}\n[**Notes**]{size=23}\nplain and [big]{size=40}"
        )
    );
    // And no size drifts on the way round again.
    let (twice, same) = exported("textbox", again, without_annotations);
    assert_eq!(
        &twice["objects"]["general"][0]["properties"]["paragraphs"],
        ps
    );
    assert_eq!(same["text"], back["text"]);
}

/// Text that looks like marks stays text, there and back.
#[test]
fn marks_in_the_text_itself_are_kept() {
    for text in [
        "2 * 3 * 4",
        "a_b_c `d` ~~e~~",
        "[x](y) and [z]{size=20}",
        "C:\\*.csv \\",
        "[open",
        "{size=20}",
    ] {
        for style in [
            json!({}),
            json!({ "color": "#ff0000", "fontWeight": "bold" }),
        ] {
            let ps = json!([{ "textRuns": [run(text, style.clone())] }, { "textRuns": [run("much more text than that has, all of it plain", json!({}))] }]);
            let o = read_one("textbox", text_of(ps), json!({}));
            let (visual, _) = exported("textbox", o.clone(), without_annotations);
            let runs = &visual["objects"]["general"][0]["properties"]["paragraphs"][0]["textRuns"];
            let all: String = (runs.as_array().unwrap().iter())
                .map(|r| r["value"].as_str().unwrap())
                .collect();
            assert_eq!(all, text, "{o}");
        }
    }
}

#[test]
fn visuals_get_the_themes_own_background() {
    let at = "/visualStyles/*/*/background/0/color/solid/color";
    let mut g = Given {
        themes: json!({ "customTheme": { "name": "T.json", "type": "RegisteredResources" } }),
        ..Default::default()
    };
    for (theme, want) in [
        (json!({ "name": "T" }), "#FFFFFF"),
        (
            json!({ "name": "T", "background": "#101010", "backgroundLight": "#C8C6C4" }),
            "#101010",
        ),
        (
            json!({ "visualStyles": { "*": { "*": { "background": [{ "color": { "solid": { "color": "#202020" } } }] } } } }),
            "#202020",
        ),
    ] {
        g.resources = vec![("RegisteredResources", "T.json", "T.json", theme.to_string())];
        for (r, _) in [g.pbir(), g.legacy()] {
            assert_eq!(r.theme.unwrap().json.pointer(at), Some(&json!(want)));
        }
    }
    // Styles of another shape than a theme's are left alone.
    for odd in [
        json!({ "visualStyles": 1 }),
        json!({ "visualStyles": { "*": { "*": { "background": 1 } } } }),
    ] {
        g.resources = vec![("RegisteredResources", "T.json", "T.json", odd.to_string())];
        assert_eq!(
            g.pbir().0.theme.unwrap().json["visualStyles"],
            odd["visualStyles"]
        );
    }
}

/// A new card with values `V` and `W` and the given objects.
fn new_card(objects: Value) -> (Value, Vec<Skipped>) {
    let (m, mut files) = chart(false, json!([]));
    let mut v: Value = serde_json::from_str(&files[VISUAL]).unwrap();
    let data = v["visual"]["query"]["queryState"]["Y"].clone();
    v["visual"] = json!({ "visualType": "cardVisual", "query": { "queryState": { "Data": data } }, "objects": objects });
    files.insert(VISUAL.into(), v.to_string());
    let mut skipped = Vec::new();
    let r = charted_tmdl::pbir::read_pbir(&m, &files, &mut skipped).unwrap();
    (json!(r.pages[0].visuals[0]), skipped)
}

fn label(value: &str, order: u64, of: &str) -> Value {
    json!({ "properties": { "value": { "expr": sum_of(of) } },
        "selector": { "metadata": format!("Sum(T.{value})"), "id": format!("field-{value}{order}"), "order": order } })
}

#[test]
fn a_new_cards_reference_labels_come_with_their_values() {
    let units = |value: &str, units: &str| {
        json!({ "properties": { "valueDisplayUnits": lit(units) },
        "selector": { "metadata": format!("Sum(T.{value})"), "id": format!("field-{value}0") } })
    };
    let (v, skipped) = new_card(json!({
        "referenceLabel": [label("W", 0, "V"), label("V", 1, "V"), label("V", 0, "W"), label("W", 1, "W")],
        "referenceLabelValue": [units("V", "1D"), units("V", "1D"), units("W", "1D"), units("W", "1D")],
    }));
    let columns: Vec<_> = v["roles"]["reference"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["field"]["column"].as_str().unwrap())
        .collect();
    assert_eq!(columns, ["w", "v", "v", "w"]);
    assert_eq!(v["objects"]["reference"]["displayUnits"], json!("none"));
    assert_eq!(formatting(&skipped), []);
    // Units said for some of them only, and values with different numbers of labels.
    let (v, skipped) = new_card(json!({
        "referenceLabel": [label("V", 0, "V"), label("W", 0, "W")],
        "referenceLabelValue": [units("V", "1D")],
    }));
    assert_eq!(v["objects"].get("reference"), None);
    assert_eq!(formatting(&skipped).len(), 1);
    let (v, skipped) = new_card(json!({ "referenceLabel": [label("V", 0, "V")] }));
    assert_eq!(v["roles"].get("reference"), None);
    assert_eq!(formatting(&skipped).len(), 1);
    // A label for a field that isn't there, and far too many of them.
    let (v, _) = new_card(json!({ "referenceLabel": [label("V", 0, "nowhere")] }));
    assert_eq!(v["roles"].get("reference"), None);
    let many: Vec<_> = (0..5_000)
        .map(|i| label(if i % 2 == 0 { "V" } else { "W" }, i, "V"))
        .collect();
    let (v, _) = new_card(json!({ "referenceLabel": many }));
    assert_eq!(v["roles"]["reference"].as_array().unwrap().len(), 40);
}

#[test]
fn a_colour_rule_leaves_the_bars_in_the_themes_colours() {
    let plain = |c: &str| json!({ "properties": { "fill": { "solid": { "color": { "expr": { "Literal": { "Value": format!("'{c}'") } } } } } } });
    let rule = json!({ "properties": { "fill": { "solid": { "color": { "expr": { "Conditional": { "Cases": [] } } } } } },
        "selector": { "data": [{ "dataViewWildcard": { "matchingOption": 1 } }] } });
    let g = visuals(vec![
        (
            "barChart",
            json!({ "dataPoint": [plain("#CECEDB"), rule] }),
            json!({}),
        ),
        (
            "barChart",
            json!({ "dataPoint": [plain("#CECEDB")] }),
            json!({}),
        ),
    ]);
    let (o, skipped) = g.read();
    assert_eq!(o[0].get("colors"), None);
    assert_eq!(o[1]["colors"]["fill"], json!("#CECEDB"));
    assert_eq!(
        formatting(&skipped),
        [(
            "Conditional formatting",
            "1 setting on 1 visual not brought in"
        )]
    );
}

#[test]
fn titles_and_lines_as_power_bi_draws_them_unsaid() {
    let text = |t: &str| json!({ "title": [{ "properties": { "text": lit(t) } }], "subTitle": [{ "properties": { "text": lit(t) } }] });
    let g = visuals(vec![
        ("pivotTable", json!({}), json!({})),
        ("tableEx", json!({}), text("'Sales'")),
        ("cardVisual", json!({}), text("'Sales'")),
        ("lineClusteredColumnComboChart", json!({}), json!({})),
        ("advancedSlicerVisual", json!({}), json!({})),
        (
            "slicer",
            json!({ "general": [{ "properties": { "orientation": lit("1D") } }], "data": [{ "properties": { "mode": lit("'Dropdown'") } }] }),
            json!({}),
        ),
    ]);
    let o = g.read().0;
    assert_eq!(o[0]["title"]["show"], json!(false));
    assert_eq!(o[1]["title"].get("show"), None);
    assert_eq!(o[1]["title"]["subtitleShow"], json!(true));
    assert_eq!(o[2]["title"]["show"], json!(true));
    assert_eq!(o[3]["lines"]["markers"], json!(false));
    assert_eq!(o[4]["slicer"]["style"], json!("tiles"));
    assert_eq!(o[5]["slicer"]["style"], json!("dropdown"));
}

#[test]
fn a_text_box_keeps_the_themes_font_by_name() {
    let boxed = |f: &str| {
        text_of(
            json!([{ "textRuns": [run("Report", json!({ "fontFamily": f, "fontSize": "28pt" }))] }]),
        )
    };
    let g = visuals(vec![
        ("textbox", boxed("Heading"), json!({})),
        ("textbox", boxed("body"), json!({})),
        ("textbox", boxed("inherit"), json!({})),
    ]);
    let o = g.read().0;
    assert_eq!(o[0]["text"]["fontFamily"], json!("Heading"));
    assert_eq!(o[1]["text"]["fontFamily"], json!("Body"));
    assert_eq!(o[2]["text"].get("fontFamily"), None);
    let (visual, _) = exported("textbox", o[0].clone(), without_annotations);
    let style = &visual["objects"]["general"][0]["properties"]["paragraphs"][0]["textRuns"][0];
    // As it was: neither shrunk nor in a stand-in font.
    assert_eq!(
        style["textStyle"],
        json!({ "fontFamily": "Heading", "fontSize": "28pt" })
    );
}

/// A theme can have titles on for tables too, but there is none to show without a text.
#[test]
fn a_table_without_a_title_has_none_whatever_the_theme() {
    let titled = one("title", "text", lit("'Detail'"));
    let mut g = visuals(vec![
        ("pivotTable", json!({}), json!({})),
        ("tableEx", json!({}), one("title", "show", lit("true"))),
        ("pivotTable", json!({}), titled),
        ("lineChart", json!({}), json!({})),
    ]);
    g.themes = json!({ "customTheme": { "name": "T.json", "type": "RegisteredResources" } });
    let on = json!({ "*": { "title": [{ "show": true }] } });
    let theme = json!({ "name": "T", "visualStyles": { "*": on, "pivotTable": on } });
    g.resources = vec![("RegisteredResources", "T.json", "T.json", theme.to_string())];
    let (o, _) = g.read();
    let show = |i: usize| o[i].pointer("/title/show").cloned();
    assert_eq!([show(0), show(1)], [Some(json!(false)), Some(json!(false))]);
    assert_eq!([show(2), show(3)], [None, None]);
}

/// A rectangle two pixels high is a line across the page, and came in as a band.
#[test]
fn a_thin_divider_stays_thin() {
    let files = |ty: &str| {
        let position = json!({ "x": 5, "y": 6, "width": 900, "height": 1.5 });
        Files::from([
            ("definition/report.json".into(), "{}".into()),
            ("definition/pages/p/page.json".into(), "{}".into()),
            (
                "definition/pages/p/visuals/v/visual.json".into(),
                json!({ "name": "v", "position": position, "visual": { "visualType": ty } })
                    .to_string(),
            ),
        ])
    };
    let height = |ty: &str| {
        let r = charted_tmdl::pbir::read_pbir(&Model::default(), &files(ty), &mut Vec::new());
        r.unwrap().pages[0].visuals[0].position.height
    };
    assert_eq!([height("shape"), height("basicShape")], [1.5, 1.5]);
    // What is read or clicked keeps a size that can be.
    assert_eq!(height("slicer"), 20.0);
}

/// One line of a text box in someone else's report can be of any length.
#[test]
fn a_line_far_longer_than_any_text_is_read_at_once() {
    let start = std::time::Instant::now();
    for line in ["[".repeat(400_000), "*a ".repeat(130_000)] {
        assert_eq!(charted_tmdl::pbir::plain_text(&line), line);
    }
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}
