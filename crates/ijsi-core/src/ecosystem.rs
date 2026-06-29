//! Project-type (ecosystem) detection (PARITY 4).
//!
//! The oracle was PHP-only (`composer install`). This generalizes to every ecosystem a
//! JetBrains IDE can index. Detection drives two things: the dependency-install step (M2) and
//! the set of lock/manifest files folded into the fingerprint (M1, PARITY 6).

use std::path::Path;

use serde::{Deserialize, Serialize};

/// A recognized project ecosystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ecosystem {
    Php,
    JavaScript,
    Python,
    Go,
    Jvm,
    Ruby,
    Rust,
    Unknown,
}

impl Default for Ecosystem {
    fn default() -> Self {
        Ecosystem::Unknown
    }
}

/// Detection rule: the first ecosystem whose marker file is present wins. Order is fixed so
/// detection is deterministic for repos that carry more than one manifest.
const RULES: &[(Ecosystem, &[&str])] = &[
    (Ecosystem::Php, &["composer.json", "artisan"]),
    (Ecosystem::JavaScript, &["package.json"]),
    (
        Ecosystem::Python,
        &["pyproject.toml", "requirements.txt", "setup.py", "Pipfile"],
    ),
    (Ecosystem::Go, &["go.mod"]),
    (
        Ecosystem::Jvm,
        &[
            "pom.xml",
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ],
    ),
    (Ecosystem::Ruby, &["Gemfile"]),
    (Ecosystem::Rust, &["Cargo.toml"]),
];

impl Ecosystem {
    /// Detect the ecosystem of the project rooted at `repo`.
    pub fn detect(repo: &Path) -> Ecosystem {
        for (eco, markers) in RULES {
            if markers.iter().any(|m| repo.join(m).exists()) {
                return *eco;
            }
        }
        Ecosystem::Unknown
    }

    /// Stable lowercase label.
    pub fn label(&self) -> &'static str {
        match self {
            Ecosystem::Php => "php",
            Ecosystem::JavaScript => "javascript",
            Ecosystem::Python => "python",
            Ecosystem::Go => "go",
            Ecosystem::Jvm => "jvm",
            Ecosystem::Ruby => "ruby",
            Ecosystem::Rust => "rust",
            Ecosystem::Unknown => "unknown",
        }
    }

    /// Candidate dependency lock/manifest files, in fingerprint order (locks before manifests).
    /// The fingerprint folds in whichever of these exist, generalizing the oracle's
    /// `composer.lock` then `composer.json`.
    pub fn dependency_files(&self) -> &'static [&'static str] {
        match self {
            Ecosystem::Php => &["composer.lock", "composer.json"],
            Ecosystem::JavaScript => &[
                "pnpm-lock.yaml",
                "package-lock.json",
                "yarn.lock",
                "bun.lockb",
                "package.json",
            ],
            Ecosystem::Python => &[
                "poetry.lock",
                "Pipfile.lock",
                "requirements.txt",
                "pyproject.toml",
                "setup.py",
                "Pipfile",
            ],
            Ecosystem::Go => &["go.sum", "go.mod"],
            Ecosystem::Jvm => &[
                "gradle.lockfile",
                "pom.xml",
                "build.gradle",
                "build.gradle.kts",
            ],
            Ecosystem::Ruby => &["Gemfile.lock", "Gemfile"],
            Ecosystem::Rust => &["Cargo.lock", "Cargo.toml"],
            Ecosystem::Unknown => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn touch(dir: &Path, name: &str) {
        fs::write(dir.join(name), b"x").unwrap();
    }

    #[test]
    fn detects_each_ecosystem() {
        let cases = [
            ("composer.json", Ecosystem::Php),
            ("artisan", Ecosystem::Php),
            ("package.json", Ecosystem::JavaScript),
            ("pyproject.toml", Ecosystem::Python),
            ("requirements.txt", Ecosystem::Python),
            ("go.mod", Ecosystem::Go),
            ("pom.xml", Ecosystem::Jvm),
            ("build.gradle.kts", Ecosystem::Jvm),
            ("Gemfile", Ecosystem::Ruby),
            ("Cargo.toml", Ecosystem::Rust),
        ];
        for (marker, expected) in cases {
            let d = tempdir().unwrap();
            touch(d.path(), marker);
            assert_eq!(Ecosystem::detect(d.path()), expected, "marker {marker}");
        }
    }

    #[test]
    fn unknown_without_manifest() {
        let d = tempdir().unwrap();
        assert_eq!(Ecosystem::detect(d.path()), Ecosystem::Unknown);
    }

    #[test]
    fn detection_is_deterministic_by_priority() {
        // composer.json + package.json -> Php wins (declared first).
        let d = tempdir().unwrap();
        touch(d.path(), "composer.json");
        touch(d.path(), "package.json");
        assert_eq!(Ecosystem::detect(d.path()), Ecosystem::Php);
    }

    #[test]
    fn dependency_files_are_lock_then_manifest() {
        assert_eq!(
            Ecosystem::Php.dependency_files(),
            &["composer.lock", "composer.json"]
        );
        assert_eq!(Ecosystem::Unknown.dependency_files().len(), 0);
    }
}
