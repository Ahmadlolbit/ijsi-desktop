# PLAN.md — ijsi-desktop roadmap

Milestones build on each other. Each milestone is delivered as one or more small PRs into
`main` (see CLAUDE.md golden rules). Keep `PROGRESS.md` current. Parity references point at
`PARITY.md` sections.

## M0 — Foundation (in progress)

- [x] Decisions locked (stack, repo name, license, scope). See memory + PROGRESS.
- [x] Repo initialized on GitHub (private, MIT) under Ahmadlolbit; reference oracle vendored.
- [x] Planning docs: CLAUDE.md, PARITY.md, ARCHITECTURE.md, PLAN.md, PROGRESS.md, PR template.
- [x] Scaffold the Cargo workspace (`ijsi-core` + `ijsi-cli` + `src-tauri`) + React/Tailwind
      frontend. Frontend builds (`pnpm build`); core/CLI build and unit tests pass; the UI calls
      a real `app_info` engine command over the Tauri bridge. shadcn/ui components land in M1.

## M1 — Read-only fleet view (no mutations) — COMPLETE

Goal: open the app, see every repo with correct at-a-glance status, change settings.
Delivered across PRs #3-#9 (config, ecosystem, scan, git+fingerprint, IDE detection, tools,
doctor, status; CLI + Tauri exposure; Repositories/Health/Settings pages). 35 engine tests pass.

- `config.rs` (PARITY 1) + Settings page bound to all keys; config file written for coexistence.
- `ide.rs` IDE detection across OSes (PARITY 2); show detected IDE(s) in Health.
- `ecosystem.rs` project-type detection (PARITY 4, detection only).
- `scan.rs` repo discovery + `repo_id` (PARITY 3).
- `git.rs` default branch + read-only head short SHA (PARITY 5, no mutation).
- `fingerprint.rs` (PARITY 6) computed on scan so rows show UpToDate / NeedsIndex immediately.
- `doctor.rs` (PARITY 14) + Health page.
- Repositories page: list, status chips, search/filter, multi-select (read-only).
- **Tests:** fingerprint (a)(b)(c)(d); scan against a fixture REPOS_DIR; config precedence.

## M2 — Indexing pipeline — COMPLETE

Delivered across PRs #11-#14: `proc` (low-priority streaming subprocess), `deps` (per-ecosystem
install), `indexer`, mutating `git` fetch + fast-forward, the bounded-concurrency `jobqueue` with
live `ProgressEvent`s, the `ijsi refresh` CLI, Tauri streaming `refresh` + log commands, the
Repositories page refresh wiring, and the Logs page. 49 engine tests pass. Per-job cancellation is
deferred to M5 (Polish).

Goal: actually index repos with live progress, in parallel, cancellable.

- `proc.rs` low-priority streaming subprocess (PARITY 13).
- `deps` install per ecosystem (PARITY 4).
- `indexer.rs` shared-indexes CLI invocation + log capture (PARITY 12).
- `git.rs` fetch + ff-only update (PARITY 5) with the non-destructive guarantees.
- `jobqueue.rs` bounded-concurrency pipeline (PARITY 11); cancel one/all.
- Per-row progress bars + phase labels; Logs page + per-repo log viewer.
- **Tests:** ff-only skips on dirty/diverged; pipeline result codes; log files created.

## M3 — Upload (MinIO / S3) — COMPLETE

Delivered across PRs #15-#17: `upload.rs` (readiness/preflight, login, setup + public grant, test,
streamed `mirror` publish, all probing `mc`/`mcli`), the post-refresh upload step with
`.needs_upload` retry, the `ijsi s3` CLI command, Tauri s3 commands + a refresh `noUpload` flag,
and the MinIO page with the live readiness checklist. 51 engine tests pass. End-to-end `mc mirror`
to a live bucket is left for the owner to drive. Original goal text below.


- `upload.rs` preflight/publish/setup/login/test (PARITY 10) — probe `mc` and `mcli`.
- MinIO page: endpoint/bucket/prefix/url fields, login (keychain + client alias), test, setup
  (bucket + public grant), re-upload now, live readiness checklist.
