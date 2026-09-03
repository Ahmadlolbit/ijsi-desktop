//! Configuration (PARITY 1).
//!
//! Effective value = defaults < config file < `IJSI_*` environment override, exactly like the
//! bash oracle. Defaults mirror the bash keys (and the same `CACHE_DIR`/`REPOS_DIR` locations)
//! so the native app and the bash tool can coexist and share state on one machine.
//!
//! The native app stores its own settings as TOML; writing the bash-format shell config for
//! the legacy tool's sake is a later, optional addition.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};

/// How the regenerated `intellij.yaml` reaches version control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum YamlVcs {
    /// Write the file, touch nothing.
    Off,
    /// Write the file and un-exclude it; the user commits it.
    Leave,
    /// Open/refresh the `ijsi/intellij-yaml` pull request (default).
    #[default]
    Pr,
}

impl YamlVcs {
    /// Parse loosely, mirroring the oracle's `pr|*` fallthrough (unknown -> Pr).
    pub fn parse(s: &str) -> YamlVcs {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => YamlVcs::Off,
            "leave" => YamlVcs::Leave,
            _ => YamlVcs::Pr,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            YamlVcs::Off => "off",
            YamlVcs::Leave => "leave",
            YamlVcs::Pr => "pr",
        }
    }
}

/// Fully-resolved configuration. Serialized camelCase for both the TOML file and the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// Folder containing the repositories to manage (one repo per subfolder).
    pub repos_dir: String,
    /// Root of the generated index cache + state (shared with the bash tool by default).
    pub cache_dir: String,
    /// The JetBrains shared-indexes CLI command or path.
    pub cli: String,
    /// The MinIO client command. Defaults to `mc`; detection also probes `mcli`.
    pub mc: String,
    /// The Composer command (PHP ecosystem). Other ecosystems resolve their own tools.
    pub composer: String,
    /// Extra whitespace-separated flags appended to `composer install` (e.g.
    /// `--ignore-platform-reqs` when the host PHP lacks an extension the code only needs at
    /// runtime - indexing does not).
    #[serde(default)]
    pub composer_args: String,
    /// JetBrains Toolbox apps directory used by IDE auto-detection.
    pub toolbox_apps: String,
    /// IDE install dir, or `auto` to detect. Generalizes the oracle's `PHPSTORM_IDE`.
    pub ide: String,
    /// Branch to track per repo. Empty = auto-detect (origin/HEAD, then main/master).
    pub default_branch: String,
    /// How `intellij.yaml` reaches VCS.
    pub intellij_yaml_vcs: YamlVcs,
    /// MinIO/S3 alias name in the client's store.
    pub s3_alias: String,
    /// MinIO/S3 endpoint URL.
    pub s3_endpoint: String,
    /// Target bucket.
    pub s3_bucket: String,
    /// Optional object-key prefix within the bucket.
    pub s3_prefix: String,
    /// Override for the public download base URL (blank = derive from endpoint+bucket+prefix).
    pub public_base_url: String,
    /// Worker threads for a refresh. 0 = auto (`max(1, cpus - 2)`).
    #[serde(default)]
    pub max_jobs: u32,
    /// How many shared-index generations may run at once. They all write into one
    /// `--data-directory`, and the JetBrains tool's concurrency safety there is unverified, so
    /// the default is 1 (serial, matching the oracle). 0 = unlimited.
    #[serde(default = "default_index_concurrency")]
    pub index_concurrency: u32,
    /// Only repo basenames matching one of these patterns (exact, or `*` wildcards) are managed.
    /// Empty = every discovered repo. Lets a mixed projects folder host the fleet safely.
    #[serde(default)]
    pub repos_include: Vec<String>,
    /// Repo basenames matching any of these patterns are never managed. Applied after include.
    #[serde(default)]
    pub repos_exclude: Vec<String>,
    /// Branch the intellij.yaml PR flow force-pushes to. Blank = the default.
    #[serde(default = "default_pr_branch")]
    pub pr_branch: String,
    /// Title (and commit message) of the intellij.yaml PR. Blank = the default. Teams with
    /// title conventions (ticket prefixes) set theirs here.
    #[serde(default = "default_pr_title")]
    pub pr_title: String,
    /// Body of the intellij.yaml PR. `{branch}` expands to `pr_branch`. Blank = the default.
    #[serde(default = "default_pr_body")]
    pub pr_body: String,
}

