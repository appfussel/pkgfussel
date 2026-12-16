//! What the dependencies of a project bring in, from the Gradle module metadata or the poms in
//! the Gradle cache. Of a module
//! asked for in several versions the highest wins, as in Gradle; the project's platforms take part
//! with their versions. What a pom has for tests, as provided or as optional is not passed on, and
//! exclusions hold below where they are written. Projects of the build pass on their runtime
//! dependencies.

use crate::registry::requirement;
use crate::report::{self, Report};
use crate::{cache, packages, project};
use pkgfussel_core::sizes::{self, SizeRoot};
use pkgfussel_core::{
    DependencyGraph, DependencyNode, DependencyRoot, Package, Result, Section, SizeReport, Source, Workspace,
};
use pkgfussel_maven::pom::Model;
use pkgfussel_maven::version::Version;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// Far beyond any real project; keeps a broken cache from running on.
const MOST: usize = 5000;

/// A module by `group:name`, or a project of the build by its folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Target {
    Module(String),
    Project(String),
}

/// One module in one version, or a project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Module(String, String),
    Project(String),
}

struct Node {
    name: String,
    version: Option<String>,
    /// The jar or aar in the cache; none for a project.
    file: Option<PathBuf>,
    project: bool,
    deps: Vec<usize>,
}

struct Graph {
    nodes: Vec<Node>,
    roots: Vec<(String, Section, Option<usize>)>,
}

fn split(name: &str) -> Option<(&str, &str)> {
    name.split_once(':')
}

fn excluded(by: &[String], name: &str) -> bool {
    let (group, artifact) = split(name).unwrap_or((name, ""));
    by.iter().any(|e| {
        let (g, a) = e.split_once(':').unwrap_or((e, "*"));
        (g == "*" || g == group) && (a == "*" || a == artifact)
    })
}

/// The version in the cache that `declared` gets.
fn cached(name: &str, declared: &str) -> Option<String> {
    let (group, artifact) = split(name)?;
    if declared.trim().is_empty() {
        return None;
    }
    cache::installed(group, artifact, &requirement(declared))
}

