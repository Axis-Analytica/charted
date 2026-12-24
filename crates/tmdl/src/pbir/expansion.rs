//! Which rows of a matrix are open, and how far down its columns go.
//!
//! Power BI marks the levels shown as `active`, and keeps in `expansionStates` for each
//! level whether its members start open, with a tree of the members that are the other way
//! round. charted keeps the same in the visual's `expansion` object:
//!
//! - `rows`: for each row field, whether its members are open;
//! - `toggled`: the paths of members (their values as text) that aren't as their level is;
//! - `columns`: how many of the column fields are shown.
use super::*;

pub(super) const EXPANSION: &str = "expansion";

/// Most members opened one by one that are read.
const MAX_TOGGLED: usize = 5_000;

/// A level of a matrix as the file has it: the field, its name there, and if it is shown.
pub(super) struct Level {
    pub query_ref: String,
    pub active: bool,
}

/// What the file says is open, and how many members it opens or closes that can't be told.
#[derive(Default)]
pub(super) struct Read {
    pub object: Option<Value>,
    pub lost: usize,
}

/// `rows` and `columns` are the levels that came in, in order; `fields` the row fields.
pub(super) fn read(
    model: &Model,
    vis: &Value,
    rows: &[Level],
    columns: &[Level],
    fields: &[Projection],
) -> Read {
    let mut out = serde_json::Map::new();
    let state = states(vis, "Rows");
    let levels: &[Value] = state
        .and_then(|s| s.get("levels")?.as_array())
        .map_or(&[], Vec::as_slice);
    let named = |l: &Value, r: &Level| {
        let refs = l.get("queryRefs").and_then(Value::as_array);
        refs.is_some_and(|q| q.iter().any(|q| q.as_str() == Some(&r.query_ref)))
    };
    // Open down to the last level shown, unless the level says for itself.
    let last = rows.iter().rposition(|r| r.active).unwrap_or(0);
    let open: Vec<bool> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let said = levels.iter().find(|l| named(l, r));
            i + 1 < rows.len()
                && said.map_or(i < last, |l| {
                    l.get("isCollapsed").and_then(Value::as_bool) != Some(true)
                })
        })
        .collect();
    // A member is known by its values from the top, so a level that didn't come in, or that
    // is told apart by another column, leaves nothing to know it by.
    let known = |depth: usize| {
        let (Some(l), Some(r), Some(f)) = (levels.get(depth), rows.get(depth), fields.get(depth))
        else {
            return false;
        };
        let keys = l.get("identityKeys").and_then(Value::as_array);
        let own = keys.is_some_and(|k| {
            k.len() == 1
                && projection(model, &k[0], &BTreeMap::new()).is_some_and(|p| p.field == f.field)
        });
        named(l, r) && own
    };
    let depth = (0..rows.len())
        .take_while(|d| known(*d))
        .count()
        .min(rows.len().saturating_sub(1));
    let mut toggled = Vec::new();
    let mut lost = 0;
    if let Some(root) = state.and_then(|s| s.get("root")) {
        toggles(root, depth, &mut Vec::new(), &mut toggled, &mut lost);
    }
    if open.contains(&true) || !toggled.is_empty() {
        out.insert("rows".into(), json!(open));
    }
    if !toggled.is_empty() {
        out.insert("toggled".into(), json!(toggled));
    }
    if let Some(last) = columns.iter().rposition(|c| c.active)
        && last + 1 < columns.len()
    {
        out.insert("columns".into(), json!(last + 1));
    }
    Read {
        object: (!out.is_empty()).then_some(Value::Object(out)),
        lost,
    }
}

fn states<'a>(vis: &'a Value, role: &str) -> Option<&'a Value> {
    let all = vis.get("expansionStates")?.as_array()?;
    all.iter().find(|s| {
        let roles = s.get("roles").and_then(Value::as_array);
        roles.is_some_and(|r| r.iter().any(|r| r.as_str() == Some(role)))
    })
}

