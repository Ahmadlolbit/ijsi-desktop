//! End-to-end pipeline harness (the sandbox test the plan calls the oracle harness).
//!
//! Runs the full `run_refresh` pipeline against sandbox repos with file-based git origins, a
//! fake IDE home, and stub composer / indexer / MinIO binaries - fully hermetic, no PHP or
//! network. Scenarios run sequentially inside one test so the process-global refresh gate is
//! never contended.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use ijsi_core::{run_refresh, Config, RefreshOptions, RefreshSummary};

struct Sandbox {
    root: tempfile::TempDir,
    config: Config,
}

fn sh(script: &str, path: &Path) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

impl Sandbox {
    fn new() -> Sandbox {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        for dir in ["repos", "cache", "bin", "bucket", "origins", "ide"] {
            fs::create_dir_all(r.join(dir)).unwrap();
        }

        fs::write(
            r.join("ide/product-info.json"),
            r#"{"name":"PhpStorm","version":"2026.2.3","buildNumber":"262.1","productCode":"PS"}"#,
        )
        .unwrap();

        // Stub indexer: validates --ij, writes a chunk under the data dir, emits the yaml block.
        sh(
            "#!/bin/sh\n\
             ide=\"\"; project=\"\"; baseurl=\"\"; data=\"\"\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in\n\
                 --ij) ide=\"$2\"; shift 2;;\n\
                 --project) project=\"$2\"; shift 2;;\n\
                 --base-url) baseurl=\"$2\"; shift 2;;\n\
                 --data-directory) data=\"$2\"; shift 2;;\n\
                 *) shift;;\n\
               esac\n\
             done\n\
             [ -f \"$ide/product-info.json\" ] || exit 2\n\
             name=$(basename \"$project\")\n\
             mkdir -p \"$data/server/$name\"\n\
             date +%s%N > \"$data/server/$name/chunk.ijx\"\n\
             echo indexing done\n\
             echo \"sharedIndex:\"\n\
             echo \"  project:\"\n\
             echo \"    - url: $baseurl/$name\"\n\
             echo \"consents:\"\n\
             echo \"  - decision: allowed\"\n\
             echo trailing log line\n",
            &r.join("bin/indexer"),
        );

        // Stub composer: `install` creates vendor/ in the cwd.
        sh(
            "#!/bin/sh\n[ \"$1\" = install ] && mkdir -p vendor && echo composer ok\nexit 0\n",
            &r.join("bin/composer"),
        );

        // Stub MinIO client: alias ls succeeds; mirror copies into the bucket dir.
        let bucket = r.join("bucket");
        sh(
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  alias) exit 0;;\n  mirror) shift; [ \"$1\" = --overwrite ] && shift; cp -r \"$1/.\" \"{}\"/; exit 0;;\nesac\nexit 0\n",
                bucket.display()
            ),
            &r.join("bin/mc"),
        );

        let mut config = Config::defaults().unwrap();
        config.repos_dir = r.join("repos").to_string_lossy().into_owned();
        config.cache_dir = r.join("cache").to_string_lossy().into_owned();
        config.cli = r.join("bin/indexer").to_string_lossy().into_owned();
        config.composer = r.join("bin/composer").to_string_lossy().into_owned();
        config.mc = r.join("bin/mc").to_string_lossy().into_owned();
        // Explicit IDE path: also proves the pipeline honors the configured IDE (PARITY 2).
        config.ide = r.join("ide").to_string_lossy().into_owned();
        config.intellij_yaml_vcs = ijsi_core::YamlVcs::Leave;
        config.s3_endpoint = "http://127.0.0.1:9".into();
        config.s3_bucket = "e2e".into();

        Sandbox { root, config }
    }

    fn add_repo(&self, name: &str) {
        let r = self.root.path();
        let origin = r.join("origins").join(format!("{name}.git"));
        let out = Command::new("git")
            .args(["init", "-q", "--bare", "-b", "main"])
            .arg(&origin)
            .output()
            .unwrap();
        assert!(out.status.success());

        let seed = r.join(format!("seed-{name}"));
        let out = Command::new("git")
            .arg("clone")
            .arg("-q")
            .arg(&origin)
            .arg(&seed)
            .output()
            .unwrap();
        assert!(out.status.success());
        git(&seed, &["checkout", "-q", "-B", "main"]);
        git(&seed, &["config", "user.email", "t@t"]);
        git(&seed, &["config", "user.name", "t"]);
        fs::write(seed.join("composer.json"), b"{}\n").unwrap();
        fs::write(
            seed.join("composer.lock"),
            format!("{{\"seed\":\"{name}\"}}\n"),
        )
        .unwrap();
        fs::write(seed.join("src.php"), format!("<?php // {name} v1\n")).unwrap();
        git(&seed, &["add", "-A"]);
        git(
            &seed,
            &["-c", "commit.gpgsign=false", "commit", "-qm", "init"],
        );
        git(&seed, &["push", "-q", "-u", "origin", "main"]);

        let clone = r.join("repos").join(name);
        let out = Command::new("git")
            .arg("clone")
            .arg("-q")
            .arg(&origin)
            .arg(&clone)
            .output()
            .unwrap();
        assert!(out.status.success());
        git(&clone, &["config", "user.email", "t@t"]);
        git(&clone, &["config", "user.name", "t"]);
    }

    fn seed(&self, name: &str) -> PathBuf {
        self.root.path().join(format!("seed-{name}"))
    }

    fn repo(&self, name: &str) -> PathBuf {
        self.root.path().join("repos").join(name)
    }

    fn refresh(&self, opts: &RefreshOptions) -> RefreshSummary {
        let cancel = AtomicBool::new(false);
        run_refresh(&self.config, opts, &cancel, |_| {}).unwrap()
    }
}

