//! Per-ecosystem dependency install (PARITY 4), generalizing the oracle's single `composer
//! install`. Resolves the command to run so `vendor/` (or the ecosystem equivalent) matches the
//! committed lock before indexing. The PHP path reproduces the oracle exactly; the others are
//! sensible baselines that honour the lockfile where one exists.

use std::path::Path;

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
        // Exact parity with the oracle.
        Ecosystem::Php => Some(cmd(
            &config.composer,
            &[
                "install",
                "--no-interaction",
                "--no-progress",
                "--prefer-dist",
            ],
        )),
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
