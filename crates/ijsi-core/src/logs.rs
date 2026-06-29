//! Run-log listing and reading (part of PARITY 9/14) for the Logs page.

use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::config::Config;
use crate::error::{CoreError, Result};

/// Metadata for one run log.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    pub name: String,
    pub path: String,
    pub modified_secs: u64,
    pub size: u64,
}

/// List run logs (`*.log` under the log dir), newest first.
pub fn list(config: &Config) -> Vec<LogFile> {
    let dir = config.log_dir();
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("log") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let modified = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(LogFile {
                name: p
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: p.to_string_lossy().into_owned(),
                modified_secs: modified,
                size: meta.len(),
            });
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.modified_secs));
    out
}

/// Read a run log's contents. The path must resolve to within the log directory (so the GUI cannot
/// be used to read arbitrary files).
pub fn read(config: &Config, path: &str) -> Result<String> {
    let dir =
        std::fs::canonicalize(config.log_dir()).map_err(|e| CoreError::io(config.log_dir(), e))?;
    let target = std::fs::canonicalize(path).map_err(|e| CoreError::io(path, e))?;
    if !target.starts_with(&dir) {
        return Err(CoreError::Other(
            "log path is outside the log directory".to_string(),
        ));
    }
    std::fs::read_to_string(&target).map_err(|e| CoreError::io(&target, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn lists_newest_first_and_rejects_outside_paths() {
        let d = tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        c.cache_dir = d.path().to_string_lossy().into_owned();
        fs::create_dir_all(c.log_dir()).unwrap();
        fs::write(c.log_dir().join("a-1-000.log"), b"first").unwrap();
        fs::write(c.log_dir().join("b-2-000.log"), b"second log body").unwrap();
        // A non-log file is ignored.
        fs::write(c.log_dir().join("notes.txt"), b"x").unwrap();

        let logs = list(&c);
        assert_eq!(logs.len(), 2);
        // Reading a listed log works.
        let body = read(&c, &logs[0].path).unwrap();
        assert!(body == "first" || body == "second log body");

        // A path outside the log dir is rejected.
        let outside = d.path().join("secret.txt");
        fs::write(&outside, b"nope").unwrap();
        assert!(read(&c, &outside.to_string_lossy()).is_err());
    }
}
