//! Reading `Cargo.toml`: the package, the workspace and the dependencies.

use globset::Glob;
use pkgfussel_core::{Error, Result, Section};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, TableLike};

pub fn read(dir: &Path) -> Result<DocumentMut> {
    let path = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| Error::not_found(format!("{}: {e}", path.display())))?;
    text.parse().map_err(|e| Error::invalid(format!("{}: {e}", path.display())))
}

pub fn package_name(doc: &DocumentMut) -> Option<String> {
    doc.get("package")?.get("name")?.as_str().map(str::to_owned)
}

/// The version of the package; `version.workspace = true` takes it from the workspace root.
pub fn package_version(doc: &DocumentMut, workspace: Option<&DocumentMut>) -> Option<String> {
    let version = doc.get("package")?.get("version")?;
    if let Some(v) = version.as_str() {
        return Some(v.to_owned());
    }
    let inherited = version.as_table_like()?.get("workspace")?.as_bool()?;
    inherited.then(|| workspace?.get("workspace")?.get("package")?.get("version")?.as_str().map(str::to_owned))?
}

pub fn description(doc: &DocumentMut) -> Option<String> {
    doc.get("package")?.get("description")?.as_str().map(str::to_owned)
}

/// The folder whose `Cargo.toml` has the `[workspace]` that `dir` belongs to: `dir` itself or the
/// nearest folder above it.
pub fn workspace_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find(|d| read(d).is_ok_and(|doc| doc.contains_key("workspace"))).map(Path::to_owned)
}

/// The member folders of the workspace at `root`, `root` itself left out, sorted.
pub fn members(root: &Path, doc: &DocumentMut) -> Result<Vec<PathBuf>> {
    let Some(workspace) = doc.get("workspace") else { return Ok(Vec::new()) };
    let strings = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(Item::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    let excluded: Vec<PathBuf> = strings("exclude").iter().flat_map(|p| expand(root, p)).collect();
    let mut found: Vec<PathBuf> = strings("members")
        .iter()
        .flat_map(|p| expand(root, p))
        .filter(|d| d.join("Cargo.toml").is_file() && !excluded.contains(d))
        .filter_map(|d| dunce::canonicalize(d).ok())
        .filter(|d| d != root)
        .collect();
    found.sort();
    found.dedup();
    Ok(found)
}

/// The folders a member pattern like `crates/*` stands for.
fn expand(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut dirs = vec![root.to_owned()];
    for part in pattern.trim_end_matches('/').split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if !part.contains(['*', '?', '[']) {
            dirs = dirs.into_iter().map(|d| d.join(part)).filter(|d| d.is_dir()).collect();
            continue;
        }
        let Ok(glob) = Glob::new(part).map(|g| g.compile_matcher()) else { return Vec::new() };
        dirs = dirs
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir() && glob.is_match(e.file_name()))
            .map(|e| e.path())
            .collect();
    }
    dirs
}

/// One dependency as written in a `Cargo.toml`, with `workspace = true` already filled in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spec {
    /// The name the code uses; the key in the table.
    pub name: String,
    /// The crate's name on the registry, when it differs (`package = "..."`).
    pub package: Option<String>,
    pub section: Section,
    pub version: Option<String>,
    pub path: Option<String>,
    pub git: Option<String>,
    /// `branch`, `tag` or `rev` of a git dependency.
    pub reference: Option<String>,
    /// Another registry than crates.io.
    pub registry: Option<String>,
    pub optional: bool,
    pub inherited: bool,
    /// The table it is in, e.g. `dependencies` or `target`, `cfg(unix)`, `dependencies`; for an
    /// inherited one, the table of the workspace root it comes from.
    pub table: Vec<String>,
    /// Written as `name = "1.0"` rather than as a table with `version`.
    pub short: bool,
}

impl Spec {
    pub fn crate_name(&self) -> &str {
        self.package.as_deref().unwrap_or(&self.name)
    }

