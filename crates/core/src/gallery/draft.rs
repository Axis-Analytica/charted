//! What the gallery's samples are written with: tables, measures and a page, in few words.

use std::collections::BTreeMap;

use charted_compiler::steps::{Query, Source};
use charted_model::*;
use serde_json::{Value, json};

use crate::ids::stable_id;

/// Last year, a target, what an eye should pass over: a grey that is seen on light and on
/// dark pages.
pub const GREY: &str = "#8C9691";
/// Good and bad, and nothing else.
pub const GOOD: &str = "#248A5B";
pub const BAD: &str = "#C94A3E";

pub const DOLLARS: &str = "\\$#,0";
pub const PERCENT: &str = "0.0%";
pub const CHANGE: &str = "+0.0%;-0.0%;0.0%";
pub const DOLLARS_CHANGE: &str = "+\\$#,0;-\\$#,0;\\$0";
pub const POINTS: &str = "+0.0 \"pts\";-0.0 \"pts\";0.0 \"pts\"";

pub struct Col(Column);

fn column(name: &str, data_type: DataType) -> Col {
    Col(Column {
        id: String::new(),
        name: name.into(),
        data_type,
        kind: ColumnKind::Data {
            source_column: name.into(),
        },
        description: None,
        format_string: None,
        summarize_by: Summarize::Default,
        data_category: None,
        sort_by: None,
        display_folder: None,
        hidden: false,
        is_key: false,
        extras: Default::default(),
    })
}

pub fn text(name: &str) -> Col {
    column(name, DataType::String)
}

pub fn date(name: &str) -> Col {
    let mut c = column(name, DataType::Date);
    c.0.format_string = Some("yyyy-mm-dd".into());
    c
}

/// A number that is counted or added up.
pub fn whole(name: &str) -> Col {
    let mut c = column(name, DataType::Int64);
    c.0.format_string = Some("#,0".into());
    c
}

/// A number that names something: a year, a month.
pub fn label(name: &str) -> Col {
    let mut c = column(name, DataType::Int64);
    c.0.summarize_by = Summarize::None;
    c
}

pub fn number(name: &str) -> Col {
    let mut c = column(name, DataType::Double);
    c.0.format_string = Some("#,0.0".into());
    c
}

/// Money in a currency nobody has named.
pub fn amount(name: &str, data_type: DataType) -> Col {
    let mut c = column(name, data_type);
    c.0.format_string = Some("#,0.00".into());
    c
}

pub fn dollars(name: &str) -> Col {
    let mut c = column(name, DataType::Double);
    c.0.format_string = Some("\\$#,0.00".into());
    c
}

impl Col {
    pub fn key(mut self) -> Self {
        self.0.is_key = true;
        self
    }

    pub fn says(mut self, description: &str) -> Self {
        self.0.description = Some(description.into());
        self
    }
}

pub struct Draft {
    sample: &'static str,
    pub model: Model,
    pub queries: Vec<Query>,
}

/// Where a visual is: x, y, width and height.
pub type At = (f64, f64, f64, f64);

impl Draft {
    pub fn new(sample: &'static str, name: &str, description: &str) -> Self {
        let model = Model {
            name: name.into(),
            description: Some(description.into()),
            ..Default::default()
        };
        Draft {
            sample,
            model,
            queries: Vec::new(),
        }
    }

    pub fn id(&self, of: &str) -> Id {
        stable_id(&format!("gallery/{}/{of}", self.sample))
    }

    /// A table whose rows are in `data/{file}.csv`.
    pub fn table(&mut self, name: &str, file: &str, description: &str, columns: Vec<Col>) {
        self.queries.push(Query {
            id: self.id(&format!("query/{name}")),
            name: name.into(),
            table: file.into(),
            source: Source::Csv {
                path: format!("data/{file}.csv"),
                delimiter: None,
                header: true,
                encoding: None,
                decimal: None,
            },
            steps: vec![],
            step_names: Default::default(),
            no_load: false,
            power_bi: None,
        });
        let columns = (columns.into_iter())
            .map(|Col(mut c)| {
                c.id = self.id(&format!("column/{name}/{}", c.name));
                c
            })
            .collect();
        self.model.tables.push(Table {
            id: self.id(&format!("table/{name}")),
            name: name.into(),
            description: Some(description.into()),
            source: file.into(),
            columns,
            measures: vec![],
            hidden: false,
            hierarchies: vec![],
            is_date_table: false,
            calculation_group: None,
            calculated: None,
            extras: Default::default(),
        });
    }

    /// The calendar every sample has.
    pub fn calendar(&mut self) {
        self.table(
            "Date",
            "date",
            "One row for each day. Charts and time calculations use this table's dates.",
            vec![
                date("Date").key(),
                label("Year"),
                text("Quarter"),
                text("Month"),
                label("Month number").says("Puts the months in the order of the year."),
                date("Week start").says("The Monday of the week."),
            ],
        );
        let t = self.model.tables.last_mut().expect("the calendar");
        t.is_date_table = true;
        let by = t.column_by_name("Month number").map(|c| c.id.clone());
        for c in &mut t.columns {
            match c.name.as_str() {
                "Month" => c.sort_by.clone_from(&by),
                "Month number" => c.hidden = true,
                "Week start" => c.format_string = Some("d mmm".into()),
                _ => {}
            }
        }
    }

