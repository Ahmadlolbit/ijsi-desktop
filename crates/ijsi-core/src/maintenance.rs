//! Cache/state maintenance (PARITY 14): forget index state, prune logs, clear the cache.

use std::path::PathBuf;
use std::time::SystemTime;

use crate::config::Config;
use crate::error::{CoreError, Result};
use crate::fingerprint;

/// Create the cache directory skeleton (mirrors the oracle's `ensure_dirs`).
pub fn ensure_dirs(config: &Config) -> Result<()> {
    for dir in [
        config.state_dir(),
        config.log_dir(),
        config.data_dir(),
        config.config_artifacts_dir(),
        config.pr_worktrees_dir(),
    ] {
        std::fs::create_dir_all(&dir).map_err(|e| CoreError::io(&dir, e))?;
    }
    Ok(())
}

/// Forget every repo's stored fingerprint (`*.sha256`), so the next refresh re-checks all repos.
/// Returns how many state files were removed.
pub fn reset_all_state(config: &Config) -> Result<usize> {
    let mut removed = 0;
    if let Ok(rd) = std::fs::read_dir(config.state_dir()) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("sha256")
                && std::fs::remove_file(&p).is_ok()
            {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Forget one repo's stored fingerprint.
pub fn reset_repo_state(config: &Config, repo_id: &str) -> Result<()> {
    let p = fingerprint::state_file(config, repo_id);
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| CoreError::io(&p, e))?;
    }
    Ok(())
}

/// Delete old run logs, keeping the newest `keep`. Returns how many were removed.
pub fn prune_logs(config: &Config, keep: usize) -> Result<usize> {
    let mut files: Vec<(PathBuf, SystemTime)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(config.log_dir()) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("log") {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files.push((p, modified));
        }
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.1)); // newest first
    let mut removed = 0;
    for (p, _) in files.into_iter().skip(keep) {
        if std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Remove the entire cache directory and recreate the skeleton.
pub fn clear_cache(config: &Config) -> Result<()> {
    let _ = std::fs::remove_dir_all(&config.cache_dir);
    ensure_dirs(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn cfg(cache: &std::path::Path) -> Config {
        let mut c = Config::defaults().unwrap();
        c.cache_dir = cache.to_string_lossy().into_owned();
        c
    }

    #[test]
    fn reset_all_state_removes_only_sha256() {
        let d = tempdir().unwrap();
        let c = cfg(d.path());
        ensure_dirs(&c).unwrap();
        fs::write(c.state_dir().join("a.sha256"), b"x").unwrap();
        fs::write(c.state_dir().join("b.sha256"), b"y").unwrap();
        fs::write(c.state_dir().join(".needs_upload"), b"").unwrap();
        assert_eq!(reset_all_state(&c).unwrap(), 2);
        assert!(
            c.state_dir().join(".needs_upload").exists(),
            "marker is preserved"
        );
    }

    #[test]
    fn prune_logs_keeps_newest() {
        let d = tempdir().unwrap();
        let c = cfg(d.path());
        ensure_dirs(&c).unwrap();
        for i in 0..5 {
            fs::write(c.log_dir().join(format!("run-{i}.log")), b"log").unwrap();
        }
        let removed = prune_logs(&c, 2).unwrap();
        assert_eq!(removed, 3);
        let remaining = fs::read_dir(c.log_dir())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .and_then(|s| s.to_str())
                    == Some("log")
            })
            .count();
        assert_eq!(remaining, 2);
    }

    #[test]
    fn clear_cache_removes_and_recreates() {
        let d = tempdir().unwrap();
        let c = cfg(d.path());
        ensure_dirs(&c).unwrap();
        fs::write(c.state_dir().join("a.sha256"), b"x").unwrap();
        clear_cache(&c).unwrap();
        assert!(c.state_dir().is_dir(), "skeleton recreated");
        assert!(!c.state_dir().join("a.sha256").exists(), "old state gone");
    }
}