    /// The keys of its version requirement in its manifest (the root's, when inherited).
    pub fn version_keys(&self) -> Vec<String> {
        let mut keys = self.table.clone();
        keys.push(self.name.clone());
        if !self.short {
            keys.push("version".to_owned());
        }
        keys
    }

    /// The platform of a `[target.'cfg(...)'.dependencies]` entry.
    pub fn target(&self) -> Option<&str> {
        match self.table.as_slice() {
            [first, target, _] if first == "target" => Some(target),
            _ => None,
        }
    }
}

const SECTIONS: [(&str, Section); 5] = [
    ("dependencies", Section::Dependencies),
    ("dev-dependencies", Section::DevDependencies),
    ("dev_dependencies", Section::DevDependencies),
    ("build-dependencies", Section::BuildDependencies),
    ("build_dependencies", Section::BuildDependencies),
];

/// Every dependency of the package in `doc`, platform-specific ones included; `workspace` is the
/// root manifest that `workspace = true` refers to. A dependency of one name in two places (e.g.
/// for two platforms) is listed once per section.
pub fn dependencies(doc: &DocumentMut, workspace: Option<&DocumentMut>) -> Vec<Spec> {
    let mut tables: Vec<(&dyn TableLike, Section, Vec<String>)> = Vec::new();
    for (key, section) in SECTIONS {
        if let Some(t) = doc.get(key).and_then(Item::as_table_like) {
            tables.push((t, section, vec![key.to_owned()]));
        }
    }
    if let Some(targets) = doc.get("target").and_then(Item::as_table_like) {
        for (platform, target) in targets.iter() {
            for (key, section) in SECTIONS {
                if let Some(t) = target.get(key).and_then(Item::as_table_like) {
                    tables.push((t, section, vec!["target".to_owned(), platform.to_owned(), key.to_owned()]));
                }
            }
        }
    }
    let inherited = workspace.and_then(|w| w.get("workspace")?.get("dependencies")?.as_table_like());
    let mut out: Vec<Spec> = Vec::new();
    for (table, section, path) in tables {
        for (name, item) in table.iter() {
            let mut spec = spec(name, item, section, path.clone());
            if spec.inherited
                && let Some(from) = inherited.and_then(|t| t.get(name))
            {
                let base = self::spec(name, from, section, vec!["workspace".to_owned(), "dependencies".to_owned()]);
                spec =
                    Spec { optional: spec.optional, inherited: true, package: spec.package.or(base.package), ..base };
            }
            if spec.optional && section == Section::Dependencies {
                spec.section = Section::OptionalDependencies;
            }
            if !out.iter().any(|o| o.name == spec.name && o.section == spec.section) {
                out.push(spec);
            }
        }
    }
    out
}

/// The crates `[patch.<registry>]` of a root manifest puts in place of the published ones, with the registry.
pub fn patches(doc: &DocumentMut) -> Vec<(String, Spec)> {
    let Some(patch) = doc.get("patch").and_then(Item::as_table_like) else { return Vec::new() };
    let mut out = Vec::new();
    for (registry, table) in patch.iter() {
        let Some(table) = table.as_table_like() else { continue };
        let path = vec!["patch".to_owned(), registry.to_owned()];
        for (name, item) in table.iter() {
            out.push((registry.to_owned(), spec(name, item, Section::Overrides, path.clone())));
        }
    }
    out
}

/// `[workspace.dependencies]` of a root manifest, as the virtual root's own list.
pub fn workspace_dependencies(doc: &DocumentMut) -> Vec<Spec> {
    let Some(table) = doc.get("workspace").and_then(|w| w.get("dependencies")).and_then(Item::as_table_like) else {
        return Vec::new();
    };
    let path = vec!["workspace".to_owned(), "dependencies".to_owned()];
    table.iter().map(|(name, item)| spec(name, item, Section::Dependencies, path.clone())).collect()
}

