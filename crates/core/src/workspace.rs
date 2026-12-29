//! How charted itself is laid out, per user: named profiles (Standard, Report + model,
//! Two report pages, and the user's own), each a [`Layout`] of where the panes go (docked
//! left, right or along the bottom, floating, or hidden), an optional second view beside the first, and the
//! commands hidden from toolbars and menus. Kept in `<state dir>/workspace.json`, with its
//! own undo (layout isn't the project's), and changed by the user or their agent.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Place {
    Left,
    Right,
    /// Along the bottom, under the page and between the panes on the sides.
    Bottom,
    Float,
    Hidden,
}

/// Where a floating pane is, in pixels from the top left of the report area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FloatRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PaneLayout {
    pub place: Place,
    /// Where a hidden pane shows when it is opened again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub home: Option<Place>,
    /// Which spot it has in its place, in reading order. Panes of one place with the same
    /// number share the spot, as tabs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub slot: Option<u32>,
    /// The tab in front, where panes share a spot (the first when none says so).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub front: Option<bool>,
    /// A pane's width at a side, when the user resized it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub width: Option<f64>,
    /// Its share of the bottom edge against the panes beside it there (1 when not set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub share: Option<f64>,
    /// Where it floats (kept while docked, so floating again puts it back).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub float: Option<FloatRect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ViewKind {
    Report,
    Data,
    Model,
    Query,
}

/// A second view beside the one picked in the rail; a second report shows its own page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Split {
    pub view: ViewKind,
    /// The first view's share of the width (0.2–0.8).
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Layout {
    /// By pane: bookmarks, selection, sync, filters, visualizations, fields, agent. A pane
    /// not listed takes its default place.
    #[serde(default)]
    pub panes: BTreeMap<String, PaneLayout>,
    /// How high the panes along the bottom are, when the user resized them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bottom_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub split: Option<Split>,
    /// Commands left out of toolbars and menus (still in the command palette).
    #[serde(default)]
    pub hidden: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// The built-in profile it started as (it can be reset to it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub builtin: Option<String>,
    pub layout: Layout,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Workspace {
    pub profiles: Vec<Profile>,
    /// The profile in use, by id.
    pub active: String,
    /// What the file was written as ([`VERSION`]; none before there were versions).
    #[serde(default)]
    pub version: u32,
}

/// The layouts' version. 2: the bottom edge, tabs and an order, and a default with fewer
/// panes beside each other. 3: a default with Visualizations on the left, Fields on the right
/// and the agent along the bottom. A layout from before that stays as its user had it
/// ([`carry`], [`carry_2`]).
const VERSION: u32 = 3;

/// A command the user can hide, as the UI lists it (for the agent's `list_commands`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CommandInfo {
    pub id: String,
    pub label: String,
    /// Where it shows: "report toolbar", "file menu", "top bar".
    pub place: String,
    /// How often the user has used it on this machine.
    pub uses: u32,
}

/// The panes, in the order they dock.
pub const PANES: &[&str] = &[
    "bookmarks",
    "selection",
    "sync",
    "filters",
    "visualizations",
    "fields",
    "agent",
];

/// A pane when the layout doesn't say: Filters and Visualizations share a spot on the left,
/// as tabs, Fields is on the right, and the agent along the bottom, where a 16:9 page leaves
/// room. The rest are closed, and open as tabs with Fields: they are used beside the format
/// settings of a visual, not in place of them.
pub fn default_pane(pane: &str) -> PaneLayout {
    let (place, home) = match pane {
        "filters" | "visualizations" => (Place::Left, None),
        "fields" => (Place::Right, None),
        "agent" => (Place::Bottom, None),
        _ => (Place::Hidden, Some(Place::Right)),
    };
    pane_at(pane, place, home, 0)
}

fn pane_at(pane: &str, place: Place, home: Option<Place>, slot: u32) -> PaneLayout {
    PaneLayout {
        place,
        home,
        slot: Some(slot),
        front: (pane == "visualizations").then_some(true),
        width: None,
        share: None,
        float: None,
    }
}

/// What [`default_pane`] was in version 2: everything on the right, the agent closed.
fn default_pane_2(pane: &str) -> PaneLayout {
    match pane {
        "filters" | "visualizations" => pane_at(pane, Place::Right, None, 0),
        "fields" => pane_at(pane, Place::Right, None, 1),
        "agent" => pane_at(pane, Place::Hidden, Some(Place::Bottom), 0),
        _ => pane_at(pane, Place::Hidden, Some(Place::Left), 0),
    }
}

