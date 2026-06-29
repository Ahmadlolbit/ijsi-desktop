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
        &[
            "show-ref",
            "--verify",
            "--quiet",
            "refs/remotes/origin/main",
        ],
    )
    .is_ok()
    {
        return "main".to_string();
    }
    if run_git(
        repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            "refs/remotes/origin/master",
        ],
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

/// `git fetch --prune origin` (PARITY 5). On failure the caller marks the repo Skipped.
pub fn fetch(repo: &Path) -> Result<()> {
    run_git(repo, &["fetch", "--prune", "origin"]).map(|_| ())
}

/// The branch currently checked out, or empty if detached/unresolvable.
pub fn current_branch(repo: &Path) -> String {
    run_git(repo, &["symbolic-ref", "--short", "-q", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Fast-forward `branch` to `origin/<branch>` non-destructively (PARITY 5, `update_repo`).
///
/// Operates only when the repo is already on its default branch (never switches the user's branch).
/// Discards our own regenerated `intellij.yaml` first so it cannot block the merge, then runs
/// `git merge --ff-only`. Any failure returns an error without mutating further; the user's repo is
/// never force-reset.
pub fn fast_forward(repo: &Path, branch: &str) -> Result<()> {
    let current = current_branch(repo);
    if current != branch {
        let on = if current.is_empty() {
            "a detached HEAD"
        } else {
            current.as_str()
        };
        return Err(CoreError::Git(format!(
            "not on {branch} (on {on}); skipping to avoid switching your branch"
        )));
    }
    // Discard our own regenerated intellij.yaml so it can't block the fast-forward (ignore errors).
    let _ = run_git(repo, &["checkout", "--", "intellij.yaml"]);
    run_git(repo, &["merge", "--ff-only", &format!("origin/{branch}")])
        .map(|_| ())
        .map_err(|_| CoreError::Git("could not fast-forward (dirty or diverged)".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use tempfile::tempdir;

    fn g(repo: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {:?}: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn rev(repo: &Path, what: &str) -> String {
        String::from_utf8_lossy(
            &Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(["rev-parse", what])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string()
    }

    fn init(name: &str) -> (tempfile::TempDir, PathBuf) {
        let d = tempdir().unwrap();
        let repo = d.path().join(name);
        fs::create_dir_all(&repo).unwrap();
        g(&repo, &["init", "-q", "-b", "main"]);
        g(&repo, &["config", "user.email", "t@t"]);
        g(&repo, &["config", "user.name", "t"]);
        fs::write(repo.join("f.txt"), b"1\n").unwrap();
        g(&repo, &["add", "-A"]);
        g(
            &repo,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "c1"],
        );
        g(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        (d, repo)
    }

    #[test]
    fn fast_forward_advances_when_origin_is_ahead() {
        let (_d, repo) = init("api");
        let c1 = rev(&repo, "HEAD");
        // Advance, point origin/main at the new commit, then move local main back to c1.
        fs::write(repo.join("f.txt"), b"2\n").unwrap();
        g(&repo, &["add", "-A"]);
        g(
            &repo,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "c2"],
        );
        let c2 = rev(&repo, "HEAD");
        g(&repo, &["update-ref", "refs/remotes/origin/main", &c2]);
        g(&repo, &["reset", "--hard", "-q", &c1]);

        assert_eq!(rev(&repo, "HEAD"), c1);
        fast_forward(&repo, "main").unwrap();
        assert_eq!(
            rev(&repo, "HEAD"),
            c2,
            "local main fast-forwarded to origin/main"
        );
    }

    #[test]
    fn fast_forward_errors_when_diverged() {
        let (_d, repo) = init("api");
        let c1 = rev(&repo, "HEAD");
        // Local commit on main.
        fs::write(repo.join("f.txt"), b"local\n").unwrap();
        g(&repo, &["add", "-A"]);
        g(
            &repo,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "local"],
        );
        // A different commit for origin/main, built detached so local main keeps its own history.
        g(&repo, &["checkout", "-q", "--detach", &c1]);
        fs::write(repo.join("f.txt"), b"remote\n").unwrap();
        g(&repo, &["add", "-A"]);
        g(
            &repo,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "remote"],
        );
        let remote = rev(&repo, "HEAD");
        g(&repo, &["update-ref", "refs/remotes/origin/main", &remote]);
        g(&repo, &["checkout", "-q", "main"]);

        assert!(
            fast_forward(&repo, "main").is_err(),
            "diverged must not fast-forward"
        );
    }

    #[test]
    fn fast_forward_skips_when_not_on_branch() {
        let (_d, repo) = init("api");
        g(&repo, &["checkout", "-q", "-b", "feature"]);
        let err = fast_forward(&repo, "main").unwrap_err();
        assert!(err.to_string().contains("not on main"));
    }
}