fn spec(name: &str, item: &Item, section: Section, table: Vec<String>) -> Spec {
    let mut spec = Spec { name: name.to_owned(), section, table, ..Spec::default() };
    if let Some(version) = item.as_str() {
        spec.version = Some(version.to_owned());
        spec.short = true;
        return spec;
    }
    let Some(t) = item.as_table_like() else { return spec };
    let text = |key: &str| t.get(key).and_then(Item::as_str).map(str::to_owned);
    spec.version = text("version");
    spec.path = text("path");
    spec.git = text("git");
    spec.reference = text("branch").or_else(|| text("tag")).or_else(|| text("rev"));
    spec.package = text("package");
    spec.registry = text("registry");
    spec.optional = t.get("optional").and_then(Item::as_bool).unwrap_or(false);
    spec.inherited = t.get("workspace").and_then(Item::as_bool).unwrap_or(false);
    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_per_registry() {
        let doc: DocumentMut = r#"
            [patch.crates-io]
            serde = { path = "../serde" }
            [patch."https://github.com/org/repo"]
            demo = { git = "https://github.com/me/demo", branch = "fix" }
        "#
        .parse()
        .unwrap();
        let found: Vec<_> = patches(&doc)
            .into_iter()
            .map(|(registry, spec)| (registry, spec.name, spec.path, spec.git, spec.section))
            .collect();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], ("crates-io".into(), "serde".into(), Some("../serde".into()), None, Section::Overrides));
        assert_eq!(
            (found[1].0.as_str(), found[1].3.as_deref()),
            ("https://github.com/org/repo", Some("https://github.com/me/demo"))
        );
    }

    #[test]
    fn every_form_of_a_dependency() {
        let root: DocumentMut = r#"
            [workspace.dependencies]
            serde = { version = "1.0.200", features = ["derive"] }
            local = { path = "crates/local" }
        "#
        .parse()
        .unwrap();
        let doc: DocumentMut = r#"
            [package]
            name = "app"
            version.workspace = true

            [dependencies]
            anyhow = "1"
            serde = { workspace = true, optional = true }
            local.workspace = true
            json = { package = "serde_json", version = "~1.0" }
            git-dep = { git = "https://github.com/a/b", branch = "main" }

            [dependencies.tokio]
            version = "1.40"
            features = ["full"]

            [target.'cfg(unix)'.dependencies]
            libc = "0.2"

            [dev-dependencies]
            anyhow = "1"

            [build-dependencies]
            cc = "1"
        "#
        .parse()
        .unwrap();
        let deps = dependencies(&doc, Some(&root));
        let find = |name: &str, section| deps.iter().find(|d| d.name == name && d.section == section).expect(name);
        assert_eq!(find("anyhow", Section::Dependencies).version.as_deref(), Some("1"));
        assert_eq!(find("anyhow", Section::DevDependencies).version.as_deref(), Some("1"));
        let serde = find("serde", Section::OptionalDependencies);
        assert_eq!((serde.version.as_deref(), serde.inherited), (Some("1.0.200"), true));
        assert_eq!(find("local", Section::Dependencies).path.as_deref(), Some("crates/local"));
        assert_eq!(find("json", Section::Dependencies).crate_name(), "serde_json");
        assert_eq!(find("git-dep", Section::Dependencies).reference.as_deref(), Some("main"));
        assert_eq!(find("tokio", Section::Dependencies).version.as_deref(), Some("1.40"));
        let libc = find("libc", Section::Dependencies);
        assert_eq!((libc.version.as_deref(), libc.target()), (Some("0.2"), Some("cfg(unix)")));
        assert_eq!(libc.version_keys(), ["target", "cfg(unix)", "dependencies", "libc"]);
        assert_eq!(serde.version_keys(), ["workspace", "dependencies", "serde", "version"]);
        assert_eq!(find("tokio", Section::Dependencies).version_keys(), ["dependencies", "tokio", "version"]);
        assert_eq!(find("cc", Section::BuildDependencies).version.as_deref(), Some("1"));
        // No version of its own: from the workspace.
        assert_eq!(package_version(&doc, Some(&root)), None);
        let root_with_version: DocumentMut = "[workspace.package]\nversion = \"0.3.0\"".parse().unwrap();
        assert_eq!(package_version(&doc, Some(&root_with_version)).as_deref(), Some("0.3.0"));
    }
}
