//! Builds inside the build: `buildSrc` and those the settings include with `includeBuild`, and the
//! convention plugins they write as scripts, `src/main/kotlin/my.convention.gradle.kts`, which a
//! project applies with `id("my.convention")`.

use crate::project;
use crate::script::{self, PluginNotation};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static INCLUDE_BUILD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bincludeBuild\s*\(?\s*["']([^"']+)["']"#).expect("pattern"));
static PACKAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*package\s+([\w.]+)").expect("pattern"));

/// The builds inside the build at `root`: `buildSrc` and the included builds below `root`.
pub fn builds(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if root.join("buildSrc").is_dir() {
        out.push(root.join("buildSrc"));
    }
    let settings = project::first(root, &project::SETTINGS)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .map(|t| script::mask_comments(&t))
        .unwrap_or_default();
    for c in INCLUDE_BUILD.captures_iter(&settings) {
        let Ok(dir) = dunce::canonicalize(root.join(&c[1])) else { continue };
        if dir != root && dir.starts_with(root) && dir.is_dir() && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

/// Folders a search for convention scripts skips.
const SKIP: [&str; 4] = ["build", ".gradle", ".git", "node_modules"];

fn scripts_in(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if depth > 0 && !SKIP.contains(&name.as_str()) {
                scripts_in(&path, depth - 1, out);
            }
        } else if (name.ends_with(".gradle.kts") || name.ends_with(".gradle"))
            && !project::BUILD.contains(&name.as_str())
            && !project::SETTINGS.contains(&name.as_str())
        {
            let source = path.to_string_lossy().replace('\\', "/");
            if source.contains("/src/main/kotlin/") || source.contains("/src/main/groovy/") {
                out.push(path);
            }
        }
    }
}

/// The plugin id of the convention script `file`: its name, after its package if it has one.
fn id(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_string_lossy();
    let name = name.strip_suffix(".gradle.kts").or_else(|| name.strip_suffix(".gradle"))?;
    let text = std::fs::read_to_string(file).ok()?;
    Some(match PACKAGE.captures(&script::mask_comments(&text)) {
        Some(c) => format!("{}.{name}", &c[1]),
        None => name.to_owned(),
    })
}

/// The convention scripts of the build at `root`, by the plugin id they make.
pub fn scripts(root: &Path) -> HashMap<String, PathBuf> {
    let mut files = Vec::new();
    for build in builds(root) {
        scripts_in(&build, 8, &mut files);
    }
    files.into_iter().filter_map(|f| Some((id(&f)?, f))).collect()
}

/// The convention scripts the project in `dir` applies, those they apply in turn included.
pub fn applied(dir: &Path) -> Vec<PathBuf> {
    let root = project::root_of(dir);
    let scripts = scripts(&root);
    if scripts.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<PathBuf> = Vec::new();
    let mut todo: Vec<script::Script> = vec![project::build(dir)];
    while let Some(script) = todo.pop() {
        for plugin in &script.plugins {
            let PluginNotation::Id { id, .. } = plugin else { continue };
            let Some(file) = scripts.get(id) else { continue };
            if out.contains(file) {
                continue;
            }
            out.push(file.clone());
            if let Ok(text) = std::fs::read_to_string(file) {
                todo.push(script::parse(&text));
            }
        }
    }
    out
}
