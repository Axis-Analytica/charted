//! What both of Power BI's report formats say in the same way: filters, visual groups,
//! bookmarks and the custom theme.

use std::collections::{HashMap, HashSet};

use super::*;

/// Filters a report's bookmarks may hold together. Each bookmark keeps whole lists of
/// them, so a small file could otherwise ask for any amount of memory.
const MAX_BOOKMARK_FILTERS: usize = 1_000_000;

/// A query definition's `From` names, by alias.
pub(super) fn query_aliases(query: &Value) -> BTreeMap<String, String> {
    let from = query.get("From").and_then(Value::as_array);
    from.into_iter()
        .flatten()
        .filter_map(|s| {
            Some((
                s.get("Name")?.as_str()?.to_string(),
                s.get("Entity")?.as_str()?.to_string(),
            ))
        })
        .collect()
}

// --- Filters ------------------------------------------------------------------------

/// What a filter's definition keeps of `field`'s values, or None when it says something
/// charted doesn't read.
fn condition(model: &Model, field: &Projection, def: &Value) -> Option<FilterKind> {
    let [one] = def.get("Where")?.as_array()?.as_slice() else {
        return None;
    };
    let c = one.get("Condition")?;
    let on_column = is_plain_column(field);
    if let Some(i) = c.get("In").filter(|i| i.get("Table").is_some()) {
        return on_column.then(|| top_n(model, field, i, def)).flatten();
    }
    if let Some(b) = c.get("Between") {
        return on_column.then(|| last_days(b)).flatten();
    }
    let term = |c: &Value| term(c, on_column);
    if !on_column {
        // A value has conditions, not a list to choose from.
        let (both, or) = match (c.get("And"), c.get("Or")) {
            (Some(b), None) => (b, false),
            (None, Some(b)) => (b, true),
            _ => {
                return Some(FilterKind::Advanced {
                    conditions: vec![term(c)?],
                    or: false,
                });
            }
        };
        return Some(FilterKind::Advanced {
            conditions: vec![term(both.get("Left")?)?, term(both.get("Right")?)?],
            or,
        });
    }
    let (inner, exclude) = match c.get("Not") {
        Some(n) => (n.get("Expression")?, true),
        None => (c, false),
    };
    if let Some(i) = inner.get("In") {
        let [e] = i.get("Expressions")?.as_array()?.as_slice() else {
            return None;
        };
        is_column(e).then_some(())?;
        let rows = i.get("Values")?.as_array()?;
        let values = rows.iter().map(|row| literal_text(row.get(0)?));
        return Some(FilterKind::Basic {
            values: values.collect::<Option<_>>()?,
            exclude,
        });
    }
    if let Some(c) = term(c)
        && matches!(c.op, FilterOp::Equals | FilterOp::NotEquals)
    {
        return Some(FilterKind::Basic {
            exclude: c.op == FilterOp::NotEquals,
            values: vec![c.value],
        });
    }
    let (both, or) = match (c.get("And"), c.get("Or")) {
        (Some(b), None) => (b, false),
        (None, Some(b)) => (b, true),
        _ => {
            return Some(FilterKind::Advanced {
                conditions: vec![term(c)?],
                or: false,
            });
        }
    };
    Some(FilterKind::Advanced {
        conditions: vec![term(both.get("Left")?)?, term(both.get("Right")?)?],
        or,
    })
}

fn is_plain_column(p: &Projection) -> bool {
    p.aggregation.is_none() && matches!(p.field, FieldRef::Column { .. })
}

