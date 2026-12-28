//! What the user chose (`<state dir>/agent.json`): which agent and model, the providers
//! they agreed to send the model's names to, and the projects whose data the agent may
//! see. None of it is read from a project folder, which someone else may have written.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSettings {
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub models: BTreeMap<String, String>,
    /// Agents the user agreed to send to, with when (seconds since 1970).
    #[serde(default)]
    pub consent: BTreeMap<String, u64>,
    /// The project folders the user let the agent see data in.
    #[serde(default)]
    pub data_projects: BTreeSet<String>,
    /// The project folders the user doesn't let the agent see the made-up rows of. It sees
    /// those of others while every row of a project is made up (`charted_core::invented`).
    #[serde(default)]
    pub hidden_made_up: BTreeSet<String>,
}

fn read<T: for<'a> Deserialize<'a> + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write<T: Serialize>(path: &Path, v: &T) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(path, serde_json::to_vec_pretty(v).unwrap_or_default());
}

impl UserSettings {
    pub fn load(state_dir: &Path) -> Self {
        read(&state_dir.join("agent.json"))
    }
    pub fn save(&self, state_dir: &Path) {
        write(&state_dir.join("agent.json"), self)
    }
}

/// A project folder as one name, however it was opened.
pub fn project_key(project: &Path) -> String {
    charted_core::os::canonicalize(project)
        .unwrap_or_else(|_| project.to_path_buf())
        .display()
        .to_string()
}

impl UserSettings {
    /// Whether the user let the agent see this project's data.
    pub fn sees_data(&self, project: &Path) -> bool {
        self.data_projects.contains(&project_key(project))
    }
    pub fn set_data(&mut self, project: &Path, on: bool) {
        if on {
            self.data_projects.insert(project_key(project));
        } else {
            self.data_projects.remove(&project_key(project));
        }
    }
    /// Whether the agent may see the project while all its rows are made up.
    pub fn sees_made_up(&self, project: &Path) -> bool {
        !self.hidden_made_up.contains(&project_key(project))
    }
    pub fn set_made_up(&mut self, project: &Path, on: bool) {
        if on {
            self.hidden_made_up.remove(&project_key(project));
        } else {
            self.hidden_made_up.insert(project_key(project));
        }
    }
}

/// The project's instructions for the agent (naming rules, colours, "always use the Date
/// table"): `agent.md` in the project folder, kept with the project. The agent reads them
/// with every request.
pub const INSTRUCTIONS: &str = "agent.md";

/// The most of them sent with a request.
const INSTRUCTIONS_MAX: usize = 8000;

/// Where `agent.md` is, unless it is a link that leads out of the project folder: its
/// text goes to the agent's provider, so it mustn't be some other file.
fn instructions_path(project: &Path) -> Result<PathBuf, String> {
    let path = project.join(INSTRUCTIONS);
    let link = std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
    if link {
        let inside = match (path.canonicalize(), project.canonicalize()) {
            (Ok(target), Ok(root)) => target.starts_with(root),
            _ => false,
        };
        if !inside {
            return Err(format!(
                "{INSTRUCTIONS} is a link that leads out of the project; charted doesn't use it"
            ));
        }
    }
    Ok(path)
}

/// The file's text (the start of a huge one), or nothing.
fn read_instructions(path: &Path) -> String {
    let mut bytes = Vec::new();
    if path.is_file()
        && let Ok(f) = std::fs::File::open(path)
    {
        let _ = f.take(8 * INSTRUCTIONS_MAX as u64).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn instructions(project: &Path) -> String {
    let text = instructions_path(project)
        .map(|p| read_instructions(&p))
        .unwrap_or_default();
    match text.char_indices().nth(INSTRUCTIONS_MAX) {
        Some((at, _)) => text[..at].to_string(),
        None => text,
    }
}

/// Writes the instructions (removes the file when they're empty).
pub fn set_instructions(project: &Path, text: &str) -> Result<(), String> {
    let path = instructions_path(project)?;
    if text.trim().is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    let text = if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    };
    std::fs::write(&path, text).map_err(|e| format!("couldn't write {}: {e}", path.display()))
}

/// Adds one instruction as a bullet at the end.
pub fn add_instruction(project: &Path, line: &str) -> Result<(), String> {
    let mut text = std::fs::read_to_string(instructions_path(project)?).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("- {}\n", line.trim().trim_start_matches("- ")));
    set_instructions(project, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_access_is_the_users_not_the_projects() {
        let tmp = tempfile::tempdir().unwrap();
        // A project that arrives claiming data access is on.
        let cache = tmp.path().join(".cache/agent");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("settings.json"), r#"{"data": true}"#).unwrap();
        let mut u = UserSettings::default();
        assert!(!u.sees_data(tmp.path()));
        u.set_data(tmp.path(), true);
        assert!(u.sees_data(tmp.path()));
        u.set_data(tmp.path(), false);
        assert!(!u.sees_data(tmp.path()));
    }

    #[cfg(unix)]
    #[test]
    fn instructions_linked_from_outside_are_not_read_or_written() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("p");
        std::fs::create_dir_all(&project).unwrap();
        let secret = tmp.path().join("secret");
        std::fs::write(&secret, "private key\n").unwrap();
        std::os::unix::fs::symlink(&secret, project.join(INSTRUCTIONS)).unwrap();
        assert_eq!(instructions(&project), "");
        assert!(add_instruction(&project, "x").is_err());
        assert!(set_instructions(&project, "x").is_err());
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "private key\n");
    }
}