    fn ids(&self, table: &str, column: &str) -> (Id, Id) {
        let t = (self.model.table_by_name(table))
            .unwrap_or_else(|| panic!("no table {table} in {}", self.sample));
        let c = (t.column_by_name(column))
            .unwrap_or_else(|| panic!("no column {table}[{column}] in {}", self.sample));
        (t.id.clone(), c.id.clone())
    }

    /// Many rows of `from` to one of `to`.
    pub fn relate(&mut self, from: (&str, &str), to: (&str, &str), active: bool) {
        let (from_table, from_column) = self.ids(from.0, from.1);
        let (to_table, to_column) = self.ids(to.0, to.1);
        self.model.relationships.push(Relationship {
            id: self.id(&format!("relationship/{from:?}/{to:?}")),
            from_table,
            from_column,
            to_table,
            to_column,
            from_cardinality: Cardinality::Many,
            to_cardinality: Cardinality::One,
            cross_filter: CrossFilter::Single,
            active,
            extras: Default::default(),
        });
    }

    pub fn measure(&mut self, table: &str, name: &str, dax: &str, format: &str, says: &str) {
        let id = self.id(&format!("measure/{name}"));
        let t = (self.model.tables.iter_mut())
            .find(|t| t.name == table)
            .unwrap_or_else(|| panic!("no table {table}"));
        t.measures.push(Measure {
            id,
            name: name.into(),
            expression: dax.into(),
            language: ExpressionLanguage::Dax,
            description: Some(says.into()),
            format_string: Some(format.into()),
            display_folder: None,
            hidden: false,
            extras: Default::default(),
        });
    }

    /// A column, for a visual.
    pub fn col(&self, table: &str, column: &str) -> Value {
        let (t, c) = self.ids(table, column);
        json!({ "field": { "kind": "column", "table": t, "column": c } })
    }

    /// A measure, for a visual.
    pub fn m(&self, name: &str) -> Value {
        let (t, m) = (self.model.tables.iter())
            .find_map(|t| Some((t, t.measures.iter().find(|m| m.name == name)?)))
            .unwrap_or_else(|| panic!("no measure {name} in {}", self.sample));
        json!({ "field": { "kind": "measure", "table": t.id, "measure": m.id } })
    }

    /// A measure under another name.
    pub fn named(&self, name: &str, shown: &str) -> Value {
        let mut p = self.m(name);
        p["displayName"] = json!(shown);
        p
    }

    /// The key a measure's colours and columns are kept under (the UI's `cfKey`).
    pub fn key(p: &Value) -> String {
        let f = &p["field"];
        let part = |k: &str| f[k].as_str().unwrap_or_default().to_string();
        match f["kind"].as_str() {
            Some("column") => format!("c:{}:{}|", part("table"), part("column")),
            _ => format!("m:{}:{}|", part("table"), part("measure")),
        }
    }

    pub fn page(&mut self, name: &str, filters: Vec<(Value, FilterKind)>, visuals: Vec<Value>) {
        let filters = (filters.into_iter().enumerate())
            .map(|(i, (field, filter))| ReportFilter {
                id: self.id(&format!("filter/{name}/{i}")),
                field: serde_json::from_value(field).expect("a filter's field"),
                filter,
            })
            .collect();
        let visuals = (visuals.into_iter().enumerate())
            .map(|(i, mut v)| {
                v["id"] = json!(self.id(&format!("visual/{name}/{i}")));
                v["position"]["z"] = json!((i + 1) * 1000);
                serde_json::from_value::<Visual>(v.clone())
                    .unwrap_or_else(|e| panic!("visual {i} of {name}: {e}: {v}"))
            })
            .collect();
        self.model.report.pages.push(Page {
            id: self.id(&format!("page/{name}")),
            settings: PageSettings {
                filters,
                ..PageSettings::named(name)
            },
            visuals,
        });
    }
}

/// A visual, without a border: space and aligned edges keep the parts of a page apart.
pub fn visual(kind: &str, at: At, roles: Value, objects: Value) -> Value {
    let mut objects = objects;
    if objects.get("background").is_none() {
        objects["background"] = json!({ "show": false, "border": false });
    }
    json!({
        "visualType": kind,
        "position": { "x": at.0, "y": at.1, "width": at.2, "height": at.3, "z": 0 },
        "roles": roles,
        "filters": [],
        "objects": objects,
    })
}

/// The page's title and the line under it.
pub fn heading(at: At, title: &str, under: &str) -> Value {
    visual(
        "textbox",
        at,
        json!({}),
        json!({ "text": { "content": format!("# {title}\n{under}"), "fontSize": 13 } }),
    )
}

