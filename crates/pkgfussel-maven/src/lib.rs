//! Java support: Maven projects and Maven Central. Gradle reads versions, poms and registries
//! through `pom`, `registry` and `version`.

mod commands;
mod edit;
mod graph;
pub mod osv;
mod packages;
pub mod pom;
pub mod registry;
mod settings;
pub mod version;

use pkgfussel_core::{
    Advisories, BoxFuture, Change, ConfigFile, ConfigFormat, ConfigValue, DependencyGraph, Ecosystem, EcosystemInfo,
    EcosystemKind, Net, Package, PackageDetails, PackageManager, ReleaseNotes, Result, SearchHit, Section, SizeReport,
    Step, UpdateReport, Workspace, config_files,
};
use registry::Repos;
use std::path::Path;

pub struct MavenEcosystem;

const CONFIG_FILES: [config_files::Known; 2] = [
    (
        settings::PROJECT_FILE,
        "Logins, mirrors and repositories of this project; Maven reads it when .mvn/maven.config passes --settings=.mvn/settings.xml",
        ConfigFormat::Xml,
    ),
    (settings::MAVEN_CONFIG, "Options for every Maven run in this project", ConfigFormat::Arguments),
];

/// The Maven version the wrapper of the project downloads, from `distributionUrl`.
fn wrapper_version(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join(".mvn/wrapper/maven-wrapper.properties")).ok()?;
    let url = text.lines().find_map(|l| l.trim().strip_prefix("distributionUrl="))?;
    let file = url.rsplit('/').next()?;
    Some(file.strip_prefix("apache-maven-")?.split("-bin").next()?.to_owned())
}

impl Ecosystem for MavenEcosystem {
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>> {
        if !root.join("pom.xml").is_file() {
            return Ok(None);
        }
        let pom = pom::Pom::read(&root.join("pom.xml"))?;
        Ok(Some(EcosystemInfo {
            kind: EcosystemKind::Java,
            package_manager: PackageManager::Maven,
            package_manager_version: wrapper_version(root),
            has_workspaces: !pom.modules.is_empty(),
        }))
    }

    fn workspaces(&self, root: &Path) -> Result<Vec<Workspace>> {
        packages::workspaces(root)
    }

    fn packages(&self, workspace: &Workspace) -> Result<Vec<Package>> {
        packages::packages(workspace)
    }

    fn updates<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [Package],
        refresh: bool,
    ) -> BoxFuture<'a, Result<UpdateReport>> {
        Box::pin(async move { registry::updates(net, &Repos::of(root), packages, refresh).await })
    }

    fn details<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<PackageDetails>> {
        Box::pin(async move { registry::details(net, &Repos::of(root), name, refresh).await })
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
        Box::pin(async move { registry::release_notes(net, &Repos::of(root), name, from, to, refresh).await })
    }

    fn search<'a>(
        &'a self,
        net: &'a Net,
        _root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>> {
        Box::pin(async move { registry::search(net, query, refresh).await })
    }

    fn add_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        commands::add_steps(root, workspace, name, section, range)
    }

    fn change_steps(&self, root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
        commands::change_steps(root, workspace, changes)
    }

    fn range_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        _: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        commands::range_steps(root, workspace, name, range)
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

    fn remove_steps(&self, _root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
        commands::remove_steps(workspace, names)
    }

    fn sizes(&self, _root: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
        graph::sizes(workspace, progress)
    }

    fn install_signature(&self, _root: &Path, workspace: &Workspace) -> String {
        std::fs::metadata(Path::new(&workspace.dir).join("pom.xml"))
            .and_then(|m| m.modified())
            .map(|t| format!("{t:?}"))
            .unwrap_or_default()
    }

    fn registry_sizes<'a>(
        &'a self,
        _: &'a Net,
        _: &'a Path,
        packages: &'a [(String, String)],
    ) -> BoxFuture<'a, Vec<Option<u64>>> {
        Box::pin(async move { vec![None; packages.len()] })
    }

    fn dependencies(&self, _root: &Path, workspace: &Workspace) -> Result<DependencyGraph> {
        graph::dependencies(workspace)
    }

    fn advisories<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories> {
        Box::pin(async move { osv::advisories(net, &Repos::of(root), packages, refresh).await })
    }
}
