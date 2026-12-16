//! What the dependencies of a module bring in, resolved the way Maven does it from the poms in
//! the local repository: the nearest declaration of an artifact wins, the project's
//! `dependencyManagement` sets transitive versions too, exclusions hold below where they are
//! written, and test, provided and optional dependencies are not passed on.

use crate::packages::{downloaded, module_poms, section};
use crate::pom::{self, Dep, Model};
use pkgfussel_core::sizes::{self, SizeRoot};
use pkgfussel_core::{DependencyGraph, DependencyNode, DependencyRoot, Result, Section, SizeReport, Workspace};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// Far beyond any real project; keeps a broken repository from running on.
const MOST: usize = 5000;

struct Node {
    name: String,
    version: String,
    /// The pom, a module's or the one in the local repository.
    pom: PathBuf,
    module: bool,
    deps: Vec<usize>,
}

struct Graph {
    nodes: Vec<Node>,
    roots: Vec<(String, Section, Option<usize>)>,
}

fn excluded(by: &[String], name: &str) -> bool {
    let (group, artifact) = name.split_once(':').unwrap_or((name, ""));
    by.iter().any(|e| {
        let (g, a) = e.split_once(':').unwrap_or((e, "*"));
        (g == "*" || g == group) && (a == "*" || a == artifact)
    })
}

fn of(workspace: &Workspace) -> Result<Graph> {
    let model = Model::load(&Path::new(&workspace.dir).join("pom.xml"))?;
    let managed: HashMap<String, Dep> =
        model.managed().into_iter().rev().map(|(d, _)| (format!("{}:{}", d.group, d.artifact), d)).collect();
    let modules: HashMap<String, PathBuf> = module_poms(&model).into_iter().collect();
    let repo = pom::local_repository();
    let mut graph = Graph { nodes: Vec::new(), roots: Vec::new() };
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut todo: VecDeque<(usize, Vec<String>)> = VecDeque::new();

    // The node of `name` at `declared`, when its pom is on disk; new ones are queued.
    let mut add = |graph: &mut Graph,
                   todo: &mut VecDeque<(usize, Vec<String>)>,
                   name: &str,
                   declared: &str,
                   exclusions: Vec<String>| {
        if let Some(&i) = index.get(name) {
            return Some(i);
        }
        if graph.nodes.len() >= MOST {
            return None;
        }
        let (version, file, module) = match modules.get(name) {
            Some(file) => {
                let version = Model::load(file).ok().and_then(|m| m.chain[0].version_text().map(|v| m.resolve(v)));
                (version.unwrap_or_else(|| declared.to_owned()), file.clone(), true)
            }
            None => {
                let (group, artifact) = name.split_once(':')?;
                let version = downloaded(repo.as_deref()?, group, artifact, declared)?;
                let file = pom::artifact_dir(repo.as_deref()?, group, artifact)
                    .join(&version)
                    .join(format!("{artifact}-{version}.pom"));
                (version, file, false)
            }
        };
        let i = graph.nodes.len();
        graph.nodes.push(Node { name: name.to_owned(), version, pom: file, module, deps: Vec::new() });
        index.insert(name.to_owned(), i);
        todo.push_back((i, exclusions));
        Some(i)
    };

    for dep in &model.chain[0].dependencies {
        let name = format!("{}:{}", model.resolve(&dep.group), model.resolve(&dep.artifact));
        let from = managed.get(&name);
        let scope = dep.scope.clone().or_else(|| from.and_then(|m| m.scope.clone()));
        let declared =
            dep.version.as_deref().map(|v| model.resolve(v)).or_else(|| from.and_then(|m| m.version.clone()));
        let node = add(&mut graph, &mut todo, &name, declared.as_deref().unwrap_or_default(), dep.exclusions.clone());
        let section = section(scope.as_deref(), dep.optional);
        if !graph.roots.iter().any(|(n, s, _)| *n == name && *s == section) {
            graph.roots.push((name, section, node));
        }
    }

    while let Some((i, exclusions)) = todo.pop_front() {
        let Ok(owner) = Model::load(&graph.nodes[i].pom) else { continue };
        let own = owner.managed();
        let me = graph.nodes[i].name.clone();
        for dep in &owner.chain[0].dependencies {
            let from_own =
                |name: &str| own.iter().find(|(m, _)| format!("{}:{}", m.group, m.artifact) == name).map(|(m, _)| m);
            let name = format!("{}:{}", owner.resolve(&dep.group), owner.resolve(&dep.artifact));
            let scope = dep.scope.clone().or_else(|| from_own(&name).and_then(|m| m.scope.clone()));
            if dep.optional || !matches!(scope.as_deref(), None | Some("compile" | "runtime")) {
                continue;
            }
            if name == me || excluded(&exclusions, &name) {
                continue;
            }
            // The project's management first, then the version written, then what the dependency's own poms manage.
            let declared = managed
                .get(&name)
                .and_then(|m| m.version.clone())
                .or_else(|| dep.version.as_deref().map(|v| owner.resolve(v)))
                .or_else(|| from_own(&name).and_then(|m| m.version.clone()));
            let mut below = exclusions.clone();
            below.extend(dep.exclusions.iter().cloned());
            if let Some(j) = add(&mut graph, &mut todo, &name, declared.as_deref().unwrap_or_default(), below)
                && !graph.nodes[i].deps.contains(&j)
            {
                graph.nodes[i].deps.push(j);
            }
        }
    }
    Ok(graph)
}