/// `pane` as the layout has it, its spot included.
pub fn pane_of(l: &Layout, pane: &str) -> PaneLayout {
    let default = default_pane(pane);
    match l.panes.get(pane) {
        None => default,
        Some(p) => PaneLayout {
            slot: p.slot.or(default.slot),
            ..p.clone()
        },
    }
}

/// The place a pane has, or goes back to when it is opened.
fn home(pane: &str, p: &PaneLayout) -> Place {
    match (p.place, p.home) {
        (Place::Hidden, Some(h)) if h != Place::Hidden => h,
        (Place::Hidden, _) => default_pane(pane).home.unwrap_or(Place::Right),
        (place, _) => place,
    }
}

/// The spots of a place in reading order, each with the panes that share it. Hidden panes
/// keep theirs, so that they open where they were.
fn spots(l: &Layout, place: Place) -> Vec<Vec<&'static str>> {
    let mut by: BTreeMap<u32, Vec<&'static str>> = BTreeMap::new();
    for pane in PANES {
        let p = pane_of(l, pane);
        if home(pane, &p) == place {
            by.entry(p.slot.unwrap_or(0)).or_default().push(pane);
        }
    }
    by.into_values().collect()
}

/// The panes that show where `pane` does (itself included), and the one in front.
pub fn tabs_of(l: &Layout, pane: &str) -> (Vec<&'static str>, Option<&'static str>) {
    let place = pane_of(l, pane).place;
    let shown: Vec<_> = spots(l, place)
        .into_iter()
        .find(|s| s.contains(&pane))
        .unwrap_or_default()
        .into_iter()
        .filter(|p| pane_of(l, p).place != Place::Hidden)
        .collect();
    let front = shown
        .iter()
        .find(|p| pane_of(l, p).front == Some(true))
        .or(shown.first())
        .copied();
    (shown, front)
}

/// Where a pane goes beside another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Beside {
    Before,
    After,
    /// In the same spot, as tabs.
    Tabs,
}

/// The pane another one is put beside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Near {
    pub pane: String,
    pub how: Beside,
}

fn known(pane: &str) -> Result<&'static str, String> {
    PANES
        .iter()
        .find(|p| **p == pane)
        .copied()
        .ok_or_else(|| format!("there's no pane {pane}; panes: {}", PANES.join(", ")))
}

/// `l` with `pane` moved. With `near`, beside that pane, wherever it is; otherwise to
/// `place`: next to the page at a side, last along the bottom.
pub fn move_pane(
    l: &Layout,
    pane: &str,
    place: Place,
    near: Option<&Near>,
    float: Option<FloatRect>,
) -> Result<Layout, String> {
    let pane = known(pane)?;
    let mut out = l.clone();
    let mut p = pane_of(l, pane);
    if place == Place::Hidden {
        p.home = Some(home(pane, &p));
        p.place = Place::Hidden;
        out.panes.insert(pane.into(), p);
        return Ok(out);
    }
    let near = match near {
        None => None,
        Some(n) => {
            let other = known(&n.pane)?;
            if other == pane {
                return Err(format!("{pane} can't go beside itself"));
            }
            let at = pane_of(l, other);
            if at.place == Place::Hidden {
                return Err(format!("the {other} pane is hidden; show it first"));
            }
            Some((other, n.how, at))
        }
    };
    let place = near.as_ref().map_or(place, |(_, _, at)| at.place);
    let mut row = spots(l, place);
    for s in &mut row {
        s.retain(|x| *x != pane);
    }
    row.retain(|s| !s.is_empty());
    p.place = place;
    p.home = None;
    p.front = Some(true);
    if let Some(f) = float {
        p.float = Some(f);
    }
    match &near {
        Some((other, how, at)) => {
            let i = row.iter().position(|s| s.contains(other)).unwrap_or(0);
            match how {
                Beside::Before => row.insert(i, vec![pane]),
                Beside::After => row.insert(i + 1, vec![pane]),
                Beside::Tabs => {
                    p.width = at.width;
                    p.share = at.share;
                    if place == Place::Float {
                        p.float = at.float;
                    }
                    row[i].push(pane);
                }
            }
        }
        None if place == Place::Right => row.insert(0, vec![pane]),
        None => row.push(vec![pane]),
    }
    if place == Place::Float && p.float.is_none() {
        p.float = Some(DEFAULT_FLOAT);
    }
    out.panes.insert(pane.into(), p);
    for (i, spot) in row.iter().enumerate() {
        for x in spot {
            let mut q = pane_of(&out, x);
            q.slot = Some(i as u32);
            if *x != pane && spot.contains(&pane) {
                q.front = None;
            }
            out.panes.insert((*x).into(), q);
        }
    }
    Ok(out)
}

