use super::blocking;
use crate::ecosystems;
use crate::state::AppState;
use pkgfussel_core::{EcosystemKind, PackageDetails, ReleaseNotes, Result, SearchHit, UpdateReport, Workspace};
use std::path::Path;
use tauri::State;

/// Latest versions, update kinds and deprecations of a workspace's dependencies.
/// `refresh` asks the registry again instead of using the cache.
#[tauri::command]
#[specta::specta]
pub async fn check_updates(
    state: State<'_, AppState>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    refresh: bool,
) -> Result<UpdateReport> {
    let net = state.net();
    let packages = blocking(move || ecosystems::of(kind).packages(&workspace)).await?;
    ecosystems::of(kind).updates(&net, Path::new(&root), &packages, refresh).await
}

/// Packages in the registry that match `query`, to add one.
#[tauri::command]
#[specta::specta]
pub async fn search_packages(
    state: State<'_, AppState>,
    kind: EcosystemKind,
    root: String,
    query: String,
) -> Result<Vec<SearchHit>> {
    ecosystems::of(kind).search(&state.net(), Path::new(&root), &query, false).await
}

#[tauri::command]
#[specta::specta]
pub async fn package_details(
    state: State<'_, AppState>,
    kind: EcosystemKind,
    root: String,
    name: String,
    refresh: bool,
) -> Result<PackageDetails> {
    ecosystems::of(kind).details(&state.net(), Path::new(&root), &name, refresh).await
}

/// The release notes of `name` after `from` up to `to`.
#[tauri::command]
#[specta::specta]
pub async fn release_notes(
    state: State<'_, AppState>,
    kind: EcosystemKind,
    root: String,
    name: String,
    from: Option<String>,
    to: String,
    refresh: bool,
) -> Result<ReleaseNotes> {
    ecosystems::of(kind).release_notes(&state.net(), Path::new(&root), &name, from.as_deref(), &to, refresh).await
}