/// Top N: the field's values among those a query inside the filter picks, ordered by a
/// measure or a summarised column.
fn top_n(model: &Model, field: &Projection, of: &Value, def: &Value) -> Option<FilterKind> {
    let name = of.pointer("/Table/SourceRef/Source")?.as_str()?;
    let from = def.get("From")?.as_array()?;
    let source = (from.iter()).find(|s| s.get("Name").and_then(Value::as_str) == Some(name))?;
    let query = source.pointer("/Expression/Subquery/Query")?;
    // A query with conditions of its own picks from fewer values.
    if query.get("Where").is_some() {
        return None;
    }
    let ([one], [order]) = (
        query.get("Select")?.as_array()?.as_slice(),
        query.get("OrderBy")?.as_array()?.as_slice(),
    ) else {
        return None;
    };
    let aliases = query_aliases(query);
    (projection(model, one, &aliases)?.field == field.field).then_some(())?;
    let by = projection(model, order.get("Expression")?, &aliases)?;
    (!is_plain_column(&by)).then_some(())?;
    Some(FilterKind::TopN {
        count: u32::try_from(query.get("Top")?.as_u64()?).ok()?,
        bottom: order.get("Direction").and_then(Value::as_u64) == Some(1),
        by,
    })
}

/// *Is in the last …*, today included: from so many days, weeks, months or years before
/// tomorrow to today. charted has no such filter without today, or from another day.
fn last_days(between: &Value) -> Option<FilterKind> {
    is_column(between.get("Expression")?).then_some(())?;
    let day = |v: &'static str| {
        let span = between.get(v)?.get("DateSpan")?;
        (span.get("TimeUnit")?.as_u64() == Some(0)).then_some(())?;
        span.get("Expression")
    };
    day("UpperBound")?.get("Now")?;
    let shift = |v: &'static str, of: &Value| {
        let add = of.get("DateAdd")?;
        let n = add.get("Amount")?.as_i64()?;
        Some((n, add.get("TimeUnit")?.as_u64()?, add.get(v)?.clone()))
    };
    let (back, unit, tomorrow) = shift("Expression", day("LowerBound")?)?;
    let (1, 0, today) = shift("Expression", &tomorrow)? else {
        return None;
    };
    today.get("Now")?;
    Some(FilterKind::RelativeDate {
        period: RelativePeriod::Last,
        count: u32::try_from(back.checked_neg()?).ok().filter(|n| *n > 0)?,
        unit: match unit {
            0 => DateUnit::Days,
            1 => DateUnit::Weeks,
            2 => DateUnit::Months,
            3 => DateUnit::Years,
            _ => return None,
        },
    })
}

/// The value a condition compares with. A date can be given as the second it is in, which
/// is the date itself, or as its day: from that day on, and before it, are the date itself
/// too, but the other comparisons mean any time of the day.
fn compared(v: &Value, kind: Option<u64>) -> Option<Option<String>> {
    const SECOND: u64 = 5;
    let Some(span) = v.get("DateSpan") else {
        return literal_text(v);
    };
    let unit = span.get("TimeUnit")?.as_u64()?;
    let value = literal_text(span.get("Expression")?)?;
    let midnight = value.as_ref().is_some_and(|v| v.len() == 10);
    let whole_day = unit == 0 && midnight && matches!(kind, Some(2 | 3));
    (unit == SECOND || whole_day).then_some(value)
}

/// One comparison of the filter's column with a value, or of its measure or total.
fn term(c: &Value, on_column: bool) -> Option<Condition> {
    let (c, not) = match c.get("Not") {
        Some(n) => (n.get("Expression")?, true),
        None => (c, false),
    };
    let kind = ["Comparison", "Contains", "StartsWith"]
        .into_iter()
        .find(|k| c.get(k).is_some())?;
    let c = c.get(kind)?;
    (is_column(c.get("Left")?) == on_column).then_some(())?;
    let comparison = c.get("ComparisonKind").and_then(Value::as_u64);
    let value = compared(c.get("Right")?, comparison)?;
    let op = match (kind, comparison, not) {
        ("Comparison", None | Some(0), false) if value.is_none() => FilterOp::IsBlank,
        ("Comparison", None | Some(0), true) if value.is_none() => FilterOp::IsNotBlank,
        _ if value.is_none() => return None,
        ("Comparison", None | Some(0), false) => FilterOp::Equals,
        ("Comparison", None | Some(0), true) => FilterOp::NotEquals,
        ("Comparison", Some(1), false) => FilterOp::Greater,
        ("Comparison", Some(2), false) => FilterOp::GreaterOrEqual,
        ("Comparison", Some(3), false) => FilterOp::Less,
        ("Comparison", Some(4), false) => FilterOp::LessOrEqual,
        ("Contains", _, false) => FilterOp::Contains,
        ("Contains", _, true) => FilterOp::NotContains,
        ("StartsWith", _, false) => FilterOp::StartsWith,
        _ => return None,
    };
    Some(Condition {
        op,
        value,
        value2: None,
    })
}

