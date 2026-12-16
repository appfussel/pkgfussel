use crate::packages;
use pkgfussel_core::{DependencyGraph, DependencyNode, DependencyRoot, Package, Result, Section, Source};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// An installed package in the dependency graph.
pub struct Node {
    pub dir: PathBuf,
    pub package: String,
    pub version: Option<String>,
    pub deps: Vec<usize>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Manifest {
    name: Option<String>,
    version: Option<String>,
    dependencies: BTreeMap<String, Value>,
    optional_dependencies: BTreeMap<String, Value>,
}

/// The installed packages reachable from the workspace, found the way Node resolves them.
pub struct Graph {
    pub nodes: Vec<Node>,
    by_dir: HashMap<PathBuf, usize>,
}

/// A dependency of the workspace: its node, or none when it is not installed or linked, and
/// whether it is linked (a workspace or a local folder).
pub type Root = (Package, Option<usize>, bool);

impl Graph {
    /// The installed packages of the workspace in `dir`, and its dependencies as roots.
    pub fn of_workspace(dir: &Path, root: &Path) -> Result<(Self, Vec<Root>)> {
        let mut graph = Graph { nodes: Vec::new(), by_dir: HashMap::new() };
        let mut roots = Vec::new();
        // Overrides change versions in the tree; they bring nothing in themselves.
        for p in packages::list(dir, root)?.into_iter().filter(|p| p.section != Section::Overrides) {
            let found = match p.source {
                Source::Workspace | Source::Local => None,
                _ => packages::resolve(dir, root, &p.name),
            };
            let linked = matches!(p.source, Source::Workspace | Source::Local)
                || found.as_deref().is_some_and(|f| !installed_package(f));
            let node = found.filter(|f| installed_package(f)).map(|f| graph.add(f, root));
            roots.push((p, node, linked));
        }
        Ok((graph, roots))
    }

    /// The node for the package in `dir`, with everything it depends on.
    fn add(&mut self, dir: PathBuf, root: &Path) -> usize {
        if let Some(&i) = self.by_dir.get(&dir) {
            return i;
        }
        let first = self.push(dir);
        let mut todo = vec![first];
        while let Some(i) = todo.pop() {
            let dir = self.nodes[i].dir.clone();
            let manifest: Manifest = std::fs::read_to_string(dir.join("package.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            self.nodes[i].package = manifest.name.unwrap_or_default();
            self.nodes[i].version = manifest.version;
            let names: HashSet<&String> =
                manifest.dependencies.keys().chain(manifest.optional_dependencies.keys()).collect();
            let mut deps = Vec::new();
            for name in names {
                // A missing optional dependency, e.g. for another platform, is fine.
                let Some(found) = packages::resolve(&dir, root, name) else { continue };
                if !installed_package(&found) {
                    continue;
                }
                let j = match self.by_dir.get(&found) {
                    Some(&j) => j,
                    None => {
                        let j = self.push(found);
                        todo.push(j);
                        j
                    }
                };
                deps.push(j);
            }
            deps.sort_unstable();
            self.nodes[i].deps = deps;
        }
        first
    }

    fn push(&mut self, dir: PathBuf) -> usize {
        let i = self.nodes.len();
        self.by_dir.insert(dir.clone(), i);
        self.nodes.push(Node { dir, package: String::new(), version: None, deps: Vec::new() });
        i
    }
}

/// Only folders inside node_modules are packages to measure; a linked workspace or local
/// folder would bring in its own node_modules and sources.
pub fn installed_package(dir: &Path) -> bool {
    dir.components().any(|c| c.as_os_str() == "node_modules")
}

/// The installed packages of the workspace in `dir` as the app shows them.
pub fn dependencies(dir: &Path, root: &Path) -> Result<DependencyGraph> {
    let (graph, roots) = Graph::of_workspace(dir, root)?;
    let index = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    Ok(DependencyGraph {
        nodes: graph
            .nodes
            .into_iter()
            .map(|n| DependencyNode {
                name: n.package,
                version: n.version,
                deps: n.deps.into_iter().map(index).collect(),
            })
            .collect(),
        roots: roots
            .into_iter()
            .map(|(p, node, _)| DependencyRoot { name: p.name, section: p.section, node: node.map(index) })
            .collect(),
    })
}
