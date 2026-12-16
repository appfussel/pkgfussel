//! What depends on what: from `vendor/composer/installed.json`, or `composer.lock` before the
//! first install.

use crate::manifest::{self, Installed, Locked};
use pkgfussel_core::sizes::{self, SizeRoot};
use pkgfussel_core::{DependencyGraph, DependencyNode, DependencyRoot, Result, Section, SizeReport, Workspace};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

struct Graph {
    nodes: Vec<Locked>,
    deps: Vec<Vec<usize>>,
    /// The project's own requirements and their nodes, platform ones left out.
    roots: Vec<(String, Section, Option<usize>)>,
    /// Whether `nodes` is what is installed, not only locked.
    installed: bool,
}

impl Graph {
    fn of(dir: &Path) -> Result<Self> {
        let manifest = manifest::read(dir)?;
        let installed = Installed::read(dir).packages;
        let is_installed = !installed.is_empty();
        let nodes = if is_installed { installed } else { manifest::lock(dir) };
        // A name a package replaces or provides leads to that package.
        let mut by_name: HashMap<String, usize> = HashMap::new();
        for (i, p) in nodes.iter().enumerate() {
            for name in p.replace.keys().chain(p.provide.keys()) {
                by_name.entry(name.to_ascii_lowercase()).or_insert(i);
            }
        }
        for (i, p) in nodes.iter().enumerate() {
            by_name.insert(p.name.to_ascii_lowercase(), i);
        }
        let find = |name: &str| by_name.get(&name.to_ascii_lowercase()).copied();
        let deps = nodes
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut deps: Vec<usize> = p.require.keys().filter_map(|n| find(n)).filter(|&j| j != i).collect();
                deps.sort_unstable();
                deps.dedup();
                deps
            })
            .collect();
        let sections = [(&manifest.require, Section::Dependencies), (&manifest.require_dev, Section::DevDependencies)];
        let roots = sections
            .into_iter()
            .flat_map(|(required, section)| required.keys().map(move |n| (n, section)))
            .filter(|(n, _)| !manifest::is_platform(n))
            .map(|(n, section)| (n.clone(), section, find(n)))
            .collect();
        Ok(Self { nodes, deps, roots, installed: is_installed })
    }
}

pub fn dependencies(workspace: &Workspace) -> Result<DependencyGraph> {
    let graph = Graph::of(Path::new(&workspace.dir))?;
    let id = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    Ok(DependencyGraph {
        nodes: graph
            .nodes
            .iter()
            .zip(&graph.deps)
            .map(|(p, deps)| DependencyNode {
                name: p.name.clone(),
                version: Some(p.version.clone()),
                deps: deps.iter().copied().map(id).collect(),
            })
            .collect(),
        roots: graph
            .roots
            .into_iter()
            .map(|(name, section, node)| DependencyRoot { name, section, node: node.map(id) })
            .collect(),
    })
}

/// The folders in `vendor`; a package from a path repository is a link to elsewhere and not measured.
pub fn sizes(workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
    let dir = Path::new(&workspace.dir);
    let graph = Graph::of(dir)?;
    let linked = |p: &Locked| p.dist.as_ref().is_some_and(|d| d.kind == "path");
    let folder = |p: &Locked| -> Option<PathBuf> {
        if !graph.installed || linked(p) {
            return None;
        }
        let vendor = dir.join("vendor");
        let path = match &p.install_path {
            Some(relative) => vendor.join("composer").join(relative),
            None => vendor.join(&p.name),
        };
        path.is_dir().then_some(path)
    };
    let nodes: Vec<sizes::Installed> = graph
        .nodes
        .iter()
        .zip(&graph.deps)
        .map(|(p, deps)| sizes::Installed {
            package: p.name.clone(),
            version: Some(p.version.clone()),
            dir: folder(p),
            deps: deps.clone(),
        })
        .collect();
    let roots: Vec<SizeRoot> = graph
        .roots
        .iter()
        .map(|(name, section, node)| {
            let linked = node.is_some_and(|i| linked(&graph.nodes[i]));
            let node = if linked || !graph.installed { None } else { *node };
            SizeRoot { name: name.clone(), section: *section, node, linked }
        })
        .collect();
    sizes::report(&nodes, &roots, progress)
}