/// The name of the field in an expression, for the import report.
pub(super) fn property(v: &Value) -> Option<&str> {
    match v {
        Value::Object(o) => o
            .get("Level")
            .or(o.get("Property"))
            .and_then(Value::as_str)
            .or_else(|| o.values().find_map(property)),
        _ => None,
    }
}

/// The same in a list of conditions.
fn property_in(v: &Value) -> Option<&str> {
    match v {
        Value::Array(a) => a.iter().find_map(property_in),
        Value::Object(o) => property(v).or_else(|| o.values().find_map(property_in)),
        _ => None,
    }
}

/// A list of Power BI's filter containers as charted's filters, each with whether it is a
/// drill-through field. `owner` makes ids for those without a name, and `at` says where
/// they are in the import report.
pub(super) fn filters(
    model: &Model,
    list: Option<&Value>,
    owner: &str,
    at: &str,
    skipped: &mut Vec<Skipped>,
) -> Vec<(ReportFilter, bool)> {
    let mut out = Vec::new();
    for (i, f) in list
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        // PBIR names the field `field`; the older report.json `expression`.
        let Some(expr) = f.get("field").or(f.get("expression")) else {
            continue;
        };
        let field = projection(model, expr, &BTreeMap::new());
        let def = f.get("filter").filter(|d| d.get("Where").is_some());
        let kind = match (def, &field) {
            (Some(d), Some(p)) => condition(model, p, d),
            (Some(_), None) => None,
            (None, _) => Some(FilterKind::All),
        };
        if kind.is_none() {
            skipped.push(Skipped {
                kind: "filter".into(),
                name: format!("{at}: {}", property(expr).unwrap_or("?")),
                reason: if field.is_some() {
                    "charted doesn't read this kind of condition, so nothing is filtered by it"
                } else {
                    "its field isn't in the model, so nothing is filtered by it"
                }
                .into(),
                code: SkipCode::FilterCondition,
            });
        }
        let Some(field) = field else { continue };
        let how = f.get("howCreated");
        let drill = how.and_then(Value::as_str) == Some("Drillthrough")
            || how.and_then(Value::as_u64) == Some(5);
        out.push((
            ReportFilter {
                id: match f.get("name").and_then(Value::as_str) {
                    Some(n) if !n.is_empty() => n.to_string(),
                    _ => format!("{owner}-f{i}"),
                },
                // A filter on a total isn't one on the column's values.
                field: Projection {
                    aggregation: (field.aggregation)
                        .filter(|_| kind.as_ref().is_some_and(|k| *k != FilterKind::All)),
                    ..field
                },
                filter: kind.unwrap_or(FilterKind::All),
            },
            drill,
        ));
    }
    out
}

/// The same without telling drill-through fields apart.
pub(super) fn plain_filters(
    model: &Model,
    list: Option<&Value>,
    owner: &str,
    at: &str,
    skipped: &mut Vec<Skipped>,
) -> Vec<ReportFilter> {
    let all = filters(model, list, owner, at, skipped);
    all.into_iter().map(|(f, _)| f).collect()
}

