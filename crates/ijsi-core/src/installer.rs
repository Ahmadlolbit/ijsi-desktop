//! Dependency detection + installation (M5).
//!
//! Detects the OS package manager and which command-line dependencies are missing, builds a
//! ready-to-run install command per tool, and can run it (streamed). On Linux, system package
//! managers are elevated via `pkexec` (graphical auth) or `sudo`. JetBrains IDEs are NOT installed
//! here: when none is found, the UI opens the JetBrains Toolbox website instead.

use serde::Serialize;

use crate::config::Config;
use crate::error::{CoreError, Result};
use crate::ide;
use crate::proc::{self, ProcResult};

pub const TOOLBOX_URL: &str = "https://www.jetbrains.com/toolbox-app/";

/// Supported OS package managers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageManager {
    Brew,
    Winget,
    Scoop,
    Choco,
    Apt,
    Dnf,
    Pacman,
    Zypper,
    Apk,
    None,
}

impl PackageManager {
    pub fn label(self) -> &'static str {
        match self {
            PackageManager::Brew => "Homebrew",
            PackageManager::Winget => "winget",
            PackageManager::Scoop => "Scoop",
            PackageManager::Choco => "Chocolatey",
            PackageManager::Apt => "apt",
            PackageManager::Dnf => "dnf",
            PackageManager::Pacman => "pacman",
            PackageManager::Zypper => "zypper",
            PackageManager::Apk => "apk",
            PackageManager::None => "none",
        }
    }
}

/// Detect the preferred OS package manager.
pub fn detect_package_manager() -> PackageManager {
    let has = |c: &str| which::which(c).is_ok();
    #[cfg(target_os = "macos")]
    {
        if has("brew") {
            return PackageManager::Brew;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if has("winget") {
            return PackageManager::Winget;
        }
        if has("scoop") {
            return PackageManager::Scoop;
        }
        if has("choco") {
            return PackageManager::Choco;
        }
    }
    #[cfg(target_os = "linux")]
    {
        for (cmd, pm) in [
            ("pacman", PackageManager::Pacman),
            ("apt-get", PackageManager::Apt),
            ("dnf", PackageManager::Dnf),
            ("zypper", PackageManager::Zypper),
            ("apk", PackageManager::Apk),
        ] {
            if has(cmd) {
                return pm;
            }
        }
    }
    // Homebrew also runs on Linux.
    if has("brew") {
        return PackageManager::Brew;
    }
    PackageManager::None
}

struct ToolSpec {
    id: &'static str,
    label: &'static str,
    probes: &'static [&'static str],
    pkg: &'static [(PackageManager, &'static str)],
}

const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        id: "git",
        label: "git",
        probes: &["git"],
        pkg: &[
            (PackageManager::Brew, "git"),
            (PackageManager::Apt, "git"),
            (PackageManager::Dnf, "git"),
            (PackageManager::Pacman, "git"),
            (PackageManager::Zypper, "git"),
            (PackageManager::Apk, "git"),
            (PackageManager::Winget, "Git.Git"),
            (PackageManager::Scoop, "git"),
            (PackageManager::Choco, "git"),
        ],
    },
    ToolSpec {
        id: "gh",
        label: "GitHub CLI (gh)",
        probes: &["gh"],
        pkg: &[
            (PackageManager::Brew, "gh"),
            (PackageManager::Apt, "gh"),
            (PackageManager::Dnf, "gh"),
            (PackageManager::Pacman, "github-cli"),
            (PackageManager::Zypper, "gh"),
            (PackageManager::Apk, "github-cli"),
            (PackageManager::Winget, "GitHub.cli"),
            (PackageManager::Scoop, "gh"),
            (PackageManager::Choco, "gh"),
        ],
    },
    ToolSpec {
        id: "composer",
        label: "Composer (PHP)",
        probes: &["composer"],
        pkg: &[
            (PackageManager::Brew, "composer"),
            (PackageManager::Apt, "composer"),
            (PackageManager::Dnf, "composer"),
            (PackageManager::Pacman, "composer"),
            (PackageManager::Scoop, "composer"),
            (PackageManager::Choco, "composer"),
        ],
    },
    ToolSpec {
        id: "minio-client",
        label: "MinIO client (mc / mcli)",
        probes: &["mc", "mcli"],
        pkg: &[
            (PackageManager::Brew, "minio-mc"),
            (PackageManager::Pacman, "minio-client"),
            (PackageManager::Scoop, "mc"),
        ],
    },
];

fn package_for(spec: &ToolSpec, pm: PackageManager) -> Option<&'static str> {
    spec.pkg.iter().find(|(p, _)| *p == pm).map(|(_, n)| *n)
}

fn find_tool(probes: &[&str]) -> Option<String> {
    probes
        .iter()
        .find_map(|p| which::which(p).ok())
        .map(|p| p.to_string_lossy().into_owned())
}

/// A non-elevated invocation: program + args.
struct Invoke {
    program: String,
    args: Vec<String>,
    needs_elevation: bool,
}

fn pm_install(pm: PackageManager, package: &str) -> Option<Invoke> {
    let mk = |program: &str, args: &[&str], elev: bool| {
        Some(Invoke {
            program: program.to_string(),
            args: args.iter().map(|s| s.to_string()).collect(),
            needs_elevation: elev,
        })
    };
    match pm {
        PackageManager::Brew => mk("brew", &["install", package], false),
        PackageManager::Winget => mk("winget", &["install", "-e", "--id", package], false),
        PackageManager::Scoop => mk("scoop", &["install", package], false),
        PackageManager::Choco => mk("choco", &["install", "-y", package], false),
        PackageManager::Apt => mk("apt-get", &["install", "-y", package], true),
        PackageManager::Dnf => mk("dnf", &["install", "-y", package], true),
        PackageManager::Pacman => mk("pacman", &["-S", "--noconfirm", package], true),
        PackageManager::Zypper => mk("zypper", &["install", "-y", package], true),
        PackageManager::Apk => mk("apk", &["add", package], true),
        PackageManager::None => None,
    }
}

