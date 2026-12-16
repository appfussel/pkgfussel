//! The packages a Composer project requires.

use crate::manifest::{self, Installed, Locked};
use pkgfussel_core::{Package, Result, Section, Source, Workspace};
use std::path::Path;

/// Composer has no workspaces: the project is the one.
pub fn workspaces(root: &Path) -> Result<Vec<Workspace>> {
    let manifest = manifest::read(root)?;
    let folder = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(vec![Workspace {
        name: manifest.name.filter(|n| !n.trim().is_empty()).unwrap_or(folder),
        path: ".".to_owned(),
        dir: root.to_string_lossy().into_owned(),
    }])
}

pub fn packages(workspace: &Workspace) -> Result<Vec<Package>> {
    let dir = Path::new(&workspace.dir);
    let manifest = manifest::read(dir)?;
    let installed = Installed::read(dir);
    let repositories = manifest.repositories.all();
    let sections = [(&manifest.require, Section::Dependencies), (&manifest.require_dev, Section::DevDependencies)];
    let mut out = Vec::new();
    for (required, section) in sections {
        for (name, constraint) in required {
            let found = installed.get(name);
            let source = source(name, constraint, found, &repositories);
            let installed = match source {
                Source::Platform => None,
                _ => found.map(|p| p.version.clone()),
            };
            out.push(Package {
                name: name.clone(),
                section,
                declared: constraint.clone(),
                source,
                installed,
                description: found.and_then(|p| p.description.clone()).filter(|d| !d.trim().is_empty()),
                platforms: Vec::new(),
            });
        }
    }
    Ok(out)
}

fn source(name: &str, constraint: &str, found: Option<&Locked>, repositories: &[(String, String)]) -> Source {
    if manifest::is_platform(name) {
        return Source::Platform;
    }
    let dist = found.and_then(|p| p.dist.as_ref());
    if dist.is_some_and(|d| d.kind == "path") {
        return Source::Local;
    }
    // From a repository the manifest names: a git repository, or a branch of one.
    let from_vcs = found.and_then(|p| p.source.as_ref()).is_some_and(|s| {
        let url = s.url.trim_end_matches(".git");
        repositories.iter().any(|(kind, repo)| {
            matches!(kind.as_str(), "vcs" | "git" | "github" | "gitlab" | "bitbucket")
                && repo.trim_end_matches(".git") == url
        })
    });
    if from_vcs || constraint.trim().starts_with("dev-") {
        return Source::Git;
    }
    if dist.is_some_and(|d| d.kind == "artifact") {
        return Source::Url;
    }
    Source::Registry { name: name.to_owned(), range: constraint.to_owned() }
}
