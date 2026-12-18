//! Gradle support: projects of a build, dependencies from build scripts and the version catalog,
//! plugins; versions and registries through the Maven support. [`JavaEcosystem`] picks Maven or
//! Gradle for a project.

mod cache;
mod catalog;
mod commands;
mod convention;
mod edit;
mod graph;
mod hierarchy;
pub mod java;
pub(crate) mod packages;
mod project;
mod registry;
mod report;
mod script;

use pkgfussel_core::{
    Advisories, BoxFuture, Change, ConfigFile, ConfigFormat, ConfigValue, DependencyGraph, Ecosystem, EcosystemInfo,
    EcosystemKind, Net, Package, PackageDetails, PackageManager, Platform, ReleaseNotes, Result, SearchHit, Section,
    SizeReport, Step, UpdateReport, Workspace, config_files,
};
use pkgfussel_maven::MavenEcosystem;
use pkgfussel_maven::registry as maven;
use std::path::{Path, PathBuf};

pub struct GradleEcosystem;

const CONFIG_FILES: [config_files::Known; 1] =
    [(project::PROPERTIES, "Gradle's settings and the properties of this build", ConfigFormat::Ini)];

impl Ecosystem for GradleEcosystem {
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>> {
        if project::first(root, &project::SETTINGS).is_none() && project::first(root, &project::BUILD).is_none() {
            return Ok(None);
        }
        Ok(Some(EcosystemInfo {
            kind: EcosystemKind::Java,
            package_manager: PackageManager::Gradle,
            package_manager_version: project::wrapper_version(root),
            has_workspaces: !project::settings(root).includes.is_empty(),
        }))
    }

    fn workspaces(&self, root: &Path) -> Result<Vec<Workspace>> {
        project::workspaces(root)
    }

    fn packages(&self, workspace: &Workspace) -> Result<Vec<Package>> {
        packages::packages(workspace)
    }

    fn platforms(&self, workspace: &Workspace) -> Result<Vec<Platform>> {
        Ok(hierarchy::platforms(Path::new(&workspace.dir)))
    }

    fn updates<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [Package],
        refresh: bool,
    ) -> BoxFuture<'a, Result<UpdateReport>> {
        Box::pin(registry::updates(net, root, packages, refresh))
    }

    fn details<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<PackageDetails>> {
        Box::pin(async move { maven::details(net, &registry::repos(root), name, refresh).await })
    }

    fn release_notes<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        from: Option<&'a str>,
        to: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<ReleaseNotes>> {
        Box::pin(async move { maven::release_notes(net, &registry::repos(root), name, from, to, refresh).await })
    }

    fn search<'a>(
        &'a self,
        net: &'a Net,
        _root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>> {
        Box::pin(maven::search(net, query, refresh))
    }

    fn add_steps(
        &self,
        _: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        commands::add_steps(&build(workspace), workspace, name, section, range, &[])
    }

    fn add_platform_steps(
        &self,
        _: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
        platforms: &[String],
    ) -> Result<Vec<Step>> {
        commands::add_steps(&build(workspace), workspace, name, section, range, platforms)
    }

    fn change_steps(&self, _: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
        commands::change_steps(&build(workspace), workspace, changes)
    }

    fn range_steps(&self, _: &Path, workspace: &Workspace, name: &str, _: Section, range: &str) -> Result<Vec<Step>> {
        commands::range_steps(&build(workspace), workspace, name, range)
    }

    fn config_files(&self, root: &Path) -> Result<Vec<ConfigFile>> {
        config_files::files(root, &CONFIG_FILES)
    }

    fn save_config_file(&self, root: &Path, name: &str, content: Option<&str>) -> Result<()> {
        config_files::save(root, &CONFIG_FILES, name, content)
    }

    fn set_config_value(&self, root: &Path, name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()> {
        config_files::set_value(root, &CONFIG_FILES, name, key, value)
    }

    fn set_config_comment(&self, root: &Path, name: &str, key: &[String], comment: Option<&str>) -> Result<()> {
        config_files::set_comment(root, &CONFIG_FILES, name, key, comment)
    }

    fn remove_steps(&self, _: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
        commands::remove_steps(&build(workspace), workspace, names)
    }

    fn install_steps(&self, _: &Path, workspace: &Workspace) -> Result<Vec<Step>> {
        commands::install_steps(&build(workspace), workspace)
    }

    fn sizes(&self, _: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
        graph::sizes(workspace, progress)
    }

    fn install_signature(&self, root: &Path, workspace: &Workspace) -> String {
        let dir = Path::new(&workspace.dir);
        [project::first(dir, &project::BUILD), Some(root.join(catalog::FILE)), project::first(root, &project::SETTINGS)]
            .into_iter()
            .chain(catalog::files(root).into_iter().map(|(_, f)| Some(f)))
            .map(|f| {
                f.and_then(|f| std::fs::metadata(f).ok())
                    .and_then(|m| m.modified().ok())
                    .map_or_else(|| "-".to_owned(), |t| format!("{t:?}"))
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    fn registry_sizes<'a>(
        &'a self,
        _: &'a Net,
        _: &'a Path,
        packages: &'a [(String, String)],
    ) -> BoxFuture<'a, Vec<Option<u64>>> {
        Box::pin(async move { vec![None; packages.len()] })
    }

    fn dependencies(&self, _: &Path, workspace: &Workspace) -> Result<DependencyGraph> {
        graph::dependencies(workspace)
    }

    fn advisories<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories> {
        Box::pin(async move { pkgfussel_maven::osv::advisories(net, &registry::repos(root), packages, refresh).await })
    }
}

/// Java projects: Maven where there is a pom.xml, Gradle otherwise. A project that uses Kotlin is
/// detected as [`EcosystemKind::Kotlin`] and handled the same way.
pub struct JavaEcosystem;

/// Whether the build at `root` uses Kotlin: the Kotlin Maven plugin, or a Kotlin Gradle plugin in a
/// settings or build script of the build or in its version catalog.
fn uses_kotlin(root: &Path) -> bool {
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    if root.join("pom.xml").is_file() {
        return read(&root.join("pom.xml")).contains("kotlin-maven-plugin");
    }
    let plugin = regex::Regex::new(r#"org\.jetbrains\.kotlin|\bkotlin\s*\(\s*""#).expect("valid pattern");
    let mut files: Vec<PathBuf> = project::first(root, &project::SETTINGS).into_iter().collect();
    files.push(root.join("gradle/libs.versions.toml"));
    let dirs = project::workspaces(root).map(|w| w.into_iter().map(|w| PathBuf::from(w.dir)).collect());
    files.extend(dirs.unwrap_or_else(|_| vec![root.to_path_buf()]).iter().filter_map(|d| project::first(d, &project::BUILD)));
    files.iter().any(|f| plugin.is_match(&read(f)))
}

/// The root of the build the workspace is in: the opened one, or `buildSrc` or an included build in it.
fn build(workspace: &Workspace) -> PathBuf {
    project::root_of(Path::new(&workspace.dir))
}

fn at(dir: &Path) -> &'static dyn Ecosystem {
    if dir.join("pom.xml").is_file() { &MavenEcosystem } else { &GradleEcosystem }
}

fn of(workspace: &Workspace) -> &'static dyn Ecosystem {
    at(Path::new(&workspace.dir))
}

