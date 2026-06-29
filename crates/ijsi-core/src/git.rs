//! Git operations (PARITY 5). This module holds the read-only subset needed by the fleet view
//! and the fingerprint. Mutating operations (fetch, fast-forward) arrive in M2 with the
//! streaming, low-priority subprocess helper; they keep the oracle's non-destructive contract.

use std::path::Path;
use std::process::Command;

use crate::config::Config;
use crate::error::{CoreError, Result};

/// Run `git -C <repo> <args>`, returning stdout. Errors on a non-zero exit (stderr in the
/// message). stderr is otherwise ignored, matching the oracle's `2>/dev/null`.
pub fn run_git(repo: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| CoreError::Process {
            cmd: "git".into(),
            message: e.to_string(),
        })?;
    if !out.status.success() {
        return Err(CoreError::Git(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The branch treated as "main" for a repo (PARITY 5, `repo_default_branch`).
///
/// `DEFAULT_BRANCH` wins; else `origin/HEAD`; else a present `origin/main` or `origin/master`;
/// else literal `main`. Unlike the oracle this does not run the network `git remote set-head`
/// during a passive scan; that attempt belongs to the refresh path (M2) where we are already
/// online.
pub fn default_branch(config: &Config, repo: &Path) -> String {
    if !config.default_branch.is_empty() {
        return config.default_branch.clone();
    }
    if let Ok(s) = run_git(
        repo,
        &["symbolic-ref", "--short", "-q", "refs/remotes/origin/HEAD"],
    ) {
        let s = s.trim();
        if !s.is_empty() {
            return s.strip_prefix("origin/").unwrap_or(s).to_string();
        }
    }
    if run_git(
        repo,
        &["show-ref", "--verify", "--quiet", "refs/remotes/origin/main"],
    )
    .is_ok()
    {
        return "main".to_string();
    }
    if run_git(
        repo,
        &["show-ref", "--verify", "--quiet", "refs/remotes/origin/master"],
    )
    .is_ok()
    {
        return "master".to_string();
    }
    "main".to_string()
}

/// Current short HEAD SHA, or None if it cannot be resolved.
pub fn head_short(repo: &Path) -> Option<String> {
    run_git(repo, &["rev-parse", "--short", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `git -C <repo> ls-tree -r <refspec>` stdout. Used by the fingerprint; errors propagate so a
/// transient git failure aborts the fingerprint rather than silently dropping state.
pub fn ls_tree(repo: &Path, refspec: &str) -> Result<String> {
    run_git(repo, &["ls-tree", "-r", refspec])
}