/// `l` with `pane` open where it was last, and in front of the tabs it shares a spot with.
pub fn show_pane(l: &Layout, pane: &str) -> Result<Layout, String> {
    let pane = known(pane)?;
    let mut out = l.clone();
    let mut p = pane_of(l, pane);
    p.place = home(pane, &p);
    p.home = None;
    p.front = Some(true);
    if p.place == Place::Float && p.float.is_none() {
        p.float = Some(DEFAULT_FLOAT);
    }
    let place = p.place;
    out.panes.insert(pane.into(), p);
    for x in spots(l, place)
        .into_iter()
        .find(|s| s.contains(&pane))
        .unwrap_or_default()
    {
        let mut q = pane_of(&out, x);
        if x != pane && q.front.is_some() {
            q.front = None;
            out.panes.insert(x.into(), q);
        }
    }
    Ok(out)
}

/// Where a pane floats the first time.
pub const DEFAULT_FLOAT: FloatRect = FloatRect {
    x: 24.0,
    y: 24.0,
    width: 300.0,
    height: 460.0,
};

/// A layout from before version 2, saying what it meant then: each pane in a spot of its
/// own, in the order they docked, with Filters, Visualizations and Fields on the right
/// when it didn't say.
fn carry(mut l: Layout) -> Layout {
    for (i, pane) in PANES.iter().enumerate() {
        let shown = matches!(*pane, "filters" | "visualizations" | "fields");
        let p = l.panes.entry((*pane).into()).or_insert(PaneLayout {
            place: if shown { Place::Right } else { Place::Hidden },
            ..default_pane(pane)
        });
        p.slot = Some(i as u32);
        p.front = None;
        p.home = (p.place == Place::Hidden).then_some(Place::Right);
    }
    l
}

/// Whether nobody arranged the panes of a layout from before version 2: each is where it
/// was put to begin with, and as wide.
fn untouched(l: &Layout) -> bool {
    l.panes.iter().all(|(pane, p)| {
        let shown = matches!(pane.as_str(), "filters" | "visualizations" | "fields");
        p.place == if shown { Place::Right } else { Place::Hidden } && p.width.is_none()
    })
}

/// A layout of version 2, saying what it meant then where it didn't say.
fn carry_2(mut l: Layout) -> Layout {
    for pane in PANES {
        let was = default_pane_2(pane);
        let p = l.panes.entry((*pane).into()).or_insert(was.clone());
        p.slot = p.slot.or(was.slot);
    }
    l
}

/// Whether nobody arranged the panes of a layout of version 2. Opening and closing the panes
/// that were closed to begin with isn't arranging; moving or resizing one is, and closing one
/// that was open.
fn untouched_2(l: &Layout) -> bool {
    l.panes.iter().all(|(pane, p)| {
        let was = default_pane_2(pane);
        let same = match was.home {
            None => p.place == was.place,
            Some(home) => match p.place {
                Place::Hidden => p.home.is_none_or(|h| h == home),
                place => place == home,
            },
        };
        same && p.width.is_none() && p.slot.is_none_or(|s| Some(s) == was.slot)
    })
}

/// The built-in profiles: (id, name, layout).
pub fn builtins() -> Vec<(&'static str, &'static str, Layout)> {
    let split = |view| Some(Split { view, ratio: 0.5 });
    vec![
        ("standard", "Standard", Layout::default()),
        (
            "report-model",
            "Report + model",
            Layout {
                split: split(ViewKind::Model),
                ..Layout::default()
            },
        ),
        (
            "two-reports",
            "Two report pages",
            Layout {
                split: split(ViewKind::Report),
                ..Layout::default()
            },
        ),
    ]
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            profiles: builtins()
                .into_iter()
                .map(|(id, name, layout)| Profile {
                    id: id.into(),
                    name: name.into(),
                    builtin: Some(id.into()),
                    layout,
                })
                .collect(),
            active: "standard".into(),
            version: VERSION,
        }
    }
}

const FILE: &str = "workspace.json";