- `.needs_upload` retry semantics; index-without-upload path.
- **Tests:** preflight blocks correctly; public-base-url derivation; target construction.

## M4 — intellij.yaml PR flow — COMPLETE

Delivered across PRs #18-#20: `intellij_yaml.rs` (extract + fixed-point merge + unignore), `pr.rs`
(throwaway-worktree PR flow, idempotent; off/leave/pr modes), pipeline wiring (write+merge+land
after index), a Tauri `intellij_yaml_diff` command, the DiffModal preview, and clickable PR links
in repo status messages. 61 engine tests pass. The networked push/PR is exercised manually.


- `intellij_yaml.rs` extract + merge + unignore (PARITY 7, 8) — merge is a fixed point.
- `pr.rs` worktree PR flow (PARITY 9), idempotent; VCS modes off/leave/pr.
- DiffView: `origin/<branch>:intellij.yaml` vs generated, shown before push; clickable PR URL.
- **Tests:** merge idempotency; PR flow opens no 2nd PR on identical content; pushes nothing
  when unchanged.

## M5 — Installer + onboarding — COMPLETE

Delivered across PRs #21-#22: `installer.rs` (OS package-manager detection; report of missing
git/gh/composer/MinIO-client with a per-tool install command; streamed install elevated via
pkexec/sudo on Linux), Tauri `installer_report`/`install_tool`, and the Setup page (per-dependency
Install buttons + an "Open JetBrains Toolbox" prompt when no IDE is found). 64 engine tests pass.


- `installer.rs`: detect missing deps; install via brew/winget/apt/dnf/pacman/zypper; re-check.
- Onboarding flow on first run / when Health shows gaps; per-dependency install buttons.
- No JetBrains IDE -> open the JetBrains Toolbox website (no IDE auto-install).
- **Tests:** package-manager selection per OS (mockable); MinIO client name resolution.

## M6 — Polish — CORE DONE

Delivered (PRs #23-#25): maintenance actions (reset-state / prune-logs / clear-cache; engine + CLI
+ Settings), per-job cancellation (cancel flag through the queue + Tauri + a Cancel button), and
desktop notifications on refresh completion. Secrets already live in the MinIO client's own store
(no separate keychain needed). Deferred polish: a light theme, system tray, and adaptive
small-window layout. Original notes below.


- Desktop notifications on completion/failure; system tray.
- Secure secret storage end to end (keychain), no plaintext.
- Theming (dark/light), adaptive small-window layout, empty/error states, keyboard nav.
- Performance: scan + fingerprint on a background pool; responsive UI under load.

## M7 — Packaging & release — CORE DONE

Delivered (PR #26): GitHub Actions CI (fmt + clippy + tests + frontend build + debug app build on
Linux) and a release workflow (tauri-action matrix building installers for macOS arm64+x64, Linux,
and Windows on tag push), bundle metadata (category/description/publisher/deb deps), and
`docs/RELEASE.md`. Verified the app release-compiles locally (9 min, ~15 MB binary). The codebase
is rustfmt-clean and clippy-clean. Code signing/notarization is left for when certs are available.
Original notes below.


- Bundles: macOS `.dmg`/`.app`, Windows `.msi`/NSIS, Linux AppImage + `.deb`/`.rpm` (and the
  CLI binary). Code-signing where available. Auto-update via Tauri updater (optional).
- CI: build + test matrix (Linux/macOS/Windows); release workflow.
- User docs / quick start.

## Testing strategy (cross-cutting)

- The `ijsi-core` engine is unit/integration tested with fixtures; the **CLI is the oracle
  harness** — reproduce the Bash integration test (sandbox with stubbed `git` remote, dep
  manager, indexer CLI, `gh`) as Rust tests. UI smoke: app loads, repo list populates from a
  fixture REPOS_DIR. The Bash `reference/ijsi` remains the behavioural oracle.