/// A page's filters, with its drill-through (or tooltip) fields among them put where
/// charted keeps those.
pub(super) fn page_filters(
    model: &Model,
    list: Option<&Value>,
    page: &str,
    s: &mut PageSettings,
    skipped: &mut Vec<Skipped>,
) {
    let at = s.name.clone();
    for (f, drill) in filters(model, list, page, &at, skipped) {
        match (drill, s.tooltip) {
            (true, true) => s.tooltip_fields.push(f.field),
            // The field can have a value: what the page shows until it is drilled to.
            (true, false) => {
                s.drillthrough.push(f.field.clone());
                if f.is_active() {
                    s.filters.push(f);
                }
            }
            (false, _) => s.filters.push(f),
        }
    }
}

/// What a slicer's saved state chooses: None when nothing, Err when charted can't say.
/// `of` is the column it slices by: with several, a choice can be on another of them.
pub(super) fn slicer_choice(
    model: &Model,
    objects: Option<&Value>,
    of: Option<&Projection>,
) -> Result<Option<FilterKind>, ()> {
    let column = of.and_then(|p| match &p.field {
        FieldRef::Column { table, column } => model.table(table)?.column(column),
        FieldRef::Measure { .. } => None,
    });
    match objects.and_then(|o| o.pointer("/general/0/properties/filter/filter")) {
        Some(def)
            if def.get("Where").is_some()
                && column.is_some_and(|c| {
                    let on = def.get("Where").and_then(|w| property_in(w));
                    on.is_some_and(|n| !n.eq_ignore_ascii_case(&c.name))
                }) =>
        {
            Err(())
        }
        Some(def) if def.get("Where").is_some() => of
            .and_then(|p| condition(model, p, def))
            .map(Some)
            .ok_or(()),
        _ => Ok(None),
    }
}

// --- Visual groups ------------------------------------------------------------------

/// Takes visuals out of their groups, which charted doesn't have: a member's place is
/// relative to its group, a hidden group hides its members, and a group's layer is that
/// of all it holds. Visuals are in PBIR's shape. The groups themselves go away.
pub(super) fn ungroup(visuals: Vec<Value>) -> Vec<Value> {
    /// Groups inside groups that are followed (a file can say a group holds itself).
    const DEEPEST: usize = 32;
    struct Group {
        parent: Option<String>,
        x: f64,
        y: f64,
        z: f64,
        hidden: bool,
    }
    let num = |v: &Value, k: &str| v.pointer(&format!("/position/{k}")).and_then(Value::as_f64);
    let layer = |v: &Value| num(v, "z").or_else(|| num(v, "tabOrder")).unwrap_or(0.0);
    let parent = |v: &Value| Some(v.get("parentGroupName")?.as_str()?.to_string());
    let hidden = |v: &Value| v.get("isHidden").and_then(Value::as_bool) == Some(true);
    let is_group = |v: &Value| v.get("visualGroup").is_some_and(Value::is_object);
    let groups: HashMap<String, Group> = visuals
        .iter()
        .filter(|v| is_group(v))
        .filter_map(|v| {
            let g = Group {
                parent: parent(v),
                x: num(v, "x").unwrap_or(0.0),
                y: num(v, "y").unwrap_or(0.0),
                z: layer(v),
                hidden: hidden(v),
            };
            Some((v.get("name")?.as_str()?.to_string(), g))
        })
        .collect();
    if groups.is_empty() {
        return visuals;
    }
    // Per level, from the outermost: the layer, then what decides between equal ones.
    let mut out: Vec<(Vec<[f64; 3]>, Value)> = Vec::new();
    for mut v in visuals.into_iter().filter(|v| !is_group(v)) {
        let mut layers = vec![[
            layer(&v),
            num(&v, "y").unwrap_or(0.0),
            num(&v, "x").unwrap_or(0.0),
        ]];
        let (mut x, mut y) = (0.0, 0.0);
        let mut hide = hidden(&v);
        let mut up = parent(&v);
        while let Some(g) = up.as_ref().and_then(|n| groups.get(n)) {
            if layers.len() > DEEPEST {
                break;
            }
            layers.push([g.z, g.y, g.x]);
            x += g.x;
            y += g.y;
            hide |= g.hidden;
            up = g.parent.clone();
        }
        layers.reverse();
        let place = [("x", x), ("y", y)].map(|(k, by)| (k, num(&v, k).unwrap_or(0.0) + by));
        if let Some(p) = v.get_mut("position").and_then(Value::as_object_mut) {
            for (k, at) in place {
                p.insert(k.into(), json!(at));
            }
        }
        if hide {
            v["isHidden"] = json!(true);
        }
        out.push((layers, v));
    }
    out.sort_by(|(a, _), (b, _)| {
        let first = a.iter().flatten().zip(b.iter().flatten());
        let first = first.map(|(a, b)| a.total_cmp(b));
        first
            .into_iter()
            .find(|o| o.is_ne())
            .unwrap_or(a.len().cmp(&b.len()))
    });
    out.into_iter()
        .enumerate()
        .map(|(i, (_, mut v))| {
            if let Some(p) = v.get_mut("position").and_then(Value::as_object_mut) {
                p.insert("z".into(), json!(i));
            }
            v
        })
        .collect()
}

