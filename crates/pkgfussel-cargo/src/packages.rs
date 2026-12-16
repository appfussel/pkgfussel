//! The workspaces of a Cargo project and the crates each one depends on.

use crate::lock::Lock;
use crate::manifest::{self, Spec};
use pkgfussel_core::{Package, Result, Section, Source, Workspace};
use std::path::{Path, PathBuf};

pub fn workspaces(root: &Path) -> Result<Vec<Workspace>> {
    let doc = manifest::read(root)?;
    let folder = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = vec![Workspace {
        // A virtual manifest has no name; a member may well be called like the folder.
        name: manifest::package_name(&doc).unwrap_or_else(|| format!("{folder} (workspace)")),
        path: ".".to_owned(),
        dir: root.to_string_lossy().into_owned(),
    }];
    for dir in manifest::members(root, &doc)? {
        let Ok(member) = manifest::read(&dir) else { continue };
        let path = dir.strip_prefix(root).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
        let name = manifest::package_name(&member).unwrap_or_else(|| path.clone());
        out.push(Workspace { name, path, dir: dir.to_string_lossy().into_owned() });
    }
    Ok(out)
}

pub fn packages(workspace: &Workspace) -> Result<Vec<Package>> {
    let dir = Path::new(&workspace.dir);
    let doc = manifest::read(dir)?;
    let root_dir = manifest::workspace_root(dir).unwrap_or_else(|| dir.to_owned());
    let root = if root_dir == dir { None } else { manifest::read(&root_dir).ok() };
    let root_doc = root.as_ref().unwrap_or(&doc);
    // A virtual manifest has no package: its list is what the members can inherit.
    let specs = if doc.contains_key("package") {
        manifest::dependencies(&doc, Some(root_doc))
    } else {
        manifest::workspace_dependencies(&doc)
    };
    let members = manifest::members(&root_dir, root_doc).unwrap_or_default();
    let lock = Lock::read(&root_dir);
    let version = manifest::package_version(&doc, Some(root_doc));
    let member = manifest::package_name(&doc).and_then(|n| lock.member(&n, version.as_deref()));
    let sources = registry_sources();
    // Patches count for the whole workspace: they show with its root.
    let patches = if root.is_none() { manifest::patches(&doc) } else { Vec::new() };
    let patched = patches.into_iter().map(|(registry, spec)| {
        let path = spec.path.as_ref().map(|p| dunce::canonicalize(dir.join(p)).unwrap_or_else(|_| dir.join(p)));
        Package {
            declared: declared(&spec),
            installed: lock.version_of(None, spec.crate_name(), None),
            description: path.as_ref().and_then(|p| manifest::read(p).ok()).and_then(|d| manifest::description(&d)),
            source: Source::Override { target: format!("[patch.{registry}]") },
            name: spec.name,
            section: Section::Overrides,
            platforms: Vec::new(),
        }
    });
    let mut packages: Vec<Package> = specs
        .into_iter()
        .map(|spec| {
            // An inherited path is relative to the workspace root.
            let base = if spec.inherited { &root_dir } else { dir };
            let path = spec.path.as_ref().map(|p| dunce::canonicalize(base.join(p)).unwrap_or_else(|_| base.join(p)));
            let installed = lock.version_of(member, spec.crate_name(), spec.version.as_deref());
            let description = match &path {
                Some(p) => manifest::read(p).ok().and_then(|d| manifest::description(&d)),
                None => installed.as_deref().and_then(|v| described(&sources, spec.crate_name(), v)),
            };
            let source = source(&spec, path.as_deref(), &members, &root_dir);
            Package {
                declared: declared(&spec),
                name: spec.name,
                section: spec.section,
                source,
                installed,
                description,
                platforms: Vec::new(),
            }
        })
        .collect();
    packages.extend(patched);
    Ok(packages)
}

fn source(spec: &Spec, path: Option<&Path>, members: &[PathBuf], root: &Path) -> Source {
    if let Some(path) = path {
        return if members.iter().any(|m| m == path) || path == root { Source::Workspace } else { Source::Local };
    }
    if spec.git.is_some() {
        return Source::Git;
    }
    if spec.registry.is_some() {
        // Another registry than crates.io: not looked up there.
        return Source::Url;
    }
    Source::Registry {
        name: spec.crate_name().to_owned(),
        range: spec.version.clone().unwrap_or_else(|| "*".to_owned()),
    }
}

/// What the range column shows: the version requirement, or where else the crate comes from.
fn declared(spec: &Spec) -> String {
    if let Some(path) = &spec.path {
        return path.clone();
    }
    if let Some(git) = &spec.git {
        return match &spec.reference {
            Some(r) => format!("{git}#{r}"),
            None => git.clone(),
        };
    }
    let version = spec.version.clone().unwrap_or_else(|| "*".to_owned());
    match &spec.registry {
        Some(registry) => format!("{version} ({registry})"),
        None => version,
    }
}

/// The folders Cargo unpacks downloaded crates into, one per registry.
pub(crate) fn registry_sources() -> Vec<PathBuf> {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".cargo")));
    let Some(src) = home.map(|h| h.join("registry/src")) else { return Vec::new() };
    std::fs::read_dir(src).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// The description of a downloaded crate, from its own manifest.
fn described(sources: &[PathBuf], name: &str, version: &str) -> Option<String> {
    sources
        .iter()
        .find_map(|s| manifest::read(&s.join(format!("{name}-{version}"))).ok().and_then(|d| manifest::description(&d)))
}
