//! Landing `intellij.yaml` into version control (PARITY 9).
//!
//! The default `pr` mode opens or refreshes a stable `ijsi/intellij-yaml` PR using a throwaway,
//! detached git worktree at `origin/<branch>` so the user's own checkout and branch are never
//! touched. The flow is idempotent: it does nothing when the content already matches, and reuses an
//! open PR. All failures are non-fatal notes (the index is still valid).

use std::path::Path;
use std::process::Command;

use crate::config::{Config, YamlVcs};
use crate::error::{CoreError, Result};
use crate::{git, intellij_yaml};

const PR_BRANCH: &str = "ijsi/intellij-yaml";
const PR_TITLE: &str = "intellij.yaml fix";

/// The PR branch to use: the configured one, or the default when blank.
pub fn branch_name(config: &Config) -> &str {
    let b = config.pr_branch.trim();
    if b.is_empty() {
        PR_BRANCH
    } else {
        b
    }
}

/// The PR title (also the commit message): the configured one, or the default when blank.
pub fn title(config: &Config) -> &str {
    let t = config.pr_title.trim();
    if t.is_empty() {
        PR_TITLE
    } else {
        t
    }
}

/// The PR body with `{branch}` expanded to the effective branch name.
pub fn body(config: &Config) -> String {
    config.pr_body.replace("{branch}", branch_name(config))
}

/// Result of landing `intellij.yaml`.
#[derive(Debug, Clone)]
pub struct PrResult {
    pub message: String,
    pub url: Option<String>,
}

/// Extract the shared-index block from `log_text`, merge it into the repo's existing
/// `intellij.yaml`, and write it back atomically. Returns true if a block was found and written.
pub fn write_merged(repo: &Path, log_text: &str) -> Result<bool> {
    let Some(block) = intellij_yaml::extract(log_text) else {
        return Ok(false);
    };
    let gen = repo.join("intellij.yaml");
    let existing = std::fs::read_to_string(&gen).ok();
    let merged = intellij_yaml::merge(existing.as_deref(), &block);
    let tmp = repo.join(".intellij.yaml.ijsi.tmp");
    std::fs::write(&tmp, &merged).map_err(|e| CoreError::io(&tmp, e))?;
    std::fs::rename(&tmp, &gen).map_err(|e| CoreError::io(&gen, e))?;
    Ok(true)
}

/// Land `intellij.yaml` according to `INTELLIJ_YAML_VCS`.
pub fn handle(
    config: &Config,
    repo: &Path,
    repo_id: &str,
    branch: &str,
) -> Result<Option<PrResult>> {
    match config.intellij_yaml_vcs {
        YamlVcs::Off => Ok(None),
        YamlVcs::Leave => {
            intellij_yaml::unignore(repo)?;
            Ok(None)
        }
        YamlVcs::Pr => {
            intellij_yaml::unignore(repo)?;
            Ok(Some(open_pr(config, repo, repo_id, branch)))
        }
    }
}

/// The committed `intellij.yaml` on `origin/<branch>` (for diff previews and idempotency checks).
pub fn origin_yaml(repo: &Path, branch: &str) -> Option<String> {
    git::run_git(repo, &["show", &format!("origin/{branch}:intellij.yaml")]).ok()
}

/// The generated `intellij.yaml` in the working tree (for diff previews).
pub fn generated_yaml(repo: &Path) -> Option<String> {
    std::fs::read_to_string(repo.join("intellij.yaml")).ok()
}

fn gh(repo: &Path, args: &[&str]) -> Option<std::process::Output> {
    Command::new("gh")
        .current_dir(repo)
        .args(args)
        .output()
        .ok()
}

fn gh_succeeds(repo: &Path, args: &[&str]) -> bool {
    gh(repo, args).map(|o| o.status.success()).unwrap_or(false)
}