impl Workspace {
    pub fn read(state_dir: &Path) -> Self {
        let mut w: Workspace = std::fs::read(state_dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if w.profiles.is_empty() {
            w = Workspace::default();
        }
        if w.version < VERSION {
            for p in &mut w.profiles {
                // A built-in nobody arranged gets the new default; what someone saved under
                // a name stays as it looked.
                let (untouched, carry): (fn(&Layout) -> bool, fn(Layout) -> Layout) =
                    match w.version {
                        2 => (untouched_2, carry_2),
                        _ => (untouched, carry),
                    };
                if p.builtin.is_some() && untouched(&p.layout) {
                    p.layout.panes.clear();
                } else {
                    p.layout = carry(std::mem::take(&mut p.layout));
                }
            }
            w.version = VERSION;
        }
        if !w.profiles.iter().any(|p| p.id == w.active) {
            w.active = w.profiles[0].id.clone();
        }
        w
    }

    pub fn write(&self, state_dir: &Path) {
        let _ = std::fs::create_dir_all(state_dir);
        let tmp = state_dir.join(format!("{FILE}.part"));
        if std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(tmp, state_dir.join(FILE));
        }
    }

    pub fn active(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active)
            .unwrap_or(&self.profiles[0])
    }

    fn active_mut(&mut self) -> &mut Profile {
        let i = self
            .profiles
            .iter()
            .position(|p| p.id == self.active)
            .unwrap_or(0);
        &mut self.profiles[i]
    }

    /// A profile by id or (any case) name.
    pub fn find(&self, key: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == key).or_else(|| {
            self.profiles
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(key.trim()))
        })
    }
}

/// A layout as it is used: values in range, unknown panes dropped.
pub fn clean(mut l: Layout) -> Layout {
    l.panes.retain(|k, _| PANES.contains(&k.as_str()));
    for p in l.panes.values_mut() {
        p.width = p.width.map(|w| w.clamp(180.0, 640.0));
        p.share = p
            .share
            .filter(|s| s.is_finite())
            .map(|s| s.clamp(0.1, 10.0));
        if let Some(f) = &mut p.float {
            f.width = f.width.clamp(180.0, 1600.0);
            f.height = f.height.clamp(120.0, 1400.0);
            f.x = f.x.max(0.0);
            f.y = f.y.max(0.0);
        }
    }
    l.bottom_height = l.bottom_height.map(|h| h.clamp(120.0, 900.0));
    if let Some(s) = &mut l.split {
        s.ratio = if s.ratio.is_finite() {
            s.ratio.clamp(0.2, 0.8)
        } else {
            0.5
        };
    }
    l.hidden.sort();
    l.hidden.dedup();
    l
}

/// Whether two layouts differ only in which tabs are in front.
fn same_but_tabs(a: &Layout, b: &Layout) -> bool {
    let bare = |l: &Layout| {
        let mut l = l.clone();
        for pane in PANES {
            let p = PaneLayout {
                front: None,
                ..pane_of(&l, pane)
            };
            l.panes.insert((*pane).into(), p);
        }
        l
    };
    bare(a) == bare(b)
}

/// The workspace and its undo: each entry is the active profile's layout before a change,
/// with the agent request it belongs to (a request's changes undo as one).
#[derive(Debug, Clone, Default)]
pub struct Layouts {
    pub workspace: Workspace,
    undo: Vec<(String, Layout, Option<String>)>,
    redo: Vec<(String, Layout)>,
}

impl Layouts {
    pub fn read(state_dir: &Path) -> Self {
        Self {
            workspace: Workspace::read(state_dir),
            ..Self::default()
        }
    }

    pub fn can_undo(&self) -> bool {
        self.undo
            .last()
            .is_some_and(|(p, _, _)| *p == self.workspace.active)
    }

    pub fn can_redo(&self) -> bool {
        self.redo
            .last()
            .is_some_and(|(p, _)| *p == self.workspace.active)
    }