/// Which visual a file's name for one means. The same name can be on several pages (a
/// copied page keeps its visuals' names), where charted wants one id for each.
#[derive(Default)]
pub(super) struct Ids {
    taken: HashSet<String>,
    seen: HashMap<String, usize>,
    by_page: HashMap<(String, String), String>,
}

impl Ids {
    /// The id for the visual called `name` on `page`, of which `id` is wanted.
    fn claim(&mut self, page: &str, name: &str, id: &str) -> String {
        let mut own = id.to_string();
        while !self.taken.insert(own.clone()) {
            let n = self.seen.entry(id.to_string()).or_insert(1);
            *n += 1;
            own = format!("{id}-{n}");
        }
        self.by_page
            .entry((page.to_string(), name.to_string()))
            .or_insert_with(|| own.clone());
        own
    }

    /// The visuals of a page, by name and id.
    pub(super) fn on(&self, page: &str) -> Vec<(String, String)> {
        let of = self.by_page.iter().filter(|((p, _), _)| p == page);
        of.map(|((_, n), id)| (n.clone(), id.clone())).collect()
    }

    pub(super) fn of(&self, page: &str, name: &str) -> Option<&String> {
        self.by_page.get(&(page.to_string(), name.to_string()))
    }
}

/// A page's visuals, from descriptions in PBIR's shape.
pub(super) fn page_visuals(
    model: &Model,
    page: &str,
    page_name: &str,
    visuals: Vec<Value>,
    ids: &mut Ids,
    reading: &mut Reading,
    skipped: &mut Vec<Skipped>,
) -> Vec<Visual> {
    for g in visuals
        .iter()
        .filter_map(|v| v.pointer("/visualGroup/objects"))
    {
        reading.notes.group(g);
    }
    let mut out: Vec<Visual> = ungroup(visuals)
        .iter()
        .filter_map(|v| {
            let mut own = import_visual(model, v, page_name, reading, skipped)?;
            let name = v.get("name").and_then(Value::as_str).unwrap_or(&own.id);
            own.id = ids.claim(page, name, &own.id);
            Some(own)
        })
        .collect();
    // Power BI draws visuals of the same layer from the top of the page down, then from
    // left to right, so a panel lies under the text on it. Here each gets a layer of its
    // own: a saved project keeps no other order.
    out.sort_by(|a, b| {
        let (a, b) = (&a.position, &b.position);
        (a.z.cmp(&b.z))
            .then(a.y.total_cmp(&b.y))
            .then(a.x.total_cmp(&b.x))
    });
    let mut below: Option<i32> = None;
    for v in &mut out {
        if let Some(b) = below
            && v.position.z <= b
        {
            v.position.z = b.saturating_add(1);
        }
        below = Some(v.position.z);
    }
    out
}

