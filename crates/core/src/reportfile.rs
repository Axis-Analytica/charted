//! Report files, one per page and per visual so edits make small git diffs:
//!
//! ```text
//! report/report.json                        page order and report-level filters
//! report/pages/<page>/page.json             name, size, page filters
//! report/pages/<page>/visuals/<visual>.json one visual
//! ```

use charted_model::{Page, PageSettings, Report, ReportFilter, Visual};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::project::ProjectError;

pub const REPORT_DIR: &str = "report";
const REPORT_FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReportFile {
    format: u32,
    /// Page ids in display order.
    pages: Vec<String>,
    #[serde(default)]
    filters: Vec<ReportFilter>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    diagram: std::collections::BTreeMap<String, charted_model::DiagramPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<charted_model::ReportTheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_theme: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bookmarks: Vec<charted_model::Bookmark>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageFile {
    id: String,
    #[serde(flatten)]
    settings: PageSettings,
    /// Visual ids in stacking/tab order.
    #[serde(default)]
    visuals: Vec<String>,
}

/// Ids become folder and file names, so only plain ones are accepted.
fn safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn invalid(path: &Path, message: impl std::fmt::Display) -> ProjectError {
    ProjectError::Invalid {
        path: path.to_path_buf(),
        message: message.to_string(),
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, ProjectError> {
    let text = std::fs::read_to_string(path).map_err(|source| ProjectError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|e| invalid(path, e))
}

fn json<T: Serialize>(value: &T) -> String {
    let mut json = serde_json::to_string_pretty(value).expect("report serialises");
    json.push('\n');
    json
}

pub fn read(project_dir: &Path) -> Result<Report, ProjectError> {
    let dir = project_dir.join(REPORT_DIR);
    let index = dir.join("report.json");
    if !index.exists() {
        // A folder that was copied or synchronised in part. Taken for an empty report, it
        // would be saved as one.
        let page = std::fs::read_dir(dir.join("pages")).ok().and_then(|pages| {
            (pages.flatten().map(|e| e.path())).find(|p| p.join("page.json").exists())
        });
        return match page {
            Some(_) => Err(invalid(
                &index,
                "this file is missing, but the report's pages are there. The project's folder \
                 may not be complete yet: let it finish synchronising, or put the file back, \
                 and open the project again. Nothing was changed",
            )),
            None => Ok(Report::default()),
        };
    }
    let file: ReportFile = read_json(&index)?;
    let mut report = Report {
        pages: Vec::new(),
        filters: file.filters,
        diagram: file.diagram,
        theme: file.theme,
        base_theme: file.base_theme,
        bookmarks: file.bookmarks,
    };
    for id in file.pages.iter().filter(|id| safe(id)) {
        let pdir = dir.join("pages").join(id);
        let pf: PageFile = read_json(&pdir.join("page.json"))?;
        let mut visuals = Vec::new();
        for vid in pf.visuals.iter().filter(|v| safe(v)) {
            let vpath = pdir.join("visuals").join(format!("{vid}.json"));
            if vpath.exists() {
                visuals.push(read_json::<Visual>(&vpath)?);
            }
        }
        report.pages.push(Page {
            id: id.clone(),
            settings: pf.settings,
            visuals,
        });
    }
    Ok(report)
}

/// The visuals a page names whose files aren't there: they are left out when the report is
/// read. Each with its page's name.
pub fn missing_visuals(project_dir: &Path, report: &Report) -> Vec<(String, String)> {
    let pages = project_dir.join(REPORT_DIR).join("pages");
    let mut out = Vec::new();
    for p in &report.pages {
        let Ok(file) = read_json::<PageFile>(&pages.join(&p.id).join("page.json")) else {
            continue;
        };
        let read = |id: &String| p.visuals.iter().any(|v| v.id == *id);
        let lost = file.visuals.into_iter().filter(|v| !read(v));
        out.extend(lost.map(|v| (p.settings.name.clone(), v)));
    }
    out
}

/// The report's files: where in the project's folder, and what is in each.
pub fn files(report: &Report) -> Result<Vec<(String, String)>, ProjectError> {
    let mut out = Vec::new();
    let checked = |what: &str, id: &str, dir: &str| match safe(id) {
        true => Ok(()),
        false => Err(invalid(
            Path::new(dir),
            format!("{what} id \"{id}\" is not a plain identifier"),
        )),
    };
    for p in &report.pages {
        let pages = format!("{REPORT_DIR}/pages");
        checked("page", &p.id, &pages)?;
        let dir = format!("{pages}/{}", p.id);
        for v in &p.visuals {
            checked("visual", &v.id, &format!("{dir}/visuals"))?;
            out.push((format!("{dir}/visuals/{}.json", v.id), json(v)));
        }
        let page = PageFile {
            id: p.id.clone(),
            settings: p.settings.clone(),
            visuals: p.visuals.iter().map(|v| v.id.clone()).collect(),
        };
        out.push((format!("{dir}/page.json"), json(&page)));
    }
    let index = ReportFile {
        format: REPORT_FORMAT,
        pages: report.pages.iter().map(|p| p.id.clone()).collect(),
        filters: report.filters.clone(),
        diagram: report.diagram.clone(),
        theme: report.theme.clone(),
        base_theme: report.base_theme.clone(),
        bookmarks: report.bookmarks.clone(),
    };
    out.push((format!("{REPORT_DIR}/report.json"), json(&index)));
    Ok(out)
}
