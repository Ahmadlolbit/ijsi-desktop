//! Per-ecosystem dependency install (PARITY 4), generalizing the oracle's single `composer
//! install`. Resolves the command to run so `vendor/` (or the ecosystem equivalent) matches the
//! committed lock before indexing. The PHP path reproduces the oracle exactly; the others are
//! sensible baselines that honour the lockfile where one exists.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::ecosystem::Ecosystem;

/// A resolved install command: the program plus its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallCommand {
    pub program: String,
    pub args: Vec<String>,
}

fn cmd(program: &str, args: &[&str]) -> InstallCommand {
    InstallCommand {
        program: program.to_string(),
        args: args.iter().map(|s| s.to_string()).collect(),
    }
}

/// Resolve the dependency-install command for a repo, or `None` when the ecosystem has no install
/// step (or is unknown). `repo` is inspected to choose the right JS package manager by lockfile.
pub fn install_command(
    config: &Config,
    repo: &Path,
    ecosystem: Ecosystem,
) -> Option<InstallCommand> {
    let exists = |name: &str| repo.join(name).exists();
    match ecosystem {
        // Exact parity with the oracle, plus any configured extra flags.
        Ecosystem::Php => {
            let mut c = cmd(
                &config.composer,
                &[
                    "install",
                    "--no-interaction",
                    "--no-progress",
                    "--prefer-dist",
                ],
            );
            c.args
                .extend(config.composer_args.split_whitespace().map(String::from));
            Some(c)
        }
        Ecosystem::JavaScript => {
            if exists("pnpm-lock.yaml") {
                Some(cmd("pnpm", &["install", "--frozen-lockfile"]))
            } else if exists("package-lock.json") {
                Some(cmd("npm", &["ci"]))
            } else if exists("yarn.lock") {
                Some(cmd("yarn", &["install", "--frozen-lockfile"]))
            } else {
                Some(cmd("npm", &["install"]))
            }
        }
        Ecosystem::Python => {
            if exists("poetry.lock") || exists("pyproject.toml") {
                Some(cmd("poetry", &["install"]))
            } else {
                Some(cmd("pip", &["install", "-r", "requirements.txt"]))
            }
        }
        Ecosystem::Go => Some(cmd("go", &["mod", "download"])),
        Ecosystem::Jvm => {
            if exists("pom.xml") {
                Some(cmd("mvn", &["-q", "-DskipTests", "dependency:resolve"]))
            } else {
                Some(cmd("gradle", &["--quiet", "dependencies"]))
            }
        }
        Ecosystem::Ruby => Some(cmd("bundle", &["install"])),
        Ecosystem::Rust => Some(cmd("cargo", &["fetch"])),
        Ecosystem::Unknown => None,
    }
}

/// Where a stored dependency-state hash lives: `<state_dir>/<repo_id>.deps.sha256`.
pub fn state_file(config: &Config, repo_id: &str) -> PathBuf {
    config.state_dir().join(format!("{repo_id}.deps.sha256"))
}

/// The directory an install produces, per ecosystem, when there is a local one to check.
fn artifact_dir(ecosystem: Ecosystem) -> Option<&'static str> {
    match ecosystem {
        Ecosystem::Php => Some("vendor"),
        Ecosystem::JavaScript => Some("node_modules"),
        _ => None,
    }
}

/// Hash of the ecosystem's dependency files (lock then manifest contents), or `None` when none
/// exist. Stored after a successful install so an unchanged lock can skip the next install.
pub fn dependency_state_hash(repo: &Path, ecosystem: Ecosystem) -> Option<String> {
    let mut hasher = Sha256::new();
    let mut any = false;
    for f in ecosystem.dependency_files() {
        if let Ok(bytes) = std::fs::read(repo.join(f)) {
            hasher.update(&bytes);
            any = true;
        }
    }
    any.then(|| hex::encode(hasher.finalize()))
}

/// Whether the last successful install is still valid: the ecosystem has a local artifact dir
/// that exists, and the stored hash equals the current dependency-file hash. Conservative:
/// anything missing means "install again".
pub fn artifacts_fresh(
    repo: &Path,
    ecosystem: Ecosystem,
    state_file: &Path,
    current_hash: Option<&str>,
) -> bool {
    let Some(dir) = artifact_dir(ecosystem) else {
        return false;
    };
    if !repo.join(dir).is_dir() {
        return false;
    }
    let (Some(current), Ok(stored)) = (current_hash, std::fs::read_to_string(state_file)) else {
        return false;
    };
    stored.trim() == current
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn php_matches_oracle() {
        let c = Config::defaults().unwrap();
        let d = tempdir().unwrap();
        let cmd = install_command(&c, d.path(), Ecosystem::Php).unwrap();
        assert_eq!(cmd.program, "composer");
        assert_eq!(
            cmd.args,
            vec![
                "install",
                "--no-interaction",
                "--no-progress",
                "--prefer-dist"
            ]
        );
    }

    #[test]
    fn composer_args_are_appended() {
        let mut c = Config::defaults().unwrap();
        c.composer_args = "--ignore-platform-reqs --no-scripts".into();
        let d = tempdir().unwrap();
        let cmd = install_command(&c, d.path(), Ecosystem::Php).unwrap();
        assert_eq!(
            cmd.args,
            vec![
                "install",
                "--no-interaction",
                "--no-progress",
                "--prefer-dist",
                "--ignore-platform-reqs",
                "--no-scripts"
            ]
        );
    }

    #[test]
    fn artifacts_fresh_requires_dir_and_matching_hash() {
        let d = tempdir().unwrap();
        let repo = d.path();
        fs::write(repo.join("composer.json"), b"{}").unwrap();
        fs::write(repo.join("composer.lock"), b"{\"v\":1}").unwrap();
        let state = d.path().join("deps.sha256");
        let hash = dependency_state_hash(repo, Ecosystem::Php).unwrap();

        assert!(
            !artifacts_fresh(repo, Ecosystem::Php, &state, Some(&hash)),
            "no vendor dir yet"
        );

        fs::create_dir_all(repo.join("vendor")).unwrap();
        assert!(
            !artifacts_fresh(repo, Ecosystem::Php, &state, Some(&hash)),
            "no stored hash yet"
        );

        fs::write(&state, &hash).unwrap();
        assert!(artifacts_fresh(repo, Ecosystem::Php, &state, Some(&hash)));

        fs::write(repo.join("composer.lock"), b"{\"v\":2}").unwrap();
        let changed = dependency_state_hash(repo, Ecosystem::Php).unwrap();
        assert!(
            !artifacts_fresh(repo, Ecosystem::Php, &state, Some(&changed)),
            "a lock change invalidates the stored install"
        );
    }

    #[test]
    fn javascript_picks_manager_by_lockfile() {
        let c = Config::defaults().unwrap();
        let d = tempdir().unwrap();
        fs::write(d.path().join("pnpm-lock.yaml"), b"").unwrap();
        assert_eq!(
            install_command(&c, d.path(), Ecosystem::JavaScript)
                .unwrap()
                .program,
            "pnpm"
        );

        let d2 = tempdir().unwrap();
        fs::write(d2.path().join("package-lock.json"), b"{}").unwrap();
        let npm = install_command(&c, d2.path(), Ecosystem::JavaScript).unwrap();
        assert_eq!(npm.program, "npm");
        assert_eq!(npm.args, vec!["ci"]);
    }

    #[test]
    fn unknown_has_no_install() {
        let c = Config::defaults().unwrap();
        let d = tempdir().unwrap();
        assert!(install_command(&c, d.path(), Ecosystem::Unknown).is_none());
    }
}
