//! JetBrains IDE detection (PARITY 2), generalized from the oracle's PhpStorm-only
//! `resolve_phpstorm` to every JetBrains IDE across all three desktop OSes.
//!
//! The shared-indexes CLI is pointed at an IDE "home" via `--ij`; any installed IDE home works.
//! Here, an IDE home is the directory that directly contains `product-info.json` (so the
//! fingerprint, which hashes `<home>/product-info.json`, is consistent on every OS). The
//! `--ij` value may need a macOS-specific adjustment at index time; that is handled in M2.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::ecosystem::Ecosystem;

/// A detected JetBrains IDE installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ide {
    /// Directory containing `product-info.json` (passed, possibly adjusted, to `--ij`).
    pub home: String,
    /// Display name, e.g. "PhpStorm".
    pub name: String,
    /// Marketing version, e.g. "2026.1.3".
    pub version: String,
    /// Product code, e.g. "PS", "IU", "PY", "GO".
    pub product_code: String,
    /// Build number, e.g. "261.25134.104".
    pub build: String,
}

#[derive(Deserialize)]
struct ProductInfo {
    name: String,
    version: String,
    #[serde(rename = "productCode")]
    product_code: String,
    #[serde(rename = "buildNumber")]
    build_number: Option<String>,
}

fn parse_ide(home: &Path, product_info: &Path) -> Option<Ide> {
    let text = std::fs::read_to_string(product_info).ok()?;
    let pi: ProductInfo = serde_json::from_str(&text).ok()?;
    Some(Ide {
        home: home.to_string_lossy().into_owned(),
        name: pi.name,
        version: pi.version,
        product_code: pi.product_code,
        build: pi.build_number.unwrap_or_default(),
    })
}

/// Directories where JetBrains IDEs are commonly installed, filtered to those that exist.
fn search_roots(config: &Config) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if !config.toolbox_apps.is_empty() {
        roots.push(PathBuf::from(&config.toolbox_apps));
    }
    if let Some(base) = directories::BaseDirs::new() {
        let home = base.home_dir();
        roots.push(home.join(".local/share/JetBrains"));
        roots.push(home.join("Library/Application Support/JetBrains/Toolbox/apps"));
        roots.push(home.join("Applications"));
    }
    #[cfg(target_os = "linux")]
    {
        roots.push(PathBuf::from("/opt"));
        roots.push(PathBuf::from("/usr/local"));
        roots.push(PathBuf::from("/var/lib/flatpak/app"));
    }
    #[cfg(target_os = "macos")]
    {
        roots.push(PathBuf::from("/Applications"));
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(lad) = std::env::var("LOCALAPPDATA") {
            roots.push(PathBuf::from(&lad).join("JetBrains/Toolbox/apps"));
            roots.push(PathBuf::from(&lad).join("Programs"));
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            roots.push(PathBuf::from(pf).join("JetBrains"));
        }
    }
    roots.retain(|p| p.is_dir());
    roots.sort();
    roots.dedup();
    roots
}

/// Bounded-depth search for `product-info.json`. On finding one in a directory, that directory is
/// not descended further (the IDE home is the deepest we need to go), which keeps the walk cheap.
fn find_product_infos(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    const SKIP: &[&str] = &["plugins", "jbr", "lib", "node_modules", ".git", "Contents"];
    let mut found = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let pinfo = dir.join("product-info.json");
        if pinfo.is_file() {
            found.push(pinfo);
            continue;
        }
        if depth >= max_depth {
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    // Descend into "Contents" (macOS) is handled separately below; otherwise skip
                    // noisy subdirectories to keep the walk fast.
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        if name != "Contents" && SKIP.contains(&name) {
                            continue;
                        }
                    }
                    stack.push((p, depth + 1));
                }
            }
        }
    }
    found
}

