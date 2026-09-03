//! Tauri desktop front-end for ijsi-desktop.
//!
//! This layer is intentionally thin: `#[tauri::command]` wrappers call into `ijsi-core`. Mutating
//! commands (refresh, s3, ...) and event streaming land as the engine grows per `docs/PLAN.md`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::Emitter;

use ijsi_core::installer::{self, InstallerReport};
use ijsi_core::maintenance;
use ijsi_core::upload::{self, Readiness, SetupReport};
use ijsi_core::{
    doctor, ide, logs, status, Config, Doctor, Ide, RefreshOptions, RefreshSummary, Repo,
};

/// Shared flag letting `cancel_refresh` stop an in-flight `refresh`.
struct CancelFlag(Arc<AtomicBool>);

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

/// Load the configuration for editing: defaults + file, without the `IJSI_*` env layer, so a
/// Save never persists session-scoped env overrides. Behavior paths (scan/refresh/doctor) keep
/// using the effective `Config::load`.
#[tauri::command]
fn get_config() -> std::result::Result<Config, String> {
    Config::load_file_layer().map_err(|e| e.to_string())
}

/// Persist the configuration to the TOML file.
#[tauri::command]
fn set_config(config: Config) -> std::result::Result<(), String> {
    config.save().map_err(|e| e.to_string())
}

/// Import the bash tool's config file into the native config and return the result.
#[tauri::command]
fn import_bash_config() -> std::result::Result<Config, String> {
    Config::import_bash(None)
        .map(|(c, _)| c)
        .map_err(|e| e.to_string())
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

/// Run a refresh, streaming each `ProgressEvent` to the webview on the `refresh:progress` channel.
/// Resolves with the summary when the run completes.
#[tauri::command]
async fn refresh(
    app: tauri::AppHandle,
    state: tauri::State<'_, CancelFlag>,
    force: bool,
    only: Option<Vec<String>>,
    only_exact: Option<bool>,
    no_upload: Option<bool>,
) -> std::result::Result<RefreshSummary, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    let opts = RefreshOptions {
        force,
        only,
        only_exact: only_exact.unwrap_or(false),
        no_upload: no_upload.unwrap_or(false),
    };
    let cancel = state.0.clone();
    cancel.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        ijsi_core::run_refresh(&config, &opts, &cancel, move |ev| {
            let _ = app.emit("refresh:progress", ev);
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// Request cancellation of an in-flight refresh.
#[tauri::command]
fn cancel_refresh(state: tauri::State<'_, CancelFlag>) {
    state.0.store(true, Ordering::Relaxed);
}

/// MinIO readiness for the settings checklist.
#[tauri::command]
fn s3_status() -> std::result::Result<Readiness, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    Ok(upload::readiness(&config))
}

/// Store MinIO credentials in the client's alias store and persist the endpoint.
#[tauri::command]
fn s3_login(endpoint: String, access: String, secret: String) -> std::result::Result<(), String> {
    let mut config = Config::load().map_err(|e| e.to_string())?;
    upload::set_alias(&config, &endpoint, &access, &secret).map_err(|e| e.to_string())?;
    config.s3_endpoint = endpoint;
    config.save().map_err(|e| e.to_string())
}

/// Create the bucket and grant public download.
#[tauri::command]
fn s3_setup() -> std::result::Result<SetupReport, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    upload::setup(&config).map_err(|e| e.to_string())
}

/// Test the MinIO connection (lists the alias).
#[tauri::command]
fn s3_test() -> std::result::Result<String, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    upload::test_connection(&config).map_err(|e| e.to_string())
}

/// Re-upload the local indexes now, streaming `mc mirror` output on `upload:progress`.
#[tauri::command]
async fn s3_sync(app: tauri::AppHandle) -> std::result::Result<(), String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        upload::publish(&config, |line| {
            let _ = app.emit("upload:progress", line.to_string());
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

/// List run logs, newest first.
#[tauri::command]
fn list_logs() -> std::result::Result<Vec<logs::LogFile>, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    Ok(logs::list(&config))
}

/// Read a run log (restricted to the log directory).
#[tauri::command]
fn read_log(path: String) -> std::result::Result<String, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    logs::read(&config, &path).map_err(|e| e.to_string())
}

/// Dependency-installer onboarding report.
#[tauri::command]
fn installer_report() -> std::result::Result<InstallerReport, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    Ok(installer::report(&config))
}

/// Install a missing dependency via the OS package manager, streaming output on `install:progress`.
#[tauri::command]
async fn install_tool(app: tauri::AppHandle, tool_id: String) -> std::result::Result<(), String> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        installer::install(&tool_id, |line| {
            let _ = app.emit("install:progress", line.to_string());
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    match result {
        Ok(res) if res.success => Ok(()),
        Ok(_) => Err("install command failed (see output)".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Forget every repo's stored fingerprint; returns how many were cleared.
#[tauri::command]
fn reset_state() -> std::result::Result<usize, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    maintenance::reset_all_state(&config).map_err(|e| e.to_string())
}

/// Forget one repo's stored fingerprint so the next refresh re-indexes it.
#[tauri::command]
fn reset_repo_state(repo_id: String) -> std::result::Result<(), String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    maintenance::reset_repo_state(&config, &repo_id).map_err(|e| e.to_string())
}

/// Delete old run logs, keeping the newest `keep`; returns how many were removed.
#[tauri::command]
fn prune_logs(keep: usize) -> std::result::Result<usize, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    maintenance::prune_logs(&config, keep).map_err(|e| e.to_string())
}

/// Remove the entire cache directory and recreate the skeleton.
#[tauri::command]
fn clear_cache() -> std::result::Result<(), String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    maintenance::clear_cache(&config).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct YamlDiff {
    branch: String,
    current: Option<String>,
    generated: Option<String>,
}

/// The committed (`origin/<branch>:intellij.yaml`) vs generated `intellij.yaml` for a repo, for the
/// diff preview before a PR.
#[tauri::command]
fn intellij_yaml_diff(repo_path: String) -> std::result::Result<YamlDiff, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    let repo = std::path::Path::new(&repo_path);
    let branch = ijsi_core::git::default_branch(&config, repo);
    Ok(YamlDiff {
        current: ijsi_core::pr::origin_yaml(repo, &branch),
        generated: ijsi_core::pr::generated_yaml(repo),
        branch,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(CancelFlag(Arc::new(AtomicBool::new(false))))
        .invoke_handler(tauri::generate_handler![
            app_info,
            cancel_refresh,
            get_config,
            set_config,
            import_bash_config,
            scan_repos,
            run_doctor,
            detect_ides,
            refresh,
            list_logs,
            read_log,
            s3_status,
            s3_login,
            s3_setup,
            s3_test,
            s3_sync,
            intellij_yaml_diff,
            installer_report,
            install_tool,
            reset_state,
            reset_repo_state,
            prune_logs,
            clear_cache
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
