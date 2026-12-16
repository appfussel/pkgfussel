use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;
use std::path::Path;

const MAX_RECENT: usize = 15;

#[derive(Clone, Debug, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub recent_projects: Vec<String>,
    /// Projects whose package manager commands may run without asking.
    pub trusted_projects: Vec<String>,
    /// Whether release notes may come from GitHub; off, only the packages' own changelogs are read.
    pub github_notes: bool,
    /// For release notes from GitHub; without one GitHub allows 60 requests an hour.
    pub github_token: String,
    /// How long registry answers and release notes are used before they are asked for again.
    pub cache_ttl_minutes: u32,
    /// Look for a newer release at start (and install it where the app can replace itself).
    pub check_for_updates: bool,
    /// The look of each project, by its root.
    pub project_styles: BTreeMap<String, ProjectStyle>,
    /// The JDK the build tools of a Java project run on, by its root; without one it is picked.
    pub project_java: BTreeMap<String, String>,
}

/// A project's own look; an empty field keeps the default.
#[derive(Clone, Debug, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectStyle {
    /// The avatar picture as a data URL.
    pub image: String,
    /// CSS color behind the avatar; empty is transparent.
    pub background: String,
    /// CSS color that tints the toolbar and the tab.
    pub color: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recent_projects: Vec::new(),
            trusted_projects: Vec::new(),
            github_notes: false,
            github_token: String::new(),
            cache_ttl_minutes: 360,
            check_for_updates: true,
            project_styles: BTreeMap::new(),
            project_java: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_vec_pretty(self) {
            Ok(bytes) => {
                if let Err(e) = std::fs::write(path, bytes) {
                    tracing::warn!("failed to save settings: {e}");
                }
            }
            Err(e) => tracing::warn!("failed to serialize settings: {e}"),
        }
    }

    pub fn add_recent(&mut self, root: &str) {
        self.recent_projects.retain(|r| r != root);
        self.recent_projects.insert(0, root.to_owned());
        self.recent_projects.truncate(MAX_RECENT);
    }

    pub fn is_trusted(&self, root: &str) -> bool {
        self.trusted_projects.iter().any(|r| r == root)
    }
}