    /// Replaces the active profile's layout. `group`: the agent request it is part of.
    pub fn set(&mut self, layout: Layout, group: Option<&str>) {
        let layout = clean(layout);
        let active = self.workspace.active.clone();
        let p = self.workspace.active_mut();
        if p.layout == layout {
            return;
        }
        // Looking at another tab isn't a change to undo.
        if same_but_tabs(&p.layout, &layout) {
            p.layout = layout;
            return;
        }
        let old = std::mem::replace(&mut p.layout, layout);
        let joins = group.is_some()
            && self
                .undo
                .last()
                .is_some_and(|(id, _, g)| *id == active && g.as_deref() == group);
        if !joins {
            self.undo.push((active, old, group.map(str::to_string)));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        if !self.can_undo() {
            return false;
        }
        let (id, layout, _) = self.undo.pop().expect("checked");
        let p = self.workspace.active_mut();
        self.redo
            .push((id, std::mem::replace(&mut p.layout, layout)));
        true
    }

    pub fn redo(&mut self) -> bool {
        if !self.can_redo() {
            return false;
        }
        let (id, layout) = self.redo.pop().expect("checked");
        let p = self.workspace.active_mut();
        self.undo
            .push((id, std::mem::replace(&mut p.layout, layout), None));
        true
    }

    pub fn switch(&mut self, key: &str) -> Result<(), String> {
        let id = self
            .workspace
            .find(key)
            .ok_or_else(|| format!("there's no profile \"{key}\""))?
            .id
            .clone();
        self.workspace.active = id;
        Ok(())
    }

    /// A new profile, a copy of `from` (else the active one), made active.
    pub fn add(&mut self, name: &str, from: Option<&str>) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a profile needs a name".into());
        }
        if self
            .workspace
            .profiles
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(name))
        {
            return Err(format!("there's a profile \"{name}\" already"));
        }
        let layout = match from {
            Some(k) => self
                .workspace
                .find(k)
                .ok_or_else(|| format!("there's no profile \"{k}\""))?
                .layout
                .clone(),
            None => self.workspace.active().layout.clone(),
        };
        let id = uuid::Uuid::new_v4().to_string();
        self.workspace.profiles.push(Profile {
            id: id.clone(),
            name: name.into(),
            builtin: None,
            layout,
        });
        self.workspace.active = id.clone();
        Ok(id)
    }

    pub fn rename(&mut self, key: &str, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a profile needs a name".into());
        }
        let id = self
            .workspace
            .find(key)
            .ok_or_else(|| format!("there's no profile \"{key}\""))?
            .id
            .clone();
        if self
            .workspace
            .profiles
            .iter()
            .any(|p| p.id != id && p.name.eq_ignore_ascii_case(name))
        {
            return Err(format!("there's a profile \"{name}\" already"));
        }
        if let Some(p) = self.workspace.profiles.iter_mut().find(|p| p.id == id) {
            p.name = name.into();
        }
        Ok(())
    }

    pub fn delete(&mut self, key: &str) -> Result<(), String> {
        if self.workspace.profiles.len() <= 1 {
            return Err("there must be at least one profile".into());
        }
        let id = self
            .workspace
            .find(key)
            .ok_or_else(|| format!("there's no profile \"{key}\""))?
            .id
            .clone();
        self.workspace.profiles.retain(|p| p.id != id);
        self.undo.retain(|(p, _, _)| *p != id);
        self.redo.retain(|(p, _)| *p != id);
        if self.workspace.active == id {
            self.workspace.active = self.workspace.profiles[0].id.clone();
        }
        Ok(())
    }

    /// Puts a built-in profile back as it ships (an undoable layout change).
    pub fn reset(&mut self, key: &str) -> Result<(), String> {
        let p = self
            .workspace
            .find(key)
            .ok_or_else(|| format!("there's no profile \"{key}\""))?;
        let Some(b) = p.builtin.clone() else {
            return Err(format!("\"{}\" isn't a built-in profile", p.name));
        };
        let id = p.id.clone();
        let layout = builtins()
            .into_iter()
            .find(|(i, _, _)| *i == b)
            .map(|(_, _, l)| l)
            .unwrap_or_default();
        self.workspace.active = id;
        self.set(layout, None);
        Ok(())
    }
}

/// A profile saved to share (`.charted-workspace`): its name and layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileFile {
    format: String,
    version: u32,
    name: String,
    layout: Layout,
}

const PROFILE_FORMAT: &str = "charted-workspace";

impl Layouts {
    /// Writes a profile to a `.charted-workspace` file.
    pub fn export(&self, key: &str, path: &Path) -> Result<(), String> {
        let p = self
            .workspace
            .find(key)
            .ok_or_else(|| format!("there's no profile \"{key}\""))?;
        let file = ProfileFile {
            format: PROFILE_FORMAT.into(),
            version: VERSION,
            name: p.name.clone(),
            layout: p.layout.clone(),
        };
        let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        std::fs::write(path, json + "\n")
            .map_err(|e| format!("couldn't write {}: {e}", path.display()))
    }