fn toggles(
    node: &Value,
    depth: usize,
    path: &mut Vec<Option<String>>,
    out: &mut Vec<Vec<Option<String>>>,
    lost: &mut usize,
) {
    let children = node.get("children").and_then(Value::as_array);
    for c in children.into_iter().flatten() {
        let values = c.get("identityValues").and_then(Value::as_array);
        let key = match values.map(Vec::as_slice) {
            Some([one]) if path.len() < depth => literal_text(one),
            _ => None,
        };
        let on = c.get("isToggled").and_then(Value::as_bool) == Some(true);
        let Some(key) = key.filter(|_| out.len() < MAX_TOGGLED) else {
            *lost += usize::from(on);
            continue;
        };
        path.push(key);
        if on {
            out.push(path.clone());
        }
        toggles(c, depth, path, out, lost);
        path.pop();
    }
}

/// What is open, of a visual.
struct Open {
    rows: Vec<bool>,
    toggled: Vec<Vec<Option<String>>>,
    columns: usize,
}

fn open_of(v: &Visual) -> Option<Open> {
    let count = |r: &str| v.roles.get(r).map_or(0, Vec::len);
    let object = v
        .objects
        .get(EXPANSION)
        .filter(|_| v.visual_type == "matrix")?;
    let get = |k: &str| object.get(k).cloned().unwrap_or_default();
    let mut rows: Vec<bool> = serde_json::from_value(get("rows")).unwrap_or_default();
    rows.resize(count("rows"), false);
    if let Some(last) = rows.last_mut() {
        *last = false;
    }
    let columns = get("columns").as_u64().map(|n| n as usize);
    Some(Open {
        toggled: serde_json::from_value(get("toggled")).unwrap_or_default(),
        columns: columns
            .unwrap_or(usize::MAX)
            .clamp(1, count("columns").max(1)),
        rows,
    })
}

/// Whether a matrix shows level `i` of a role (`rows` or `columns`), when it says.
pub(super) fn active(v: &Visual, role: &str, i: usize) -> Option<bool> {
    let open = open_of(v)?;
    match role {
        "rows" => {
            // The deepest member that is open shows the level under it.
            let deepest = open.toggled.iter().map(Vec::len).max().unwrap_or(0);
            let by_level = open.rows.iter().take_while(|o| **o).count();
            Some(i <= deepest.max(by_level))
        }
        "columns" => Some(i < open.columns),
        _ => None,
    }
}

/// Writes a matrix's `expansionStates`.
pub(super) fn write(model: &Model, v: &Visual, visual: &mut Value) {
    let Some(open) = open_of(v) else {
        return;
    };
    let mut states = Vec::new();
    let level = |p: &Projection, open: bool| -> Option<Value> {
        let (field, query_ref, _) = field_expr(model, p)?;
        let mut l = json!({ "queryRefs": [query_ref], "identityKeys": [field], "isPinned": true });
        if !open {
            l["isCollapsed"] = json!(true);
        }
        Some(l)
    };
    let fields = |r: &str| v.roles.get(r).map_or(&[][..], Vec::as_slice);
    let rows = fields("rows");
    if rows.len() > 1 {
        let levels: Vec<Value> = rows
            .iter()
            .zip(&open.rows)
            .filter_map(|(p, o)| level(p, *o))
            .collect();
        let mut root = json!({});
        for path in &open.toggled {
            if path.len() < rows.len() {
                insert(model, rows, path, &mut root);
            }
        }
        states.push(json!({ "roles": ["Rows"], "levels": levels, "root": root }));
    }
    let columns = fields("columns");
    if columns.len() > 1 {
        let levels: Vec<Value> = columns
            .iter()
            .enumerate()
            .filter_map(|(i, p)| level(p, i + 1 < open.columns))
            .collect();
        states.push(json!({ "roles": ["Columns"], "levels": levels, "root": {} }));
    }
    if !states.is_empty() {
        visual["expansionStates"] = json!(states);
    }
}

/// Puts a member that is toggled into the tree of them.
fn insert(model: &Model, rows: &[Projection], path: &[Option<String>], root: &mut Value) {
    let mut at = root;
    for (p, key) in rows.iter().zip(path) {
        let id = json!([literal_for(model, p, key)]);
        if !at["children"].is_array() {
            at["children"] = json!([]);
        }
        let Some(list) = at["children"].as_array_mut() else {
            return;
        };
        let i = list.iter().position(|c| c["identityValues"] == id);
        let i = i.unwrap_or_else(|| {
            list.push(json!({ "identityValues": id }));
            list.len() - 1
        });
        at = &mut list[i];
    }
    at["isToggled"] = json!(true);
}
