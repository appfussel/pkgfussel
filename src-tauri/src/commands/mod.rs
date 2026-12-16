use pkgfussel_core::{Error, Result};

pub mod actions;
pub mod audit;
pub mod project;
pub mod registry;
pub mod settings;
pub mod sizes;

/// Runs blocking disk work off the async runtime.
pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| Error::internal(e.to_string()))?
}

macro_rules! all_commands {
    () => {
        tauri_specta::collect_commands![
            crate::commands::settings::get_settings,
            crate::commands::settings::save_settings,
            crate::commands::settings::read_image,
            crate::commands::settings::log_error,
            crate::commands::settings::show_log_folder,
            crate::commands::project::open_project,
            crate::commands::project::recent_projects,
            crate::commands::project::trust_project,
            crate::commands::project::untrust_project,
            crate::commands::project::config_files,
            crate::commands::project::save_config_file,
            crate::commands::project::set_config_value,
            crate::commands::project::set_config_comment,
            crate::commands::project::java_choice,
            crate::commands::project::jdk_at,
            crate::commands::project::workspaces,
            crate::commands::project::packages,
            crate::commands::project::platforms,
            crate::commands::registry::check_updates,
            crate::commands::registry::search_packages,
            crate::commands::registry::package_details,
            crate::commands::registry::release_notes,
            crate::commands::actions::apply_changes,
            crate::commands::actions::set_range,
            crate::commands::actions::add_package,
            crate::commands::actions::remove_packages,
            crate::commands::actions::install,
            crate::commands::actions::cancel_process,
            crate::commands::sizes::package_sizes,
            crate::commands::audit::dependencies,
            crate::commands::audit::audit,
        ]
    };
}

pub(crate) use all_commands;
