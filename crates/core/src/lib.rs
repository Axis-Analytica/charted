//! charted's application core.
//!
//! Owns the open project (model, undo history, loaded data), saving and crash recovery,
//! the request API shared by the desktop shell, the command line and the test server,
//! and integration with the Omarchy desktop.

pub mod api;
pub mod apptheme;
#[doc(hidden)]
pub mod atomic;
mod autosave;
pub mod bundle;
pub mod calcgraph;
pub mod calcgroups;
pub mod check;
pub mod crash;
pub mod dataview;
pub mod env;
pub mod explain;
pub mod fieldparams;
pub mod fonts;
pub mod gallery;
pub mod ids;
pub mod interfacesize;
pub mod interop;
pub mod invented;
pub mod madeup;
pub mod os;
pub mod pbimport;
pub mod pbit;
pub mod pbix;
pub mod postgres;
pub mod project;
pub mod projectsdir;
pub mod queryedit;
pub mod recent;
pub mod reconcile;
pub mod relcheck;
pub mod reportfile;
pub mod reporttheme;
pub mod roles;
pub mod sample;
mod saving;
pub mod session;
mod settings;
pub mod shell;
pub mod shown;
pub mod sources;
mod statemove;
pub mod stored;
pub mod synced;
pub mod turn;
mod types;
pub mod updates;
pub mod visualq;
pub mod workspace;

pub use api::{ApiError, App, AppState, DataRequest, Request};
pub use session::{CoreError, ProjectSnapshot, Session};
