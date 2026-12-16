use crate::pom::{self, Model, Pom};
use crate::version::{Requirement, Version};
use pkgfussel_core::{Package, Result, Section, Source, Workspace};
use std::path::{Path, PathBuf};

/// The root project, then its modules and theirs, sorted by path.
pub fn workspaces(root: &Path) -> Result<Vec<Workspace>> {
    let root = dunce::canonicalize(root)?;
    let pom = Pom::read(&root.join("pom.xml"))?;
    let mut out =
        vec![Workspace { name: pom.artifact.clone(), path: ".".to_owned(), dir: root.to_string_lossy().into_owned() }];
    let mut todo: Vec<(PathBuf, Pom)> = vec![(root.clone(), pom)];
    let mut members = Vec::new();
    while let Some((dir, pom)) = todo.pop() {
        for module in &pom.modules {
            let path = dir.join(module);
            let file = if path.is_dir() { path.join("pom.xml") } else { path.clone() };
            let Ok(found) = Pom::read(&file) else { continue };
            let Some(folder) = file.parent().and_then(|d| dunce::canonicalize(d).ok()) else { continue };
            if members.iter().any(|(d, _): &(PathBuf, String)| *d == folder) || folder == root {
                continue;
            }
            members.push((folder.clone(), found.artifact.clone()));
            todo.push((folder, found));
        }
    }
    members.sort();
    for (dir, name) in members {
        let path = dir.strip_prefix(&root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        out.push(Workspace { name, path, dir: dir.to_string_lossy().into_owned() });
    }
    Ok(out)
}

/// Where Maven puts a dependency of `scope`.
pub fn section(scope: Option<&str>, optional: bool) -> Section {
    match scope {
        Some("test") => Section::DevDependencies,
        Some("provided" | "system") => Section::PeerDependencies,
        _ if optional => Section::OptionalDependencies,
        _ => Section::Dependencies,
    }
}

/// The dependencies of the module in `workspace`. Maven keeps no lockfile: the version a
/// dependency resolves to counts as installed once it is in the local repository.
pub fn packages(workspace: &Workspace) -> Result<Vec<Package>> {
    let model = Model::load(&Path::new(&workspace.dir).join("pom.xml"))?;
    let managed = model.managed();
    let local = pom::local_repository();
    let siblings = modules_of(&model);
    let mut out: Vec<Package> = Vec::new();
    for dep in &model.chain[0].dependencies {
        let group = model.resolve(&dep.group);
        let artifact = model.resolve(&dep.artifact);
        let name = format!("{group}:{artifact}");
        let from = managed.iter().find(|(m, _)| m.group == group && m.artifact == artifact);
        let scope = dep.scope.clone().or_else(|| from.and_then(|(m, _)| m.scope.clone()));
        let section = section(scope.as_deref(), dep.optional);
        if out.iter().any(|p| p.name == name && p.section == section) {
            continue;
        }
        let (declared, source) = match (&dep.version, from) {
            _ if siblings.contains(&name) => {
                (dep.version.as_deref().map(|v| model.resolve(v)).unwrap_or_default(), Source::Workspace)
            }
            (Some(v), _) => {
                let v = model.resolve(v);
                (v.clone(), Source::Registry { name: name.clone(), range: v })
            }
            (None, Some((m, by))) => (m.version.clone().unwrap_or_default(), Source::Catalog { catalog: by.clone() }),
            (None, None) => (String::new(), Source::Catalog { catalog: String::new() }),
        };
        let found = local.as_deref().and_then(|repo| downloaded(repo, &group, &artifact, &declared));
        let description =
            found.as_deref().and_then(|v| pom::local_pom(&group, &artifact, v)).and_then(|p| p.description.or(p.name));
        out.push(Package { name, section, declared, source, installed: found, description, platforms: Vec::new() });
    }
    Ok(out)
}

/// `group:artifact` of every module the parents on disk build, so the project's own show as workspaces.
fn modules_of(model: &Model) -> Vec<String> {
    module_poms(model).into_iter().map(|(name, _)| name).collect()
}

/// Every module the parents on disk build, as `group:artifact` and its pom.
pub fn module_poms(model: &Model) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for parent in model.chain.iter().skip(1) {
        let Some(dir) = parent.file.parent() else { continue };
        for module in &parent.modules {
            let path = dir.join(module);
            let file = if path.is_dir() { path.join("pom.xml") } else { path };
            if let Ok(found) = Pom::read(&file) {
                out.push((format!("{}:{}", found.group_id().unwrap_or_default(), found.artifact), file));
            }
        }
    }
    out
}

/// The version of `group:artifact` that `declared` resolves to, when it is in the local repository.
pub fn downloaded(repo: &Path, group: &str, artifact: &str, declared: &str) -> Option<String> {
    let requirement = Requirement::parse(declared)?;
    let dir = pom::artifact_dir(repo, group, artifact);
    let present = |v: &str| dir.join(v).join(format!("{artifact}-{v}.pom")).is_file();
    if let Requirement::Soft(v) = &requirement {
        return present(&v.text).then(|| v.text.clone());
    }
    std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| Version::parse(&e.ok()?.file_name().to_string_lossy()))
        .filter(|v| requirement.matches(v) && present(&v.text))
        .max()
        .map(|v| v.text)
}