fn default_pr_branch() -> String {
    "ijsi/intellij-yaml".to_string()
}

fn default_pr_title() -> String {
    "intellij.yaml fix".to_string()
}

fn default_pr_body() -> String {
    "Adds/updates `intellij.yaml` so JetBrains IDEs download the team's prebuilt shared index \
(project sources + dependencies) from the configured bucket instead of indexing the project \
from scratch.\n\nGenerated automatically by ijsi. This PR changes only `intellij.yaml`. Safe to \
merge after a glance. The `{branch}` branch is managed by ijsi and force-pushed on each update \
- please do not push your own commits to it."
        .to_string()
}

fn default_index_concurrency() -> u32 {
    1
}

/// A sparse overlay: only `Some` fields override the layer beneath. Used for the config file
/// and the environment layers.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartialConfig {
    pub repos_dir: Option<String>,
    pub cache_dir: Option<String>,
    pub cli: Option<String>,
    pub mc: Option<String>,
    pub composer: Option<String>,
    pub composer_args: Option<String>,
    pub toolbox_apps: Option<String>,
    pub ide: Option<String>,
    pub default_branch: Option<String>,
    pub intellij_yaml_vcs: Option<YamlVcs>,
    pub s3_alias: Option<String>,
    pub s3_endpoint: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_prefix: Option<String>,
    pub public_base_url: Option<String>,
    pub max_jobs: Option<u32>,
    pub index_concurrency: Option<u32>,
    pub repos_include: Option<Vec<String>>,
    pub repos_exclude: Option<Vec<String>>,
    pub pr_branch: Option<String>,
    pub pr_title: Option<String>,
    pub pr_body: Option<String>,
}

fn home_dir() -> Result<PathBuf> {
    directories::BaseDirs::new()
        .map(|b| b.home_dir().to_path_buf())
        .ok_or(CoreError::NoHomeDir)
}

fn join_str(home: &Path, rest: &str) -> String {
    home.join(rest).to_string_lossy().into_owned()
}

/// Strip at most one trailing `/` (bash `${v%/}`).
fn rstrip_slash(s: &str) -> &str {
    s.strip_suffix('/').unwrap_or(s)
}

/// Strip at most one leading `/` (bash `${v#/}`).
fn lstrip_slash(s: &str) -> &str {
    s.strip_prefix('/').unwrap_or(s)
}

impl Config {
    /// Built-in defaults (mirror the bash oracle; HOME-derived where it does).
    pub fn defaults() -> Result<Config> {
        let home = home_dir()?;
        Ok(Config {
            repos_dir: join_str(&home, "Main"),
            cache_dir: join_str(&home, ".cache/ij-shared-indexes"),
            cli: "ij-shared-indexes-tool-cli".into(),
            mc: "mc".into(),
            composer: "composer".into(),
            composer_args: String::new(),
            toolbox_apps: join_str(&home, ".local/share/JetBrains/Toolbox/apps"),
            ide: "auto".into(),
            default_branch: String::new(),
            intellij_yaml_vcs: YamlVcs::Pr,
            s3_alias: "ijsi".into(),
            s3_endpoint: String::new(),
            s3_bucket: String::new(),
            s3_prefix: String::new(),
            public_base_url: String::new(),
            max_jobs: 0,
            index_concurrency: 1,
            repos_include: Vec::new(),
            repos_exclude: Vec::new(),
            pr_branch: default_pr_branch(),
            pr_title: default_pr_title(),
            pr_body: default_pr_body(),
        })
    }

