//! JetBrains shared-index generation (PARITY 12).
//!
//! Invokes the shared-indexes CLI at low priority, streaming its merged output to a sink (which the
//! pipeline uses to append to the per-repo log and emit progress). The generated `intellij.yaml`
//! block is later extracted from that log.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::Config;
use crate::error::Result;
use crate::proc::{self, ProcResult};

/// A unique per-run log path: `<log_dir>/<repo_id>-<secs>-<nanos>.log`. The nanosecond suffix
/// avoids the same-second collision the oracle guards against with `mktemp`.
pub fn new_log_path(config: &Config, repo_id: &str) -> PathBuf {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    config.log_dir().join(format!(
        "{repo_id}-{}-{:09}.log",
        now.as_secs(),
        now.subsec_nanos()
    ))
}

/// Run the shared-indexes CLI for `repo` against `ide_home`, streaming output to `sink`.
///
/// Mirrors the oracle's invocation:
/// `<cli> indexes --ij <ide> --project <repo> --base-url <url> --data-directory <data>`.
pub fn run_index(
    config: &Config,
    repo: &Path,
    ide_home: &Path,
    cancel: Option<&AtomicBool>,
    sink: impl FnMut(&str),
) -> Result<ProcResult> {
    let base_url = config.public_base_url().unwrap_or_default();
    let data_dir = config.data_dir();

    let ide = ide_home.to_string_lossy().into_owned();
    let project = repo.to_string_lossy().into_owned();
    let data = data_dir.to_string_lossy().into_owned();

    let args = [
        "indexes",
        "--ij",
        &ide,
        "--project",
        &project,
        "--base-url",
        &base_url,
        "--data-directory",
        &data,
    ];

    proc::run_streamed_controlled(&config.cli, &args, None, true, cancel, None, sink)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_path_is_under_log_dir_and_prefixed() {
        let mut c = Config::defaults().unwrap();
        c.cache_dir = "/tmp/ijsi-cache".into();
        let p = new_log_path(&c, "api-abc12345");
        assert!(p.starts_with("/tmp/ijsi-cache/logs"));
        let name = p.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("api-abc12345-"));
        assert!(name.ends_with(".log"));
    }
}
