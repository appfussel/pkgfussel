use super::blocking;
use crate::settings::Settings;
use crate::state::AppState;
use base64::Engine;
use pkgfussel_core::{Error, Result};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

const MAX_IMAGE_BYTES: u64 = 1024 * 1024;

#[tauri::command]
#[specta::specta]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
#[specta::specta]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) {
    state.update_settings(|s| *s = settings);
}

/// A PNG, JPEG or SVG file as a data URL, for a project's avatar.
#[tauri::command]
#[specta::specta]
pub async fn read_image(path: String) -> Result<String> {
    blocking(move || {
        let path = std::path::PathBuf::from(path);
        let mime = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("svg") => "image/svg+xml",
            _ => return Err(Error::invalid("pick a PNG, JPEG or SVG file")),
        };
        if std::fs::metadata(&path)?.len() > MAX_IMAGE_BYTES {
            return Err(Error::invalid("the picture is larger than 1 MB"));
        }
        let bytes = std::fs::read(&path)?;
        Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    })
    .await
}

/// Opens the folder with the log files in the file manager, for "Show Log Folder".
#[tauri::command]
#[specta::specta]
pub fn show_log_folder(app: AppHandle) -> Result<()> {
    let dir = app.path().app_log_dir().map_err(|e| Error::not_found(e.to_string()))?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| Error::unavailable(format!("cannot open {}: {e}", dir.display())))
}

/// Writes an error of the UI to the log file, next to the backend's own.
#[tauri::command]
#[specta::specta]
pub fn log_error(message: String) {
    tracing::error!(target: "frontend", "{message}");
}