/// Parse all IDEs found under the given roots, de-duplicated by home and sorted by name+version.
pub fn discover_in(roots: &[PathBuf]) -> Vec<Ide> {
    let mut ides = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        for pinfo in find_product_infos(root, 7) {
            if let Some(home) = pinfo.parent() {
                if !seen.insert(home.to_path_buf()) {
                    continue;
                }
                if let Some(ide) = parse_ide(home, &pinfo) {
                    ides.push(ide);
                }
            }
        }
    }
    ides.sort_by(|a, b| a.name.cmp(&b.name).then(a.version.cmp(&b.version)));
    ides
}

/// Discover all installed JetBrains IDEs for this configuration.
pub fn discover(config: &Config) -> Vec<Ide> {
    discover_in(&search_roots(config))
}

/// Preferred product codes for an ecosystem, best first.
fn preferred_codes(ecosystem: Ecosystem) -> &'static [&'static str] {
    match ecosystem {
        Ecosystem::Php => &["PS", "IU", "IC"],
        Ecosystem::JavaScript => &["WS", "IU", "IC"],
        Ecosystem::Python => &["PY", "PC", "IU", "IC"],
        Ecosystem::Go => &["GO", "IU", "IC"],
        Ecosystem::Jvm => &["IU", "IC"],
        Ecosystem::Ruby => &["RM", "IU", "IC"],
        Ecosystem::Rust => &["RR", "CL", "IU", "IC"],
        Ecosystem::Unknown => &["IU", "IC"],
    }
}

/// Numeric-aware key for comparing marketing versions, so "2026.10.1" ranks above "2026.2.1"
/// (the oracle used `sort -V`; a plain string compare gets multi-digit components wrong).
fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap_or(0))
        .collect()
}

/// Choose the best IDE for an ecosystem: the newest install of the highest-preference product
/// code present, else the newest available IDE.
pub fn select(ides: &[Ide], ecosystem: Ecosystem) -> Option<&Ide> {
    for code in preferred_codes(ecosystem) {
        let newest = ides
            .iter()
            .filter(|i| i.product_code == *code)
            .max_by_key(|i| version_key(&i.version));
        if let Some(ide) = newest {
            return Some(ide);
        }
    }
    ides.iter().max_by_key(|i| version_key(&i.version))
}

/// The IDE the pipeline must use for a repo. An explicit `ide` path in config wins (PARITY 2,
/// "explicit path wins"); otherwise pick from the already-discovered list by ecosystem. This is
/// the single selection point shared by the refresh pipeline, the fleet view, and the doctor.
pub fn choose(config: &Config, ides: &[Ide], ecosystem: Ecosystem) -> Option<Ide> {
    if config.ide != "auto" && !config.ide.is_empty() {
        let home = PathBuf::from(&config.ide);
        let pinfo = home.join("product-info.json");
        if pinfo.is_file() {
            if let Some(ide) = parse_ide(&home, &pinfo) {
                return Some(ide);
            }
        }
        // Honour the explicit path even without product-info (index time validates it).
        return Some(Ide {
            home: config.ide.clone(),
            name: "(configured)".into(),
            version: String::new(),
            product_code: String::new(),
            build: String::new(),
        });
    }
    select(ides, ecosystem).cloned()
}

/// Resolve the IDE to use for an ecosystem, discovering installs first.
pub fn resolve_for(config: &Config, ecosystem: Ecosystem) -> Option<Ide> {
    choose(config, &discover(config), ecosystem)
}

