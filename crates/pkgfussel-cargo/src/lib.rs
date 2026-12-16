//! Rust support: Cargo projects and workspaces, crates.io.

mod commands;
mod graph;
mod lock;
mod manifest;
mod osv;
mod packages;
mod registry;

use pkgfussel_core::config_files;
use pkgfussel_core::{
    Advisories, BoxFuture, Change, ConfigFile, ConfigFormat, ConfigValue, DependencyGraph, Ecosystem, EcosystemInfo,
    EcosystemKind, Net, Package, PackageDetails, PackageManager, ReleaseNotes, Result, SearchHit, Section, SizeReport,
    Step, UpdateReport, Workspace,
};
use std::path::Path;

pub struct CargoEcosystem;

/// The files in a project folder that configure Cargo and the toolchain.
const CONFIG_FILES: [config_files::Known; 2] = [
    (".cargo/config.toml", "Registries, aliases, the build target and other Cargo options", ConfigFormat::Toml),
    ("rust-toolchain.toml", "The Rust version, components and targets for this project", ConfigFormat::Toml),
];

impl Ecosystem for CargoEcosystem {
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>> {
        if !root.join("Cargo.toml").is_file() {
            return Ok(None);
        }
        let doc = manifest::read(root)?;
        Ok(Some(EcosystemInfo {
            kind: EcosystemKind::Rust,
            package_manager: PackageManager::Cargo,
            package_manager_version: None,
            has_workspaces: !manifest::members(root, &doc)?.is_empty(),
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
        _root: &'a Path,
        packages: &'a [Package],
        refresh: bool,
    ) -> BoxFuture<'a, Result<UpdateReport>> {
        Box::pin(registry::updates(net, packages, refresh))
    }

    fn details<'a>(
        &'a self,
        net: &'a Net,
        _root: &'a Path,
        name: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<PackageDetails>> {
        Box::pin(registry::details(net, name, refresh))
    }

    fn release_notes<'a>(
        &'a self,
        net: &'a Net,
        _root: &'a Path,
        name: &'a str,
        from: Option<&'a str>,
        to: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<ReleaseNotes>> {
        Box::pin(registry::release_notes(net, name, from, to, refresh))
    }

    fn change_steps(&self, _root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
        commands::change_steps(workspace, changes)
    }

    fn range_steps(
        &self,
        _root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        commands::range_steps(workspace, name, section, range)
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

    fn search<'a>(
        &'a self,
        net: &'a Net,
        _root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>> {
        Box::pin(registry::search(net, query, refresh))
    }

    fn add_steps(
        &self,
        _root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        commands::add_steps(workspace, name, section, range)
    }

    fn remove_steps(&self, _root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
        commands::remove_steps(workspace, names)
    }

    fn sizes(&self, _root: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
        graph::sizes(workspace, progress)
    }

    fn install_signature(&self, _root: &Path, workspace: &Workspace) -> String {
        let dir = Path::new(&workspace.dir);
        let root = manifest::workspace_root(dir).unwrap_or_else(|| dir.to_owned());
        std::fs::metadata(root.join("Cargo.lock"))
            .and_then(|m| m.modified())
            .map_or_else(|_| "-".to_owned(), |t| format!("{t:?}"))
    }

    fn registry_sizes<'a>(
        &'a self,
        _net: &'a Net,
        _root: &'a Path,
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
        _root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories> {
        Box::pin(osv::advisories(net, packages, refresh))
    }
}