// --- Theme --------------------------------------------------------------------------

/// Whether a resource is one of Power BI's own (a theme from its gallery, a base theme)
/// rather than one registered with the report. The older format has numbers for them.
fn is_shared(t: Option<&Value>) -> bool {
    match t {
        Some(Value::String(s)) => s == "SharedResources",
        Some(n) => n.as_u64() == Some(2),
        None => false,
    }
}

/// The items of the report's resource packages, Power BI's own or the report's.
fn resource_items(packages: Option<&Value>, shared: bool) -> impl Iterator<Item = &Value> {
    packages
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| p.get("resourcePackage").unwrap_or(p))
        .filter(move |p| is_shared(p.get("type")) == shared)
        .filter_map(|p| p.get("items")?.as_array())
        .flatten()
}

/// The text of a resource the report has with it, by its name.
pub(super) fn resource<'a>(
    name: &str,
    shared: bool,
    packages: Option<&Value>,
    files: &'a BTreeMap<String, String>,
) -> Option<&'a String> {
    let folder = if shared {
        "SharedResources"
    } else {
        "RegisteredResources"
    };
    let path = resource_items(packages, shared)
        .find(|i| i.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|i| i.get("path")?.as_str())
        .unwrap_or(name)
        .replace('\\', "/");
    [
        path,
        name.to_string(),
        format!("{name}.json"),
        format!("BaseThemes/{name}.json"),
        format!("BuiltInThemes/{name}.json"),
    ]
    .iter()
    .find_map(|p| files.get(&format!("StaticResources/{folder}/{p}")))
}

/// The report's custom theme. `collection` is its `themeCollection`, `packages` its
/// `resourcePackages`, and `files` the report folder's files.
pub(super) fn custom_theme(
    collection: Option<&Value>,
    packages: Option<&Value>,
    files: &BTreeMap<String, String>,
) -> Option<ReportTheme> {
    let custom = collection?.get("customTheme")?;
    let name = custom.get("name")?.as_str()?;
    theme_file(name, is_shared(custom.get("type")), packages, files)
}

/// A theme among the report's resources.
pub(super) fn theme_file(
    name: &str,
    shared: bool,
    packages: Option<&Value>,
    files: &BTreeMap<String, String>,
) -> Option<ReportTheme> {
    let text = resource(name, shared, packages, files)?;
    let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    json.is_object().then(|| ReportTheme {
        name: json
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(name)
            .to_string(),
        json,
    })
}

/// The base theme among the resources of a report that has no theme collection.
pub(super) fn base_theme_name(packages: Option<&Value>) -> Option<String> {
    resource_items(packages, true)
        .find(|i| match i.get("type") {
            Some(Value::String(t)) => t == "BaseTheme",
            _ => i
                .get("path")
                .and_then(Value::as_str)
                .is_some_and(|p| p.starts_with("BaseThemes")),
        })
        .and_then(|i| Some(i.get("name")?.as_str()?.to_string()))
}

// --- Bookmarks ----------------------------------------------------------------------

