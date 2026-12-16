//! Changing dependencies: the pom.xml files are written here, Maven only resolves afterwards.

use crate::edit::{self, Site};
use crate::version::Requirement;
use pkgfussel_core::{Change, Command, Error, Result, Section, Step, Workspace};
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

fn module_pom(workspace: &Workspace) -> PathBuf {
    Path::new(&workspace.dir).join("pom.xml")
}

/// `mvnw` of the project, else `mvn` when it is installed.
fn maven(root: &Path) -> Option<String> {
    let wrapper = root.join(if cfg!(windows) { "mvnw.cmd" } else { "mvnw" });
    if wrapper.is_file() {
        return Some(wrapper.to_string_lossy().into_owned());
    }
    let names: &[&str] = if cfg!(windows) { &["mvn.cmd", "mvn.exe"] } else { &["mvn"] };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).any(|dir| names.iter().any(|n| dir.join(n).is_file())).then(|| "mvn".to_owned())
}

/// Downloads what the module needs now, when Maven is there; without it the pom is changed only.
fn resolve(root: &Path, workspace: &Workspace) -> Option<Step> {
    let mut command = Command::new(&maven(root)?, root).arg("-B").arg("dependency:resolve");
    if !workspace.is_root() {
        command = command.arg("-pl").arg(&workspace.path).arg("-am");
    }
    Some(Step::Run(command))
}

/// One write per file with every change to it, the last ones first so the positions hold.
fn writes(edits: Vec<(Site, String)>) -> Result<Vec<Step>> {
    let mut by_file: BTreeMap<PathBuf, Vec<(Range<usize>, String, String)>> = BTreeMap::new();
    for (site, value) in edits {
        let (file, range, text, what) = match site {
            Site::Text { file, range, what, .. } => (file, range, value.clone(), what),
            Site::Insert { file, at, indent, what } => {
                (file, at..at, format!("\n{indent}<version>{value}</version>"), what)
            }
        };
        let list = by_file.entry(file).or_default();
        // Two dependencies on one property change it once.
        if !list.iter().any(|(r, _, _)| *r == range) {
            list.push((range, text, format!("{what} to {value}")));
        }
    }
    let mut steps = Vec::new();
    for (file, mut list) in by_file {
        let mut content =
            std::fs::read_to_string(&file).map_err(|e| Error::not_found(format!("{}: {e}", file.display())))?;
        list.sort_by_key(|(r, _, _)| std::cmp::Reverse(r.start));
        for (range, text, _) in &list {
            content.replace_range(range.clone(), text);
        }
        let summary = list.iter().rev().map(|(_, _, s)| s.as_str()).collect::<Vec<_>>().join(", ");
        steps.push(Step::WriteFile { file: file.to_string_lossy().into_owned(), content, summary });
    }
    Ok(steps)
}

pub fn change_steps(root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
    let file = module_pom(workspace);
    let edits =
        changes.iter().map(|c| Ok((edit::site(&file, &c.name)?, c.version.clone()))).collect::<Result<Vec<_>>>()?;
    let mut steps = writes(edits)?;
    steps.extend(resolve(root, workspace));
    Ok(steps)
}

pub fn range_steps(root: &Path, workspace: &Workspace, name: &str, range: &str) -> Result<Vec<Step>> {
    let range = range.trim();
    if Requirement::parse(range).is_none() {
        return Err(Error::invalid(format!("{range} is no Maven version or range")));
    }
    let mut steps = writes(vec![(edit::site(&module_pom(workspace), name)?, range.to_owned())])?;
    steps.extend(resolve(root, workspace));
    Ok(steps)
}

pub fn add_steps(root: &Path, workspace: &Workspace, name: &str, section: Section, range: &str) -> Result<Vec<Step>> {
    let range = range.trim();
    if Requirement::parse(range).is_none() {
        return Err(Error::invalid(format!("{range} is no Maven version or range")));
    }
    let (scope, optional) = match section {
        Section::Dependencies => (None, false),
        Section::DevDependencies => (Some("test"), false),
        Section::PeerDependencies => (Some("provided"), false),
        Section::OptionalDependencies => (None, true),
        Section::BuildDependencies | Section::Overrides => {
            return Err(Error::invalid("Maven dependencies go in runtime, test, provided or optional"));
        }
    };
    let file = module_pom(workspace);
    let text = std::fs::read_to_string(&file)?;
    let content = edit::add(&text, name, range, scope, optional)?;
    let mut steps = vec![Step::WriteFile {
        file: file.to_string_lossy().into_owned(),
        content,
        summary: format!("add {name} {range}"),
    }];
    steps.extend(resolve(root, workspace));
    Ok(steps)
}

pub fn remove_steps(workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
    let file = module_pom(workspace);
    let text = std::fs::read_to_string(&file)?;
    let (content, count) = edit::remove(&file, &text, names)?;
    if count == 0 {
        return Err(Error::not_found(format!("{} not found in {}", names.join(", "), file.display())));
    }
    Ok(vec![Step::WriteFile {
        file: file.to_string_lossy().into_owned(),
        content,
        summary: format!("remove {}", names.join(", ")),
    }])
}