fn newer(a: &str, b: &str) -> Ordering {
    match (Version::parse(a), Version::parse(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a.cmp(b),
    }
}

struct Walk {
    /// What Gradle resolved, where the download task noted it.
    report: Report,
    workspaces: Vec<Workspace>,
    /// An Android project: multiplatform libraries give it their Android parts.
    android: bool,
    platforms: HashMap<String, String>,
    requested: HashMap<String, Vec<String>>,
    edges: HashMap<Key, Vec<Target>>,
    todo: VecDeque<(Key, Vec<String>)>,
    seen: HashSet<Key>,
}

impl Walk {
    /// Asks for `name` at `version`, and at the version a platform sets for it.
    fn request(&mut self, name: &str, version: Option<String>, exclusions: &[String]) -> Target {
        let platform = self.platforms.get(name).and_then(|v| cached(name, v));
        for v in version.into_iter().chain(platform) {
            let list = self.requested.entry(name.to_owned()).or_default();
            if !list.contains(&v) {
                list.push(v.clone());
            }
            let key = Key::Module(name.to_owned(), v);
            if self.seen.len() < MOST && self.seen.insert(key.clone()) {
                self.todo.push_back((key, exclusions.to_vec()));
            }
        }
        Target::Module(name.to_owned())
    }

    fn project(&mut self, dir: &str) -> Target {
        let key = Key::Project(dir.to_owned());
        if self.seen.insert(key.clone()) {
            self.todo.push_back((key, Vec::new()));
        }
        Target::Project(dir.to_owned())
    }

    /// Kotlin's standard library, which the Kotlin plugin adds to a project.
    fn stdlib(&mut self, workspace: &Workspace) {
        if let Some(version) = packages::kotlin(workspace) {
            let name = "org.jetbrains.kotlin:kotlin-stdlib";
            let version = cached(name, &version);
            self.request(name, version, &[]);
        }
    }

    /// What a package of a project points to.
    fn package(&mut self, p: &Package) -> Option<Target> {
        match &p.source {
            Source::Workspace => {
                let dir = self.workspaces.iter().find(|w| w.name == p.name && !w.is_root())?.dir.clone();
                Some(self.project(&dir))
            }
            Source::Registry { name, .. } => {
                let version = p.installed.clone().or_else(|| cached(name, &p.declared));
                Some(self.request(name, version, &[]))
            }
            _ => {
                let version = p.installed.clone().or_else(|| cached(&p.name, &p.declared));
                Some(self.request(&p.name, version, &[]))
            }
        }
    }

    fn expand(&mut self, key: &Key, exclusions: &[String]) {
        let mut out = Vec::new();
        match key {
            Key::Project(dir) => {
                let Some(workspace) = self.workspaces.iter().find(|w| w.dir == *dir).cloned() else { return };
                self.stdlib(&workspace);
                for p in packages::packages(&workspace).unwrap_or_default() {
                    if p.section == Section::Dependencies
                        && let Some(t) = self.package(&p)
                    {
                        out.push(t);
                    }
                }
            }
            Key::Module(name, version) => {
                let Some((group, artifact)) = split(name) else { return };
                // A plugin's marker stands for the plugin's module.
                if artifact.ends_with(".gradle.plugin")
                    && let Some((g, n, v)) = cache::marker_target(group, artifact, version)
                {
                    out.push(self.request(&format!("{g}:{n}"), Some(v), exclusions));
                    self.edges.insert(key.clone(), out);
                    return;
                }
                // What Gradle resolved it to bring in, its exclusions applied already.
                if let Some(brought) = self.report.brought_in(name, version) {
                    for (n, v) in brought {
                        out.push(self.request(&n, Some(v), exclusions));
                    }
                    self.edges.insert(key.clone(), out);
                    return;
                }
                if let Some(requested) = cache::metadata(group, artifact, version, self.android) {
                    for r in requested {
                        if r.name == *name || excluded(exclusions, &r.name) {
                            continue;
                        }
                        let mut below = exclusions.to_vec();
                        below.extend(r.excludes);
                        let version = cached(&r.name, &r.version);
                        out.push(self.request(&r.name, version, &below));
                    }
                    self.edges.insert(key.clone(), out);
                    return;
                }
                let Some(pom) = cache::pom(group, artifact, version) else {
                    // Only the platform part is in the cache.
                    if let Some(part) = cache::variant(group, artifact, version, self.android) {
                        out.push(self.request(&format!("{group}:{part}"), Some(version.clone()), exclusions));
                        self.edges.insert(key.clone(), out);
                    }
                    return;
                };
                let owner = Model::of_with(pom, cache::pom);
                let own = owner.managed();
                for dep in &owner.chain[0].dependencies {
                    let dep_name = format!("{}:{}", owner.resolve(&dep.group), owner.resolve(&dep.artifact));
                    let managed =
                        own.iter().find(|(m, _)| format!("{}:{}", m.group, m.artifact) == dep_name).map(|(m, _)| m);
                    let scope = dep.scope.clone().or_else(|| managed.and_then(|m| m.scope.clone()));
                    if dep.optional
                        || !matches!(scope.as_deref(), None | Some("compile" | "runtime"))
                        || dep_name == *name
                        || excluded(exclusions, &dep_name)
                    {
                        continue;
                    }
                    let declared = dep
                        .version
                        .as_deref()
                        .map(|v| owner.resolve(v))
                        .or_else(|| managed.and_then(|m| m.version.clone()))
                        .unwrap_or_default();
                    let mut below = exclusions.to_vec();
                    below.extend(dep.exclusions.iter().cloned());
                    let version = cached(&dep_name, &declared);
                    out.push(self.request(&dep_name, version, &below));
                }
            }
        }
        self.edges.insert(key.clone(), out);
    }
}

/// The project's dependencies, its plugins apart: they are resolved for the build's classpath, on
/// their own, so their versions do not mix with the project's.
fn of(workspace: &Workspace) -> Result<Graph> {
    let root = project::root_of(Path::new(&workspace.dir));
    let (plugins, packages): (Vec<Package>, Vec<Package>) =
        packages::packages(workspace)?.into_iter().partition(|p| p.section == Section::BuildDependencies);
    let mut graph = resolve(workspace, &root, &packages, true)?;
    let mut build = resolve(workspace, &root, &plugins, false)?;
    // A plugin's marker goes by the plugin's id.
    for (name, _, i) in &build.roots {
        if let Some(n) = i.and_then(|i| build.nodes.get_mut(i))
            && n.name.ends_with(".gradle.plugin")
        {
            n.name = name.clone();
        }
    }
    let offset = graph.nodes.len();
    graph.nodes.extend(build.nodes.into_iter().map(|mut n| {
        n.deps.iter_mut().for_each(|d| *d += offset);
        n
    }));
    graph.roots.extend(build.roots.into_iter().map(|(name, section, i)| (name, section, i.map(|i| i + offset))));
    Ok(graph)
}

/// `packages` and what they bring in, the highest version of each module winning; `project`
/// counts the project's platforms and Kotlin's standard library in.
fn resolve(workspace: &Workspace, root: &Path, packages: &[Package], project: bool) -> Result<Graph> {
    let mut walk = Walk {
        report: report::of_build(root),
        workspaces: project::workspaces(root)?,
        android: packages::android(workspace),
        platforms: if project { packages::platforms(workspace) } else { HashMap::new() },
        requested: HashMap::new(),
        edges: HashMap::new(),
        todo: VecDeque::new(),
        seen: HashSet::new(),
    };
    if project {
        walk.stdlib(workspace);
    }
    let mut roots = Vec::new();
    for p in packages {
        let target = walk.package(p);
        roots.push((p.name.clone(), p.section, target));
    }
    while let Some((key, exclusions)) = walk.todo.pop_front() {
        walk.expand(&key, &exclusions);
    }

    // The highest version asked for wins.
    let chosen: HashMap<&String, &String> = walk
        .requested
        .iter()
        .filter_map(|(name, versions)| Some((name, versions.iter().max_by(|a, b| newer(a, b))?)))
        .collect();
    let mut graph = Graph { nodes: Vec::new(), roots: Vec::new() };
    let mut index: HashMap<Target, usize> = HashMap::new();
    let mut queue: VecDeque<(Target, usize)> = VecDeque::new();
    let mut node = |graph: &mut Graph, queue: &mut VecDeque<(Target, usize)>, target: &Target| -> Option<usize> {
        if let Some(&i) = index.get(target) {
            return Some(i);
        }
        let n = match target {
            Target::Project(dir) => {
                let name = walk.workspaces.iter().find(|w| w.dir == *dir)?.name.clone();
                Node { name, version: None, file: None, project: true, deps: Vec::new() }
            }
            Target::Module(name) => {
                let version = (*chosen.get(name)?).clone();
                let (group, artifact) = split(name)?;
                // A multiplatform module weighs what its platform part weighs.
                let file = cache::artifact(group, artifact, &version).or_else(|| {
                    let part = cache::variant(group, artifact, &version, walk.android)?;
                    cache::artifact(group, &part, &version)
                });
                Node { name: name.clone(), version: Some(version), file, project: false, deps: Vec::new() }
            }
        };
        let i = graph.nodes.len();
        graph.nodes.push(n);
        index.insert(target.clone(), i);
        queue.push_back((target.clone(), i));
        Some(i)
    };
    for (name, section, target) in roots {
        let i = target.as_ref().and_then(|t| node(&mut graph, &mut queue, t));
        graph.roots.push((name, section, i));
    }
    while let Some((target, from)) = queue.pop_front() {
        let key = match &target {
            Target::Project(dir) => Key::Project(dir.clone()),
            Target::Module(name) => Key::Module(name.clone(), chosen[name].clone()),
        };
        for dep in walk.edges.get(&key).cloned().unwrap_or_default() {
            if let Some(j) = node(&mut graph, &mut queue, &dep)
                && j != from
                && !graph.nodes[from].deps.contains(&j)
            {
                graph.nodes[from].deps.push(j);
            }
        }
    }
    Ok(graph)
}

/// The resolved dependencies of the project in `workspace`, as far as their poms are in the cache.
pub fn dependencies(workspace: &Workspace) -> Result<DependencyGraph> {
    let graph = of(workspace)?;
    let index = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    Ok(DependencyGraph {
        nodes: graph
            .nodes
            .iter()
            .map(|n| DependencyNode {
                name: n.name.clone(),
                version: n.version.clone(),
                deps: n.deps.iter().map(|&d| index(d)).collect(),
            })
            .collect(),
        roots: graph
            .roots
            .iter()
            .map(|(name, section, node)| DependencyRoot {
                name: name.clone(),
                section: *section,
                node: node.map(index),
            })
            .collect(),
    })
}

/// The size of each dependency's jar in the Gradle cache, with what it brings in.
pub fn sizes(workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
    let graph = of(workspace)?;
    let nodes: Vec<sizes::Installed> = graph
        .nodes
        .iter()
        .map(|n| sizes::Installed {
            package: n.name.clone(),
            version: n.version.clone(),
            dir: n.file.clone(),
            deps: n.deps.clone(),
        })
        .collect();
    let roots: Vec<SizeRoot> = graph
        .roots
        .iter()
        .map(|(name, section, node)| SizeRoot {
            name: name.clone(),
            section: *section,
            node: *node,
            linked: node.is_some_and(|i| graph.nodes[i].project),
        })
        .collect();
    sizes::report(&nodes, &roots, progress)
}
