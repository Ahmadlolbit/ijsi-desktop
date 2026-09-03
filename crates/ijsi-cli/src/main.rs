//! Headless `ijsi` CLI: a thin front-end over `ijsi-core`.
//!
//! The full surface is available headlessly - refresh (with cancel via Ctrl-C and a --json
//! summary for scripting), s3, logs, maintenance, doctor, and config (show/set/import-bash).
//! Keeping a CLI over the same engine makes the ported behaviour scriptable and testable
//! against the bash oracle.

use ijsi_core::{
    doctor, logs, maintenance, run_refresh, status, upload, Config, PartialConfig, RefreshOptions,
    RepoStatus,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") | Some("--version") | Some("-V") => {
            println!(
                "ijsi {} ({})",
                env!("CARGO_PKG_VERSION"),
                ijsi_core::engine_info()
            );
        }
        Some("list") => cmd_list(),
        Some("logs") => cmd_logs(args.get(1).map(String::as_str)),
        Some("refresh") => cmd_refresh(&args[1..]),
        Some("s3") => cmd_s3(&args[1..]),
        Some("reset-state") => cmd_reset_state(&args[1..]),
        Some("prune-logs") => cmd_prune_logs(args.get(1).map(String::as_str)),
        Some("clear-cache") => cmd_clear_cache(),
        Some("check") | Some("doctor") => cmd_check(),
        Some("config") => cmd_config(&args[1..]),
        Some("help") | Some("--help") | Some("-h") | None => print_usage(),
        Some(other) => {
            eprintln!("ijsi: unknown command: {other}\n");
            print_usage();
            std::process::exit(1);
        }
    }
}

fn load() -> Config {
    match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            std::process::exit(1);
        }
    }
}

fn status_label(s: RepoStatus) -> &'static str {
    use RepoStatus::*;
    match s {
        Unknown => "unknown",
        UpToDate => "up-to-date",
        NeedsIndex => "needs-index",
        Updating => "updating",
        InstallingDeps => "installing",
        Indexing => "indexing",
        Uploading => "uploading",
        PrOpen => "pr-open",
        Skipped => "skipped",
        Failed => "failed",
    }
}

fn cmd_list() {
    let config = load();
    let repos = match status::fleet(&config) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("scan error: {e}");
            std::process::exit(1);
        }
    };
    if repos.is_empty() {
        println!("No repositories found under {}", config.repos_dir);
        return;
    }
    for r in repos {
        let branch = r.default_branch.unwrap_or_default();
        let head = r.head_short.unwrap_or_else(|| "-------".to_string());
        println!(
            "{:<28} {:<16} {:<12} {:<11} {}",
            r.name,
            format!("{branch}@{head}"),
            status_label(r.status),
            r.ecosystem.label(),
            r.path
        );
        if let Some(msg) = r.message {
            println!("    {msg}");
        }
    }
}

fn cmd_refresh(args: &[String]) {
    let mut opts = RefreshOptions::default();
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-f" || a == "--force" {
            opts.force = true;
        } else if a == "--no-upload" {
            opts.no_upload = true;
        } else if a == "--json" {
            json = true;
        } else if a == "--only" {
            i += 1;
            if let Some(v) = args.get(i) {
                opts.only = Some(parse_only(v));
            }
        } else if let Some(v) = a.strip_prefix("--only=") {
            opts.only = Some(parse_only(v));
        } else if a == "-h" || a == "--help" {
            println!("usage: ijsi refresh [--force] [--only a,b,...] [--no-upload] [--json]");
            return;
        } else {
            eprintln!("refresh: unknown argument: {a}");
            std::process::exit(1);
        }
        i += 1;
    }

    let config = load();
    if !json {
        println!("Refreshing repositories under {} ...\n", config.repos_dir);
    }

    // Ctrl-C requests a graceful cancel: running composer/indexer processes are killed and the
    // run winds down (children are spawned in their own process group, so the terminal's SIGINT
    // no longer reaches them directly). A second Ctrl-C hard-exits.
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let cancel = std::sync::Arc::clone(&cancel);
        let _ = ctrlc::set_handler(move || {
            if cancel.swap(true, std::sync::atomic::Ordering::Relaxed) {
                std::process::exit(130);
            }
            eprintln!("\nCancelling... (press Ctrl-C again to hard-exit)");
        });
    }
    let result = run_refresh(&config, &opts, &cancel, |ev| {
        if ev.done && !json {
            println!(
                "  {:<11} {}{}",
                status_label(ev.status),
                short_id(&ev.repo_id),
                ev.message.map(|m| format!("  - {m}")).unwrap_or_default()
            );
        }
    });

    match result {
        Ok(s) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&s).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!(
                    "\nSummary: indexed={} up-to-date={} skipped={} failed={} (of {})",
                    s.indexed, s.up_to_date, s.skipped, s.failed, s.total
                );
            }
            if s.failed > 0 {
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("refresh error: {e}");
            std::process::exit(1);
        }
    }
}