    /// Adds the profile in a `.charted-workspace` file (renamed if the name is taken) and
    /// makes it active. Returns its id.
    pub fn import(&mut self, path: &Path) -> Result<String, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("couldn't read {}: {e}", path.display()))?;
        let file: ProfileFile = serde_json::from_str(&text)
            .map_err(|e| format!("{} isn't a layout profile: {e}", path.display()))?;
        if file.format != PROFILE_FORMAT {
            return Err(format!("{} isn't a layout profile", path.display()));
        }
        if file.version > VERSION {
            return Err(
                "this layout profile is from a newer charted; update charted to open it".into(),
            );
        }
        let base = match file.name.trim() {
            "" => "Imported",
            n => n,
        };
        let taken = |n: &str| {
            self.workspace
                .profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(n))
        };
        let mut name = base.to_string();
        let mut i = 2;
        while taken(&name) {
            name = format!("{base} ({i})");
            i += 1;
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.workspace.profiles.push(Profile {
            id: id.clone(),
            name,
            builtin: None,
            layout: clean(match file.version {
                VERSION.. => file.layout,
                2 => carry_2(file.layout),
                _ => carry(file.layout),
            }),
        });
        self.workspace.active = id.clone();
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floated(pane: &str) -> Layout {
        let mut l = Layout::default();
        l.panes.insert(
            pane.into(),
            PaneLayout {
                place: Place::Float,
                home: None,
                slot: Some(0),
                front: None,
                width: None,
                share: None,
                float: Some(FloatRect {
                    x: 10.0,
                    y: 10.0,
                    width: 300.0,
                    height: 400.0,
                }),
            },
        );
        l
    }

    #[test]
    fn layouts_undo_and_a_request_undoes_as_one() {
        let mut l = Layouts::default();
        assert!(!l.can_undo());
        l.set(floated("fields"), None);
        assert!(l.can_undo());
        l.set(floated("filters"), Some("g"));
        let mut both = floated("filters");
        both.hidden = vec!["align-left".into()];
        l.set(both.clone(), Some("g"));
        assert_eq!(l.workspace.active().layout, both);
        // The agent's two changes undo together, back to the user's.
        assert!(l.undo());
        assert_eq!(l.workspace.active().layout, floated("fields"));
        assert!(l.redo());
        assert_eq!(l.workspace.active().layout, both);
    }

    #[test]
    fn profiles_switch_copy_rename_reset_and_delete() {
        let mut l = Layouts::default();
        assert_eq!(l.workspace.profiles.len(), 3);
        l.switch("Report + model").unwrap();
        assert_eq!(
            l.workspace.active().layout.split.unwrap().view,
            ViewKind::Model
        );
        let id = l.add("Mine", None).unwrap();
        assert_eq!(l.workspace.active, id);
        assert!(l.add("mine", None).is_err());
        l.rename("Mine", "Wide").unwrap();
        l.switch("two-reports").unwrap();
        l.set(floated("fields"), None);
        l.reset("Two report pages").unwrap();
        assert_eq!(
            l.workspace.active().layout.split.unwrap().view,
            ViewKind::Report
        );
        assert!(l.workspace.active().layout.panes.is_empty());
        l.delete("Wide").unwrap();
        assert_eq!(l.workspace.profiles.len(), 3);
        assert!(l.reset("Nope").is_err());
    }

    /// The shown panes of a place, spot by spot, the tab in front first.
    fn shown(l: &Layout, place: Place) -> Vec<Vec<&'static str>> {
        spots(l, place)
            .into_iter()
            .map(|s| {
                let mut s: Vec<_> = s
                    .into_iter()
                    .filter(|p| pane_of(l, p).place == place)
                    .collect();
                if let Some(first) = s.first() {
                    let front = tabs_of(l, first).1;
                    s.sort_by_key(|p| Some(*p) != front);
                }
                s
            })
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn near(pane: &str, how: Beside) -> Option<Near> {
        Some(Near {
            pane: pane.into(),
            how,
        })
    }

    #[test]
    fn panes_move_to_a_place_beside_each_other_and_into_tabs() {
        let l = Layout::default();
        assert_eq!(shown(&l, Place::Left), [["visualizations", "filters"]]);
        assert_eq!(shown(&l, Place::Right), [["fields"]]);
        assert_eq!(shown(&l, Place::Bottom), [["agent"]]);
        // From a side with two spots.
        let l = carry_2(l);
        assert_eq!(
            shown(&l, Place::Right),
            [vec!["visualizations", "filters"], vec!["fields"]]
        );
        // Next to the page at a side, last along the bottom.
        let l = move_pane(&l, "filters", Place::Right, None, None).unwrap();
        assert_eq!(
            shown(&l, Place::Right),
            [["filters"], ["visualizations"], ["fields"]]
        );
        let l = move_pane(&l, "filters", Place::Bottom, None, None).unwrap();
        let l = move_pane(&l, "agent", Place::Bottom, None, None).unwrap();
        assert_eq!(shown(&l, Place::Bottom), [["filters"], ["agent"]]);
        // Beside another pane, wherever it is.
        let after = near("fields", Beside::After);
        let l = move_pane(&l, "agent", Place::Left, after.as_ref(), None).unwrap();
        assert_eq!(
            shown(&l, Place::Right),
            [["visualizations"], ["fields"], ["agent"]]
        );
        // As tabs, taking the width of the spot, with the moved pane in front.
        let mut l = l;
        let mut fields = pane_of(&l, "fields");
        fields.width = Some(333.0);
        l.panes.insert("fields".into(), fields);
        let tabs = near("fields", Beside::Tabs);
        let l = move_pane(&l, "filters", Place::Hidden, None, None).unwrap();
        let l = show_pane(&l, "filters").unwrap();
        assert_eq!(
            shown(&l, Place::Bottom),
            [["filters"]],
            "opens where it was"
        );
        let l = move_pane(&l, "filters", Place::Left, tabs.as_ref(), None).unwrap();
        assert_eq!(
            shown(&l, Place::Right),
            [
                vec!["visualizations"],
                vec!["filters", "fields"],
                vec!["agent"]
            ]
        );
        assert_eq!(pane_of(&l, "filters").width, Some(333.0));
        assert!(move_pane(&l, "fields", Place::Left, tabs.as_ref(), None).is_err());
        assert!(move_pane(&l, "nope", Place::Left, None, None).is_err());
        assert!(
            move_pane(
                &l,
                "fields",
                Place::Left,
                near("sync", Beside::Tabs).as_ref(),
                None
            )
            .is_err()
        );
    }

    #[test]
    fn another_tab_in_front_is_not_an_undo_step() {
        let mut l = Layouts::default();
        let to = |l: &Layouts, pane| show_pane(&l.workspace.active().layout, pane).unwrap();
        l.set(to(&l, "filters"), None);
        assert_eq!(
            shown(&l.workspace.active().layout, Place::Left)[0],
            ["filters", "visualizations"]
        );
        assert!(!l.can_undo());
        l.set(to(&l, "bookmarks"), None);
        l.set(to(&l, "selection"), None);
        assert_eq!(
            shown(&l.workspace.active().layout, Place::Right),
            [["selection", "bookmarks", "fields"]]
        );
        assert!(l.can_undo());
    }

    #[test]
    fn layouts_from_before_tabs_stay_as_they_were() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(FILE),
            r#"{"active":"mine","profiles":[
              {"id":"standard","name":"Standard","builtin":"standard","layout":{"panes":{"agent":{"place":"hidden"},"fields":{"place":"right"}},"hidden":["align-left"]}},
              {"id":"report-model","name":"Report + model","builtin":"report-model","layout":{"panes":{"agent":{"place":"right","width":300}},"split":{"view":"model","ratio":0.4},"hidden":[]}},
              {"id":"mine","name":"Mine","layout":{"panes":{"filters":{"place":"left"},"selection":{"place":"float","float":{"x":9,"y":9,"width":300,"height":300}}},"hidden":[]}}]}"#,
        )
        .unwrap();
        let w = Workspace::read(d.path());
        assert_eq!(w.active, "mine");
        // Untouched panes: the new default, and what else was set stays.
        assert!(w.profiles[0].layout.panes.is_empty());
        assert_eq!(w.profiles[0].layout.hidden, ["align-left"]);
        let l = &w.profiles[1].layout;
        assert_eq!(
            shown(l, Place::Right),
            [["filters"], ["visualizations"], ["fields"], ["agent"]]
        );
        assert_eq!(pane_of(l, "agent").width, Some(300.0));
        assert_eq!(l.split.unwrap().view, ViewKind::Model);
        let l = &w.profiles[2].layout;
        assert_eq!(shown(l, Place::Left), [["filters"]]);
        assert_eq!(shown(l, Place::Right), [["visualizations"], ["fields"]]);
        assert_eq!(shown(l, Place::Float), [["selection"]]);
        // Panes that were closed open on the right, where they did.
        let l = show_pane(l, "bookmarks").unwrap();
        assert_eq!(pane_of(&l, "bookmarks").place, Place::Right);
        // Once written it is read as it is, and an exported old profile stays as it was too.
        w.write(d.path());
        assert_eq!(Workspace::read(d.path()), w);
        let path = d.path().join("old.charted-workspace");
        std::fs::write(
            &path,
            r#"{"format":"charted-workspace","version":1,"name":"Old","layout":{}}"#,
        )
        .unwrap();
        let mut l = Layouts::default();
        l.import(&path).unwrap();
        assert_eq!(
            shown(&l.workspace.active().layout, Place::Right),
            [["filters"], ["visualizations"], ["fields"]]
        );
    }

    /// Version 2 had everything on the right and the agent closed. Who never arranged the
    /// panes gets the new default; everyone else keeps what they see.
    #[test]
    fn only_a_layout_nobody_arranged_gets_the_new_default() {
        let read = |builtin: bool, panes: &str| {
            let d = tempfile::tempdir().unwrap();
            let builtin = if builtin {
                r#""builtin":"standard","#
            } else {
                ""
            };
            let file = format!(
                r#"{{"active":"standard","version":2,"profiles":[{{"id":"standard","name":"Standard",{builtin}"layout":{{"panes":{panes},"hidden":["align-left"]}}}}]}}"#
            );
            std::fs::write(d.path().join(FILE), file).unwrap();
            let w = Workspace::read(d.path());
            w.write(d.path());
            assert_eq!(Workspace::read(d.path()), w, "read once, it stays");
            assert_eq!(w.profiles[0].layout.hidden, ["align-left"]);
            w.profiles[0].layout.clone()
        };
        let new = |l: &Layout| l.panes.is_empty();
        assert!(new(&read(true, "{}")));
        // Opened, closed, and another tab in front.
        for panes in [
            r#"{"agent":{"place":"bottom","slot":0,"front":true}}"#,
            r#"{"agent":{"place":"hidden","home":"bottom","slot":0}}"#,
            r#"{"filters":{"place":"right","slot":0,"front":true},"visualizations":{"place":"right","slot":0}}"#,
        ] {
            assert!(new(&read(true, panes)), "{panes}");
        }
        let right = [vec!["visualizations", "filters"], vec!["fields"]];
        // Moved, made wider, or closed: all the panes stay, those it says nothing of too.
        let l = read(true, r#"{"agent":{"place":"left","slot":0}}"#);
        assert_eq!(shown(&l, Place::Right), right);
        assert_eq!(shown(&l, Place::Left), [["agent"]]);
        let l = read(true, r#"{"fields":{"place":"right","slot":1,"width":320}}"#);
        assert_eq!(shown(&l, Place::Right), right);
        assert!(shown(&l, Place::Bottom).is_empty());
        let l = read(
            true,
            r#"{"filters":{"place":"hidden","home":"right","slot":0}}"#,
        );
        assert_eq!(shown(&l, Place::Right), [["visualizations"], ["fields"]]);
        // And what somebody saved under a name.
        let l = read(false, "{}");
        assert_eq!(shown(&l, Place::Right), right);
        assert!(shown(&l, Place::Bottom).is_empty());
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("old.charted-workspace");
        let file = r#"{"format":"charted-workspace","version":2,"name":"Old","layout":{}}"#;
        std::fs::write(&path, file).unwrap();
        let mut all = Layouts::default();
        all.import(&path).unwrap();
        assert_eq!(shown(&all.workspace.active().layout, Place::Right), right);
    }

    #[test]
    fn layouts_are_kept_in_range() {
        let mut l = floated("fields");
        l.panes.get_mut("fields").unwrap().width = Some(5.0);
        l.panes.insert("nonsense".into(), l.panes["fields"].clone());
        l.split = Some(Split {
            view: ViewKind::Report,
            ratio: 3.0,
        });
        let c = clean(l);
        assert_eq!(c.panes["fields"].width, Some(180.0));
        assert!(!c.panes.contains_key("nonsense"));
        assert_eq!(c.split.unwrap().ratio, 0.8);
    }

    #[test]
    fn a_missing_or_broken_file_gives_the_built_ins() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Workspace::read(d.path()).profiles.len(), 3);
        std::fs::write(d.path().join(FILE), "{nope").unwrap();
        assert_eq!(Workspace::read(d.path()).active, "standard");
        let mut l = Layouts::read(d.path());
        l.add("Mine", None).unwrap();
        l.workspace.write(d.path());
        assert_eq!(Workspace::read(d.path()).profiles.len(), 4);
    }

    #[test]
    fn a_profile_exports_and_imports_under_a_free_name() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("wide.charted-workspace");
        let mut l = Layouts::default();
        l.add("Wide", None).unwrap();
        l.set(floated("fields"), None);
        l.export("Wide", &path).unwrap();
        let id = l.import(&path).unwrap();
        assert_eq!(l.workspace.active, id);
        assert_eq!(l.workspace.active().name, "Wide (2)");
        assert_eq!(l.workspace.active().layout, floated("fields"));
        // Into someone else's charted, under its own name.
        let mut other = Layouts::default();
        other.import(&path).unwrap();
        assert_eq!(other.workspace.active().name, "Wide");
        std::fs::write(
            &path,
            r#"{"format":"something","version":1,"name":"x","layout":{}}"#,
        )
        .unwrap();
        assert!(other.import(&path).is_err());
        std::fs::write(&path, "{nope").unwrap();
        assert!(other.import(&path).is_err());
    }
}
