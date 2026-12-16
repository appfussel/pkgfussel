use crate::detect;
use crate::manifest::{self, Manifest};
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use pkgfussel_core::{Error, PackageManager, Result, Workspace};
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PnpmWorkspace {
    packages: Vec<String>,
    overrides: std::collections::BTreeMap<String, String>,
}

/// The `overrides` of pnpm-workspace.yaml, where pnpm 10 keeps its settings.
pub fn pnpm_overrides(root: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(root.join("pnpm-workspace.yaml")) else { return Vec::new() };
    let file: Option<PnpmWorkspace> = serde_saphyr::from_str(&text).ok().flatten();
    file.unwrap_or_default().overrides.into_iter().collect()
}

/// The workspace globs of the project at `root`: from pnpm-workspace.yaml for pnpm, from package.json otherwise.
pub fn patterns(root: &Path, package_manager: PackageManager, manifest: &Manifest) -> Result<Vec<String>> {
    if package_manager == PackageManager::Pnpm {
        let path = root.join("pnpm-workspace.yaml");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let file: Option<PnpmWorkspace> =
            serde_saphyr::from_str(&text).map_err(|e| Error::invalid(format!("{}: {e}", path.display())))?;
        return Ok(file.unwrap_or_default().packages);
    }
    Ok(manifest.workspaces.as_ref().map(|w| w.patterns().to_vec()).unwrap_or_default())
}

/// The root workspace of the project at `root`, then its members sorted by path.
pub fn list(root: &Path) -> Result<Vec<Workspace>> {
    let root = dunce::canonicalize(root)?;
    let manifest = manifest::read(&root)?;
    let (package_manager, _) = detect::package_manager(&root, &manifest);
    let fallback = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut found = vec![Workspace {
        name: manifest.name.clone().unwrap_or(fallback),
        path: ".".into(),
        dir: root.to_string_lossy().into_owned(),
    }];

    let patterns = patterns(&root, package_manager, &manifest)?;
    if patterns.is_empty() {
        return Ok(found);
    }
    let matcher = Matcher::new(&patterns)?;
    let mut members = Vec::new();
    walk(&root, "", &matcher, &mut members)?;
    members.sort();
    for path in members {
        let dir = root.join(&path);
        let name = manifest::read(&dir)?.name.unwrap_or_else(|| path.clone());
        found.push(Workspace { name, path, dir: dir.to_string_lossy().into_owned() });
    }
    Ok(found)
}

/// Globs to include and `!` globs to leave out, matched against `/`-separated relative paths.
struct Matcher {
    include: GlobSet,
    exclude: GlobSet,
}

impl Matcher {
    fn new(patterns: &[String]) -> Result<Self> {
        let mut include = GlobSetBuilder::new();
        let mut exclude = GlobSetBuilder::new();
        for pattern in patterns {
            let (negated, pattern) = match pattern.trim().strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, pattern.trim()),
            };
            let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
            if pattern.is_empty() {
                continue;
            }
            let glob = glob(pattern)?;
            if negated {
                exclude.add(glob);
            } else {
                include.add(glob);
            }
        }
        let build = |b: GlobSetBuilder| b.build().map_err(|e| Error::invalid(e.to_string()));
        Ok(Self { include: build(include)?, exclude: build(exclude)? })
    }

    fn is_match(&self, path: &str) -> bool {
        self.include.is_match(path) && !self.exclude.is_match(path)
    }
}

fn glob(pattern: &str) -> Result<Glob> {
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map_err(|e| Error::invalid(format!("workspace pattern `{pattern}`: {e}")))
}

/// Collects the folders below `dir` that hold a package.json and match; skips node_modules and hidden folders.
fn walk(dir: &Path, prefix: &str, matcher: &Matcher, found: &mut Vec<String>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "node_modules" || name.starts_with('.') || !entry.file_type()?.is_dir() {
            continue;
        }
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        if matcher.is_match(&path) && entry.path().join("package.json").is_file() {
            found.push(path.clone());
        }
        walk(&entry.path(), &path, matcher, found)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negations_and_double_stars() {
        let m = Matcher::new(&["packages/*".into(), "./libs/**/".into(), "!packages/internal".into()]).unwrap();
        assert!(m.is_match("packages/a"));
        assert!(!m.is_match("packages/a/nested"));
        assert!(!m.is_match("packages/internal"));
        assert!(m.is_match("libs/ui"));
        assert!(m.is_match("libs/deep/ui"));
        assert!(!m.is_match("apps/web"));
    }
}