fn cmd_logs(arg: Option<&str>) {
    let keep: usize = arg.and_then(|s| s.parse().ok()).unwrap_or(20);
    let config = load();
    let list = logs::list(&config);
    if list.is_empty() {
        println!("No run logs under {}", config.log_dir().display());
        return;
    }
    for l in list.into_iter().take(keep) {
        println!("{:>9}  {}", human_size(l.size), l.path);
    }
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn parse_only(csv: &str) -> Vec<String> {
    csv.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Strip the trailing `-<8 hex>` from a repo id for friendlier display.
fn short_id(repo_id: &str) -> String {
    match repo_id.rsplit_once('-') {
        Some((name, hash)) if hash.len() == 8 && hash.chars().all(|c| c.is_ascii_hexdigit()) => {
            name.to_string()
        }
        _ => repo_id.to_string(),
    }
}

fn cmd_s3(args: &[String]) {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let config = load();
    match sub {
        "status" | "" => {
            let r = upload::readiness(&config);
            println!(
                "MinIO client:      {}",
                r.client.as_deref().unwrap_or("not found")
            );
            println!("Alias:             {}", config.s3_alias);
            println!(
                "Endpoint:          {}",
                if config.s3_endpoint.is_empty() {
                    "<unset>"
                } else {
                    &config.s3_endpoint
                }
            );
            println!(
                "Bucket:            {}",
                if config.s3_bucket.is_empty() {
                    "<unset>"
                } else {
                    &config.s3_bucket
                }
            );
            println!("Upload target:     {}", r.target);
            println!(
                "Public base URL:   {}",
                r.public_base_url.as_deref().unwrap_or("<unset>")
            );
            println!(
                "Readiness:         {}",
                if r.ready { "READY" } else { "NOT READY" }
            );
            for p in &r.problems {
                println!("  - {p}");
            }
            if r.needs_upload {
                println!("Pending upload:    YES (next refresh/sync retries)");
            }
        }
        "test" => match upload::test_connection(&config) {
            Ok(out) => {
                print!("{out}");
                println!("Connection OK.");
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "setup" => match upload::setup(&config) {
            Ok(rep) => {
                if rep.prefix_warning {
                    eprintln!("WARNING: no prefix set - the ENTIRE bucket is publicly downloadable and listable.");
                }
                println!(
                    "Public download enabled. IDEs can fetch indexes from {}",
                    rep.public_base_url.as_deref().unwrap_or("<unset>")
                );
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "login" => cmd_s3_login(config),
        "sync" | "publish" => match upload::publish(&config, |l| println!("{l}")) {
            Ok(()) => {
                println!("Upload complete.");
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "-h" | "--help" => println!("usage: ijsi s3 [status|login|setup|test|sync]"),
        other => {
            eprintln!("s3: unknown subcommand: {other}");
            eprintln!("usage: ijsi s3 [status|login|setup|test|sync]");
            std::process::exit(1);
        }
    }
}

fn cmd_s3_login(mut config: Config) {
    use std::io::Write;
    let mut endpoint = String::new();
    let mut access = String::new();
    print!("S3 endpoint URL (e.g. https://minio.example.com:9000): ");
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut endpoint);
    print!("Access key: ");
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut access);
    let secret = rpassword::prompt_password("Secret key (hidden): ").unwrap_or_default();

    let endpoint = endpoint.trim().to_string();
    let access = access.trim().to_string();
    let secret = secret.trim().to_string();
    if endpoint.is_empty() || access.is_empty() || secret.is_empty() {
        eprintln!("All three fields are required.");
        std::process::exit(1);
    }

    match upload::set_alias(&config, &endpoint, &access, &secret) {
        Ok(()) => {
            config.s3_endpoint = endpoint;
            if let Err(e) = config.save() {
                eprintln!("warning: credentials stored, but could not save config: {e}");
            }
            println!(
                "Saved credentials to the MinIO client alias '{}'.",
                config.s3_alias
            );
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

fn cmd_reset_state(args: &[String]) {
    let config = load();
    match args.first() {
        None => {
            let n = maintenance::reset_all_state(&config).unwrap_or(0);
            println!("State reset ({n} repos). Next refresh re-checks all repos.");
        }
        Some(name) => {
            let paths = ijsi_core::scan::discover_filtered(&config).unwrap_or_default();
            let found = paths.into_iter().find(|p| {
                let base = p
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                base == *name || base.contains(name.as_str())
            });
            match found {
                Some(p) => {
                    let id = ijsi_core::scan::repo_id(&p);
                    let _ = maintenance::reset_repo_state(&config, &id);
                    println!(
                        "State reset for {} (next refresh re-indexes it).",
                        p.display()
                    );
                }
                None => {
                    eprintln!("No matching repo for: {name}");
                    std::process::exit(1);
                }
            }
        }
    }
}

fn cmd_prune_logs(arg: Option<&str>) {
    let keep: usize = match arg {
        Some(s) => match s.parse() {
            Ok(n) => n,
            Err(_) => {
                eprintln!("prune-logs: keep must be a non-negative integer");
                std::process::exit(1);
            }
        },
        None => 100,
    };
    let config = load();
    let removed = maintenance::prune_logs(&config, keep).unwrap_or(0);
    println!("Pruned {removed} old log file(s); kept newest {keep}.");
}

fn cmd_clear_cache() {
    let config = load();
    match maintenance::clear_cache(&config) {
        Ok(()) => println!("Cache cleared: {}", config.cache_dir),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

fn cmd_check() {
    let config = load();
    let d = doctor::run(&config);

    println!("ijsi {}\n", env!("CARGO_PKG_VERSION"));

    println!("Tools:");
    for t in &d.tools {
        let state = match &t.path {
            Some(p) => p.clone(),
            None => format!("not found: {}", t.command),
        };
        println!("  {:<14} {}", format!("{}:", t.name), state);
    }

    println!("\nJetBrains IDEs:");
    if d.ides.is_empty() {
        println!("  none detected (install via the JetBrains Toolbox)");
    } else {
        for ide in &d.ides {
            println!(
                "  {} {} [{}]  {}",
                ide.name, ide.version, ide.product_code, ide.home
            );
        }
    }

    if !d.ide_selection.is_empty() {
        println!("\nIDE selection (per fleet ecosystem):");
        for s in &d.ide_selection {
            println!(
                "  {:<11} -> {}",
                s.ecosystem,
                s.ide.as_deref().unwrap_or("none usable")
            );
        }
    }

    println!("\nRepositories:");
    println!(
        "  folder:           {} ({})",
        d.repos_dir,
        if d.repos_dir_exists {
            "found"
        } else {
            "MISSING"
        }
    );
    println!("  repos discovered: {}", d.repo_count);
    println!("  branch tracked:   {}", d.default_branch_mode);
    println!("  intellij.yaml:    {}", d.intellij_yaml_vcs);

    println!("\nHosting (MinIO):");
    println!(
        "  public base-url:  {}",
        d.public_base_url.as_deref().unwrap_or("<unset>")
    );
    println!(
        "  readiness:        {}",
        if d.minio_ready { "READY" } else { "NOT READY" }
    );
    for p in &d.minio_problems {
        println!("    - {p}");
    }

    println!("\nCache:  {}", d.cache_dir);
}

fn cmd_config(args: &[String]) {
    match args.first().map(String::as_str).unwrap_or("show") {
        "path" => match Config::config_file_path() {
            Ok(p) => println!("{}", p.display()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        },
        "set" => {
            let (Some(key), Some(value)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: ijsi config set <key> <value>");
                std::process::exit(1);
            };
            let Some(overlay) = PartialConfig::from_key_value(key, value) else {
                eprintln!("config: unknown key or invalid value: {key}");
                std::process::exit(1);
            };
            let mut c = match Config::load_file_layer() {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            };
            c.apply(&overlay);
            match c.save() {
                Ok(()) => println!("Set {key}."),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "import-bash" => {
            let explicit = args.get(1).map(std::path::PathBuf::from);
            match Config::import_bash(explicit.as_deref()) {
                Ok((_, from)) => {
                    println!("Imported the bash tool's config from {}", from.display());
                    println!("Review the result with: ijsi config show");
                }
                Err(e) => {
                    eprintln!("import-bash: {e}");
                    std::process::exit(1);
                }
            }
        }
        "show" | "" => {
            let c = load();
            println!(
                "config file:        {}",
                Config::config_file_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            );
            println!("repos_dir:          {}", c.repos_dir);
            println!("cache_dir:          {}", c.cache_dir);
            println!("cli:                {}", c.cli);
            println!("mc:                 {}", c.mc);
            println!("composer:           {}", c.composer);
            println!("toolbox_apps:       {}", c.toolbox_apps);
            println!("ide:                {}", c.ide);
            println!(
                "default_branch:     {}",
                if c.default_branch.is_empty() {
                    "<auto>"
                } else {
                    &c.default_branch
                }
            );
            println!("intellij_yaml_vcs:  {}", c.intellij_yaml_vcs.as_str());
            println!("s3_alias:           {}", c.s3_alias);
            println!(
                "s3_endpoint:        {}",
                if c.s3_endpoint.is_empty() {
                    "<unset>"
                } else {
                    &c.s3_endpoint
                }
            );
            println!(
                "s3_bucket:          {}",
                if c.s3_bucket.is_empty() {
                    "<unset>"
                } else {
                    &c.s3_bucket
                }
            );
            println!(
                "s3_prefix:          {}",
                if c.s3_prefix.is_empty() {
                    "<none>"
                } else {
                    &c.s3_prefix
                }
            );
            println!(
                "public_base_url:    {}",
                c.public_base_url()
                    .unwrap_or_else(|| "<auto/none>".to_string())
            );
        }
        other => {
            eprintln!("config: unknown subcommand: {other}");
            eprintln!("usage: ijsi config [show|path|set <key> <value>|import-bash [file]]");
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    println!(
        "ijsi {} - headless engine CLI for ijsi-desktop\n\n\
         USAGE\n  \
         ijsi list            List discovered repos with computed status\n  \
         ijsi refresh [opts]  Update + index changed repos\n                       \
           --force, -f      re-index everything\n                       \
           --only a,b,...   only repos matching these names\n                       \
           --no-upload      index locally without uploading\n                       \
           --json           print only a machine-readable summary\n  \
         ijsi s3 [sub]        MinIO: status | login | setup | test | sync\n  \
         ijsi reset-state [name]  Forget fingerprints (all, or one repo)\n  \
         ijsi prune-logs [keep]   Delete old logs, keep newest <keep> (default 100)\n  \
         ijsi clear-cache     Remove the whole cache directory\n  \
         ijsi check | doctor  Tools, IDEs, repos, and MinIO readiness\n  \
         ijsi logs [n]        List the newest n run logs (default 20)\n  \
         ijsi config [show|path|set <key> <value>|import-bash [file]]\n                       \
           Show config, its path, set one key, or import the bash tool's config\n  \
         ijsi version         Print version\n  \
         ijsi help            This help",
        env!("CARGO_PKG_VERSION")
    );
}
