use super::blocking;
use crate::ecosystems;
use crate::process::{ProcessEvent, Processes};
use crate::state::AppState;
use pkgfussel_core::{Change, EcosystemKind, Error, Result, Section, Step, Workspace};
use std::path::PathBuf;
use tauri::State;
use tauri::ipc::Channel;

/// Lifecycle scripts run arbitrary code: nothing runs in a project the user has not trusted.
fn ensure_trusted(state: &AppState, root: &str) -> Result<()> {
    if state.settings().is_trusted(root) {
        Ok(())
    } else {
        Err(Error::unsupported("The project is in restricted mode; trust it to run package manager commands"))
    }
}

/// The JDK chosen for a Java or Kotlin project in its settings.
fn java_home(state: &AppState, kind: EcosystemKind, root: &str) -> Option<String> {
    matches!(kind, EcosystemKind::Java | EcosystemKind::Kotlin).then(|| state.settings().project_java.get(root).cloned()).flatten()
}

/// Runs the commands on `java`, over the one the ecosystem picked.
fn with_java(steps: Vec<Step>, java: Option<String>) -> Vec<Step> {
    let Some(java) = java else { return steps };
    steps
        .into_iter()
        .map(|step| match step {
            Step::Run(mut command) => {
                command.env.retain(|(name, _)| name != "JAVA_HOME");
                Step::Run(command.env("JAVA_HOME", java.clone()))
            }
            other => other,
        })
        .collect()
}

/// Sets dependencies of `workspace` to other versions, e.g. to update them.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn apply_changes(
    state: State<'_, AppState>,
    processes: State<'_, Processes>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    changes: Vec<Change>,
    events: Channel<ProcessEvent>,
) -> Result<()> {
    ensure_trusted(&state, &root)?;
    let java = java_home(&state, kind, &root);
    let steps = blocking(move || ecosystems::of(kind).change_steps(&PathBuf::from(root), &workspace, &changes)).await?;
    processes.run(&with_java(steps, java), &events).await
}

/// Writes another range for one dependency, as the user typed it, and installs what it allows.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn set_range(
    state: State<'_, AppState>,
    processes: State<'_, Processes>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    name: String,
    section: Section,
    range: String,
    events: Channel<ProcessEvent>,
) -> Result<()> {
    ensure_trusted(&state, &root)?;
    let java = java_home(&state, kind, &root);
    let steps =
        blocking(move || ecosystems::of(kind).range_steps(&PathBuf::from(root), &workspace, &name, section, &range))
            .await?;
    processes.run(&with_java(steps, java), &events).await
}

/// Adds `name` with `range` to `section` of the workspace, for `platforms` in a multiplatform
/// project, and installs it.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn add_package(
    state: State<'_, AppState>,
    processes: State<'_, Processes>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    name: String,
    section: Section,
    range: String,
    platforms: Vec<String>,
    events: Channel<ProcessEvent>,
) -> Result<()> {
    ensure_trusted(&state, &root)?;
    let java = java_home(&state, kind, &root);
    let steps = blocking(move || {
        let (ecosystem, root) = (ecosystems::of(kind), PathBuf::from(root));
        if platforms.is_empty() {
            ecosystem.add_steps(&root, &workspace, &name, section, &range)
        } else {
            ecosystem.add_platform_steps(&root, &workspace, &name, section, &range, &platforms)
        }
    })
    .await?;
    processes.run(&with_java(steps, java), &events).await
}

#[tauri::command]
#[specta::specta]
pub async fn remove_packages(
    state: State<'_, AppState>,
    processes: State<'_, Processes>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    names: Vec<String>,
    events: Channel<ProcessEvent>,
) -> Result<()> {
    ensure_trusted(&state, &root)?;
    let java = java_home(&state, kind, &root);
    let steps = blocking(move || ecosystems::of(kind).remove_steps(&PathBuf::from(root), &workspace, &names)).await?;
    processes.run(&with_java(steps, java), &events).await
}

#[tauri::command]
#[specta::specta]
pub fn cancel_process(processes: State<'_, Processes>, id: u32) {
    processes.cancel(id);
}

/// Downloads or installs everything the workspace declares.
#[tauri::command]
#[specta::specta]
pub async fn install(
    state: State<'_, AppState>,
    processes: State<'_, Processes>,
    kind: EcosystemKind,
    root: String,
    workspace: Workspace,
    events: Channel<ProcessEvent>,
) -> Result<()> {
    ensure_trusted(&state, &root)?;
    let java = java_home(&state, kind, &root);
    let steps = blocking(move || ecosystems::of(kind).install_steps(&PathBuf::from(root), &workspace)).await?;
    processes.run(&with_java(steps, java), &events).await
}
