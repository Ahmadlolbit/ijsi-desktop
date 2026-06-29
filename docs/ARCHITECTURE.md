# ARCHITECTURE.md — ijsi-desktop

## Overview

ijsi-desktop is a Tauri 2 application. The correctness-critical logic lives in a pure Rust
engine crate that is shared by two front-ends: a headless CLI and the Tauri GUI. The web UI
(React) talks to the engine only through a thin Tauri command/event bridge.

```
┌──────────────────────────── React + TypeScript UI ─────────────────────────────┐
│  RepositoriesPage · SettingsPage · MinioPage · LogsPage · HealthPage · Installer │
│  components: RepoRow · StatusChip · DiffView · ProgressBar · Toasts               │
└───────▲─────────────────────────────────────────────────────────▲───────────────┘
        │ invoke(commands)                                          │ listen(events)
┌───────┴──────────────────── src-tauri (Tauri bridge) ────────────┴───────────────┐
│  #[tauri::command] thin wrappers · event emitters · window/tray/notifications     │
└───────▲───────────────────────────────────────────────────────────────────────────┘
        │ calls
┌───────┴────────────────────────── crates/ijsi-core (engine) ──────────────────────┐
│  config · keychain · scan · ide · ecosystem · git · deps · indexer · upload · pr   │
│  fingerprint · jobqueue · doctor · installer · model · events                      │
└────────────────────────────────────────────────────────────────────────────────────┘
        ▲ also used by
┌───────┴──────────── crates/ijsi-cli (headless) ──────────────────────────────────┐
│  `ijsi refresh|s3|config|list|logs|check|...` — parity surface, scriptable, tested │
└────────────────────────────────────────────────────────────────────────────────────┘
```

## Workspace layout

```
Cargo.toml                     # [workspace] members = core, cli, src-tauri
crates/
  ijsi-core/                   # library crate, no UI deps
    src/
      lib.rs
      config.rs                # load/save, precedence, IJSI_* env (PARITY 1)
      keychain.rs              # OS keychain via `keyring` crate
      model.rs                 # Repo, RepoStatus, JobPhase, Result codes
      events.rs                # progress/finished event types (channel/trait)
      scan.rs                  # RepoScanner (PARITY 3)
      ide.rs                   # JetBrains IDE detection, all OSes (PARITY 2)
      ecosystem.rs             # project-type detection + install commands (PARITY 4)
      git.rs                   # default branch, fetch, ff-only update (PARITY 5)
      fingerprint.rs           # the re-index gate (PARITY 6) — heavily tested
      indexer.rs               # shared-indexes CLI invocation (PARITY 12)
      intellij_yaml.rs         # extract + merge + unignore (PARITY 7,8)
      pr.rs                    # worktree PR flow (PARITY 9)
      upload.rs                # MinIO/S3 preflight/publish/setup (PARITY 10)
      jobqueue.rs              # bounded-concurrency pipeline (PARITY 11)
      doctor.rs                # health/readiness report (PARITY 14)
      installer.rs             # detect + install missing deps; Toolbox link
      proc.rs                  # subprocess helper: low-priority, streaming (PARITY 13)
    tests/                     # fixture-based parity tests
  ijsi-cli/
    src/main.rs                # arg parsing -> ijsi-core
src-tauri/
  src/main.rs  src/commands.rs # Tauri commands/events over ijsi-core
  tauri.conf.json  icons/  capabilities/
src/                           # React app (Vite root)
  main.tsx  App.tsx  routes/  pages/  components/  lib/  store/  styles/
```

## Engine design

- **Stateless services, explicit state dir.** Like the oracle, services do not hold mutable
  global state; they read/write `CACHE_DIR` subdirs and emit progress events. State lives in
  `state/<repo_id>.sha256` and `state/.needs_upload`.
- **Async + concurrency.** `tokio` runtime. `jobqueue` runs each `RepoJob` through the pipeline
  (PARITY 11) with a semaphore of `max(1, num_cpus - 2)`. Jobs are independent; one failure does
  not stop others. A single queue + mutex guarantees no overlapping refreshes.
