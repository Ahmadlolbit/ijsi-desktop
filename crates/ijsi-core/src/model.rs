//! Domain model surfaced to the front-ends (serialized camelCase for the webview).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ecosystem::Ecosystem;

/// At-a-glance state of a repository row (Appendix A of the brief).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepoStatus {
    Unknown,
    UpToDate,
    NeedsIndex,
    Updating,
    InstallingDeps,
    Indexing,
    Uploading,
    PrOpen,
    Skipped,
    Failed,
}

impl Default for RepoStatus {
    fn default() -> Self {
        RepoStatus::Unknown
    }
}

/// One repository row. Discovery fills id/name/path/ecosystem; later phases enrich the rest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    /// Collision-resistant id (sanitized basename + short path hash); keys state + worktrees.
    pub id: String,
    /// Basename of the repo directory.
    pub name: String,
    /// Absolute path.
    pub path: String,
    /// Resolved default branch (origin/HEAD -> main -> master); None until git resolves it.
    pub default_branch: Option<String>,
    /// Current short HEAD SHA; None until git resolves it.
    pub head_short: Option<String>,
    /// Current status.
    pub status: RepoStatus,
    /// Last stored fingerprint digest (from the state dir), if any.
    pub fingerprint: Option<String>,
    /// Human-readable status line (e.g. "could not fast-forward").
    pub message: Option<String>,
    /// Path to the most recent run log for this repo.
    pub last_log_path: Option<String>,
    /// URL of an open intellij.yaml PR, if one exists.
    pub pr_url: Option<String>,
    /// Detected project ecosystem.
    pub ecosystem: Ecosystem,
    /// Whether the row is selected for "index selected".
    pub selected: bool,
}

impl Repo {
    /// Build a freshly-discovered row (status Unknown until fingerprint/git enrich it).
    pub fn discovered(path: &Path, id: String, ecosystem: Ecosystem) -> Repo {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Repo {
            id,
            name,
            path: path.to_string_lossy().into_owned(),
            default_branch: None,
            head_short: None,
            status: RepoStatus::Unknown,
            fingerprint: None,
            message: None,
            last_log_path: None,
            pr_url: None,
            ecosystem,
            selected: false,
        }
    }
}