    /// Overlay the `Some` fields of `p` onto self.
    pub fn apply(&mut self, p: &PartialConfig) {
        if let Some(v) = &p.repos_dir {
            self.repos_dir = v.clone();
        }
        if let Some(v) = &p.cache_dir {
            self.cache_dir = v.clone();
        }
        if let Some(v) = &p.cli {
            self.cli = v.clone();
        }
        if let Some(v) = &p.mc {
            self.mc = v.clone();
        }
        if let Some(v) = &p.composer {
            self.composer = v.clone();
        }
        if let Some(v) = &p.composer_args {
            self.composer_args = v.clone();
        }
        if let Some(v) = &p.toolbox_apps {
            self.toolbox_apps = v.clone();
        }
        if let Some(v) = &p.ide {
            self.ide = v.clone();
        }
        if let Some(v) = &p.default_branch {
            self.default_branch = v.clone();
        }
        if let Some(v) = p.intellij_yaml_vcs {
            self.intellij_yaml_vcs = v;
        }
        if let Some(v) = &p.s3_alias {
            self.s3_alias = v.clone();
        }
        if let Some(v) = &p.s3_endpoint {
            self.s3_endpoint = v.clone();
        }
        if let Some(v) = &p.s3_bucket {
            self.s3_bucket = v.clone();
        }
        if let Some(v) = &p.s3_prefix {
            self.s3_prefix = v.clone();
        }
        if let Some(v) = &p.public_base_url {
            self.public_base_url = v.clone();
        }
        if let Some(v) = p.max_jobs {
            self.max_jobs = v;
        }
        if let Some(v) = p.index_concurrency {
            self.index_concurrency = v;
        }
        if let Some(v) = &p.repos_include {
            self.repos_include = v.clone();
        }
        if let Some(v) = &p.repos_exclude {
            self.repos_exclude = v.clone();
        }
        if let Some(v) = &p.pr_branch {
            self.pr_branch = v.clone();
        }
        if let Some(v) = &p.pr_title {
            self.pr_title = v.clone();
        }
        if let Some(v) = &p.pr_body {
            self.pr_body = v.clone();
        }
    }

    /// Resolve the three layers: defaults < file < env.
    pub fn resolve(file: &PartialConfig, env: &PartialConfig) -> Result<Config> {
        let mut c = Config::defaults()?;
        c.apply(file);
        c.apply(env);
        Ok(c)
    }

    /// Load the effective config: defaults, then the TOML file (if any), then `IJSI_*` env.
    pub fn load() -> Result<Config> {
        let path = Config::config_file_path()?;
        let file = read_file_partial(&path)?;
        let env = PartialConfig::from_env();
        Config::resolve(&file, &env)
    }

    /// Load defaults + the TOML file, WITHOUT the `IJSI_*` env layer. This is what a settings
    /// editor must read: editing the effective config would bake session-scoped env overrides
    /// into the file on the next save.
    pub fn load_file_layer() -> Result<Config> {
        let path = Config::config_file_path()?;
        let file = read_file_partial(&path)?;
        let mut c = Config::defaults()?;
        c.apply(&file);
        Ok(c)
    }

