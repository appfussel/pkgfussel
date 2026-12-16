//! Node.js projects: package manager detection, workspaces and installed packages.

mod audit;
mod commands;
mod config;
mod detect;
mod graph;
mod manifest;
mod npmrc;
mod packages;
mod registry;
mod sizes;
mod workspaces;

use pkgfussel_core::{
    Advisories, BoxFuture, Change, ConfigFile, ConfigValue, DependencyGraph, Ecosystem, EcosystemInfo, EcosystemKind,
    Net, Package, PackageDetails, ReleaseNotes, Result, SearchHit, Section, SizeReport, Step, UpdateReport, Workspace,
};
use std::path::Path;

pub struct NodeEcosystem;

/// The project root of `workspace`: `path` is relative to it, so it is that many folders up.
fn root_of(workspace: &Workspace) -> &Path {
    let dir = Path::new(&workspace.dir);
    let depth = if workspace.is_root() { 0 } else { workspace.path.split('/').count() };
    dir.ancestors().nth(depth).unwrap_or(dir)
}

impl Ecosystem for NodeEcosystem {
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>> {
        let Some(manifest) = manifest::read_optional(root)? else {
            return Ok(None);
        };
        let (package_manager, package_manager_version) = detect::package_manager(root, &manifest);
        let has_workspaces = !workspaces::patterns(root, package_manager, &manifest)?.is_empty();
        Ok(Some(EcosystemInfo { kind: EcosystemKind::Node, package_manager, package_manager_version, has_workspaces }))
    }

    fn workspaces(&self, root: &Path) -> Result<Vec<Workspace>> {
        workspaces::list(root)
    }

    fn packages(&self, workspace: &Workspace) -> Result<Vec<Package>> {
        packages::list(Path::new(&workspace.dir), root_of(workspace))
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
        Box::pin(registry::details(net, root, name, refresh))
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
        Box::pin(registry::release_notes(net, root, name, from, to, refresh))
    }

    fn change_steps(&self, root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>> {
        commands::change_steps(root, workspace, changes)
    }

    fn range_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>> {
        commands::range_steps(root, workspace, name, section, range)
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

    fn search<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>> {
        Box::pin(registry::search(net, root, query, refresh))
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

    fn remove_steps(&self, root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>> {
        Ok(vec![Step::Run(commands::remove_command(root, workspace, names)?)])
    }

    fn sizes(&self, _root: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
        sizes::sizes(Path::new(&workspace.dir), root_of(workspace), progress)
    }

    fn install_signature(&self, _root: &Path, workspace: &Workspace) -> String {
        sizes::install_signature(Path::new(&workspace.dir), root_of(workspace))
    }

    fn registry_sizes<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, String)],
    ) -> BoxFuture<'a, Vec<Option<u64>>> {
        Box::pin(registry::registry_sizes(net, root, packages))
    }

    fn dependencies(&self, _root: &Path, workspace: &Workspace) -> Result<DependencyGraph> {
        graph::dependencies(Path::new(&workspace.dir), root_of(workspace))
    }

    fn advisories<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories> {
        Box::pin(audit::advisories(net, root, packages, refresh))
    }
}