/// Resolve a global default IDE (no ecosystem preference).
pub fn resolve(config: &Config) -> Option<Ide> {
    resolve_for(config, Ecosystem::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn write_ide(root: &Path, dir: &str, name: &str, code: &str, version: &str) -> PathBuf {
        let home = root.join(dir);
        fs::create_dir_all(&home).unwrap();
        let pi = format!(
            r#"{{"name":"{name}","version":"{version}","buildNumber":"261.1","productCode":"{code}"}}"#
        );
        fs::write(home.join("product-info.json"), pi).unwrap();
        home
    }

    #[test]
    fn discovers_and_parses_ides() {
        let d = tempdir().unwrap();
        write_ide(d.path(), "phpstorm", "PhpStorm", "PS", "2026.1.3");
        write_ide(d.path(), "goland", "GoLand", "GO", "2026.1.1");

        let ides = discover_in(&[d.path().to_path_buf()]);
        assert_eq!(ides.len(), 2);
        let codes: HashSet<&str> = ides.iter().map(|i| i.product_code.as_str()).collect();
        assert!(codes.contains("PS") && codes.contains("GO"));
        let ps = ides.iter().find(|i| i.product_code == "PS").unwrap();
        assert_eq!(ps.name, "PhpStorm");
        assert_eq!(ps.version, "2026.1.3");
    }

    #[test]
    fn version_key_orders_multi_digit_components_numerically() {
        assert!(version_key("2026.10.1") > version_key("2026.2.1"));
        assert!(version_key("2026.2.3") > version_key("2026.2.1"));
        assert_eq!(version_key("2026.1"), vec![2026, 1]);
    }

    #[test]
    fn select_picks_the_newest_install_of_the_preferred_code() {
        let mk = |version: &str, home: &str| Ide {
            home: home.into(),
            name: "PhpStorm".into(),
            version: version.into(),
            product_code: "PS".into(),
            build: String::new(),
        };
        let ides = vec![mk("2026.2.1", "/ps-old"), mk("2026.2.3", "/ps-new")];
        assert_eq!(select(&ides, Ecosystem::Php).unwrap().home, "/ps-new");
    }

    #[test]
    fn choose_prefers_the_explicit_config_path_over_detection() {
        let d = tempdir().unwrap();
        let home = write_ide(d.path(), "custom", "IntelliJ IDEA", "IU", "2026.1.0");
        let detected = vec![Ide {
            home: "/detected".into(),
            name: "PhpStorm".into(),
            version: "2026.2.3".into(),
            product_code: "PS".into(),
            build: String::new(),
        }];
        let mut config = Config::defaults().unwrap();
        config.ide = home.to_string_lossy().into_owned();
        let ide = choose(&config, &detected, Ecosystem::Php).unwrap();
        assert_eq!(ide.product_code, "IU", "explicit path wins over detection");

        config.ide = "auto".into();
        let ide = choose(&config, &detected, Ecosystem::Php).unwrap();
        assert_eq!(ide.home, "/detected");
    }

    #[test]
    fn select_prefers_ecosystem_then_falls_back_to_newest() {
        let ides = vec![
            Ide {
                home: "/a".into(),
                name: "GoLand".into(),
                version: "2026.1.1".into(),
                product_code: "GO".into(),
                build: String::new(),
            },
            Ide {
                home: "/b".into(),
                name: "PhpStorm".into(),
                version: "2026.1.3".into(),
                product_code: "PS".into(),
                build: String::new(),
            },
        ];
        assert_eq!(select(&ides, Ecosystem::Php).unwrap().product_code, "PS");
        assert_eq!(select(&ides, Ecosystem::Go).unwrap().product_code, "GO");
        // Ruby not installed -> newest available wins (PhpStorm 2026.1.3 > GoLand 2026.1.1).
        assert_eq!(select(&ides, Ecosystem::Ruby).unwrap().product_code, "PS");
    }

    #[test]
    fn explicit_path_wins() {
        let d = tempdir().unwrap();
        let home = write_ide(d.path(), "custom", "IntelliJ IDEA", "IU", "2026.1.0");
        let mut config = Config::defaults().unwrap();
        config.ide = home.to_string_lossy().into_owned();
        let ide = resolve_for(&config, Ecosystem::Php).unwrap();
        assert_eq!(ide.product_code, "IU");
        assert_eq!(ide.home, home.to_string_lossy());
    }

    #[test]
    fn no_ides_yields_none() {
        let d = tempdir().unwrap();
        assert!(discover_in(&[d.path().to_path_buf()]).is_empty());
        assert!(select(&[], Ecosystem::Php).is_none());
    }
}
