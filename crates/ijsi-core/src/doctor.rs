//! Health / readiness report (PARITY 14) - the data behind the `check`/`doctor` command and the
//! GUI Health panel.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

use crate::config::Config;
use crate::ecosystem::Ecosystem;
use crate::ide::{self, Ide};
use crate::scan;
use crate::tools::{self, ToolStatus};

/// Which IDE the pipeline would use for one ecosystem present in the fleet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeSelection {
    pub ecosystem: String,
    pub ide: Option<String>,
}

/// Aggregate health report.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Doctor {
    /// External tool presence (indexer, dependency managers, gh, MinIO client, low priority).
    pub tools: Vec<ToolStatus>,
    /// Installed JetBrains IDEs.
    pub ides: Vec<Ide>,
    /// The IDE the pipeline would pick per ecosystem found in the fleet - this is where an
    /// unexpected pick (two installs of one IDE, an ignored explicit path) becomes visible.
    pub ide_selection: Vec<IdeSelection>,
    pub repos_dir: String,
    pub repos_dir_exists: bool,
    pub repo_count: usize,
    pub default_branch_mode: String,
    pub intellij_yaml_vcs: String,
    pub minio_ready: bool,
    pub minio_problems: Vec<String>,
    pub public_base_url: Option<String>,
    pub cache_dir: String,
}

/// True if `u` begins with a URL scheme (`^[A-Za-z][A-Za-z0-9+.-]*://`), porting the oracle's
/// preflight scheme check.
pub fn has_scheme(u: &str) -> bool {
    match u.find("://") {
        Some(idx) if idx > 0 => {
            let scheme = &u[..idx];
            let mut chars = scheme.chars();
            chars.next().is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
        }
        _ => false,
    }
}

/// Pure MinIO preflight (PARITY 10, `s3_preflight`): one line per problem; empty = ready.
pub fn preflight_problems(
    config: &Config,
    client_found: bool,
    alias_configured: bool,
) -> Vec<String> {
    let mut problems = Vec::new();
    if !client_found {
        problems.push(format!(
            "MinIO client not found (tried: {})",
            tools::minio_candidates(config).join(", ")
        ));
    } else if !alias_configured {
        problems.push(format!(
            "MinIO alias '{}' not configured (run: s3 login)",
            config.s3_alias
        ));
    }
    if config.s3_bucket.is_empty() {
        problems.push("bucket name not set".to_string());
    }
    match config.public_base_url() {
        Some(u) if has_scheme(&u) => {}
        _ => problems.push(
            "public base URL has no scheme; set S3 endpoint (https://...) or public base URL"
                .to_string(),
        ),
    }
    problems
}

/// Whether the MinIO alias is configured, by running `<client> alias ls <alias>` (read-only).
fn alias_configured(client: &str, alias: &str) -> bool {
    Command::new(client)
        .args(["alias", "ls", alias])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Run the full health report.
pub fn run(config: &Config) -> Doctor {
    let mut tool_list = vec![
        tools::detect("git", "git"),
        tools::detect("indexer CLI", &config.cli),
        tools::detect("composer", &config.composer),
        tools::detect("gh (for PRs)", "gh"),
        tools::detect_minio(config),
    ];
    // Low-priority helpers (best-effort; absent is fine).
    if cfg!(unix) {
        tool_list.push(tools::detect("nice", "nice"));
        tool_list.push(tools::detect("ionice", "ionice"));
    }

    let ides = ide::discover(config);

    let repos_dir = config.repos_dir.clone();
    let repos_dir_exists = Path::new(&repos_dir).is_dir();
    let repo_paths = scan::discover_repo_paths(Path::new(&repos_dir)).unwrap_or_default();
    let repo_count = repo_paths.len();

    let mut ecosystems: Vec<Ecosystem> = repo_paths.iter().map(|p| Ecosystem::detect(p)).collect();
    ecosystems.sort_by_key(|e| e.label());
    ecosystems.dedup();
    let ide_selection = ecosystems
        .into_iter()
        .map(|e| IdeSelection {
            ecosystem: e.label().to_string(),
            ide: ide::choose(config, &ides, e).map(|i| {
                if i.build.is_empty() {
                    format!("{} {} at {}", i.name, i.version, i.home)
                } else {
                    format!("{} {} (build {}) at {}", i.name, i.version, i.build, i.home)
                }
            }),
        })
        .collect();

    let minio = tools::minio_client(config);
    let client_found = minio.is_some();
    let alias_ok = minio
        .as_ref()
        .map(|(cmd, _)| alias_configured(cmd, &config.s3_alias))
        .unwrap_or(false);
    let minio_problems = preflight_problems(config, client_found, alias_ok);

    Doctor {
        tools: tool_list,
        ides,
        ide_selection,
        repos_dir,
        repos_dir_exists,
        repo_count,
        default_branch_mode: if config.default_branch.is_empty() {
            "auto (origin/HEAD)".to_string()
        } else {
            config.default_branch.clone()
        },
        intellij_yaml_vcs: config.intellij_yaml_vcs.as_str().to_string(),
        minio_ready: minio_problems.is_empty(),
        minio_problems,
        public_base_url: config.public_base_url(),
        cache_dir: config.cache_dir.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_detection() {
        assert!(has_scheme("https://minio.example.com:9000"));
        assert!(has_scheme("http://x"));
        assert!(!has_scheme("minio.example.com"));
        assert!(!has_scheme("://nohost"));
        assert!(!has_scheme("/bucket"));
    }

    #[test]
    fn preflight_flags_missing_client_bucket_and_url() {
        let c = Config::defaults().unwrap(); // empty bucket, no endpoint
        let problems = preflight_problems(&c, false, false);
        assert!(problems
            .iter()
            .any(|p| p.contains("MinIO client not found")));
        assert!(problems.iter().any(|p| p.contains("bucket name not set")));
        assert!(problems.iter().any(|p| p.contains("public base URL")));
    }

    #[test]
    fn preflight_clean_when_ready() {
        let mut c = Config::defaults().unwrap();
        c.s3_endpoint = "https://minio.example.com:9000".into();
        c.s3_bucket = "indexes".into();
        let problems = preflight_problems(&c, true, true);
        assert!(problems.is_empty(), "unexpected problems: {problems:?}");
    }

    #[test]
    fn preflight_flags_unconfigured_alias() {
        let mut c = Config::defaults().unwrap();
        c.s3_endpoint = "https://minio.example.com:9000".into();
        c.s3_bucket = "indexes".into();
        let problems = preflight_problems(&c, true, false);
        assert!(problems.iter().any(|p| p.contains("alias")));
    }
}
