//! Tauri desktop front-end for ijsi-desktop.
//!
//! This layer is intentionally thin: `#[tauri::command]` wrappers call into `ijsi-core`. Mutating
//! commands (refresh, s3, ...) and event streaming land as the engine grows per `docs/PLAN.md`.

use serde::Serialize;

use ijsi_core::{doctor, ide, status, Config, Doctor, Ide, Repo};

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

/// Load the effective configuration (defaults < file < env).
#[tauri::command]
fn get_config() -> std::result::Result<Config, String> {
    Config::load().map_err(|e| e.to_string())
}

/// Persist the configuration to the TOML file.
#[tauri::command]
fn set_config(config: Config) -> std::result::Result<(), String> {
    config.save().map_err(|e| e.to_string())
}

/// Discover and evaluate every repository under `repos_dir` (read-only fleet view).
#[tauri::command]
fn scan_repos() -> std::result::Result<Vec<Repo>, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    status::fleet(&config).map_err(|e| e.to_string())
}

/// Run the health/doctor report.
#[tauri::command]
fn run_doctor() -> std::result::Result<Doctor, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    Ok(doctor::run(&config))
}

/// List installed JetBrains IDEs.
#[tauri::command]
fn detect_ides() -> std::result::Result<Vec<Ide>, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    Ok(ide::discover(&config))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_config,
            set_config,
            scan_repos,
            run_doctor,
            detect_ides
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
