//! Changing dependencies: the build's files are written here, Gradle only resolves afterwards.

use crate::edit::{self, Edit};
use crate::java;
use crate::registry::requirement;
use crate::report;
use pkgfussel_core::{Change, Command, Error, Result, Section, Step, Workspace};
use pkgfussel_maven::version::Requirement;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

const WRAPPER: &str = if cfg!(windows) { "gradlew.bat" } else { "gradlew" };

/// `gradlew` of the build or of a build around it, as `buildSrc` and included builds use the
/// outer one's, with the folder it is in; else `gradle` when it is installed.
fn gradle(root: &Path) -> Option<(String, PathBuf)> {
    if let Some(dir) = root.ancestors().find(|d| d.join(WRAPPER).is_file()) {
        return Some((dir.join(WRAPPER).to_string_lossy().into_owned(), dir.to_owned()));
    }
    let names: &[&str] = if cfg!(windows) { &["gradle.bat", "gradle.exe"] } else { &["gradle"] };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .any(|dir| names.iter().any(|n| dir.join(n).is_file()))
        .then(|| ("gradle".to_owned(), root.to_owned()))
}

/// Gradle for the build at `root`, run on a Java it supports when the default one is too new for it.
fn command(root: &Path) -> Option<Command> {
    let (gradle, wrapper) = gradle(root)?;
    let command = Command::new(&gradle, root);
    Some(match java::home(&wrapper) {
        Some(home) => command.env("JAVA_HOME", home),
        None => command,
    })
}

/// Resolves and downloads the project's dependencies now, when Gradle is there; without it the
/// files are changed only.
fn resolve(root: &Path, workspace: &Workspace) -> Vec<Step> {
    download(root, workspace).unwrap_or_default()
}

/// One write per file with every edit to it, the last ones first so the positions hold.
fn writes(edits: Vec<Edit>) -> Result<Vec<Step>> {
    let mut by_file: BTreeMap<PathBuf, Vec<(Range<usize>, String, String)>> = BTreeMap::new();
    for Edit { file, range, text, what } in edits {
        let list = by_file.entry(file).or_default();
        // Two dependencies on one variable change it once.
        if !list.iter().any(|(r, _, _)| *r == range) {
            list.push((range, text, what));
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

/// A version or range Gradle understands, with nothing in it that would break the file.
fn checked(version: &str) -> Result<&str> {
    let version = version.trim();
    if version.is_empty()
        || version.contains(['"', '\'', '\n', '$', ' '])
        || Requirement::parse(&requirement(version)).is_none()
    {
        return Err(Error::invalid(format!("{version} is no Gradle version or range")));
    }
    Ok(version)
}

fn changed(what: String, version: &str) -> String {
    format!("{what} to {version}")
}

pub fn change_steps(root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
    let edits = changes
        .iter()
        .map(|c| {
            let version = checked(&c.version)?;
            let mut e = edit::site(root, workspace, &c.name)?.edit(version);
            e.what = changed(e.what, version);
            Ok(e)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut steps = writes(edits)?;
    steps.extend(resolve(root, workspace));
    Ok(steps)
}

pub fn range_steps(root: &Path, workspace: &Workspace, name: &str, range: &str) -> Result<Vec<Step>> {
    change_steps(
        root,
        workspace,
        &[Change { name: name.to_owned(), section: Section::Dependencies, version: range.to_owned() }],
    )
}

pub fn add_steps(
    root: &Path,
    workspace: &Workspace,
    name: &str,
    section: Section,
    range: &str,
    platforms: &[String],
) -> Result<Vec<Step>> {
    let range = checked(range)?;
    let mut steps = writes(edit::add(root, workspace, name, section, range, platforms)?)?;
    steps.extend(resolve(root, workspace));
    Ok(steps)
}

/// An init script with a task that resolves every configuration of a project, so Gradle downloads
/// all it needs. Leniently: what cannot be resolved here, like another platform's parts, is left out.
/// With `-Ppkgfussel.report=<folder>` it writes there what it resolved, one file per project: the
/// versions each requested dependency got and the modules each module brought in.
const DOWNLOAD: &str = r#"import groovy.json.JsonOutput
import org.gradle.api.artifacts.component.ModuleComponentIdentifier
import org.gradle.api.artifacts.component.ModuleComponentSelector
import org.gradle.api.artifacts.result.ResolvedDependencyResult

def report = gradle.startParameter.projectProperties["pkgfussel.report"]

allprojects {
    tasks.register("downloadDependencies") {
        def resolvable = configurations.matching { it.canBeResolved }
        def path = project.path
        doLast {
            def requested = new TreeMap()
            def edges = new TreeMap()
            def module = { id -> id instanceof ModuleComponentIdentifier ? "${id.group}:${id.module}:${id.version}".toString() : null }
            resolvable.each { configuration ->
                configuration.incoming.artifactView { lenient = true }.files.files
                def result
                try {
                    result = configuration.incoming.resolutionResult
                    result.root
                } catch (Exception ignored) {
                    return
                }
                result.root.dependencies.each { d ->
                    if (d instanceof ResolvedDependencyResult && d.requested instanceof ModuleComponentSelector
                            && d.selected.id instanceof ModuleComponentIdentifier) {
                        def key = "${d.requested.group}:${d.requested.module}@${d.requested.version}".toString()
                        requested.computeIfAbsent(key) { new TreeSet() } << d.selected.id.version
                    }
                }
                result.allComponents.each { c ->
                    def from = module(c.id)
                    if (from == null) return
                    def to = edges.computeIfAbsent(from) { new TreeSet() }
                    c.dependencies.each { d ->
                        def target = d instanceof ResolvedDependencyResult ? module(d.selected.id) : null
                        if (target != null && target != from) to << target
                    }
                }
            }
            if (report) {
                def dir = new File(report)
                dir.mkdirs()
                new File(dir, path.replace(':', '_') + ".json").text = JsonOutput.toJson([requested: requested, edges: edges])
            }
        }
    }
}
"#;

/// Gradle downloads the dependencies of the project, or of the whole build from its root, and
/// notes what it resolved. `buildSrc` is built, and so resolved, with the build around it.
fn download(root: &Path, workspace: &Workspace) -> Option<Vec<Step>> {
    let root = match root.parent() {
        Some(outer) if root.file_name().is_some_and(|n| n == "buildSrc") => outer,
        _ => root,
    };
    let gradle = command(root)?;
    let script = std::env::temp_dir().join("pkgfussel-download.gradle").to_string_lossy().into_owned();
    let project = Path::new(&workspace.dir)
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let task = if project.is_empty() || project.starts_with("buildSrc") {
        "downloadDependencies".to_owned()
    } else {
        format!(":{}:downloadDependencies", project.replace('/', ":"))
    };
    let mut gradle = gradle.args(["--init-script", &script, "--no-configuration-cache", "--console=plain"]);
    if let Some(dir) = report::dir(root) {
        gradle = gradle.arg(format!("-Ppkgfussel.report={}", dir.to_string_lossy()));
    }
    Some(vec![
        Step::WriteFile {
            file: script.clone(),
            content: DOWNLOAD.to_owned(),
            summary: "Gradle task downloadDependencies".to_owned(),
        },
        Step::Run(gradle.arg(task)),
    ])
}

pub fn install_steps(root: &Path, workspace: &Workspace) -> Result<Vec<Step>> {
    download(root, workspace)
        .ok_or_else(|| Error::unavailable("The project has no gradlew and Gradle is not installed"))
}

pub fn remove_steps(root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
    writes(edit::remove(root, workspace, names)?)
}
