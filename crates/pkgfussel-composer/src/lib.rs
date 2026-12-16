//! PHP support: Composer projects and Packagist.

mod audit;
mod auth;
mod commands;
mod config;
mod graph;
mod manifest;
mod packages;
mod registry;
mod repos;
mod version;

use pkgfussel_core::{
    Advisories, BoxFuture, Change, ConfigFile, ConfigValue, DependencyGraph, Ecosystem, EcosystemInfo, EcosystemKind,
    Net, Package, PackageDetails, PackageManager, ReleaseNotes, Result, SearchHit, Section, SizeReport, Step,
    UpdateReport, Workspace,
};
use registry::Stabilities;
use repos::Repos;
use std::path::Path;

pub struct ComposerEcosystem;

impl Ecosystem for ComposerEcosystem {
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>> {
        if !root.join("composer.json").is_file() {
            return Ok(None);
        }
        manifest::read(root)?;
        Ok(Some(EcosystemInfo {
            kind: EcosystemKind::Php,
            package_manager: PackageManager::Composer,
            package_manager_version: None,
            has_workspaces: false,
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
        Box::pin(async move {
            let stabilities = manifest::read(root).map(|m| Stabilities::of(&m)).unwrap_or_default();
            registry::updates(net, &Repos::load(net, root, refresh).await, stabilities, packages, refresh).await
        })
    }

    fn details<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<PackageDetails>> {
        Box::pin(async move { registry::details(net, &Repos::load(net, root, refresh).await, name, refresh).await })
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
        Box::pin(async move {
            let repos = Repos::load(net, root, false).await;
            registry::release_notes(net, &repos, name, from, to, refresh).await
        })
    }

    fn search<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>> {
        Box::pin(async move { registry::search(net, &Repos::load(net, root, refresh).await, query, refresh).await })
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

    fn remove_steps(&self, _root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
        commands::remove_steps(workspace, names)
    }

    fn config_files(&self, root: &Path) -> Result<Vec<ConfigFile>> {
        config::files(root)
    }

    fn save_config_file(&self, root: &Path, name: &str, content: Option<&str>) -> Result<()> {
        config::save(root, name, content)
    }

    fn set_config_value(&self, root: &Path, name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()> {
        config::set_value(root, name, key, value)
    }

    fn set_config_comment(&self, root: &Path, name: &str, key: &[String], comment: Option<&str>) -> Result<()> {
        config::set_comment(root, name, key, comment)
    }

    fn sizes(&self, _root: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
        graph::sizes(workspace, progress)
    }

    fn install_signature(&self, _root: &Path, workspace: &Workspace) -> String {
        let dir = Path::new(&workspace.dir);
        ["vendor/composer/installed.json", "composer.lock"]
            .iter()
            .map(|f| {
                std::fs::metadata(dir.join(f))
                    .and_then(|m| m.modified())
                    .map_or_else(|_| "-".to_owned(), |t| format!("{t:?}"))
            })
            .collect::<Vec<_>>()
            .join("|")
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
        root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories> {
        Box::pin(async move { audit::advisories(net, &Repos::load(net, root, refresh).await, packages, refresh).await })
    }
}
