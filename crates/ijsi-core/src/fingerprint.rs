//! The re-index gate (PARITY 6) - the single most important invariant.
//!
//! The fingerprint is `sha256` of a byte stream reproduced exactly from the oracle so a PHP repo
//! produces the same digest the bash tool would. It deliberately excludes the committed
//! `intellij.yaml` row from the tree listing, so merging the tool's own `intellij.yaml` PRs
//! never changes the fingerprint (no re-index loop). A dependency-lock change, or any other
//! tracked source change, does change it.
//!
//! Exact byte stream (then sha256, lowercase hex):
//! ```text
//! ide=<ide home or "">\n
//! baseurl=<public base url or "">\n
//! [if <ide>/product-info.json exists] <sha256hex>  -\n      (i.e. `sha256sum < product-info.json`)
//! <tree>\n                                                   (ls-tree -r origin/<branch>, intellij.yaml row dropped)
//! [for each existing dependency file, in order] <sha256hex>  -\n
//! ```

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::ecosystem::Ecosystem;
use crate::error::{CoreError, Result};
use crate::{git, scan};

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

/// Reproduce `sha256sum < file`: `"<hex>  -\n"`. Returns None if the file is absent.
fn sha256sum_line(file: &Path) -> Result<Option<String>> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(format!("{}  -\n", sha256_hex(&bytes)))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CoreError::io(file, e)),
    }
}

/// Drop the row whose tab-separated path is exactly `intellij.yaml`, then rejoin without a
/// trailing newline (matching bash command-substitution, which strips trailing newlines).
fn filter_tree(raw: &str) -> String {
    let kept: Vec<&str> = raw
        .lines()
        .filter(|line| match line.split_once('\t') {
            Some((_, path)) => path != "intellij.yaml",
            None => true,
        })
        .collect();
    kept.join("\n")
}

/// Compute the fingerprint of `repo` on `branch`. `ide_home` is the resolved IDE install dir (its
/// `product-info.json` is folded in when present); `ecosystem` selects the dependency files
/// (generalizing the oracle's hardcoded `composer.lock`/`composer.json`).
pub fn compute(
    config: &Config,
    repo: &Path,
    branch: &str,
    ide_home: Option<&Path>,
    ecosystem: Ecosystem,
) -> Result<String> {
    let mut block: Vec<u8> = Vec::new();

    let ide_str = ide_home
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    block.extend_from_slice(format!("ide={ide_str}\n").as_bytes());

    let baseurl = config.public_base_url().unwrap_or_default();
    block.extend_from_slice(format!("baseurl={baseurl}\n").as_bytes());

    if let Some(ide) = ide_home {
        let pinfo = ide.join("product-info.json");
        if pinfo.is_file() {
            if let Some(line) = sha256sum_line(&pinfo)? {
                block.extend_from_slice(line.as_bytes());
            }
        }
    }

    let raw = git::ls_tree(repo, &format!("origin/{branch}"))?;
    block.extend_from_slice(filter_tree(&raw).as_bytes());
    block.push(b'\n');

    for f in ecosystem.dependency_files() {
        let p = repo.join(f);
        if p.is_file() {
            if let Some(line) = sha256sum_line(&p)? {
                block.extend_from_slice(line.as_bytes());
            }
        }
    }

    Ok(sha256_hex(&block))
}

/// Path of the stored fingerprint for a repo id: `<state_dir>/<repo_id>.sha256`.
pub fn state_file(config: &Config, repo_id: &str) -> std::path::PathBuf {
    config.state_dir().join(format!("{repo_id}.sha256"))
}

