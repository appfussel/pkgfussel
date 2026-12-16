use crate::{
    Advisories, Change, ConfigFile, ConfigValue, DependencyGraph, EcosystemInfo, Error, Net, Package, PackageDetails,
    Platform, Project, ReleaseNotes, Result, SearchHit, Section, SizeReport, Step, UpdateReport, Workspace,
};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;

/// What the network methods of [`Ecosystem`] return; boxed so the trait stays usable as `dyn`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Support for one kind of project. Calls read the disk and block; run them off the UI thread.
pub trait Ecosystem: Send + Sync {
    /// What the project at `root` uses, or `None` when it is not this kind of project.
    fn detect(&self, root: &Path) -> Result<Option<EcosystemInfo>>;

    /// The workspaces of the project at `root`; the root workspace is always first.
    fn workspaces(&self, root: &Path) -> Result<Vec<Workspace>>;

    /// The dependencies `workspace` declares, with the installed versions.
    fn packages(&self, workspace: &Workspace) -> Result<Vec<Package>>;

    /// What the registry says about `packages` of the project at `root`: latest versions,
    /// update kinds, deprecations. A package the registry cannot tell about gets an error of its own.
    fn updates<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [Package],
        refresh: bool,
    ) -> BoxFuture<'a, Result<UpdateReport>>;

    /// Versions, links and description of the package `name` (as the registry calls it).
    fn details<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<PackageDetails>>;

    /// The release notes of `name` after `from` up to `to`; only those of `to` without `from`.
    fn release_notes<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        name: &'a str,
        from: Option<&'a str>,
        to: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<ReleaseNotes>>;

    /// Packages in the registry that match `query`, best first.
    fn search<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        query: &'a str,
        refresh: bool,
    ) -> BoxFuture<'a, Result<Vec<SearchHit>>>;

    /// The steps that add `name` with `range` to `section` of `workspace`.
    fn add_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>>;

    /// The platforms of a multiplatform workspace, parents before children; empty for others.
    fn platforms(&self, _workspace: &Workspace) -> Result<Vec<Platform>> {
        Ok(Vec::new())
    }

    /// Like [`Ecosystem::add_steps`], for some platforms of a multiplatform project, as packages
    /// name their platforms. Only some ecosystems know platforms.
    fn add_platform_steps(
        &self,
        _root: &Path,
        _workspace: &Workspace,
        _name: &str,
        _section: Section,
        _range: &str,
        _platforms: &[String],
    ) -> Result<Vec<Step>> {
        Err(Error::unsupported("This kind of project has no platforms"))
    }

    /// The steps that set the dependencies of `workspace` to the versions of `changes`, run one
    /// after the other. Each keeps its section and the kind of its range (`^`, `~`, exact), and
    /// exactly the chosen version gets installed.
    fn change_steps(&self, root: &Path, workspace: &Workspace, changes: &[Change]) -> Result<Vec<Step>>;

    /// The steps that write `range` as the range of the dependency `name` in `section` of
    /// `workspace`, exactly as given, and install what it allows.
    fn range_steps(
        &self,
        root: &Path,
        workspace: &Workspace,
        name: &str,
        section: Section,
        range: &str,
    ) -> Result<Vec<Step>>;

    /// The files in `root` that configure its package manager, existing or not.
    fn config_files(&self, root: &Path) -> Result<Vec<ConfigFile>>;

    /// Writes `content` to the config file `name` of `root`, or deletes it on `None`.
    /// Only the files [`Ecosystem::config_files`] names can be written.
    fn save_config_file(&self, root: &Path, name: &str, content: Option<&str>) -> Result<()>;

    /// Sets one setting of the config file `name` of `root`, or removes it on `None`; every
    /// other line of the file stays. Creates the file when it is not there.
    fn set_config_value(&self, root: &Path, name: &str, key: &[String], value: Option<&ConfigValue>) -> Result<()>;

    /// Sets the comment of one setting of the config file `name` of `root`, or removes it on `None`.
    fn set_config_comment(&self, root: &Path, name: &str, key: &[String], comment: Option<&str>) -> Result<()>;

    /// The steps that remove the dependencies `names` from `workspace`, from every section they are in.
    fn remove_steps(&self, root: &Path, workspace: &Workspace, names: &[String]) -> Result<Vec<Step>>;

    /// The steps that download or install everything `workspace` declares, without changing what
    /// it declares. Not every package manager has them.
    fn install_steps(&self, _root: &Path, _workspace: &Workspace) -> Result<Vec<Step>> {
        Err(Error::unsupported("Installing is not available for this kind of project"))
    }

    /// The disk usage of the installed dependencies of `workspace`; `progress` hears how many
    /// packages of how many are measured.
    fn sizes(&self, root: &Path, workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport>;

    /// Changes whenever the installed packages of `workspace` may have changed, so sizes can be kept until then.
    fn install_signature(&self, root: &Path, workspace: &Workspace) -> String;

    /// The unpacked sizes the registry tells for `packages` (name and version each), in the same order.
    fn registry_sizes<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, String)],
    ) -> BoxFuture<'a, Vec<Option<u64>>>;

    /// The installed packages of `workspace` and what depends on what.
    fn dependencies(&self, root: &Path, workspace: &Workspace) -> Result<DependencyGraph>;

    /// The known vulnerabilities of `packages` (name and installed versions each).
    fn advisories<'a>(
        &'a self,
        net: &'a Net,
        root: &'a Path,
        packages: &'a [(String, Vec<String>)],
        refresh: bool,
    ) -> BoxFuture<'a, Advisories>;
}

/// Every ecosystem of `ecosystems` found at `root`.
pub fn detect(root: &Path, ecosystems: &[&dyn Ecosystem]) -> Result<Vec<EcosystemInfo>> {
    let mut found = Vec::new();
    for ecosystem in ecosystems {
        found.extend(ecosystem.detect(root)?);
    }
    Ok(found)
}

/// The project at `path`; an error when none of `ecosystems` finds anything there.
pub fn open(path: &Path, ecosystems: &[&dyn Ecosystem]) -> Result<Project> {
    let root = dunce::canonicalize(path).map_err(|e| Error::not_found(format!("{}: {e}", path.display())))?;
    if !root.is_dir() {
        return Err(Error::invalid(format!("{} is not a folder", root.display())));
    }
    let found = detect(&root, ecosystems)?;
    if found.is_empty() {
        return Err(Error::not_found(format!(
            "No package.json, Cargo.toml, composer.json, pom.xml or Gradle build in {}",
            root.display()
        )));
    }
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.display().to_string());
    Ok(Project { root: root.to_string_lossy().into_owned(), name, ecosystems: found })
}
