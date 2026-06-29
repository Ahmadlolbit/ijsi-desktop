//! External command-line tool detection (part of PARITY 14).
//!
//! The engine orchestrates several CLIs (the shared-indexes tool, per-ecosystem dependency
//! managers, `gh`, the MinIO client). This module locates them on PATH and, crucially, resolves
//! the MinIO client by probing both `mc` and `mcli` (Arch and several distros ship `mcli`).

use serde::Serialize;

use crate::config::Config;

/// Presence of one external tool.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    /// Human label, e.g. "indexer CLI".
    pub name: String,
    /// The command that was looked up.
    pub command: String,
    /// Whether it was found on PATH.
    pub found: bool,
    /// Resolved absolute path, if found.
    pub path: Option<String>,
}

/// Look up a single command, labelling it `name`.
pub fn detect(name: &str, command: &str) -> ToolStatus {
    match which::which(command) {
        Ok(p) => ToolStatus {
            name: name.to_string(),
            command: command.to_string(),
            found: true,
            path: Some(p.to_string_lossy().into_owned()),
        },
        Err(_) => ToolStatus {
            name: name.to_string(),
            command: command.to_string(),
            found: false,
            path: None,
        },
    }
}

/// MinIO client candidates in priority order: the configured value, then `mc`, then `mcli`.
pub fn minio_candidates(config: &Config) -> Vec<String> {
    let mut out = Vec::new();
    for c in [config.mc.as_str(), "mc", "mcli"] {
        if !c.is_empty() && !out.iter().any(|e: &String| e == c) {
            out.push(c.to_string());
        }
    }
    out
}

/// Resolve the MinIO client by probing the candidates. Returns the command name and its path.
pub fn minio_client(config: &Config) -> Option<(String, String)> {
    for cand in minio_candidates(config) {
        if let Ok(p) = which::which(&cand) {
            return Some((cand, p.to_string_lossy().into_owned()));
        }
    }
    None
}

/// Detect the MinIO client as a `ToolStatus`, reporting which candidate was found.
pub fn detect_minio(config: &Config) -> ToolStatus {
    match minio_client(config) {
        Some((cmd, path)) => ToolStatus {
            name: "MinIO client".to_string(),
            command: cmd,
            found: true,
            path: Some(path),
        },
        None => ToolStatus {
            name: "MinIO client".to_string(),
            command: minio_candidates(config).join(" / "),
            found: false,
            path: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minio_candidates_dedup_and_order() {
        let mut c = Config::defaults().unwrap();
        c.mc = "mc".into();
        // configured "mc" should not duplicate the literal "mc"; mcli always trails.
        assert_eq!(minio_candidates(&c), vec!["mc", "mcli"]);

        c.mc = "mcli".into();
        assert_eq!(minio_candidates(&c), vec!["mcli", "mc"]);

        c.mc = "/custom/minio".into();
        assert_eq!(minio_candidates(&c), vec!["/custom/minio", "mc", "mcli"]);
    }

    #[test]
    fn detect_reports_missing() {
        let s = detect("nope", "definitely-not-a-real-command-xyz");
        assert!(!s.found);
        assert!(s.path.is_none());
    }
}