impl Ecosystem for JavaEcosystem {
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>> {
        let Some(mut info) = at(root).detect(root)? else { return Ok(None) };
        if uses_kotlin(root) {
            info.kind = EcosystemKind::Kotlin;
        }
        Ok(Some(info))
    }

    fn workspaces(&self, root: &Path) -> Result<Vec<Workspace>> {
        at(root).workspaces(root)
    }

    fn packages(&self, workspace: &Workspace) -> Result<Vec<Package>> {
        of(workspace).packages(workspace)
    }

    fn platforms(&self, workspace: &Workspace) -> Result<Vec<Platform>> {
        of(workspace).platforms(workspace)
    }

    fn updates<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [Package],
        refresh: bool,
    ) -> BoxFuture<'a, Result<UpdateReport>> {
        at(root).updates(net, root, packages, refresh)
    }

    fn details<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<PackageDetails>> {
        at(root).details(net, root, name, refresh)
    }

    fn release_notes<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        from: Option<&'a str>,
        to: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<ReleaseNotes>> {
        at(root).release_notes(net, root, name, from, to, refresh)
    }

    fn search<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>> {
        at(root).search(net, root, query, refresh)
    }

    fn add_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        of(workspace).add_steps(root, workspace, name, section, range)
    }

    fn add_platform_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
        platforms: &[String],
    ) -> Result<Vec<Step>> {
        of(workspace).add_platform_steps(root, workspace, name, section, range, platforms)
    }

    fn change_steps(&self, root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
        of(workspace).change_steps(root, workspace, changes)
    }

    fn range_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        of(workspace).range_steps(root, workspace, name, section, range)
    }

    fn config_files(&self, root: &Path) -> Result<Vec<ConfigFile>> {
        at(root).config_files(root)
    }

    fn save_config_file(&self, root: &Path, name: &str, content: Option<&str>) -> Result<()> {
        at(root).save_config_file(root, name, content)
    }

    fn set_config_value(&self, root: &Path, name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()> {
        at(root).set_config_value(root, name, key, value)
    }

    fn set_config_comment(&self, root: &Path, name: &str, key: &[String], comment: Option<&str>) -> Result<()> {
        at(root).set_config_comment(root, name, key, comment)
    }

    fn remove_steps(&self, root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
        of(workspace).remove_steps(root, workspace, names)
    }

    fn install_steps(&self, root: &Path, workspace: &Workspace) -> Result<Vec<Step>> {
        of(workspace).install_steps(root, workspace)
    }

    fn sizes(&self, root: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
        of(workspace).sizes(root, workspace, progress)
    }

    fn install_signature(&self, root: &Path, workspace: &Workspace) -> String {
        of(workspace).install_signature(root, workspace)
    }

    fn registry_sizes<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, String)],
    ) -> BoxFuture<'a, Vec<Option<u64>>> {
        at(root).registry_sizes(net, root, packages)
    }

    fn dependencies(&self, root: &Path, workspace: &Workspace) -> Result<DependencyGraph> {
        of(workspace).dependencies(root, workspace)
    }

    fn advisories<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories> {
        at(root).advisories(net, root, packages, refresh)
    }
}