/// Apply elevation on Linux (pkexec, then sudo) and flatten to the actual program + args to run.
fn resolve_invoke(inv: Invoke) -> (String, Vec<String>) {
    if inv.needs_elevation {
        let escalator = if which::which("pkexec").is_ok() {
            Some("pkexec")
        } else if which::which("sudo").is_ok() {
            Some("sudo")
        } else {
            None
        };
        if let Some(esc) = escalator {
            let mut args = vec![inv.program];
            args.extend(inv.args);
            return (esc.to_string(), args);
        }
    }
    (inv.program, inv.args)
}

/// Status of one installable dependency.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInstallStatus {
    pub id: String,
    pub label: String,
    pub found: bool,
    pub path: Option<String>,
    /// Whether this tool can be installed via the detected package manager.
    pub installable: bool,
    /// The exact command that would run (for display/consent), if installable.
    pub command_preview: Option<String>,
}

/// The full installer/onboarding report.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerReport {
    pub package_manager: PackageManager,
    pub package_manager_label: String,
    pub tools: Vec<ToolInstallStatus>,
    pub has_jetbrains_ide: bool,
    pub toolbox_url: String,
}

fn preview(pm: PackageManager, package: &str) -> Option<String> {
    let inv = pm_install(pm, package)?;
    let (program, args) = resolve_invoke(inv);
    Some(format!("{program} {}", args.join(" ")))
}

/// Build the detection report.
pub fn report(config: &Config) -> InstallerReport {
    let pm = detect_package_manager();
    let tools = TOOLS
        .iter()
        .map(|spec| {
            let path = find_tool(spec.probes);
            let package = package_for(spec, pm);
            ToolInstallStatus {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                found: path.is_some(),
                path,
                installable: package.is_some(),
                command_preview: package.and_then(|p| preview(pm, p)),
            }
        })
        .collect();
    InstallerReport {
        package_manager: pm,
        package_manager_label: pm.label().to_string(),
        tools,
        has_jetbrains_ide: !ide::discover(config).is_empty(),
        toolbox_url: TOOLBOX_URL.to_string(),
    }
}

/// Install a tool by id via the detected package manager, streaming output to `sink`.
pub fn install(tool_id: &str, sink: impl FnMut(&str)) -> Result<ProcResult> {
    let spec = TOOLS
        .iter()
        .find(|t| t.id == tool_id)
        .ok_or_else(|| CoreError::Other(format!("unknown tool: {tool_id}")))?;
    let pm = detect_package_manager();
    let package = package_for(spec, pm).ok_or_else(|| {
        CoreError::Other(format!(
            "{} cannot be installed via {} - install it manually",
            spec.label,
            pm.label()
        ))
    })?;
    let inv = pm_install(pm, package)
        .ok_or_else(|| CoreError::Other("no package manager available".to_string()))?;
    let (program, args) = resolve_invoke(inv);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    proc::run_streamed(&program, &arg_refs, None, false, sink)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pm_install_builds_expected_commands() {
        let brew = pm_install(PackageManager::Brew, "git").unwrap();
        assert_eq!(brew.program, "brew");
        assert_eq!(brew.args, vec!["install", "git"]);
        assert!(!brew.needs_elevation);

        let pac = pm_install(PackageManager::Pacman, "git").unwrap();
        assert_eq!(pac.program, "pacman");
        assert_eq!(pac.args, vec!["-S", "--noconfirm", "git"]);
        assert!(pac.needs_elevation);

        let win = pm_install(PackageManager::Winget, "Git.Git").unwrap();
        assert_eq!(win.args, vec!["install", "-e", "--id", "Git.Git"]);

        assert!(pm_install(PackageManager::None, "git").is_none());
    }

    #[test]
    fn package_mapping_present_for_core_tools() {
        let git = TOOLS.iter().find(|t| t.id == "git").unwrap();
        assert_eq!(package_for(git, PackageManager::Pacman), Some("git"));
        assert_eq!(package_for(git, PackageManager::Brew), Some("git"));
        let gh = TOOLS.iter().find(|t| t.id == "gh").unwrap();
        assert_eq!(package_for(gh, PackageManager::Pacman), Some("github-cli"));
        // MinIO client is not packaged everywhere.
        let mc = TOOLS.iter().find(|t| t.id == "minio-client").unwrap();
        assert_eq!(package_for(mc, PackageManager::Apt), None);
        assert_eq!(
            package_for(mc, PackageManager::Pacman),
            Some("minio-client")
        );
    }

    #[test]
    fn elevation_prefixes_escalator_on_linux_pms() {
        // A non-elevated invoke is unchanged.
        let (p, a) = resolve_invoke(Invoke {
            program: "brew".into(),
            args: vec!["install".into(), "git".into()],
            needs_elevation: false,
        });
        assert_eq!(p, "brew");
        assert_eq!(a, vec!["install", "git"]);

        // An elevated one is wrapped (pkexec or sudo, depending on the host).
        let (p, a) = resolve_invoke(Invoke {
            program: "pacman".into(),
            args: vec!["-S".into(), "git".into()],
            needs_elevation: true,
        });
        if which::which("pkexec").is_ok() || which::which("sudo").is_ok() {
            assert!(p == "pkexec" || p == "sudo");
            assert_eq!(a, vec!["pacman", "-S", "git"]);
        } else {
            assert_eq!(p, "pacman");
        }
    }
}
