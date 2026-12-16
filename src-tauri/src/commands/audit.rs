use super::blocking;
use crate::ecosystems;
use crate::state::AppState;
use pkgfussel_core::{AuditFinding, AuditReport, DependencyGraph, EcosystemKind, Result, Vulnerable, Workspace};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use tauri::State;

/// The installed packages of the workspace and what depends on what.
#[tauri::command]
#[specta::specta]
pub async fn dependencies(kind: EcosystemKind, root: String, workspace: Workspace) -> Result<DependencyGraph> {
    blocking(move || ecosystems::of(kind).dependencies(&PathBuf::from(root), &workspace)).await
}

/// The known vulnerabilities of the workspace's installed packages, from their registries.
#[tauri::command]
#[specta::specta]
pub async fn audit(
    state: State<'_, AppState>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    refresh: bool,
) -> Result<AuditReport> {
    let ecosystem = ecosystems::of(kind);
    let root = PathBuf::from(root);
    let r = root.clone();
    let graph = blocking(move || ecosystem.dependencies(&r, &workspace)).await?;

    let mut wanted: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for node in &graph.nodes {
        if let Some(version) = &node.version {
            wanted.entry(&node.name).or_default().insert(version);
        }
    }
    let packages: Vec<(String, Vec<String>)> = wanted
        .iter()
        .map(|(name, versions)| ((*name).to_owned(), versions.iter().map(|v| (*v).to_owned()).collect()))
        .collect();
    let found = ecosystem.advisories(&state.net(), &root, &packages, refresh).await;

    let by_version: HashMap<(&str, &str), &Vulnerable> =
        found.found.iter().map(|f| ((f.name.as_str(), f.version.as_str()), f)).collect();
    let findings = graph
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            let found = by_version.get(&(node.name.as_str(), node.version.as_deref()?))?;
            Some(AuditFinding {
                node: u32::try_from(i).ok()?,
                advisories: found.advisories.clone(),
                fix: found.fix.clone(),
            })
        })
        .collect();
    Ok(AuditReport {
        checked: u32::try_from(packages.len()).unwrap_or(u32::MAX),
        findings,
        problems: found.problems,
        stale: found.stale,
        graph,
    })
}
