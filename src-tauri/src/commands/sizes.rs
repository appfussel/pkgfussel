use super::blocking;
use crate::ecosystems;
use crate::state::AppState;
use pkgfussel_core::{EcosystemKind, Result, SizeReport, Workspace};
use serde::Serialize;
use specta::Type;
use std::path::PathBuf;
use tauri::State;
use tauri::ipc::Channel;

/// How far measuring the packages got.
#[derive(Clone, Debug, Serialize, Type)]
pub struct SizeProgress {
    pub done: u32,
    pub total: u32,
}

/// The disk usage of the workspace's dependencies; kept until something gets installed or
/// removed, unless `refresh` asks to measure again.
#[tauri::command]
#[specta::specta]
pub async fn package_sizes(
    state: State<'_, AppState>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    refresh: bool,
    progress: Channel<SizeProgress>,
) -> Result<SizeReport> {
    let ecosystem = ecosystems::of(kind);
    let root = PathBuf::from(root);
    let (r, ws) = (root.clone(), workspace.clone());
    let signature = blocking(move || Ok(ecosystem.install_signature(&r, &ws))).await?;
    if !refresh && let Some(report) = state.sizes(&workspace.dir, &signature) {
        return Ok(report);
    }
    let (r, ws) = (root.clone(), workspace.clone());
    let mut report = blocking(move || {
        ecosystem.sizes(&r, &ws, &|done, total| {
            let _ = progress.send(SizeProgress { done, total });
        })
    })
    .await?;
    let wanted: Vec<_> = report
        .packages
        .iter()
        .map(|p| (p.entry.package.clone(), p.entry.version.clone().unwrap_or_default()))
        .collect();
    let registry = ecosystem.registry_sizes(&state.net(), &root, &wanted).await;
    for (p, size) in report.packages.iter_mut().zip(registry) {
        p.registry_size = size;
    }
    state.keep_sizes(&workspace.dir, signature, report.clone());
    Ok(report)
}
