//! MinIO / S3 upload (PARITY 10).
//!
//! All actions go through the MinIO client (`mc` or `mcli` - probed by [`crate::tools`]). The S3
//! secret is never written to our config; it lives only in the client's own alias store
//! (`~/.mc/config.json`, mode 0600), matching the oracle. The pure preflight check is reused from
//! [`crate::doctor`].

use std::process::{Command, Stdio};

use serde::Serialize;

use crate::config::Config;
use crate::doctor;
use crate::error::{CoreError, Result};
use crate::proc;
use crate::tools;

/// Live readiness of the MinIO upload path (drives the checklist UI and gates publishing).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readiness {
    pub ready: bool,
    pub problems: Vec<String>,
    /// The resolved client command (mc/mcli), if found.
    pub client: Option<String>,
    pub target: String,
    pub public_base_url: Option<String>,
    /// Whether a previous index is still pending upload.
    pub needs_upload: bool,
}

/// Whether the client's alias is configured: `<client> alias ls <alias>` succeeds.
pub fn alias_configured(client: &str, alias: &str) -> bool {
    Command::new(client)
        .args(["alias", "ls", alias])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Compute the current readiness.
pub fn readiness(config: &Config) -> Readiness {
    let client = tools::minio_client(config).map(|(c, _)| c);
    let found = client.is_some();
    let alias_ok = client
        .as_deref()
        .map(|c| alias_configured(c, &config.s3_alias))
        .unwrap_or(false);
    let problems = doctor::preflight_problems(config, found, alias_ok);
    Readiness {
        ready: problems.is_empty(),
        problems,
        client,
        target: config.s3_target(),
        public_base_url: config.public_base_url(),
        needs_upload: config.needs_upload_marker().exists(),
    }
}

fn require_client(config: &Config) -> Result<String> {
    tools::minio_client(config).map(|(c, _)| c).ok_or_else(|| {
        CoreError::Other(format!(
            "MinIO client not found (tried: {})",
            tools::minio_candidates(config).join(", ")
        ))
    })
}

fn run_ok(client: &str, args: &[&str]) -> bool {
    Command::new(client)
        .args(args)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run(client: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(client)
        .args(args)
        .output()
        .map_err(|e| CoreError::Process {
            cmd: client.to_string(),
            message: e.to_string(),
        })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(CoreError::Other(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

/// `<alias>/<bucket>` reference used by bucket operations.
pub fn bucket_ref(config: &Config) -> String {
    format!("{}/{}", config.s3_alias, config.s3_bucket)
}

/// Run a command feeding `input` on stdin, discarding output; true on exit 0.
fn run_ok_with_stdin(client: &str, args: &[&str], input: &str) -> bool {
    use std::io::Write;

    let child = Command::new(client)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    if let Some(mut sin) = child.stdin.take() {
        let _ = sin.write_all(input.as_bytes());
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

/// Register/update the alias from credentials. The keys are fed on stdin first (the client
/// prompts for missing keys), so they never appear in the process list; the argv forms remain
/// as fallbacks for clients without prompting. The secret is stored by the client, not by us.
pub fn set_alias(config: &Config, endpoint: &str, access: &str, secret: &str) -> Result<()> {
    let client = require_client(config)?;
    if run_ok_with_stdin(
        &client,
        &["alias", "set", &config.s3_alias, endpoint],
        &format!("{access}\n{secret}\n"),
    ) {
        return Ok(());
    }
    if run_ok(
        &client,
        &["alias", "set", &config.s3_alias, endpoint, access, secret],
    ) {
        return Ok(());
    }
    if run_ok(
        &client,
        &[
            "config",
            "host",
            "add",
            &config.s3_alias,
            endpoint,
            access,
            secret,
        ],
    ) {
        return Ok(());
    }
    Err(CoreError::Other(
        "could not register the MinIO alias (check the endpoint and keys)".to_string(),
    ))
}

/// Grant anonymous (public) download on a target (command was renamed over time; try newest first).
pub fn set_public(config: &Config, target: &str) -> Result<()> {
    let client = require_client(config)?;
    if run_ok(&client, &["anonymous", "set", "download", target]) {
        return Ok(());
    }
    if run_ok(&client, &["policy", "set", "download", target]) {
        return Ok(());
    }
    if run_ok(&client, &["policy", "download", target]) {
        return Ok(());
    }
    Err(CoreError::Other(
        "could not grant anonymous download (set the bucket policy manually)".to_string(),
    ))
}

/// Outcome of `setup`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupReport {
    /// True when no prefix is set, so the whole bucket became public/listable.
    pub prefix_warning: bool,
    pub public_base_url: Option<String>,
}

/// Create the bucket if needed and grant public download (PARITY 10, `cmd_s3_setup`).
pub fn setup(config: &Config) -> Result<SetupReport> {
    let client = require_client(config)?;
    if !alias_configured(&client, &config.s3_alias) {
        return Err(CoreError::Other(
            "set credentials first (s3 login)".to_string(),
        ));
    }
    if config.s3_bucket.is_empty() {
        return Err(CoreError::Other("set a bucket name first".to_string()));
    }
    run(&client, &["mb", "--ignore-existing", &bucket_ref(config)])?;
    let target = config.s3_target();
    set_public(config, &target)?;
    Ok(SetupReport {
        prefix_warning: config.s3_prefix.is_empty(),
        public_base_url: config.public_base_url(),
    })
}

/// Test the connection by listing the alias (PARITY 10, `cmd_s3_test`).
pub fn test_connection(config: &Config) -> Result<String> {
    let client = require_client(config)?;
    if !alias_configured(&client, &config.s3_alias) {
        return Err(CoreError::Other(format!(
            "alias '{}' not configured (s3 login)",
            config.s3_alias
        )));
    }
    run(&client, &["ls", &config.s3_alias])
}

/// Upload the generated indexes to the bucket (PARITY 10, `s3_publish`), streaming `mc mirror`
/// output. mirror is incremental: only changed files transfer. On success the `.needs_upload`
/// marker is cleared here - the one place that owns that lifecycle.
pub fn publish(config: &Config, sink: impl FnMut(&str)) -> Result<()> {
    let src = config.server_dir();
    if !src.is_dir() {
        return Err(CoreError::Other(format!(
            "nothing to upload: {} does not exist (run a refresh first)",
            src.display()
        )));
    }
    let r = readiness(config);
    if !r.ready {
        return Err(CoreError::Other(format!(
            "upload not ready: {}",
            r.problems.join("; ")
        )));
    }
    let client = require_client(config)?;
    let target = config.s3_target();
    let src_str = src.to_string_lossy().into_owned();
    let result = proc::run_streamed(
        &client,
        &["mirror", "--overwrite", &src_str, &target],
        None,
        true,
        sink,
    )?;
    if result.success {
        let _ = std::fs::remove_file(config.needs_upload_marker());
        Ok(())
    } else {
        Err(CoreError::Other(
            "upload failed (mirror). Check the connection and bucket policy.".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_ref_combines_alias_and_bucket() {
        let mut c = Config::defaults().unwrap();
        c.s3_alias = "ijsi".into();
        c.s3_bucket = "indexes".into();
        assert_eq!(bucket_ref(&c), "ijsi/indexes");
    }

    #[test]
    #[cfg(unix)]
    fn set_alias_feeds_the_keys_on_stdin() {
        use std::os::unix::fs::PermissionsExt;

        let d = tempfile::tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        let marker = d.path().join("got-stdin");
        let stub = d.path().join("stub-mc");
        std::fs::write(
            &stub,
            format!(
                "#!/bin/sh\ncase \"$1\" in\nalias)\n  read -r a; read -r s\n  [ \"$a\" = AKEY ] && [ \"$s\" = SKEY ] && touch {} && exit 0\n  exit 1;;\nesac\nexit 0\n",
                marker.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        c.mc = stub.to_string_lossy().into_owned();

        set_alias(&c, "http://127.0.0.1:9", "AKEY", "SKEY").unwrap();
        assert!(marker.exists(), "keys must arrive via stdin, not argv");
    }

    #[test]
    #[cfg(unix)]
    fn publish_clears_the_needs_upload_marker_on_success() {
        use std::os::unix::fs::PermissionsExt;

        let d = tempfile::tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        c.cache_dir = d.path().join("cache").to_string_lossy().into_owned();
        c.s3_endpoint = "http://127.0.0.1:9".into();
        c.s3_bucket = "bucket".into();

        let stub = d.path().join("stub-mc");
        std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        c.mc = stub.to_string_lossy().into_owned();

        std::fs::create_dir_all(c.server_dir()).unwrap();
        std::fs::create_dir_all(c.state_dir()).unwrap();
        std::fs::write(c.needs_upload_marker(), b"").unwrap();

        publish(&c, |_| {}).unwrap();
        assert!(
            !c.needs_upload_marker().exists(),
            "publish owns clearing the marker"
        );
    }

    #[test]
    fn readiness_reports_problems_when_unconfigured() {
        // Default config has no bucket/endpoint, so it can never be ready regardless of the client.
        let c = Config::defaults().unwrap();
        let r = readiness(&c);
        assert!(!r.ready);
        assert!(!r.problems.is_empty());
        assert_eq!(r.target, c.s3_target());
    }
}
