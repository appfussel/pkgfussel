//! A Gradle build on disk: the settings script, the projects it includes, their build scripts
//! and `gradle.properties`.

use crate::script::{self, Script};
use pkgfussel_core::{Result, Workspace};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const SETTINGS: [&str; 2] = ["settings.gradle.kts", "settings.gradle"];
pub const BUILD: [&str; 2] = ["build.gradle.kts", "build.gradle"];
pub const PROPERTIES: &str = "gradle.properties";

pub fn first(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

fn read(dir: &Path, names: &[&str]) -> Script {
    first(dir, names).and_then(|f| std::fs::read_to_string(f).ok()).map(|t| script::parse(&t)).unwrap_or_default()
}

pub fn settings(root: &Path) -> Script {
    read(root, &SETTINGS)
}

pub fn build(dir: &Path) -> Script {
    read(dir, &BUILD)
}

/// The root of the build `dir` belongs to: the nearest folder with a settings script, or
/// `buildSrc`, which needs none.
pub fn root_of(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| first(d, &SETTINGS).is_some() || d.file_name().is_some_and(|n| n == "buildSrc"))
        .unwrap_or(dir)
        .to_owned()
}

/// The project in `dir` with the convention scripts it applies: their dependencies and plugins
/// count as its own.
pub fn build_with_conventions(dir: &Path) -> Script {
    let mut script = build(dir);
    for file in crate::convention::applied(dir) {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let convention = script::parse(&text);
        script.dependencies.extend(convention.dependencies);
        script.plugins.extend(convention.plugins);
        for (k, v) in convention.variables {
            script.variables.entry(k).or_insert(v);
        }
    }
    script
}

/// `key=value` and `key: value` lines of `gradle.properties`.
pub fn properties(dir: &Path) -> HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(dir.join(PROPERTIES)) else { return HashMap::new() };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(['#', '!']))
        .filter_map(|l| {
            let at = l.find(['=', ':'])?;
            Some((l[..at].trim().to_owned(), l[at + 1..].trim().to_owned()))
        })
        .collect()
}

/// The Gradle version the wrapper downloads, from `distributionUrl`.
pub fn wrapper_version(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("gradle/wrapper/gradle-wrapper.properties")).ok()?;
    let url = text.lines().find_map(|l| l.trim().strip_prefix("distributionUrl="))?;
    let file = url.rsplit('/').next()?;
    let rest = file.strip_prefix("gradle-")?;
    Some(rest.trim_end_matches(".zip").trim_end_matches("-bin").trim_end_matches("-all").to_owned())
}

/// `:libs:util` → `libs/util`.
pub fn folder(path: &str) -> String {
    path.trim_start_matches(':').replace(':', "/")
}

/// The root project, then every project the settings include, sorted by path, then the projects
/// of `buildSrc` and of the builds the settings include below the root.
pub fn workspaces(root: &Path) -> Result<Vec<Workspace>> {
    let root = dunce::canonicalize(root)?;
    let mut out = own_workspaces(&root);
    for build in crate::convention::builds(&root) {
        let Ok(inner) = workspaces(&build) else { continue };
        let Ok(at) = build.strip_prefix(&root) else { continue };
        let at = at.to_string_lossy().replace('\\', "/");
        out.extend(
            inner
                .into_iter()
                .map(|w| Workspace { path: if w.is_root() { at.clone() } else { format!("{at}/{}", w.path) }, ..w }),
        );
    }
    Ok(out)
}

fn own_workspaces(root: &Path) -> Vec<Workspace> {
    let settings = settings(root);
    let name = settings
        .root_name
        .clone()
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| ".".to_owned());
    let mut out = vec![Workspace { name, path: ".".to_owned(), dir: root.to_string_lossy().into_owned() }];
    let mut members: Vec<Workspace> = settings
        .includes
        .iter()
        .map(|p| folder(p))
        .filter(|f| !f.is_empty() && root.join(f).is_dir())
        .map(|f| Workspace {
            name: f.rsplit('/').next().unwrap_or(&f).to_owned(),
            dir: root.join(&f).to_string_lossy().into_owned(),
            path: f,
        })
        .collect();
    members.sort_by(|a, b| a.path.cmp(&b.path));
    members.dedup_by(|a, b| a.path == b.path);
    out.extend(members);
    out
}

/// Repository URLs of the whole build: the settings, the root script and every project's script.
pub fn repositories(root: &Path) -> Vec<String> {
    let mut urls = settings(root).repositories;
    for workspace in workspaces(root).unwrap_or_default() {
        for url in build(Path::new(&workspace.dir)).repositories {
            if !urls.contains(&url) {
                urls.push(url);
            }
        }
    }
    urls
}