fn gh_capture(repo: &Path, args: &[&str]) -> Option<String> {
    let out = gh(repo, args)?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn cleanup_worktree(repo: &Path, wt: &Path) {
    let _ = git::run_git(
        repo,
        &["worktree", "remove", "--force", &wt.to_string_lossy()],
    );
    let _ = std::fs::remove_dir_all(wt);
    let _ = git::run_git(repo, &["worktree", "prune"]);
}

fn note(message: impl Into<String>) -> PrResult {
    PrResult {
        message: message.into(),
        url: None,
    }
}

/// Open or update the `ijsi/intellij-yaml` PR (PARITY 9). Non-fatal: returns a note on any skip.
pub fn open_pr(config: &Config, repo: &Path, repo_id: &str, branch: &str) -> PrResult {
    let pr_branch = branch_name(config);
    let pr_title = title(config);
    let pr_body = body(config);
    let gen = repo.join("intellij.yaml");
    if !gen.is_file() {
        return note("no intellij.yaml to land");
    }
    if which::which("gh").is_err() {
        return note("gh not found - skipping PR (set intellij.yaml mode to 'leave')");
    }
    if !gh_succeeds(repo, &["repo", "view"]) {
        return note("no GitHub remote / gh not authed - skipping PR");
    }

    let new = match std::fs::read_to_string(&gen) {
        Ok(s) => s,
        Err(_) => return note("could not read intellij.yaml"),
    };
    let new_cmp = new.trim_end_matches('\n');

    let cur = origin_yaml(repo, branch).unwrap_or_default();
    if new_cmp == cur.trim_end_matches('\n') {
        return PrResult {
            message: format!("intellij.yaml already current on {branch}"),
            url: gh_capture(
                repo,
                &["pr", "view", pr_branch, "--json", "url", "-q", ".url"],
            ),
        };
    }

    let _ = git::run_git(repo, &["fetch", "origin", pr_branch]);
    let prcur = git::run_git(
        repo,
        &["show", &format!("origin/{pr_branch}:intellij.yaml")],
    )
    .unwrap_or_default();

    if new_cmp != prcur.trim_end_matches('\n') {
        let wt = config.pr_worktrees_dir().join(repo_id);
        let wt_str = wt.to_string_lossy().into_owned();
        let _ = std::fs::remove_dir_all(&wt);
        let _ = git::run_git(repo, &["worktree", "prune"]);
        if git::run_git(
            repo,
            &[
                "worktree",
                "add",
                "-f",
                "--detach",
                &wt_str,
                &format!("origin/{branch}"),
            ],
        )
        .is_err()
        {
            let _ = git::run_git(repo, &["worktree", "prune"]);
            return note("could not prepare PR worktree - skipping");
        }

        if std::fs::copy(&gen, wt.join("intellij.yaml")).is_err() {
            cleanup_worktree(repo, &wt);
            return note("could not stage intellij.yaml - skipping");
        }
        let _ = git::run_git(&wt, &["add", "-f", "intellij.yaml"]);
        if git::run_git(&wt, &["diff", "--cached", "--quiet"]).is_ok() {
            cleanup_worktree(repo, &wt);
            return note(format!("intellij.yaml unchanged vs {branch}"));
        }

        let mut cargs: Vec<&str> = vec!["-c", "commit.gpgsign=false"];
        if git::run_git(&wt, &["config", "user.email"]).is_err() {
            cargs.extend(["-c", "user.name=ijsi", "-c", "user.email=ijsi@localhost"]);
        }
        cargs.extend(["commit", "-q", "-m", pr_title]);
        if git::run_git(&wt, &cargs).is_err() {
            cleanup_worktree(repo, &wt);
            return note("could not create the intellij.yaml commit - skipping");
        }
        if git::run_git(
            &wt,
            &[
                "push",
                "-f",
                "origin",
                &format!("HEAD:refs/heads/{pr_branch}"),
            ],
        )
        .is_err()
        {
            cleanup_worktree(repo, &wt);
            return note(format!(
                "pushed nothing: no push access to {pr_branch} - skipping"
            ));
        }
        cleanup_worktree(repo, &wt);
    }

    // Only an OPEN PR counts as already-open; a merged/closed one must not suppress a new one.
    let state = gh_capture(
        repo,
        &["pr", "view", pr_branch, "--json", "state", "-q", ".state"],
    );
    if state.as_deref() == Some("OPEN") {
        return PrResult {
            message: format!("{pr_title} already open (branch {pr_branch} updated)"),
            url: gh_capture(
                repo,
                &["pr", "view", pr_branch, "--json", "url", "-q", ".url"],
            ),
        };
    }

    match gh_capture(
        repo,
        &[
            "pr", "create", "--base", branch, "--head", pr_branch, "--title", pr_title, "--body",
            &pr_body,
        ],
    ) {
        Some(url) => PrResult {
            message: format!("opened {pr_title} PR"),
            url: Some(url),
        },
        None => note(format!(
            "pushed {pr_branch} but could not open PR (open it manually)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn write_merged_writes_file_when_block_present() {
        let d = tempdir().unwrap();
        let repo = d.path();
        let log = "noise\nsharedIndex:\n  url: https://x/y\nmore noise\n";
        assert!(write_merged(repo, log).unwrap());
        let written = fs::read_to_string(repo.join("intellij.yaml")).unwrap();
        assert!(written.contains("sharedIndex:"));
        assert!(written.contains("url: https://x/y"));
        // The temp file must not linger.
        assert!(!repo.join(".intellij.yaml.ijsi.tmp").exists());
    }

    #[test]
    fn write_merged_preserves_existing_sections() {
        let d = tempdir().unwrap();
        let repo = d.path();
        fs::write(
            repo.join("intellij.yaml"),
            "team:\n  owner: x\nsharedIndex:\n  url: OLD\n",
        )
        .unwrap();
        let log = "sharedIndex:\n  url: NEW\n";
        assert!(write_merged(repo, log).unwrap());
        let written = fs::read_to_string(repo.join("intellij.yaml")).unwrap();
        assert!(written.contains("team:"));
        assert!(written.contains("url: NEW"));
        assert!(!written.contains("url: OLD"));
    }

    #[test]
    fn write_merged_false_without_block() {
        let d = tempdir().unwrap();
        assert!(!write_merged(d.path(), "just logs\nno yaml\n").unwrap());
    }

    #[test]
    fn pr_naming_falls_back_and_renders_the_branch_placeholder() {
        let mut c = Config::defaults().unwrap();
        assert_eq!(branch_name(&c), "ijsi/intellij-yaml");
        assert_eq!(title(&c), "intellij.yaml fix");
        assert!(body(&c).contains("`ijsi/intellij-yaml` branch"));

        c.pr_branch = "chore/shared-index".into();
        c.pr_title = "SW-2587 update intellij.yaml".into();
        c.pr_body = "Managed branch: {branch}.".into();
        assert_eq!(branch_name(&c), "chore/shared-index");
        assert_eq!(title(&c), "SW-2587 update intellij.yaml");
        assert_eq!(body(&c), "Managed branch: chore/shared-index.");

        c.pr_branch = "  ".into();
        assert_eq!(branch_name(&c), "ijsi/intellij-yaml", "blank falls back");
    }

    #[test]
    fn handle_off_does_nothing() {
        let d = tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        c.intellij_yaml_vcs = YamlVcs::Off;
        assert!(handle(&c, d.path(), "id", "main").unwrap().is_none());
    }
}
