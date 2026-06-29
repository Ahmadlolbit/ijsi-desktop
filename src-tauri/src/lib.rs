//! Tauri desktop front-end for ijsi-desktop.
//!
//! This layer is intentionally thin: `#[tauri::command]` wrappers call into `ijsi-core` and
//! stream events to the webview. Real commands (scan, refresh, doctor, s3, ...) land as the
//! engine grows per `docs/PLAN.md`. For now it exposes a single `app_info` command so the UI
//! can confirm the Rust <-> webview bridge works end to end.

use serde::Serialize;

#[derive(Serialize)]
struct AppInfo {
    name: String,
    version: String,
    engine: String,
}

/// Identity of the app + engine, surfaced in the UI to prove the bridge is wired.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "ijsi-desktop".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        engine: ijsi_core::engine_info(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
