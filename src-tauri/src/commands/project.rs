use super::blocking;
use crate::ecosystems;
use crate::state::AppState;
use pkgfussel_core::{
    ConfigFile, ConfigValue, EcosystemInfo, EcosystemKind, JavaChoice, Jdk, Package, Platform, Project, Result,
    Workspace,
};
use serde::Serialize;
use specta::Type;
use std::path::{Path, PathBuf};
use tauri::State;

/// A project as a tab gets it: what was found in it, and whether its commands may run.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProject {
    pub project: Project,
    /// False while it is in restricted mode: reading only, no package manager commands.
    pub trusted: bool,
}

/// A recently opened project for the start screen.
#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub root: String,
    pub exists: bool,
    /// Empty when the folder is gone or no longer a project.
    pub ecosystems: Vec<EcosystemInfo>,
}

/// Opens the folder at `path` and puts it first in the recent projects.
#[tauri::command]
#[specta::specta]
pub async fn open_project(state: State<'_, AppState>, path: String) -> Result<OpenedProject> {
    let project = blocking(move || pkgfussel_core::open(Path::new(&path), ecosystems::ALL)).await?;
    let trusted = state.update_settings(|s| {
        s.add_recent(&project.root);
        s.is_trusted(&project.root)
    });
    Ok(OpenedProject { project, trusted })
}

/// The recent projects with what they hold now, for the start screen.
#[tauri::command]
#[specta::specta]
pub async fn recent_projects(state: State<'_, AppState>) -> Result<Vec<RecentProject>> {
    let roots = state.settings().recent_projects;
    blocking(move || {
        Ok(roots
            .into_iter()
            .map(|root| {
                let dir = PathBuf::from(&root);
                let exists = dir.is_dir();
                let ecosystems =
                    if exists { pkgfussel_core::detect(&dir, ecosystems::ALL).unwrap_or_default() } else { Vec::new() };
                RecentProject { root, exists, ecosystems }
            })
            .collect())
    })
    .await
}

/// Lifts restricted mode for the project at `root`.
#[tauri::command]
#[specta::specta]
pub fn trust_project(state: State<'_, AppState>, root: String) {
    state.update_settings(|s| {
        if !s.is_trusted(&root) {
            s.trusted_projects.push(root);
        }
    });
}

/// Puts the project at `root` back into restricted mode.
#[tauri::command]
#[specta::specta]
pub fn untrust_project(state: State<'_, AppState>, root: String) {
    state.update_settings(|s| s.trusted_projects.retain(|r| r != &root));
}

#[tauri::command]
#[specta::specta]
pub async fn config_files(kind: EcosystemKind, root: String) -> Result<Vec<ConfigFile>> {
    blocking(move || ecosystems::of(kind).config_files(Path::new(&root))).await
}

/// Writes one config file of the project, or deletes it when `content` is `None`.
#[tauri::command]
#[specta::specta]
pub async fn save_config_file(kind: EcosystemKind, root: String, name: String, content: Option<String>) -> Result<()> {
    blocking(move || ecosystems::of(kind).save_config_file(Path::new(&root), &name, content.as_deref())).await
}

/// Changes one setting of a config file, or removes it when `value` is `None`.
#[tauri::command]
#[specta::specta]
pub async fn set_config_value(
    kind: EcosystemKind,
    root: String,
    name: String,
    key: Vec<String>,
    value: Option<ConfigValue>,
) -> Result<()> {
    blocking(move || ecosystems::of(kind).set_config_value(Path::new(&root), &name, &key, value.as_ref())).await
}

/// Changes the comment of one setting of a config file, or removes it when `comment` is `None`.
#[tauri::command]
#[specta::specta]
pub async fn set_config_comment(
    kind: EcosystemKind,
    root: String,
    name: String,
    key: Vec<String>,
    comment: Option<String>,
) -> Result<()> {
    blocking(move || ecosystems::of(kind).set_config_comment(Path::new(&root), &name, &key, comment.as_deref())).await
}

#[tauri::command]
#[specta::specta]
pub async fn workspaces(root: String, kind: EcosystemKind) -> Result<Vec<Workspace>> {
    blocking(move || ecosystems::of(kind).workspaces(Path::new(&root))).await
}

#[tauri::command]
#[specta::specta]
pub async fn packages(kind: EcosystemKind, workspace: Workspace) -> Result<Vec<Package>> {
    blocking(move || ecosystems::of(kind).packages(&workspace)).await
}

/// The platforms of a multiplatform workspace, parents before children.
#[tauri::command]
#[specta::specta]
pub async fn platforms(kind: EcosystemKind, workspace: Workspace) -> Result<Vec<Platform>> {
    blocking(move || ecosystems::of(kind).platforms(&workspace)).await
}

/// The Javas a Java project's build can run on.
#[tauri::command]
#[specta::specta]
pub async fn java_choice(root: String) -> Result<JavaChoice> {
    blocking(move || Ok(pkgfussel_gradle::java::choice(&PathBuf::from(root)))).await
}

/// The JDK at `path`: its folder, its `bin` or its `java`.
#[tauri::command]
#[specta::specta]
pub async fn jdk_at(path: String) -> Result<Jdk> {
    blocking(move || pkgfussel_gradle::java::at(&PathBuf::from(path))).await
}