/// The last stored fingerprint for a repo, if any.
pub fn read_stored(config: &Config, repo_id: &str) -> Option<String> {
    std::fs::read_to_string(state_file(config, repo_id))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Whether `repo` is up to date: a stored fingerprint exists and equals the fresh one.
pub fn is_up_to_date(
    config: &Config,
    repo: &Path,
    branch: &str,
    ide_home: Option<&Path>,
    ecosystem: Ecosystem,
) -> Result<bool> {
    let repo_id = scan::repo_id(repo);
    match read_stored(config, &repo_id) {
        Some(stored) => Ok(stored == compute(config, repo, branch, ide_home, ecosystem)?),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use tempfile::tempdir;

    fn git(repo: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            status.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&status.stderr)
        );
    }

    /// Commit the current tree and point refs/remotes/origin/<branch> at it (simulates a remote).
    fn commit_as_origin(repo: &Path, branch: &str, msg: &str) {
        git(repo, &["add", "-A"]);
        git(
            repo,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", msg],
        );
        git(
            repo,
            &[
                "update-ref",
                &format!("refs/remotes/origin/{branch}"),
                "HEAD",
            ],
        );
    }

    fn init_repo(name: &str) -> (tempfile::TempDir, PathBuf) {
        let d = tempdir().unwrap();
        let repo = d.path().join(name);
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.email", "t@t"]);
        git(&repo, &["config", "user.name", "t"]);
        (d, repo)
    }

    fn cfg() -> Config {
        // Minimal config; no S3 so baseurl is empty.
        let mut c = Config::defaults().unwrap();
        c.s3_endpoint.clear();
        c.public_base_url.clear();
        c
    }

    fn seed_php_repo(repo: &Path) {
        fs::write(repo.join("composer.json"), b"{\"name\":\"x\"}\n").unwrap();
        fs::write(repo.join("composer.lock"), b"{\"packages\":[]}\n").unwrap();
        fs::write(repo.join("src.php"), b"<?php // v1\n").unwrap();
        commit_as_origin(repo, "main", "init");
    }

    #[test]
    fn intellij_yaml_only_change_does_not_change_fingerprint() {
        let (_d, repo) = init_repo("api");
        seed_php_repo(&repo);
        let fp1 = compute(&cfg(), &repo, "main", None, Ecosystem::Php).unwrap();

        // Add intellij.yaml and re-commit to origin/main. It is excluded from the tree, and the
        // working-tree dependency files are unchanged, so the fingerprint must not move.
        fs::write(repo.join("intellij.yaml"), b"sharedIndex:\n  url: x\n").unwrap();
        commit_as_origin(&repo, "main", "add intellij.yaml");
        let fp2 = compute(&cfg(), &repo, "main", None, Ecosystem::Php).unwrap();

        assert_eq!(
            fp1, fp2,
            "intellij.yaml-only change must not change the fingerprint"
        );
    }

    #[test]
    fn composer_lock_change_changes_fingerprint() {
        let (_d, repo) = init_repo("api");
        seed_php_repo(&repo);
        let fp1 = compute(&cfg(), &repo, "main", None, Ecosystem::Php).unwrap();

        // The lock is hashed from the working tree; a new package -> new lock -> new fingerprint.
        fs::write(
            repo.join("composer.lock"),
            b"{\"packages\":[{\"name\":\"new\"}]}\n",
        )
        .unwrap();
        let fp2 = compute(&cfg(), &repo, "main", None, Ecosystem::Php).unwrap();

        assert_ne!(fp1, fp2, "composer.lock change must change the fingerprint");
    }

    #[test]
    fn source_change_changes_fingerprint() {
        let (_d, repo) = init_repo("api");
        seed_php_repo(&repo);
        let fp1 = compute(&cfg(), &repo, "main", None, Ecosystem::Php).unwrap();

        fs::write(repo.join("src.php"), b"<?php // v2 changed\n").unwrap();
        commit_as_origin(&repo, "main", "change source");
        let fp2 = compute(&cfg(), &repo, "main", None, Ecosystem::Php).unwrap();

        assert_ne!(
            fp1, fp2,
            "a tracked source change must change the fingerprint"
        );
    }

    #[test]
    fn stable_and_independent_of_repo_path() {
        // Two repos at different paths with identical content must share a fingerprint (the
        // digest hashes contents/object-ids, never the repo path).
        let (_d1, repo1) = init_repo("api-here");
        seed_php_repo(&repo1);
        let (_d2, repo2) = init_repo("api-elsewhere");
        seed_php_repo(&repo2);

        let fp1a = compute(&cfg(), &repo1, "main", None, Ecosystem::Php).unwrap();
        let fp1b = compute(&cfg(), &repo1, "main", None, Ecosystem::Php).unwrap();
        let fp2 = compute(&cfg(), &repo2, "main", None, Ecosystem::Php).unwrap();

        assert_eq!(fp1a, fp1b, "stable across runs");
        assert_eq!(fp1a, fp2, "independent of the absolute repo path");
    }
}