/// Adds Power BI's bookmarks to a report whose pages are read. `list` has them one by
/// one, taken out of their groups.
pub(super) fn bookmarks(
    model: &Model,
    list: &[Value],
    ids: &Ids,
    report: &mut Report,
    skipped: &mut Vec<Skipped>,
) {
    let mut out: Vec<Bookmark> = Vec::new();
    let mut taken = HashSet::new();
    let mut held = 0;
    // Bookmarks that also show or hide visuals, which charted's don't.
    let mut display: Vec<String> = Vec::new();
    // And those with a slicer's choice that charted doesn't read.
    let mut unread: Vec<String> = Vec::new();
    let pages: HashMap<&str, &Page> = report.pages.iter().map(|p| (p.id.as_str(), p)).collect();
    for (i, b) in list.iter().enumerate() {
        let text = |k: &str| b.get(k).and_then(Value::as_str);
        let name = text("displayName").or(text("name")).unwrap_or("?");
        let option = |k: &str| b.pointer(&format!("/options/{k}")).and_then(Value::as_bool);
        let state = b.get("explorationState");
        let section = state
            .and_then(|s| s.get("activeSection"))
            .and_then(Value::as_str);
        let Some(page) = section.and_then(|s| pages.get(s)) else {
            skipped.push(Skipped {
                kind: "bookmark".into(),
                name: name.into(),
                reason: "the page it shows isn't in the report".into(),
                code: SkipCode::BookmarkParts,
            });
            continue;
        };
        let mut id = text("name").unwrap_or_default().to_string();
        if id.is_empty() || !taken.insert(id.clone()) {
            id = format!("bookmark-{i}");
            taken.insert(id.clone());
        }
        let mut own = Bookmark {
            id,
            name: name.into(),
            page: page.id.clone(),
            report_filters: report.filters.clone(),
            page_filters: page.settings.filters.clone(),
            visuals: BTreeMap::new(),
        };
        let shown = state
            .and_then(|s| s.get("sections"))
            .and_then(|s| s.get(&page.id));
        let containers = || {
            let c = shown.and_then(|s| s.get("visualContainers"));
            c.and_then(Value::as_object).into_iter().flatten()
        };
        // "Data" off: it leaves filters, slicers and sorting as they are, for which
        // the report's own stand in.
        if option("suppressData") != Some(true) {
            // Those that were there have their names, others the field they are on.
            let entries = |v: Option<&Value>| {
                let f = v?.get("filters")?;
                let named = f.get("byName").and_then(Value::as_object);
                let named = named.into_iter().flat_map(|o| o.values());
                let others = f.get("byExpr").and_then(Value::as_array);
                Some(Value::Array(
                    named.chain(others.into_iter().flatten()).cloned().collect(),
                ))
            };
            let mut merge = |base: &mut Vec<ReportFilter>, v: Option<&Value>, owner: &str| {
                let list = entries(v);
                merge(
                    base,
                    plain_filters(model, list.as_ref(), owner, name, skipped),
                );
            };
            merge(&mut own.report_filters, state, &own.id);
            merge(&mut own.page_filters, shown, &format!("{}-page", own.id));
            let targets: Option<HashSet<&str>> = (option("applyOnlyToTargetVisuals") == Some(true))
                .then(|| {
                    let t = b.pointer("/options/targetVisualNames");
                    let t = t.and_then(Value::as_array).into_iter().flatten();
                    t.filter_map(Value::as_str).collect()
                });
            for (theirs, c) in containers() {
                if targets
                    .as_ref()
                    .is_some_and(|t| !t.contains(theirs.as_str()))
                {
                    continue;
                }
                let Some(v) = ids.of(&page.id, theirs).and_then(|id| page.visual(id)) else {
                    continue;
                };
                let mut filters = v.filters.clone();
                merge(&mut filters, Some(c), &format!("{}-{}", own.id, v.id));
                let single = c.get("singleVisual");
                let objects = single.and_then(|s| s.pointer("/objects/merge"));
                let sort = single
                    .and_then(|s| s.pointer("/orderBy/0"))
                    .and_then(|s| sort_of(model, &v.roles, s));
                held += filters.len();
                let sliced = v.roles.values().flatten().next();
                let selection = slicer_choice(model, objects, sliced).unwrap_or_else(|()| {
                    unread.push(own.name.clone());
                    None
                });
                own.visuals.insert(
                    v.id.clone(),
                    VisualState {
                        filters,
                        selection,
                        sort: sort.or_else(|| v.sort.clone()),
                        drill: single
                            .and_then(|s| drill_of(model, v, s.get("activeProjections")?))
                            .unwrap_or_else(|| v.drill.clone()),
                    },
                );
            }
        }
        held += own.report_filters.len() + own.page_filters.len() + 1;
        if held > MAX_BOOKMARK_FILTERS {
            skipped.push(Skipped {
                kind: "bookmark".into(),
                name: name.into(),
                reason: "the report has more bookmarks than an import reads".into(),
                code: SkipCode::BookmarkParts,
            });
            break;
        }
        let hides = page.visuals.iter().any(|v| v.hidden)
            || containers().any(|(_, c)| {
                c.pointer("/singleVisual/display/mode")
                    .and_then(Value::as_str)
                    == Some("hidden")
            });
        if hides && option("suppressDisplay") != Some(true) {
            display.push(own.name.clone());
        }
        out.push(own);
    }
    unread.dedup();
    let mut tell = |mut names: Vec<String>, reason: &str| {
        if names.is_empty() {
            return;
        }
        let more = names.len().saturating_sub(5);
        names.truncate(5);
        let mut name = names.join(", ");
        if more > 0 {
            name.push_str(&format!(" and {more} more"));
        }
        skipped.push(Skipped {
            kind: "bookmark".into(),
            name,
            reason: reason.into(),
            code: SkipCode::BookmarkParts,
        });
    };
    tell(
        display,
        "showing and hiding visuals isn't part of charted's bookmarks; the page, filters, slicers and sorting are",
    );
    tell(
        unread,
        "charted doesn't read what one of its slicers had chosen, so the bookmark clears that slicer",
    );
    report.bookmarks = out;
}

