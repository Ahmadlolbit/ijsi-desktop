//! Fleet status enrichment: turn discovered repos into rows with a real [`RepoStatus`] computed
//! from the fingerprint, without mutating anything. This is what the read-only Repositories page
//! renders, and why rows can show "Up to date" / "Needs index" immediately (PARITY 6, 11).

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::ecosystem::Ecosystem;
use crate::error::Result;
use crate::ide::{self, Ide};
use crate::model::{Repo, RepoStatus};
use crate::{fingerprint, git, last_run, scan};

/// Evaluate one repository against the (already discovered) IDE list. Read-only: it resolves the
/// branch and HEAD, picks the IDE for the repo's ecosystem, reads any stored fingerprint, and
/// compares a freshly computed fingerprint to decide UpToDate vs NeedsIndex. If the fingerprint
/// cannot be computed (e.g. no local `origin/<branch>` ref yet), the status is Unknown with a
/// hint to refresh.
pub fn evaluate(config: &Config, path: &Path, ides: &[Ide]) -> Repo {
    let ecosystem = Ecosystem::detect(path);
    let mut repo = Repo::discovered(path, scan::repo_id(path), ecosystem);

    let branch = git::default_branch(config, path);
    repo.default_branch = Some(branch.clone());
    repo.head_short = git::head_short(path);
    repo.fingerprint = fingerprint::read_stored(config, &repo.id);

    let ide_home: Option<PathBuf> =
        ide::choose(config, ides, ecosystem).map(|i| PathBuf::from(&i.home));
    if ide_home.is_none() {
        repo.message = Some("no JetBrains IDE detected".to_string());
    }

    match fingerprint::is_up_to_date(config, path, &branch, ide_home.as_deref(), ecosystem) {
        Ok(true) => repo.status = RepoStatus::UpToDate,
        Ok(false) => repo.status = RepoStatus::NeedsIndex,
        Err(e) => {
            repo.status = RepoStatus::Unknown;
            repo.message = Some(format!("status unknown (refresh to update): {e}"));
        }
    }

    // Decorate with the persisted last-run outcome so log paths and PR links survive restarts.
    if let Some(last) = last_run::read(config, &repo.id) {
        repo.last_log_path = last.log_path;
        if repo.message.is_none() {
            repo.message = last.message;
        }
    }
    repo
}

/// Discover and evaluate every repository under `repos_dir`. IDEs are discovered once and shared
/// across all rows (avoiding a filesystem walk per repo).
pub fn fleet(config: &Config) -> Result<Vec<Repo>> {
    let ides = ide::discover(config);
    let paths = scan::discover_filtered(config)?;
    Ok(paths.iter().map(|p| evaluate(config, p, &ides)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;
    use tempfile::tempdir;

    fn git_cmd(repo: &Path, args: &[&str]) {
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

    fn make_repo(dir: &Path) -> PathBuf {
        let repo = dir.join("api");
        fs::create_dir_all(&repo).unwrap();
        git_cmd(&repo, &["init", "-q", "-b", "main"]);
        git_cmd(&repo, &["config", "user.email", "t@t"]);
        git_cmd(&repo, &["config", "user.name", "t"]);
        fs::write(repo.join("composer.json"), b"{}\n").unwrap();
        fs::write(repo.join("composer.lock"), b"{}\n").unwrap();
        git_cmd(&repo, &["add", "-A"]);
        git_cmd(
            &repo,
            &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "init"],
        );
        git_cmd(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo
    }

    fn config_with_cache(cache: &Path) -> Config {
        let mut c = Config::defaults().unwrap();
        c.cache_dir = cache.to_string_lossy().into_owned();
        c
    }

    #[test]
    fn needs_index_without_stored_state() {
        let work = tempdir().unwrap();
        let cache = tempdir().unwrap();
        let repo = make_repo(work.path());
        let cfg = config_with_cache(cache.path());

        let r = evaluate(&cfg, &repo, &[]);
        assert_eq!(r.status, RepoStatus::NeedsIndex);
        assert_eq!(r.default_branch.as_deref(), Some("main"));
        assert_eq!(r.ecosystem, Ecosystem::Php);
    }

    #[test]
    fn up_to_date_when_stored_matches() {
        let work = tempdir().unwrap();
        let cache = tempdir().unwrap();
        let repo = make_repo(work.path());
        let cfg = config_with_cache(cache.path());

        // Compute the fingerprint exactly as evaluate() will (no IDE), and store it.
        let fp = fingerprint::compute(&cfg, &repo, "main", None, Ecosystem::Php).unwrap();
        fs::create_dir_all(cfg.state_dir()).unwrap();
        fs::write(fingerprint::state_file(&cfg, &scan::repo_id(&repo)), &fp).unwrap();

        let r = evaluate(&cfg, &repo, &[]);
        assert_eq!(r.status, RepoStatus::UpToDate);
        assert_eq!(r.fingerprint.as_deref(), Some(fp.as_str()));
    }
}
