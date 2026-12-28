//! What was changed in Power BI since charted exported a report.
//!
//! An export has everything twice: in Power BI's own terms, and as charted has it, in
//! annotations that Power BI keeps when it saves. The second says more, and is out of date
//! as soon as somebody edits the report there. So the report is read a second time without
//! its annotations, and so is what charted would write for them: where the two readings
//! differ, somebody changed it, and Power BI's is what the report is now.
//!
//! Formatting has a finer way of its own (`format::merge`), which has been before this.
use std::collections::{BTreeMap, HashSet};

use super::expansion::EXPANSION;
use super::parts::Ids;
use super::*;

/// Settings of a visual that aren't formatting, by their object here.
const SETTINGS: &[&str] = &["action", "syncGroup", EXPANSION];

/// The report as charted's annotations have it.
fn noted(files: &BTreeMap<String, String>) -> Option<Report> {
    let json = |text: &str| -> Option<Value> {
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    };
    let own: Value = annotation_of(
        &json(files.get("definition/report.json")?)?,
        "chartedReport",
    )?;
    let part = |name: &str| own.get(name).cloned().unwrap_or_default();
    let mut out = Report {
        filters: serde_json::from_value(part("filters")).unwrap_or_default(),
        bookmarks: serde_json::from_value(part("bookmarks")).unwrap_or_default(),
        theme: serde_json::from_value(part("theme")).unwrap_or_default(),
        base_theme: own["baseTheme"].as_str().map(str::to_string),
        ..Default::default()
    };
    let mut recent = false;
    for (path, text) in files {
        let Some(name) = (path.strip_prefix("definition/pages/"))
            .and_then(|p| p.strip_suffix("/page.json"))
            .filter(|n| !n.contains('/'))
        else {
            continue;
        };
        let Some(settings) = json(text).and_then(|p| annotation_of(&p, "chartedPage")) else {
            continue;
        };
        let prefix = format!("definition/pages/{name}/visuals/");
        let mut have = HashSet::new();
        let visuals = (files.range(prefix.clone()..))
            .take_while(|(k, _)| k.starts_with(&prefix))
            .filter_map(|(_, t)| json(t))
            .filter_map(|v| {
                recent |= annotation_of::<Value>(&v, "chartedFormat").is_some();
                annotation_of::<Visual>(&v, "chartedVisual")
            })
            // One copied in Power BI has the annotation of the first.
            .filter(|v| have.insert(short(&v.id)))
            .collect();
        out.pages.push(Page {
            id: name.to_string(),
            settings,
            visuals,
        });
    }
    // Older exports didn't write all of it in Power BI's terms: what is missing there
    // says nothing.
    recent.then_some(out)
}