/// What a chart shows, in words, and in smaller type what it measures.
pub fn title(text: &str, under: &str) -> Value {
    json!({ "text": text, "fontSize": 14, "subtitleShow": true, "subtitle": under, "subtitleFontSize": 12 })
}

pub fn dropdown(d: &Draft, at: At, table: &str, column: &str) -> Value {
    visual(
        "slicer",
        at,
        json!({ "field": [d.col(table, column)] }),
        json!({ "slicer": { "style": "dropdown" }, "selection": { "search": false } }),
    )
}

/// A rule that colours a number by its sign. `up` is the colour of what is above zero.
fn by_sign(up: &str, down: &str) -> Value {
    json!({
        "mode": "rules", "field": null,
        "min": { "kind": "lowest", "value": 0 }, "mid": null, "max": { "kind": "highest", "value": 0 },
        "minColor": down, "midColor": GREY, "maxColor": up,
        "rules": [
            { "from": 0, "to": null, "unit": "number", "color": up },
            { "from": null, "to": 0, "unit": "number", "color": down },
        ],
    })
}

/// A bar instead of the number, from zero to the right for more and to the left for less.
/// The number has a column of its own, as a bar under it makes it hard to read.
pub fn bars(up: &str, down: &str) -> Value {
    let mut r = by_sign(up, down);
    r["mode"] = json!("gradient");
    r["rules"] = json!([]);
    r["positive"] = json!(up);
    r["negative"] = json!(down);
    r["barOnly"] = json!(true);
    json!({ "dataBars": r })
}

/// Which way a change is good.
#[derive(Clone, Copy)]
pub enum Good {
    Up,
    Down,
}

/// One number of a page's headline.
pub struct Headline {
    pub value: Value,
    /// Its units (K, M) and decimals, or as its format has it.
    pub units: Option<(&'static str, &'static str)>,
    /// Coloured by its sign.
    pub good: Option<Good>,
    /// Coloured as bad when it is less than this.
    pub least: Option<f64>,
}

pub fn headline(value: Value) -> Headline {
    Headline {
        value,
        units: None,
        good: None,
        least: None,
    }
}

impl Headline {
    pub fn units(mut self, units: &'static str, decimals: &'static str) -> Self {
        self.units = Some((units, decimals));
        self
    }

    pub fn least(mut self, least: f64) -> Self {
        self.least = Some(least);
        self
    }

    pub fn good(mut self, good: Good) -> Self {
        self.good = Some(good);
        self
    }
}

/// The page's most important numbers in one line, each under its name. A table of one row:
/// it keeps names, numbers and edges aligned, here and in Power BI.
pub fn headlines(at: At, numbers: Vec<Headline>) -> Value {
    // Table cells have their text a little further in than titles: the edges line up.
    let at = (at.0 - 5.0, at.1, at.2 + 5.0, at.3);
    let width = (at.2 / numbers.len() as f64).floor();
    let widths = vec![width; numbers.len()];
    headline_table(at, numbers, &widths, json!({}))
}

/// As [`headlines`], with a width for each number.
pub fn headline_table(at: At, numbers: Vec<Headline>, widths: &[f64], more: Value) -> Value {
    let mut formats: BTreeMap<String, Value> = BTreeMap::new();
    let mut rules: BTreeMap<String, Value> = BTreeMap::new();
    for (n, width) in numbers.iter().zip(widths) {
        let mut f = json!({ "width": width, "align": "left" });
        if let Some((units, decimals)) = n.units {
            f["displayUnits"] = json!(units);
            f["decimals"] = json!(decimals);
        }
        formats.insert(Draft::key(&n.value), f);
        let mut rule = match n.good {
            Some(Good::Up) => by_sign(GOOD, BAD),
            Some(Good::Down) => by_sign(BAD, GOOD),
            None => Value::Null,
        };
        if let Some(least) = n.least {
            rule = by_sign(GOOD, BAD);
            rule["rules"] = json!([{ "from": null, "to": least, "unit": "number", "color": BAD }]);
        }
        if !rule.is_null() {
            rules.insert(Draft::key(&n.value), json!({ "fontColor": rule }));
        }
    }
    let columns: Vec<Value> = numbers.into_iter().map(|n| n.value).collect();
    let mut objects = json!({
        "title": { "show": false },
        "totals": { "show": false },
        "grid": { "fontSize": 28, "rowLines": false, "rowPadding": 2 },
        "headers": { "fontSize": 13, "align": "left" },
        "columnFormats": formats,
        "conditionalFormatting": rules,
    });
    for (k, v) in more.as_object().into_iter().flatten() {
        objects[k] = v.clone();
    }
    visual("table", at, json!({ "columns": columns }), objects)
}

/// In a template's filter: the latest value there is, though its rows may not go to its
/// end. Any other value that the rows don't have becomes the latest one that is over.
pub const LATEST: &str = "latest";

pub fn is(value: &str) -> FilterKind {
    FilterKind::Basic {
        values: vec![Some(value.into())],
        exclude: false,
    }
}
