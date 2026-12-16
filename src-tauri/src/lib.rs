mod commands;
mod ecosystems;
mod logging;
mod process;
mod settings;
mod state;

use state::AppState;
use std::path::Path;
use tauri::Manager;

pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(commands::all_commands!())
        .typ::<pkgfussel_core::Error>()
        .error_handling(tauri_specta::ErrorHandlingMode::Throw)
        .dangerously_cast_bigints_to_number()
}

pub fn export_bindings(builder: &tauri_specta::Builder<tauri::Wry>) {
    let target = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts"));
    if !target.parent().is_some_and(Path::is_dir) {
        return;
    }
    let fresh = std::env::temp_dir().join(format!("pkgfussel-bindings-{}.ts", std::process::id()));
    builder
        .export(specta_typescript::Typescript::default().header("// @ts-nocheck\n/* eslint-disable */\n"), &fresh)
        .expect("failed to export TypeScript bindings");
    let text = std::fs::read(&fresh).expect("exported TypeScript bindings");
    let _ = std::fs::remove_file(&fresh);
    // Only rewritten when it changes, so Vite does not reload for nothing.
    if std::fs::read(target).ok().as_deref() != Some(text.as_slice()) {
        std::fs::write(target, text).expect("failed to write TypeScript bindings");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings(&builder);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            logging::init(&app.path().app_log_dir()?, &app.package_info().version.to_string());
            app.manage(process::Processes::default());
            app.manage(AppState::new(&app.path().app_config_dir()?, app.path().app_cache_dir()?)?);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn export_bindings() {
        super::export_bindings(&super::specta_builder());
    }
}