    /// Persist this config to the TOML file (creating parent dirs as needed).
    pub fn save(&self) -> Result<()> {
        let path = Config::config_file_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
        }
        let body = toml::to_string_pretty(self)?;
        std::fs::write(&path, body).map_err(|e| CoreError::io(&path, e))?;
        Ok(())
    }

    /// Where the native app's TOML config lives. `IJSI_DESKTOP_CONFIG` overrides it (handy for
    /// tests and portable installs).
    pub fn config_file_path() -> Result<PathBuf> {
        if let Some(p) = std::env::var_os("IJSI_DESKTOP_CONFIG") {
            return Ok(PathBuf::from(p));
        }
        let dirs = directories::ProjectDirs::from("com", "ahmadlolbit", "ijsi-desktop")
            .ok_or(CoreError::NoHomeDir)?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    // --- derived cache subdirectories (mirror the oracle's layout) ---
    pub fn data_dir(&self) -> PathBuf {
        Path::new(&self.cache_dir).join("tool-data")
    }
    pub fn state_dir(&self) -> PathBuf {
        Path::new(&self.cache_dir).join("state")
    }
    pub fn log_dir(&self) -> PathBuf {
        Path::new(&self.cache_dir).join("logs")
    }
    pub fn config_artifacts_dir(&self) -> PathBuf {
        Path::new(&self.cache_dir).join("configs")
    }
    pub fn pr_worktrees_dir(&self) -> PathBuf {
        Path::new(&self.cache_dir).join("pr-worktrees")
    }
    /// Directory `mc mirror` uploads from.
    pub fn server_dir(&self) -> PathBuf {
        self.data_dir().join("server")
    }
    /// Marker file: indexes generated locally but not yet uploaded.
    pub fn needs_upload_marker(&self) -> PathBuf {
        self.state_dir().join(".needs_upload")
    }

    /// Public download URL the IDE uses (PARITY 10, `s3_public_base_url`). `None` when there is
    /// no valid base (never emit a host-less `/bucket`).
    pub fn public_base_url(&self) -> Option<String> {
        if !self.public_base_url.is_empty() {
            return Some(rstrip_slash(&self.public_base_url).to_string());
        }
        if self.s3_endpoint.is_empty() {
            return None;
        }
        let mut u = rstrip_slash(&self.s3_endpoint).to_string();
        if !self.s3_bucket.is_empty() {
            u.push('/');
            u.push_str(&self.s3_bucket);
        }
        if !self.s3_prefix.is_empty() {
            u.push('/');
            u.push_str(lstrip_slash(&self.s3_prefix));
        }
        Some(u)
    }

    /// `mc` upload target: `<alias>/<bucket>[/<prefix>]` (PARITY 10, `s3_target`).
    pub fn s3_target(&self) -> String {
        let mut t = format!("{}/{}", self.s3_alias, self.s3_bucket);
        if !self.s3_prefix.is_empty() {
            t.push('/');
            t.push_str(lstrip_slash(&self.s3_prefix));
        }
        t
    }

    /// One-time import of the bash tool's config into the native TOML config.
    ///
    /// Reads the sourced-shell config (at `explicit`, or the oracle's default location), overlays
    /// its keys onto the current file layer, and persists the result. The `IJSI_*` environment
    /// layer is deliberately excluded from what gets saved: env overrides stay session-scoped and
    /// are never baked into the file. Returns the imported config and the bash file it came from.
    pub fn import_bash(explicit: Option<&Path>) -> Result<(Config, PathBuf)> {
        let path = match explicit {
            Some(p) => p.to_path_buf(),
            None => PartialConfig::bash_config_path().ok_or(CoreError::NoHomeDir)?,
        };
        let text = std::fs::read_to_string(&path).map_err(|e| CoreError::io(&path, e))?;
        let bash = PartialConfig::from_bash_str(&text);
        let file = read_file_partial(&Config::config_file_path()?)?;
        let mut c = Config::defaults()?;
        c.apply(&file);
        c.apply(&bash);
        c.save()?;
        Ok((c, path))
    }
}

