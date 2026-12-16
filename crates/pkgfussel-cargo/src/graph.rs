//! What depends on what, from `Cargo.lock`: the crates a workspace builds with.

use crate::commands::Context;
use crate::lock::Locked;
use crate::packages::registry_sources;
use pkgfussel_core::sizes::{self, Installed, SizeRoot};
use pkgfussel_core::{DependencyGraph, DependencyNode, DependencyRoot, Result, SizeReport, Workspace};
use std::collections::HashMap;
use std::path::PathBuf;

/// The locked crates reachable from the workspace, and its own dependencies as roots.
pub struct Graph<'a> {
    pub nodes: Vec<&'a Locked>,
    pub deps: Vec<Vec<usize>>,
    /// Each dependency of the manifest with its node, if it is locked.
    pub roots: Vec<(&'a crate::manifest::Spec, Option<usize>)>,
}

impl<'a> Graph<'a> {
    pub fn of(cx: &'a Context) -> Self {
        let lock = &cx.lock;
        let member = cx.member.as_ref().and_then(|(n, v)| lock.member(n, v.as_deref()));
        let mut graph = Graph { nodes: Vec::new(), deps: Vec::new(), roots: Vec::new() };
        let mut index: HashMap<*const Locked, usize> = HashMap::new();

        for spec in &cx.specs {
            let local = spec.path.is_some();
            let found = lock.version_of(member, spec.crate_name(), spec.version.as_deref()).and_then(|version| {
                let same = |p: &&Locked| p.name == spec.crate_name() && p.version == version;
                let mut all = lock.packages.iter().filter(same);
                let first = all.clone().next();
                all.find(|p| p.source.is_none() == local).or(first)
            });
            let node = found.map(|p| graph.add(p, cx, &mut index));
            graph.roots.push((spec, node));
        }
        graph
    }

    fn add(&mut self, package: &'a Locked, cx: &'a Context, index: &mut HashMap<*const Locked, usize>) -> usize {
        if let Some(&i) = index.get(&std::ptr::from_ref(package)) {
            return i;
        }
        let i = self.nodes.len();
        index.insert(std::ptr::from_ref(package), i);
        self.nodes.push(package);
        self.deps.push(Vec::new());
        for entry in &package.dependencies {
            if let Some(dep) = resolve(&cx.lock.packages, entry) {
                let j = self.add(dep, cx, index);
                self.deps[i].push(j);
            }
        }
        i
    }
}

/// The locked package a dependency entry (`name`, `name version` or `name version (source)`) means.
fn resolve<'a>(packages: &'a [Locked], entry: &str) -> Option<&'a Locked> {
    let (head, source) = match entry.split_once(" (") {
        Some((head, rest)) => (head, Some(rest.trim_end_matches(')'))),
        None => (entry, None),
    };
    let mut words = head.split_whitespace();
    let name = words.next()?;
    let version = words.next();
    packages.iter().find(|p| {
        p.name == name
            && version.is_none_or(|v| p.version == v)
            && source.is_none_or(|s| p.source.as_deref() == Some(s))
    })
}

pub fn dependencies(workspace: &Workspace) -> Result<DependencyGraph> {
    let cx = Context::new(workspace)?;
    let graph = Graph::of(&cx);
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
            .iter()
            .map(|(spec, node)| DependencyRoot { name: spec.name.clone(), section: spec.section, node: node.map(id) })
            .collect(),
    })
}

/// The unpacked sources of the locked crates in Cargo's registry folders; path and git crates
/// are not measured.
pub fn sizes(workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
    let cx = Context::new(workspace)?;
    let graph = Graph::of(&cx);
    let sources = registry_sources();
    let unpacked = |p: &Locked| -> Option<PathBuf> {
        let registry = p.source.as_deref()?.starts_with("registry+") || p.source.as_deref()?.starts_with("sparse+");
        let folder = format!("{}-{}", p.name, p.version);
        registry.then(|| sources.iter().map(|s| s.join(&folder)).find(|d| d.is_dir()))?
    };
    let nodes: Vec<Installed> = graph
        .nodes
        .iter()
        .zip(&graph.deps)
        .map(|(p, deps)| Installed {
            package: p.name.clone(),
            version: Some(p.version.clone()),
            dir: unpacked(p),
            deps: deps.clone(),
        })
        .collect();
    let roots: Vec<SizeRoot> = graph
        .roots
        .iter()
        .map(|(spec, node)| {
            let linked = spec.path.is_some() || spec.git.is_some();
            SizeRoot { name: spec.name.clone(), section: spec.section, node: if linked { None } else { *node }, linked }
        })
        .collect();
    sizes::report(&nodes, &roots, progress)
}