/// The resolved dependencies of the module in `workspace`, as far as their poms are downloaded.
pub fn dependencies(workspace: &Workspace) -> Result<DependencyGraph> {
    let graph = of(workspace)?;
    let index = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    Ok(DependencyGraph {
        nodes: graph
            .nodes
            .iter()
            .map(|n| DependencyNode {
                name: n.name.clone(),
                version: Some(n.version.clone()),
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

/// The size of each dependency's jar in the local repository, with what it brings in.
pub fn sizes(workspace: &Workspace, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
    let graph = of(workspace)?;
    let jar = |n: &Node| {
        let artifact = n.name.split_once(':').map_or(n.name.as_str(), |(_, a)| a);
        let file = n.pom.with_file_name(format!("{artifact}-{}.jar", n.version));
        (!n.module && file.is_file()).then_some(file)
    };
    let nodes: Vec<sizes::Installed> = graph
        .nodes
        .iter()
        .map(|n| sizes::Installed {
            package: n.name.clone(),
            version: Some(n.version.clone()),
            dir: jar(n),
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
            linked: node.is_some_and(|i| graph.nodes[i].module),
        })
        .collect();
    sizes::report(&nodes, &roots, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(name: &str, deps: &str) -> String {
        format!(
            "<project><parent><groupId>org.demo</groupId><artifactId>shop</artifactId><version>1.0</version></parent>\
             <artifactId>{name}</artifactId><dependencies>{deps}</dependencies></project>"
        )
    }

    fn dep(name: &str, extra: &str) -> String {
        format!(
            "<dependency><groupId>org.demo</groupId><artifactId>{name}</artifactId><version>1.0</version>{extra}</dependency>"
        )
    }

    #[test]
    fn modules_scopes_and_exclusions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let parent = "<project><groupId>org.demo</groupId><artifactId>shop</artifactId><version>1.0</version>\
             <modules><module>web</module><module>core</module><module>util</module><module>testkit</module></modules></project>";
        let files = [
            ("pom.xml", parent.to_owned()),
            (
                "web/pom.xml",
                module(
                    "web",
                    &[
                        dep("core", "<exclusions><exclusion><groupId>org.demo</groupId><artifactId>util</artifactId></exclusion></exclusions>"),
                        dep("testkit", "<scope>test</scope>"),
                    ]
                    .concat(),
                ),
            ),
            ("core/pom.xml", module("core", &[dep("util", ""), dep("testkit", "<scope>test</scope>")].concat())),
            ("util/pom.xml", module("util", "")),
            ("testkit/pom.xml", module("testkit", &dep("util", ""))),
        ];
        for (path, text) in files {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        }
        let web =
            Workspace { name: "web".into(), path: "web".into(), dir: root.join("web").to_string_lossy().into_owned() };
        let graph = dependencies(&web).unwrap();
        let name = |i: u32| graph.nodes[i as usize].name.as_str();
        let roots: Vec<_> = graph.roots.iter().map(|r| (r.name.as_str(), r.section, r.node.map(name))).collect();
        assert_eq!(
            roots,
            [
                ("org.demo:core", Section::Dependencies, Some("org.demo:core")),
                ("org.demo:testkit", Section::DevDependencies, Some("org.demo:testkit"))
            ]
        );
        // core's util is excluded, its test dependency is not passed on; testkit brings util itself.
        let deps = |n: &str| {
            let node = graph.nodes.iter().find(|x| x.name == n).unwrap();
            node.deps.iter().map(|&d| name(d)).collect::<Vec<_>>()
        };
        assert!(deps("org.demo:core").is_empty());
        assert_eq!(deps("org.demo:testkit"), ["org.demo:util"]);
        assert_eq!(graph.nodes.len(), 3);
    }
}