/// Undo the quoting bash `%q` (used by the oracle's `save_config`) applies to a value: matching
/// single/double quotes, `$'...'` ANSI-C quoting (common escapes), and backslash escapes in bare
/// words. Single-quoted content is literal.
fn unquote_bash(raw: &str) -> String {
    let v = raw.trim();
    let b = v.as_bytes();
    if b.len() >= 2 && b[0] == b'\'' && b[b.len() - 1] == b'\'' {
        return v[1..v.len() - 1].to_string();
    }
    let inner = if b.len() >= 3 && v.starts_with("$'") && v.ends_with('\'') {
        let mut out = String::new();
        let mut chars = v[2..v.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        return out;
    } else if b.len() >= 2 && b[0] == b'"' && b[b.len() - 1] == b'"' {
        &v[1..v.len() - 1]
    } else {
        v
    };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl PartialConfig {
    /// Build the environment layer from `IJSI_*` variables. An empty value counts as unset,
    /// matching bash `${IJSI_X:-...}`.
    pub fn from_env() -> PartialConfig {
        let g = |k: &str| std::env::var(k).ok().filter(|s| !s.is_empty());
        PartialConfig {
            repos_dir: g("IJSI_REPOS_DIR"),
            cache_dir: g("IJSI_CACHE_DIR"),
            cli: g("IJSI_CLI"),
            mc: g("IJSI_MC"),
            composer: g("IJSI_COMPOSER"),
            composer_args: g("IJSI_COMPOSER_ARGS"),
            toolbox_apps: g("IJSI_TOOLBOX_APPS"),
            // Accept the generalized IJSI_IDE, falling back to the oracle's IJSI_PHPSTORM_IDE.
            ide: g("IJSI_IDE").or_else(|| g("IJSI_PHPSTORM_IDE")),
            default_branch: g("IJSI_DEFAULT_BRANCH"),
            intellij_yaml_vcs: g("IJSI_INTELLIJ_YAML_VCS").map(|s| YamlVcs::parse(&s)),
            s3_alias: g("IJSI_S3_ALIAS"),
            s3_endpoint: g("IJSI_S3_ENDPOINT"),
            s3_bucket: g("IJSI_S3_BUCKET"),
            s3_prefix: g("IJSI_S3_PREFIX"),
            public_base_url: g("IJSI_PUBLIC_BASE_URL"),
            max_jobs: g("IJSI_MAX_JOBS").and_then(|s| s.parse().ok()),
            index_concurrency: g("IJSI_INDEX_CONCURRENCY").and_then(|s| s.parse().ok()),
            repos_include: g("IJSI_REPOS_INCLUDE").map(|s| csv_list(&s)),
            repos_exclude: g("IJSI_REPOS_EXCLUDE").map(|s| csv_list(&s)),
            pr_branch: g("IJSI_PR_BRANCH"),
            pr_title: g("IJSI_PR_TITLE"),
            pr_body: g("IJSI_PR_BODY"),
        }
    }

    /// Where the bash oracle keeps its config: `$IJSI_CONFIG`, else
    /// `${XDG_CONFIG_HOME:-~/.config}/ijsi/config` (oracle `CONFIG_FILE`).
    pub fn bash_config_path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("IJSI_CONFIG") {
            return Some(PathBuf::from(p));
        }
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| directories::BaseDirs::new().map(|b| b.home_dir().join(".config")))?;
        Some(base.join("ijsi/config"))
    }

    /// Build a one-key overlay from a `key value` pair, accepting the TOML camelCase names,
    /// snake_case, and the bash tool's UPPER_CASE names (case and separators are ignored).
    /// Returns `None` for an unknown key or an unparsable value.
    pub fn from_key_value(key: &str, value: &str) -> Option<PartialConfig> {
        let norm: String = key
            .chars()
            .filter(|c| *c != '_' && *c != '-')
            .collect::<String>()
            .to_ascii_lowercase();
        let mut p = PartialConfig::default();
        let v = value.to_string();
        match norm.as_str() {
            "reposdir" => p.repos_dir = Some(v),
            "cachedir" => p.cache_dir = Some(v),
            "cli" => p.cli = Some(v),
            "mc" => p.mc = Some(v),
            "composer" => p.composer = Some(v),
            "composerargs" => p.composer_args = Some(v),
            "toolboxapps" => p.toolbox_apps = Some(v),
            "ide" | "phpstormide" => p.ide = Some(v),
            "defaultbranch" => p.default_branch = Some(v),
            "intellijyamlvcs" => p.intellij_yaml_vcs = Some(YamlVcs::parse(&v)),
            "s3alias" => p.s3_alias = Some(v),
            "s3endpoint" => p.s3_endpoint = Some(v),
            "s3bucket" => p.s3_bucket = Some(v),
            "s3prefix" => p.s3_prefix = Some(v),
            "publicbaseurl" => p.public_base_url = Some(v),
            "maxjobs" => p.max_jobs = Some(v.parse().ok()?),
            "indexconcurrency" => p.index_concurrency = Some(v.parse().ok()?),
            "reposinclude" => p.repos_include = Some(csv_list(&v)),
            "reposexclude" => p.repos_exclude = Some(csv_list(&v)),
            "prbranch" => p.pr_branch = Some(v),
            "prtitle" => p.pr_title = Some(v),
            "prbody" => p.pr_body = Some(v),
            _ => return None,
        }
        Some(p)
    }

    /// Parse the bash tool's sourced-shell config (`KEY=value` lines) into a sparse overlay.
    ///
    /// Comments and blank lines are skipped, values are bash-unquoted, and an empty value counts
    /// as unset, matching the oracle's `${VAR:-default}` resolution. `PHPSTORM_IDE` maps onto the
    /// generalized `ide` key; unknown keys are ignored.
    pub fn from_bash_str(s: &str) -> PartialConfig {
        let mut p = PartialConfig::default();
        for line in s.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, raw)) = line.split_once('=') else {
                continue;
            };
            let value = unquote_bash(raw);
            if value.is_empty() {
                continue;
            }
            let slot = match key.trim() {
                "REPOS_DIR" => &mut p.repos_dir,
                "CACHE_DIR" => &mut p.cache_dir,
                "CLI" => &mut p.cli,
                "MC" => &mut p.mc,
                "COMPOSER" => &mut p.composer,
                "TOOLBOX_APPS" => &mut p.toolbox_apps,
                "PHPSTORM_IDE" | "IDE" => &mut p.ide,
                "DEFAULT_BRANCH" => &mut p.default_branch,
                "INTELLIJ_YAML_VCS" => {
                    p.intellij_yaml_vcs = Some(YamlVcs::parse(&value));
                    continue;
                }
                "S3_ALIAS" => &mut p.s3_alias,
                "S3_ENDPOINT" => &mut p.s3_endpoint,
                "S3_BUCKET" => &mut p.s3_bucket,
                "S3_PREFIX" => &mut p.s3_prefix,
                "PUBLIC_BASE_URL" => &mut p.public_base_url,
                _ => continue,
            };
            *slot = Some(value);
        }
        p
    }
}

