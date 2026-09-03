//! Per-repo last-run record, persisted next to the fingerprint state so the fleet view can show
//! the previous outcome (message with any PR link, log path) after an app restart instead of
//! only while the refresh session lives.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::model::RepoStatus;

/// What the last refresh left behind for one repo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    pub status: RepoStatus,
    pub message: Option<String>,
    pub log_path: Option<String>,
    /// Unix seconds when the run finished.
    pub at_secs: u64,
}

fn file(config: &Config, repo_id: &str) -> PathBuf {
    config.state_dir().join(format!("{repo_id}.last.json"))
}

/// Record a repo's terminal outcome (best-effort; a failed write only loses the row decoration).
pub fn write(
    config: &Config,
    repo_id: &str,
    status: RepoStatus,
    message: &str,
    log_path: Option<&str>,
) {
    let record = LastRun {
        status,
        message: Some(message.to_string()),
        log_path: log_path.map(String::from),
        at_secs: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default(),
    };
    if let Ok(body) = serde_json::to_string(&record) {
        let _ = std::fs::write(file(config, repo_id), body);
    }
}

/// The stored last-run record for a repo, if any.
pub fn read(config: &Config, repo_id: &str) -> Option<LastRun> {
    let text = std::fs::read_to_string(file(config, repo_id)).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_a_record() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        c.cache_dir = d.path().to_string_lossy().into_owned();
        std::fs::create_dir_all(c.state_dir()).unwrap();

        assert!(read(&c, "repo-x").is_none());
        write(
            &c,
            "repo-x",
            RepoStatus::UpToDate,
            "indexed; opened PR (https://x)",
            Some("/log"),
        );
        let r = read(&c, "repo-x").unwrap();
        assert_eq!(r.status, RepoStatus::UpToDate);
        assert_eq!(r.message.as_deref(), Some("indexed; opened PR (https://x)"));
        assert_eq!(r.log_path.as_deref(), Some("/log"));
        assert!(r.at_secs > 0);
    }
}
