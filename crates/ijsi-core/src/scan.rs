//! Repository discovery (PARITY 3).
//!
//! A candidate is a direct subdirectory of `REPOS_DIR` that is a git working tree and carries a
//! recognized project manifest. This generalizes the oracle's `is_repo` (which required
//! `composer.json` or `artisan`) to every supported ecosystem, while keeping the
//! collision-resistant per-repo id.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::ecosystem::Ecosystem;
use crate::error::{CoreError, Result};
use crate::model::Repo;
use crate::sanitize_id;

/// Collision-resistant id: sanitized basename + `-` + first 8 hex of sha256(absolute real path).
/// Two repos whose names differ only in punctuation never share a state file or PR worktree
/// (oracle: `repo_id_for`).
pub fn repo_id(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let base = abs
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(abs.to_string_lossy().as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("{}-{}", sanitize_id(&base), &digest[..8])
}

/// A directory is a repo iff it has a `.git` directory and a recognized project manifest.
pub fn is_repo(path: &Path) -> bool {
    path.join(".git").is_dir() && Ecosystem::detect(path) != Ecosystem::Unknown
}

/// Every candidate repo directly under `repos_dir`, sorted by name and de-duplicated. A missing
/// `repos_dir` yields an empty list (not an error), matching the oracle.
pub fn discover_repo_paths(repos_dir: &Path) -> Result<Vec<PathBuf>> {
    if !repos_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(repos_dir).map_err(|e| CoreError::io(repos_dir, e))? {
        let entry = entry.map_err(|e| CoreError::io(repos_dir, e))?;
        let p = entry.path();
        if p.is_dir() && is_repo(&p) {
            out.push(p);
        }
    }
    out.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    out.dedup();
    Ok(out)
}

/// One `*`-wildcard pattern match against a repo basename (exact when no `*` present).
fn name_matches(name: &str, pattern: &str) -> bool {
    if !pattern.contains('*') {
        return name == pattern;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            let Some(after) = rest.strip_prefix(part) else {
                return false;
            };
            rest = after;
        } else if i == parts.len() - 1 && !pattern.ends_with('*') {
            return rest.ends_with(part);
        } else {
            let Some(idx) = rest.find(part) else {
                return false;
            };
            rest = &rest[idx + part.len()..];
        }
    }
    true
}

/// Discover repos and apply the configured include/exclude patterns: a non-empty
/// `repos_include` keeps only matching basenames; `repos_exclude` then removes matches. This is
/// the discovery every managing path (scan, fleet, refresh, doctor) must use, so a mixed
/// projects folder never gets uninvited repos indexed.
pub fn discover_filtered(config: &Config) -> Result<Vec<PathBuf>> {
    let mut paths = discover_repo_paths(Path::new(&config.repos_dir))?;
    paths.retain(|p| {
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let included = config.repos_include.is_empty()
            || config
                .repos_include
                .iter()
                .any(|pat| name_matches(&name, pat));
        included
            && !config
                .repos_exclude
                .iter()
                .any(|pat| name_matches(&name, pat))
    });
    Ok(paths)
}

/// Discover repos under the configured `repos_dir` and build their rows (status Unknown; git
/// and fingerprint enrichment happen in later phases).
pub fn scan(config: &Config) -> Result<Vec<Repo>> {
    let paths = discover_filtered(config)?;
    Ok(paths
        .iter()
        .map(|p| {
            let id = repo_id(p);
            let eco = Ecosystem::detect(p);
            Repo::discovered(p, id, eco)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn make_repo(parent: &Path, name: &str, manifest: &str) -> PathBuf {
        let repo = parent.join(name);
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join(manifest), b"{}").unwrap();
        repo
    }

    #[test]
    fn is_repo_requires_git_and_manifest() {
        let d = tempdir().unwrap();
        let ok = make_repo(d.path(), "api", "composer.json");
        assert!(is_repo(&ok));

        let no_manifest = d.path().join("bare");
        fs::create_dir_all(no_manifest.join(".git")).unwrap();
        assert!(!is_repo(&no_manifest));

        let no_git = d.path().join("loose");
        fs::create_dir_all(&no_git).unwrap();
        fs::write(no_git.join("composer.json"), b"{}").unwrap();
        assert!(!is_repo(&no_git));
    }

    #[test]
    fn discover_sorts_and_filters() {
        let d = tempdir().unwrap();
        make_repo(d.path(), "charlie", "package.json");
        make_repo(d.path(), "alpha", "composer.json");
        make_repo(d.path(), "bravo", "go.mod");
        // Non-repos that must be excluded.
        fs::create_dir_all(d.path().join("not-a-repo")).unwrap();
        fs::write(d.path().join("a-file"), b"x").unwrap();

        let paths = discover_repo_paths(d.path()).unwrap();
        let names: Vec<String> = paths
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["alpha", "bravo", "charlie"]);
    }

    #[test]
    fn missing_repos_dir_is_empty_not_error() {
        let d = tempdir().unwrap();
        let missing = d.path().join("does-not-exist");
        assert!(discover_repo_paths(&missing).unwrap().is_empty());
    }

    #[test]
    fn name_matches_supports_exact_and_wildcards() {
        assert!(name_matches("wsc_api", "wsc_api"));
        assert!(!name_matches("wsc_api", "wsc"));
        assert!(name_matches("wsc_api", "wsc_*"));
        assert!(name_matches("fast_sim_api", "*_api"));
        assert!(name_matches("smart_offers_api", "*offers*"));
        assert!(!name_matches("oracle-sync", "wsc_*"));
    }

    #[test]
    fn discover_filtered_applies_include_then_exclude() {
        let d = tempdir().unwrap();
        make_repo(d.path(), "wsc_api", "composer.json");
        make_repo(d.path(), "wsc_otp_api", "composer.json");
        make_repo(d.path(), "oracle-sync", "composer.json");
        let mut c = Config::defaults().unwrap();
        c.repos_dir = d.path().to_string_lossy().into_owned();

        c.repos_include = vec!["wsc_*".to_string()];
        let names: Vec<String> = discover_filtered(&c)
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["wsc_api", "wsc_otp_api"]);

        c.repos_exclude = vec!["*otp*".to_string()];
        let names: Vec<String> = discover_filtered(&c)
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["wsc_api"], "exclude wins after include");
    }

    #[test]
    fn repo_id_is_stable_and_path_sensitive() {
        let d = tempdir().unwrap();
        let a = make_repo(d.path(), "api-billing", "composer.json");
        let b = make_repo(d.path(), "api-orders", "composer.json");

        let id_a1 = repo_id(&a);
        let id_a2 = repo_id(&a);
        assert_eq!(id_a1, id_a2, "same path -> same id");
        assert_ne!(repo_id(&a), repo_id(&b), "different paths -> different ids");
        assert!(id_a1.starts_with("api-billing-"));
        // 8 hex chars of suffix.
        assert_eq!(id_a1.rsplit('-').next().unwrap().len(), 8);
    }

    #[test]
    fn repo_id_sanitizes_punctuation() {
        let d = tempdir().unwrap();
        let dotted = make_repo(d.path(), "api.billing", "composer.json");
        let id = repo_id(&dotted);
        // '.' is allowed; the basename is preserved before the hash suffix.
        assert!(id.starts_with("api.billing-"));
    }
}