/// Split a comma-separated env value into trimmed, non-empty entries.
fn csv_list(s: &str) -> Vec<String> {
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn read_file_partial(path: &Path) -> Result<PartialConfig> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(toml::from_str(&s)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PartialConfig::default()),
        Err(e) => Err(CoreError::io(path, e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes tests that mutate process-wide environment variables.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn sample() -> Config {
        Config {
            repos_dir: "/repos".into(),
            cache_dir: "/cache".into(),
            cli: "ij-shared-indexes-tool-cli".into(),
            mc: "mc".into(),
            composer: "composer".into(),
            composer_args: String::new(),
            toolbox_apps: "/tb".into(),
            ide: "auto".into(),
            default_branch: String::new(),
            intellij_yaml_vcs: YamlVcs::Pr,
            s3_alias: "ijsi".into(),
            s3_endpoint: String::new(),
            s3_bucket: String::new(),
            s3_prefix: String::new(),
            public_base_url: String::new(),
            max_jobs: 0,
            index_concurrency: 1,
            repos_include: Vec::new(),
            repos_exclude: Vec::new(),
            pr_branch: default_pr_branch(),
            pr_title: default_pr_title(),
            pr_body: default_pr_body(),
        }
    }

    #[test]
    fn layers_apply_in_precedence_order() {
        let mut c = sample();
        let file = PartialConfig {
            repos_dir: Some("/from-file".into()),
            s3_bucket: Some("file-bucket".into()),
            ..Default::default()
        };
        let env = PartialConfig {
            s3_bucket: Some("env-bucket".into()),
            ..Default::default()
        };
        c.apply(&file);
        assert_eq!(c.repos_dir, "/from-file");
        assert_eq!(c.s3_bucket, "file-bucket");
        c.apply(&env);
        assert_eq!(c.s3_bucket, "env-bucket"); // env overrides file
        assert_eq!(c.repos_dir, "/from-file"); // untouched by env
    }

    #[test]
    fn public_base_url_explicit_wins_and_strips_one_trailing_slash() {
        let mut c = sample();
        c.public_base_url = "https://cdn.example.com/idx/".into();
        assert_eq!(
            c.public_base_url().as_deref(),
            Some("https://cdn.example.com/idx")
        );
    }

    #[test]
    fn public_base_url_derived_from_endpoint_bucket_prefix() {
        let mut c = sample();
        c.s3_endpoint = "https://minio.example.com:9000/".into();
        c.s3_bucket = "indexes".into();
        c.s3_prefix = "/team".into();
        assert_eq!(
            c.public_base_url().as_deref(),
            Some("https://minio.example.com:9000/indexes/team")
        );
    }

    #[test]
    fn public_base_url_none_without_endpoint() {
        assert_eq!(sample().public_base_url(), None);
    }

    #[test]
    fn s3_target_includes_prefix() {
        let mut c = sample();
        c.s3_bucket = "indexes".into();
        c.s3_prefix = "team".into();
        assert_eq!(c.s3_target(), "ijsi/indexes/team");
    }

    #[test]
    fn yaml_vcs_parses_with_pr_fallthrough() {
        assert_eq!(YamlVcs::parse("off"), YamlVcs::Off);
        assert_eq!(YamlVcs::parse("LEAVE"), YamlVcs::Leave);
        assert_eq!(YamlVcs::parse("pr"), YamlVcs::Pr);
        assert_eq!(YamlVcs::parse("nonsense"), YamlVcs::Pr);
    }

    #[test]
    fn toml_roundtrips() {
        let c = sample();
        let s = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn cache_subdirs_match_oracle_layout() {
        let c = sample();
        assert_eq!(c.data_dir(), Path::new("/cache/tool-data"));
        assert_eq!(c.state_dir(), Path::new("/cache/state"));
        assert_eq!(c.server_dir(), Path::new("/cache/tool-data/server"));
    }

    #[test]
    fn load_file_layer_excludes_the_env_overlay() {
        let _guard = ENV_LOCK.lock().unwrap();
        let d = tempfile::tempdir().unwrap();
        let toml_path = d.path().join("config.toml");
        std::fs::write(&toml_path, "s3Bucket = \"from-file\"\n").unwrap();

        std::env::set_var("IJSI_DESKTOP_CONFIG", &toml_path);
        std::env::set_var("IJSI_S3_BUCKET", "from-env");
        let file_layer = Config::load_file_layer().unwrap();
        let effective = Config::load().unwrap();
        std::env::remove_var("IJSI_S3_BUCKET");
        std::env::remove_var("IJSI_DESKTOP_CONFIG");

        assert_eq!(file_layer.s3_bucket, "from-file");
        assert_eq!(effective.s3_bucket, "from-env");
    }

    #[test]
    fn from_key_value_accepts_all_naming_styles() {
        assert_eq!(
            PartialConfig::from_key_value("reposDir", "/x")
                .unwrap()
                .repos_dir
                .as_deref(),
            Some("/x")
        );
        assert_eq!(
            PartialConfig::from_key_value("REPOS_DIR", "/y")
                .unwrap()
                .repos_dir
                .as_deref(),
            Some("/y")
        );
        assert_eq!(
            PartialConfig::from_key_value("max_jobs", "4")
                .unwrap()
                .max_jobs,
            Some(4)
        );
        assert_eq!(
            PartialConfig::from_key_value("reposInclude", "wsc_*, fast_sim_api")
                .unwrap()
                .repos_include,
            Some(vec!["wsc_*".to_string(), "fast_sim_api".to_string()])
        );
        assert_eq!(
            PartialConfig::from_key_value("intellijYamlVcs", "leave")
                .unwrap()
                .intellij_yaml_vcs,
            Some(YamlVcs::Leave)
        );
        assert!(PartialConfig::from_key_value("nonsense", "x").is_none());
        assert!(
            PartialConfig::from_key_value("maxJobs", "not-a-number").is_none(),
            "bad numbers are rejected, not zeroed"
        );
    }

    #[test]
    fn bash_config_parses_oracle_output() {
        let text = "\
# ijsi configuration  -  sourced as bash. IJSI_* env vars override these.
# NOTE: S3 credentials are NOT stored here.

REPOS_DIR=/home/x/Main

CACHE_DIR=/home/x/.cache/ij-shared-indexes
CLI=ij-shared-indexes-tool-cli
MC=mcli
PHPSTORM_IDE=auto
DEFAULT_BRANCH=''
INTELLIJ_YAML_VCS=leave
S3_ALIAS=ijsi
S3_ENDPOINT='http://192.168.1.10:9000'
S3_BUCKET=\"jetbrains-index\"
S3_PREFIX=''
PUBLIC_BASE_URL=''
";
        let p = PartialConfig::from_bash_str(text);
        assert_eq!(p.repos_dir.as_deref(), Some("/home/x/Main"));
        assert_eq!(p.mc.as_deref(), Some("mcli"));
        assert_eq!(p.ide.as_deref(), Some("auto"), "PHPSTORM_IDE maps to ide");
        assert_eq!(p.intellij_yaml_vcs, Some(YamlVcs::Leave));
        assert_eq!(p.s3_endpoint.as_deref(), Some("http://192.168.1.10:9000"));
        assert_eq!(p.s3_bucket.as_deref(), Some("jetbrains-index"));
        assert!(p.default_branch.is_none(), "empty value counts as unset");
        assert!(p.s3_prefix.is_none());
        assert!(p.public_base_url.is_none());
    }

    #[test]
    fn bash_config_unquotes_escaped_and_ansi_values() {
        let text = "\
REPOS_DIR=/home/x/My\\ Repos
TOOLBOX_APPS=$'/home/x/Tool\\'s'
UNKNOWN_KEY=ignored
not a key value line
";
        let p = PartialConfig::from_bash_str(text);
        assert_eq!(p.repos_dir.as_deref(), Some("/home/x/My Repos"));
        assert_eq!(p.toolbox_apps.as_deref(), Some("/home/x/Tool's"));
        assert!(p.cli.is_none());
    }

    #[test]
    fn import_bash_overlays_onto_file_and_saves_without_env() {
        let _guard = ENV_LOCK.lock().unwrap();
        let d = tempfile::tempdir().unwrap();
        let toml_path = d.path().join("config.toml");
        let bash_path = d.path().join("bash-config");
        std::fs::write(
            &toml_path,
            "reposDir = \"/from-toml\"\ns3Bucket = \"old\"\n",
        )
        .unwrap();
        std::fs::write(&bash_path, "S3_BUCKET=new-bucket\nMC=mcli\n").unwrap();

        // Point the native config at the temp file; env layer must not leak into the save.
        std::env::set_var("IJSI_DESKTOP_CONFIG", &toml_path);
        std::env::set_var("IJSI_S3_ALIAS", "env-alias");
        let (c, from) = Config::import_bash(Some(&bash_path)).unwrap();
        std::env::remove_var("IJSI_S3_ALIAS");
        std::env::remove_var("IJSI_DESKTOP_CONFIG");

        assert_eq!(from, bash_path);
        assert_eq!(c.repos_dir, "/from-toml", "existing file values survive");
        assert_eq!(c.s3_bucket, "new-bucket", "bash values win over the file");
        assert_eq!(c.mc, "mcli");
        let saved = std::fs::read_to_string(&toml_path).unwrap();
        assert!(saved.contains("new-bucket"));
        assert!(
            !saved.contains("env-alias"),
            "env overrides must not be baked into the saved file"
        );
    }
}
