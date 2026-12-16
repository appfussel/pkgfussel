use crate::graph::Graph;
use pkgfussel_core::sizes::{self, Installed, SizeRoot};
use pkgfussel_core::{Result, SizeReport};
use std::path::Path;

pub fn sizes(dir: &Path, root: &Path, progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
    let (graph, roots) = Graph::of_workspace(dir, root)?;
    let nodes: Vec<Installed> = graph
        .nodes
        .into_iter()
        .map(|n| Installed { package: n.package, version: n.version, dir: Some(n.dir), deps: n.deps })
        .collect();
    let roots: Vec<SizeRoot> = roots
        .into_iter()
        .map(|(p, node, linked)| SizeRoot { name: p.name, section: p.section, node, linked })
        .collect();
    sizes::report(&nodes, &roots, progress)
}

/// The modification times of what every install touches, as one string.
pub fn install_signature(dir: &Path, root: &Path) -> String {
    let places = [
        root.join("node_modules"),
        root.join("node_modules/.package-lock.json"),
        root.join("node_modules/.modules.yaml"),
        root.join("node_modules/.pnpm"),
        root.join("node_modules/.yarn-integrity"),
        root.join("node_modules/.yarn-state.yml"),
        dir.join("node_modules"),
        dir.join("package.json"),
    ];
    places
        .iter()
        .map(|p| match std::fs::metadata(p).and_then(|m| m.modified()) {
            Ok(t) => format!("{:?}", t),
            Err(_) => "-".to_owned(),
        })
        .collect::<Vec<_>>()
        .join("|")
}