- **Subprocess** (`proc.rs`): wraps `tokio::process::Command`, applies OS-appropriate low
  priority (PARITY 13), streams stdout/stderr line-by-line into both the per-repo log file and
  `progress` events.
- **Events** (`events.rs`): the engine emits `progress { repo_id, phase, line }` and
  `finished { repo_id, result }`. The CLI prints them; the Tauri bridge re-emits them to the
  webview via `app.emit`.
- **Errors**: `thiserror`-based typed errors; phases map cleanly to `RepoStatus` (PARITY 11).

## Domain model (model.rs)

```rust
enum RepoStatus { Unknown, UpToDate, NeedsIndex, Updating, InstallingDeps,
                  Indexing, Uploading, PrOpen, Skipped, Failed }
struct Repo { name, path, default_branch, head_short, status, fingerprint,
              message, last_log_path, pr_url, ecosystem, ide_hint, selected }
```

Result codes mirror the oracle: indexed=3, up-to-date=0, skipped=4, failed=1 (kept for the CLI;
the GUI uses `RepoStatus`).

## IDE + ecosystem abstraction (the multi-IDE generalization)

- `ide.rs` enumerates installed JetBrains IDEs per OS (PARITY 2), each with a product code,
  display name, home dir, and `product-info.json`. The shared-indexes CLI works against any IDE
  home via `--ij`. Selection is global by default, with room for per-project-by-language later.
- `ecosystem.rs` maps a repo to a project type by manifest (PARITY 4) and yields the dependency
  install command and the (lock, manifest) pair folded into the fingerprint.

## Installer subsystem (installer.rs)

Detects missing CLI dependencies (git, the dependency managers, gh, MinIO client as mc OR mcli,
the indexer CLI, low-priority tools) and offers to install them through the OS package manager:
- macOS: Homebrew (`brew install ...`).
- Windows: winget (fallback Scoop/Chocolatey).
- Linux: detect pacman/apt/dnf/zypper; for MinIO client prefer the distro package (`mcli` on
  Arch) or the official binary download.
Each action shows the exact command, runs it with the user's consent, and re-checks. If **no
JetBrains IDE** is detected, the installer does NOT try to install an IDE; it opens
`https://www.jetbrains.com/toolbox-app/` so the user installs via Toolbox.

## Tauri bridge (src-tauri)

Thin `#[tauri::command]` functions: `scan_repos`, `refresh`, `refresh_selected`, `force_all`,
`cancel`, `get_config`, `set_config`, `doctor`, `s3_login/test/setup/sync`, `diff_intellij_yaml`,
`open_path`, `open_url`, `install_dependency`, `detect_ides`. Long operations stream `progress`
events; the UI subscribes and updates a store. Secrets use the keychain plugin; notifications use
the notification plugin; opening PR URLs/paths uses the shell/opener plugin.

## Frontend (src/)

- React + TypeScript + Vite; Tailwind + shadcn/ui; routing via a simple page stack.
- A typed `lib/ipc.ts` wraps `invoke`/`listen` so components never touch Tauri APIs directly.
- A store (Zustand) holds repo rows, job state, config, and doctor results; events patch it.
- Pages mirror the spec's screens: Repositories (home, list + per-row progress/actions),
  Settings (all config keys + maintenance), MinIO (creds + readiness checklist), Logs (viewer),
  Health (doctor), plus an Installer/onboarding flow for missing dependencies.
- Adaptive layout that also works in a small window. Dark/light themes.

## Cross-platform notes

- Paths via Tauri/`directories` crate; never hardcode `$HOME`-style paths in the engine.
- Keychain: macOS Keychain, Windows Credential Manager, Linux Secret Service (libsecret) /
  kwallet, via the `keyring` crate.
- Config file path mirrors the oracle on Linux (`$XDG_CONFIG_HOME/ijsi/config`) so the two
  tools coexist; equivalent per-OS config dirs elsewhere.
- The MinIO client binary name differs by distro — always probe `mc` then `mcli`.
