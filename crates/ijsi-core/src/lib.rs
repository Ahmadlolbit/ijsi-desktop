//! ijsi-core: the engine shared by the headless CLI and the Tauri desktop app.
//!
//! All correctness-critical behaviour ported from the `ijsi` bash oracle lives here so it can
//! be unit-tested independently of any UI. See `docs/PARITY.md` for the behaviours this crate
//! must reproduce. Modules (config, scan, ide, git, fingerprint, ...) land milestone by
//! milestone per `docs/PLAN.md`.

pub mod config;
pub mod deps;
pub mod doctor;
pub mod ecosystem;
pub mod error;
pub mod fingerprint;
pub mod git;
pub mod ide;
pub mod indexer;
pub mod installer;
pub mod intellij_yaml;
pub mod jobqueue;
pub mod last_run;
pub mod logs;
pub mod maintenance;
pub mod model;
pub mod pr;
pub mod proc;
pub mod scan;
pub mod status;
pub mod tools;
pub mod upload;

pub use config::{Config, PartialConfig, YamlVcs};
pub use doctor::Doctor;
pub use ecosystem::Ecosystem;
pub use error::{CoreError, Result};
pub use ide::Ide;
pub use jobqueue::{run_refresh, ProgressEvent, RefreshOptions, RefreshSummary};
pub use model::{Repo, RepoStatus};
pub use scan::{discover_filtered, discover_repo_paths, is_repo, repo_id, scan};
pub use status::{evaluate, fleet};

/// Version of the engine crate (mirrors the workspace version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Human-readable engine identity, surfaced by both front-ends.
pub fn engine_info() -> String {
    format!("ijsi-core {VERSION}")
}

/// Sanitize an arbitrary string into a filesystem-safe id fragment.
///
/// Ports the oracle's `sanitize_id` (`tr -cs 'A-Za-z0-9._-' '-'`): every maximal run of
/// characters outside the allowed set collapses to a single `-`. Used to build the
/// collision-resistant per-repo id (see `docs/PARITY.md` section 3).
pub fn sanitize_id(input: &str) -> String {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let mut out = String::with_capacity(input.len());
    let mut in_run = false;
    for c in input.chars() {
        if allowed(c) {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_info_reports_version() {
        assert!(engine_info().starts_with("ijsi-core "));
    }

    #[test]
    fn sanitize_collapses_disallowed_runs() {
        assert_eq!(sanitize_id("api-billing"), "api-billing");
        assert_eq!(sanitize_id("api.billing"), "api.billing");
        assert_eq!(sanitize_id("a b//c"), "a-b-c");
        assert_eq!(sanitize_id("weird@@name!!"), "weird-name-");
    }
}