/// How far a bookmark has a visual drilled down: the levels it lists as active, by role.
fn drill_of(model: &Model, v: &Visual, active: &Value) -> Option<Vec<DrillStep>> {
    let levels = v.roles.get(drill_role(&v.visual_type)?)?;
    let on: Vec<Projection> = active
        .as_object()?
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|f| projection(model, f, &BTreeMap::new()))
        .collect();
    let shown: Vec<bool> = levels
        .iter()
        .map(|l| on.iter().any(|p| p.field == l.field))
        .collect();
    shown.contains(&true).then(|| drill_to(&shown))
}

/// Puts a bookmark's filters into the report's: one on the same field takes its place,
/// and one on another field is added when it filters.
fn merge(base: &mut Vec<ReportFilter>, theirs: Vec<ReportFilter>) {
    for f in theirs {
        match base.iter_mut().find(|b| b.field.field == f.field.field) {
            Some(b) => b.filter = f.filter,
            None if f.is_active() => base.push(f),
            None => {}
        }
    }
}

/// A sort (`{Direction, Expression}`, 1 ascending and 2 descending) as charted's, when
/// what it sorts by is in the visual.
fn sort_of(
    model: &Model,
    roles: &BTreeMap<String, Vec<Projection>>,
    s: &Value,
) -> Option<VisualSort> {
    visual_sort(
        model,
        roles,
        s.get("Expression")?,
        s.get("Direction").and_then(Value::as_u64) == Some(2),
    )
}

/// The bookmarks in a list, with those inside groups in their place.
pub(super) fn flatten(list: Option<&Value>) -> Vec<Value> {
    fn add(list: &Value, out: &mut Vec<Value>) {
        for b in list.as_array().into_iter().flatten() {
            match b.get("children") {
                Some(c) if c.is_array() => add(c, out),
                _ => out.push(b.clone()),
            }
        }
    }
    let mut out = Vec::new();
    if let Some(l) = list {
        add(l, &mut out);
    }
    out
}

/// The same for PBIR's list, which only names them.
pub(super) fn flatten_names(list: Option<&Value>) -> Vec<String> {
    let list = flatten(list);
    let name = |b: &Value| {
        b.as_str()
            .or_else(|| b.get("name")?.as_str())
            .map(str::to_string)
    };
    list.iter().filter_map(name).collect()
}
