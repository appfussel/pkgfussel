//! What Gradle resolved, as the download task notes it: per project, the version each requested
//! dependency got and the modules each module brought in. Read where it fits what is declared now;
//! otherwise the cache has to do.

use crate::project;
use pkgfussel_maven::version::Version;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where the notes of the build at `root` go, in the app's cache.
pub fn dir(root: &Path) -> Option<PathBuf> {
    let root = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    // FNV-1a: stable across runs and Rust versions.
    let hash = root
        .to_string_lossy()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    Some(dirs::cache_dir()?.join("de.appfussel.pkgfussel/gradle").join(format!("{hash:016x}")))
}

/// The note's name for a project folder: Gradle's path with `_` for `:`.
fn file_name(path: &str) -> String {
    if path.is_empty() || path == "." { "_.json".to_owned() } else { format!("_{}.json", path.replace('/', "_")) }
}

#[derive(Debug, Default)]
pub struct Report {
    /// `group:name@requested` → the versions Gradle chose for it.
    requested: HashMap<String, Vec<String>>,
    /// `group:name:version` → the modules it brought in.
    edges: HashMap<String, Vec<String>>,
}

impl Report {
    pub fn parse(text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let map = |key: &str| -> HashMap<String, Vec<String>> {
            value
                .get(key)
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| {
                            let list =
                                v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect());
                            (k.clone(), list.unwrap_or_default())
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        Some(Self { requested: map("requested"), edges: map("edges") })
    }

    fn merge(&mut self, other: Report) {
        for (k, v) in other.requested {
            self.requested.entry(k).or_default().extend(v);
        }
        for (k, v) in other.edges {
            let list = self.edges.entry(k).or_default();
            list.extend(v.into_iter().filter(|m| !list.contains(m)).collect::<Vec<_>>());
        }
    }

    /// The version `name` got, asked for as `declared`; the highest when configurations differ.
    pub fn selected(&self, name: &str, declared: &str) -> Option<String> {
        let versions = self.requested.get(&format!("{name}@{declared}"))?;
        versions.iter().max_by_key(|v| Version::parse(v)).cloned()
    }

    /// The modules `name` at `version` brought in, as `(group:name, version)`.
    pub fn brought_in(&self, name: &str, version: &str) -> Option<Vec<(String, String)>> {
        let list = self.edges.get(&format!("{name}:{version}"))?;
        Some(list.iter().filter_map(|m| m.rsplit_once(':').map(|(n, v)| (n.to_owned(), v.to_owned()))).collect())
    }
}

/// The note on one project of a build, if Gradle wrote one.
pub fn of_project(root: &Path, path: &str) -> Option<Report> {
    Report::parse(&std::fs::read_to_string(dir(root)?.join(file_name(path))).ok()?)
}

/// The notes on every project of the build at `root`, together.
pub fn of_build(root: &Path) -> Report {
    let mut all = Report::default();
    for w in project::workspaces(root).unwrap_or_default() {
        if let Some(report) = of_project(root, &w.path) {
            all.merge(report);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = r#"{
        "requested": {
            "org.jetbrains.compose.ui:ui-tooling@1.11.1": ["1.11.1"],
            "com.google.code.gson:gson@2.10": ["2.10", "2.13.1"]
        },
        "edges": {
            "org.jetbrains.compose.ui:ui-tooling:1.11.1": ["androidx.compose.ui:ui-tooling-android:1.11.2"],
            "androidx.compose.ui:ui-tooling-android:1.11.2": []
        }
    }"#;

    #[test]
    fn versions_and_what_modules_bring_in() {
        let report = Report::parse(NOTE).unwrap();
        assert_eq!(report.selected("com.google.code.gson:gson", "2.10").as_deref(), Some("2.13.1"));
        assert_eq!(report.selected("com.google.code.gson:gson", "2.9"), None);
        assert_eq!(
            report.brought_in("org.jetbrains.compose.ui:ui-tooling", "1.11.1"),
            Some(vec![("androidx.compose.ui:ui-tooling-android".to_owned(), "1.11.2".to_owned())])
        );
        assert_eq!(report.brought_in("org.jetbrains.compose.ui:ui-tooling", "1.12.0"), None);
    }

    #[test]
    fn one_note_per_project() {
        assert_eq!(file_name("."), "_.json");
        assert_eq!(file_name("composeApp"), "_composeApp.json");
        assert_eq!(file_name("libs/util"), "_libs_util.json");
    }
}