fn plain(files: impl IntoIterator<Item = (String, String)>) -> BTreeMap<String, String> {
    let bare = |(path, text): (String, String)| {
        if path.starts_with("definition/")
            && text.contains("\"annotations\"")
            && let Ok(mut v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
            && let Some(o) = v.as_object_mut()
        {
            o.remove("annotations");
            return (path, v.to_string());
        }
        (path, text)
    };
    files.into_iter().map(bare).collect()
}

/// The filters now: ours where Power BI's are still what an export of them says, and
/// Power BI's where they aren't.
fn filters(ours: &mut Vec<ReportFilter>, now: &[ReportFilter], wrote: &[ReportFilter]) -> bool {
    // Power BI lists every field of a visual, most without a condition.
    let active = |all: &[ReportFilter]| -> Vec<ReportFilter> {
        all.iter().filter(|f| f.is_active()).cloned().collect()
    };
    let (now, wrote) = (active(now), active(wrote));
    let same = |a: &ReportFilter, b: &ReportFilter| {
        a.id == b.id && a.field.field == b.field.field && a.filter == b.filter
    };
    if now.len() == wrote.len() && now.iter().all(|f| wrote.iter().any(|w| same(f, w))) {
        return false;
    }
    let written = |f: &ReportFilter| {
        let id = short(&f.id);
        (wrote.iter().find(|w| w.id == id))
            // A filter on a drill-through field goes under that field's name.
            .or_else(|| wrote.iter().find(|w| w.field.field == f.field.field))
    };
    let mut out: Vec<ReportFilter> = Vec::new();
    for f in &now {
        let kept = wrote.iter().find(|w| same(f, w)).and_then(|w| {
            (ours.iter()).find(|o| o.is_active() && written(o).is_some_and(|x| x.id == w.id))
        });
        out.push(kept.unwrap_or(f).clone());
    }
    // What Power BI can't say was named when it was exported, and can't be changed there.
    for f in ours.iter() {
        let said = f.is_active() && written(f).is_some();
        if !said && !out.iter().any(|o| o.id == f.id || short(&f.id) == o.id) {
            out.push(f.clone());
        }
    }
    *ours = out;
    true
}

fn take<T: PartialEq + Clone>(ours: &mut T, now: &T, wrote: &T) -> bool {
    let changed = now != wrote;
    if changed {
        ours.clone_from(now);
    }
    changed
}

fn visual(ours: &mut Visual, now: &Visual, wrote: &Visual) {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let (p, n, w) = (&mut ours.position, &now.position, &wrote.position);
    for (ours, now, wrote) in [
        (&mut p.x, n.x, w.x),
        (&mut p.y, n.y, w.y),
        (&mut p.width, n.width, w.width),
        (&mut p.height, n.height, w.height),
    ] {
        if !near(now, wrote) {
            *ours = now;
        }
    }
    take(&mut p.z, &n.z, &w.z);
    let kind = take(&mut ours.visual_type, &now.visual_type, &wrote.visual_type);
    if now.roles != wrote.roles || kind {
        ours.roles.clone_from(&now.roles);
        ours.sort.clone_from(&now.sort);
        ours.drill.clone_from(&now.drill);
    } else {
        take(&mut ours.sort, &now.sort, &wrote.sort);
        take(&mut ours.drill, &now.drill, &wrote.drill);
    }
    filters(&mut ours.filters, &now.filters, &wrote.filters);
    if take(&mut ours.selection, &now.selection, &wrote.selection)
        && let Some(style) = now.objects.get("slicer").and_then(|s| s.get("style"))
        && matches!(now.selection, Some(FilterKind::Advanced { .. }))
    {
        format::set(&mut ours.objects, ("slicer", "style"), style.clone());
    }
    take(&mut ours.hidden, &now.hidden, &wrote.hidden);
    for key in SETTINGS {
        let (n, w) = (now.objects.get(*key), wrote.objects.get(*key));
        if n != w {
            match n {
                Some(n) => ours.objects.insert((*key).into(), n.clone()),
                None => ours.objects.remove(*key),
            };
        }
    }
}

fn page(ours: &mut PageSettings, now: &PageSettings, wrote: &PageSettings) {
    take(&mut ours.name, &now.name, &wrote.name);
    take(&mut ours.width, &now.width, &wrote.width);
    take(&mut ours.height, &now.height, &wrote.height);
    take(&mut ours.hidden, &now.hidden, &wrote.hidden);
    take(&mut ours.tooltip, &now.tooltip, &wrote.tooltip);
    take(
        &mut ours.tooltip_fields,
        &now.tooltip_fields,
        &wrote.tooltip_fields,
    );
    take(
        &mut ours.drillthrough,
        &now.drillthrough,
        &wrote.drillthrough,
    );
    take(
        &mut ours.keep_all_filters,
        &now.keep_all_filters,
        &wrote.keep_all_filters,
    );
    filters(&mut ours.filters, &now.filters, &wrote.filters);
}

/// Puts what was changed in Power BI into the report read from charted's annotations.
pub(super) fn put_in(
    model: &Model,
    files: &BTreeMap<String, String>,
    out: &mut Report,
    ids: &Ids,
    skipped: &mut Vec<Skipped>,
) {
    let Some(own) = noted(files) else { return };
    let theme = own.theme.clone();
    let mut exported = model.clone();
    exported.report = own;
    let (mut now_says, mut wrote_says) = (Vec::new(), Vec::new());
    let now = read_files(model, &plain(files.clone()), &mut now_says);
    let wrote = read_files(model, &plain(report_files(&exported)), &mut wrote_says);
    let (Ok((now, now_ids)), Ok((wrote, wrote_ids))) = (now, wrote) else {
        return;
    };
    // The names of the visuals on a page, as both readings have them.
    let named = |page: &str| -> Vec<(String, String)> {
        let names = now_ids.on(page).into_iter();
        (names.filter_map(|(name, id)| Some((ids.of(page, &name)?.clone(), id)))).collect()
    };
    let mut gone = Vec::new();
    for p in &mut out.pages {
        let (Some(n), Some(w)) = (now.page(&p.id), wrote.page(&p.id)) else {
            continue;
        };
        page(&mut p.settings, &n.settings, &w.settings);
        let names = named(&p.id);
        for v in &mut p.visuals {
            // What it was written as: by its own name, or for a copy by the first one's.
            let of_file = |x: &Visual| {
                files
                    .get(&format!(
                        "definition/pages/{}/visuals/{}/visual.json",
                        p.id, x.id
                    ))
                    .and_then(|t| serde_json::from_str::<Value>(t).ok())
                    .and_then(|f| annotation_of::<Visual>(&f, "chartedVisual"))
            };
            let theirs =
                (names.iter().find(|(ours, _)| *ours == v.id)).and_then(|(_, id)| n.visual(id));
            let first = theirs
                .and_then(of_file)
                .map_or_else(|| short(&v.id), |x| short(&x.id));
            let Some(was) = wrote_ids.of(&p.id, &first).and_then(|id| w.visual(id)) else {
                // Only charted has this kind of visual.
                continue;
            };
            match theirs {
                Some(t) => visual(v, t, was),
                // It is another kind now, one charted doesn't have. The report says so.
                None => gone.push(v.id.clone()),
            }
        }
        p.visuals.retain(|v| !gone.contains(&v.id));
        p.visuals.sort_by_key(|v| v.position.z);
        let on_page = |list: &[Interaction], to_ours: &dyn Fn(&str) -> Option<String>| {
            let one = |i: &Interaction| {
                Some(Interaction {
                    source: to_ours(&i.source)?,
                    target: to_ours(&i.target)?,
                    kind: i.kind,
                })
            };
            list.iter().filter_map(one).collect::<Vec<_>>()
        };
        let mut a = on_page(&n.settings.interactions, &|id| {
            let of = names.iter().find(|(_, theirs)| theirs == id)?;
            Some(of.0.clone())
        });
        let b = on_page(&w.settings.interactions, &|id| Some(id.to_string()));
        if a != b {
            a.retain(|i| p.visuals.iter().any(|v| v.id == i.source));
            p.settings.interactions = a;
        }
    }
    filters(&mut out.filters, &now.filters, &wrote.filters);
    // A report without a theme of its own is exported in the app's, which nothing here
    // knows, so a theme chosen in Power BI can't be told from it.
    if theme.is_some() {
        take(&mut out.theme, &now.theme, &wrote.theme);
    }
    bookmarks(out, &now, &wrote);
    let told = |s: &Skipped| {
        matches!(
            s.code,
            SkipCode::FilterCondition | SkipCode::VisualType | SkipCode::VisualFields
        )
    };
    for s in now_says.into_iter().filter(told) {
        if !wrote_says.contains(&s) && !skipped.contains(&s) {
            skipped.push(s);
        }
    }
}

fn bookmarks(out: &mut Report, now: &Report, wrote: &Report) {
    if now.bookmarks == wrote.bookmarks {
        return;
    }
    let ours = std::mem::take(&mut out.bookmarks);
    for b in &now.bookmarks {
        let same = wrote.bookmarks.iter().any(|w| w == b);
        let kept = ours.iter().find(|o| same && short(&o.id) == b.id);
        out.bookmarks.push(kept.unwrap_or(b).clone());
    }
}
