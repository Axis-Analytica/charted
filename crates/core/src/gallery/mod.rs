//! The sample gallery: designed reports, each answering one plain question, to learn from
//! and to start from. The first is Harbor & Pine ([`crate::sample`]); the others are four
//! made-up companies whose rows [`charted_samplegen::gallery`] writes when one is opened.
//!
//! A sample's model is built from what is said here alone, without its data, so that it
//! can also be a template: [`template`] puts its measures and its page on the tables of
//! somebody's own schema.
//!
//! What a page may use is what Power BI shows the same: the export report of every sample
//! is empty (`tests/gallery.rs`). That is why the headline numbers are a table of one row
//! and not cards: Power BI's card centres its value and has no change beside it.
//!
//! The names, the question and the design idea that the gallery shows are the UI's
//! (`ui/src/gallery/samples.ts`), as they are translated.

mod cycles;
pub(crate) mod draft;
mod foods;
pub mod ideas;
mod supplies;
mod support;
pub mod template;

use std::path::Path;

use charted_model::Model;
use charted_samplegen::gallery::Company;

use crate::project::Project;
use crate::session::CoreError;

/// What a page is drawn for: the sample, whose titles say what its data shows, or a
/// template, whose titles say what each visual is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Sample,
    Template,
}

/// A report of the gallery.
pub struct Sample {
    /// What the UI and the API call it.
    pub id: &'static str,
    /// Its project's name and folder.
    pub name: &'static str,
    company: Option<Company>,
    draft: fn(For) -> draft::Draft,
}

/// The pages the gallery names as the sources of its designs. The app opens these in the
/// browser, and no other address of theirs.
pub const SOURCES: &[&str] = &[
    "https://www.storytellingwithdata.com/blog/2019/5/13/declutter-and-question-defaults",
    "http://www.perceptualedge.com/articles/Whitepapers/Common_Pitfalls.pdf",
    "https://www.ibcs.com/wp-content/uploads/2018/12/IBCSWorkingGroup-Mandatory-vs-optional_2018-12-13_jf.pdf",
    "http://www.perceptualedge.com/articles/visual_business_intelligence/rules_for_using_color.pdf",
    "https://learn.microsoft.com/en-us/power-bi/create-reports/service-dashboards-design-tips",
];

/// Whether `url` is one of them, exactly.
pub fn is_source_page(url: &str) -> bool {
    SOURCES.contains(&url)
}

/// Harbor & Pine's id.
pub const HARBOR: &str = "retail-sales";

pub static SAMPLES: &[Sample] = &[
    Sample {
        id: "executive-summary",
        name: "Alder Lane Cycles",
        company: Some(Company::AlderLane),
        draft: cycles::draft,
    },
    Sample {
        id: "sales-target",
        name: "Kestrel Row Supplies",
        company: Some(Company::KestrelRow),
        draft: supplies::draft,
    },
    Sample {
        id: "budget-variance",
        name: "Quillmere Foods",
        company: Some(Company::Quillmere),
        draft: foods::draft,
    },
    Sample {
        id: "support-desk",
        name: "Wrenfield Software",
        company: Some(Company::Wrenfield),
        draft: support::draft,
    },
];

/// The sample with this id; Harbor & Pine is not one of them.
pub fn sample(id: &str) -> Result<&'static Sample, CoreError> {
    (SAMPLES.iter().find(|s| s.id == id))
        .ok_or_else(|| CoreError::Invalid(format!("there's no sample called \"{id}\"")))
}

/// The model and report of a sample, or of a ready-made model ([`ideas`]), without any data.
pub fn model(id: &str, purpose: For) -> Result<Model, CoreError> {
    if id == HARBOR {
        return Ok(crate::sample::model(purpose));
    }
    if let Some(idea) = ideas::idea(id) {
        return Ok(idea.draft().model);
    }
    Ok((sample(id)?.draft)(purpose).model)
}

/// Writes a sample's data and project into `dir`, which must be empty or not exist yet.
pub fn create(dir: &Path, id: &str) -> Result<Project, CoreError> {
    let s = sample(id)?;
    crate::sample::empty_for(dir)?;
    if let Some(company) = s.company {
        charted_samplegen::gallery::write(&dir.join("data"), company)
            .map_err(|e| CoreError::Invalid(e.to_string()))?;
    }
    let draft = (s.draft)(For::Sample);
    crate::sample::load(dir, s.name, draft.model, draft.queries)
}