fn push_change(seed: &Path, file: &str, content: &str) {
    let out = Command::new("git")
        .arg("-C")
        .arg(seed)
        .args(["pull", "-q", "origin", "main"])
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::write(seed.join(file), content).unwrap();
    git(seed, &["add", "-A"]);
    git(
        seed,
        &["-c", "commit.gpgsign=false", "commit", "-qm", "change"],
    );
    git(seed, &["push", "-q", "origin", "main"]);
}

#[test]
fn full_pipeline_against_sandbox_fleet() {
    let sb = Sandbox::new();
    sb.add_repo("alpha");
    sb.add_repo("beta");
    let defaults = RefreshOptions::default();

    // 1) First refresh: everything indexes, uploads, and lands intellij.yaml.
    let s = sb.refresh(&defaults);
    assert_eq!((s.indexed, s.failed, s.skipped), (2, 0, 0), "{s:?}");
    let yaml = fs::read_to_string(sb.repo("alpha").join("intellij.yaml")).unwrap();
    assert!(yaml.starts_with("sharedIndex:"), "managed block extracted");
    assert!(
        yaml.contains("http://127.0.0.1:9/e2e/alpha"),
        "references the public base URL"
    );
    assert!(!yaml.contains("trailing log line"), "log noise excluded");
    assert!(sb.repo("alpha").join("vendor").is_dir(), "deps installed");
    assert!(
        sb.root.path().join("bucket/alpha/chunk.ijx").is_file(),
        "chunks mirrored to the bucket"
    );
    assert!(
        !sb.config.needs_upload_marker().exists(),
        "marker cleared after upload"
    );

    // 2) Fingerprint gate: a rerun does nothing.
    let s = sb.refresh(&defaults);
    assert_eq!((s.up_to_date, s.indexed), (2, 0), "{s:?}");

    // 3) The anti-loop invariant: committing intellij.yaml must not re-index.
    let alpha = sb.repo("alpha");
    git(&alpha, &["add", "-f", "intellij.yaml"]);
    git(
        &alpha,
        &[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "intellij.yaml fix",
        ],
    );
    git(&alpha, &["push", "-q", "origin", "main"]);
    let s = sb.refresh(&defaults);
    assert_eq!((s.up_to_date, s.indexed), (2, 0), "{s:?}");

    // 4) A source change on origin re-indexes only that repo, fast-forwarding the clone.
    push_change(&sb.seed("beta"), "src.php", "<?php // beta v2\n");
    let s = sb.refresh(&defaults);
    assert_eq!((s.indexed, s.up_to_date), (1, 1), "{s:?}");
    let beta_src = fs::read_to_string(sb.repo("beta").join("src.php")).unwrap();
    assert!(beta_src.contains("beta v2"), "clone fast-forwarded");

    // 5) Non-destructive git: a dirty clone is skipped, its edit preserved.
    push_change(&sb.seed("alpha"), "src.php", "<?php // alpha v2\n");
    let alpha_src = sb.repo("alpha").join("src.php");
    let mut dirty = fs::read_to_string(&alpha_src).unwrap();
    dirty.push_str("// local edit\n");
    fs::write(&alpha_src, &dirty).unwrap();
    let s = sb.refresh(&defaults);
    assert_eq!(s.skipped, 1, "{s:?}");
    assert!(
        fs::read_to_string(&alpha_src)
            .unwrap()
            .contains("local edit"),
        "the user's edit survives"
    );
    git(&sb.repo("alpha"), &["checkout", "-q", "--", "src.php"]);

    // 6) Exact-only selection: "alph" matches nothing, the full name exactly one.
    let s = sb.refresh(&RefreshOptions {
        only: Some(vec!["alph".into()]),
        only_exact: true,
        force: true,
        ..Default::default()
    });
    assert_eq!(s.total, 0, "substring must not match in exact mode: {s:?}");
    let s = sb.refresh(&RefreshOptions {
        only: Some(vec!["alpha".into()]),
        only_exact: true,
        force: true,
        ..Default::default()
    });
    assert_eq!((s.total, s.indexed), (1, 1), "{s:?}");

    // 7) The unchanged-lock install skip leaves its trace in the run log.
    let logs: Vec<_> = fs::read_dir(sb.config.log_dir())
        .unwrap()
        .flatten()
        .map(|e| fs::read_to_string(e.path()).unwrap_or_default())
        .collect();
    assert!(
        logs.iter().any(|l| l.contains("install skipped")),
        "a later force run should skip the unchanged composer install"
    );

    // 8) A pre-set cancel flag starts nothing.
    let cancel = AtomicBool::new(true);
    let s = run_refresh(&sb.config, &defaults, &cancel, |_| {}).unwrap();
    assert_eq!(s.total, 0, "{s:?}");
}
