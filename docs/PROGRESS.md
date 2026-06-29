# PROGRESS.md — ijsi-desktop

Living log of what is done and what is next. Update at the end of every working session.
Newest session on top. Status of milestones is tracked in `PLAN.md`.

## Current status

- Milestones: **M0-M7 addressed.** M6 core polish done (maintenance, cancellation, notifications);
  M7 packaging done (CI + release workflows + bundle metadata). Deferred polish: light theme,
  system tray, adaptive small-window layout, and macOS/Windows code signing.
- Repo: https://github.com/Ahmadlolbit/ijsi-desktop (private, MIT, owner Ahmadlolbit).
- The app is feature-complete and shippable via CI: scan -> index -> upload -> intellij.yaml PR,
  full GUI (Repositories + diff, MinIO, Logs, Health, Setup, Settings), the `ijsi` CLI, and the
  dependency installer. 67 engine tests; rustfmt-clean; clippy-clean; release build verified.
- Possible next work: the deferred polish above; a "import bash config" step; per-repo row actions
  (force-reindex/forget-state context menu); broader service/UI tests; real end-to-end run against
  the owner's MinIO + IDEs.
- Note: the owner has a working MinIO (`ijsi` alias in `mcli`) with `jetbrains-index*` buckets; the
  native app's own config still needs its `s3Endpoint`/`s3Bucket` set (Settings or `s3 login`) to
  be upload-ready, since it does not read the bash tool's config file.

## Important conventions (do not regress)

- **No AI attribution** on commits or PRs - authored as Ahmad only, never a Co-Authored-By:
  Claude trailer or "Generated with" line. (Set 2026-06-29; see CLAUDE.md golden rule 5.)

## Build / run commands (verified on the owner's machine)

- Frontend build: `pnpm build` (tsc + vite). App + frontend dev: `pnpm tauri dev`.
- Engine tests: `cargo test -p ijsi-core`. CLI: `cargo run -p ijsi-cli -- version`.
- Full app build: `cargo build -p ijsi-desktop` (or `pnpm tauri build`).
- Note: pnpm 11 needs esbuild's build allowed (`pnpm-workspace.yaml: allowBuilds`) and
  `verify-deps-before-run=false` in `.npmrc`; both are committed.

## Open decisions / notes

- IDE selection model (global vs per-project-by-language) to be finalized during M1.
- Whether to also ship a cross-process file lock in addition to the in-process queue (M2).
- Auto-update via Tauri updater is optional, deferred to M7.

## Things the user may need to install (raise when reached)

- For building the app now: Rust (installed), Node + pnpm (installed), webkit2gtk-4.1
  (installed). No action needed yet on this machine.
- For full end-to-end testing later: a reachable MinIO endpoint + credentials. The MinIO
  client is present as `mcli`.

## Session log

### Session 1 — 2026-06-29

Scope-setting and foundation.

- Read the full reference oracle (`reference/ijsi`, 1234 lines) and `reference/NativeApp.md`.
- Locked decisions with the owner:
  - Drop Qt/Kirigami; use **Tauri 2 + Rust workspace + React/Tailwind/shadcn** (beautiful on
    all three desktop OSes). See memory `decision-tauri-stack`.
  - Generalize beyond PHP to **all JetBrains IDEs** and per-ecosystem dependency install.
  - **Auto-install** missing CLI deps (git/composer/gh/mc·mcli) via OS package managers; if no
    JetBrains IDE is found, **open the Toolbox website** instead of installing an IDE.
  - Rust engine doubles as a headless **`ijsi` CLI** ("a different engine under the hood").
  - Repo `ijsi-desktop`, **private**, **MIT**, under `Ahmadlolbit`.
  - Probe both **`mc` and `mcli`** for the MinIO client (Arch ships `mcli`).
- Created durable memory files under the Claude memory store (user, workflow, project, stack,
  parity invariants) + index.
- Initialized the GitHub repo and pushed `main` (initial commit: LICENSE, README, .gitignore,
  PR template, vendored oracle + brief under `reference/`).
- Wrote planning docs (PR #1, merged): CLAUDE.md, docs/PARITY.md, docs/ARCHITECTURE.md,
  docs/PLAN.md, docs/PROGRESS.md.
- Scaffolded the app (PR #2): Cargo workspace with `ijsi-core` (engine, seeded with
  `sanitize_id` + tests), `ijsi-cli` (headless `ijsi` binary), and `src-tauri` (Tauri 2)
  wired to the engine via an `app_info` command; React 19 + Vite 7 frontend with a
  Tailwind v4 app shell and the `@/` path alias. Verified: `pnpm build` succeeds,
  `cargo test -p ijsi-core` passes (2/2), the CLI runs.

### Session 1 (continued) — 2026-06-29 — M1 complete

Built the read-only fleet view end to end, as a series of small PRs into main:

- Engine (`ijsi-core`): `config` (PARITY 1, three-layer precedence), `ecosystem` (PARITY 4,
  all JetBrains-supported project types), `scan` + `repo_id` (PARITY 3), read-only `git`
  (PARITY 5) and the byte-exact `fingerprint` gate (PARITY 6, with the four required tests),
  `ide` detection across platforms (PARITY 2), `tools` (probes `mc` and `mcli`), `doctor`
  (PARITY 14), and `status` enrichment (`evaluate`/`fleet`). 35 engine tests pass.
- Exposed via the `ijsi` CLI (`list`, `check`, `config`) and Tauri commands
  (`get_config`, `set_config`, `scan_repos`, `run_doctor`, `detect_ides`). Verified live: the
  CLI detected `mcli`, all four installed IDEs, and the correct MinIO preflight.
- Frontend: IPC layer + UI primitives + Repositories, Health, and Settings pages wired to the
  commands; `pnpm build` passes.

### Session 1 (continued) — 2026-06-29 — M2 complete

Built the indexing pipeline end to end (PRs #11-#14):

- Engine: `proc` (low-priority merged streaming subprocess via os_pipe), `deps` (per-ecosystem
  install; PHP exact), `indexer` (shared-indexes CLI invocation + per-run log path), mutating
  `git` fetch + non-destructive fast-forward, and the bounded-concurrency `jobqueue` running the
  full per-repo pipeline with live `ProgressEvent`s. `logs` listing/reading. 49 engine tests pass.
- CLI: `ijsi refresh [--force] [--only] [--no-upload]`. Verified live against temp repos.
- GUI: Tauri streaming `refresh` + `list_logs`/`read_log`; Repositories page Refresh/Force/Index-
  selected with live per-row status; new Logs page. `pnpm build` passes.
- Owner instruction (2026-06-29): no AI attribution on commits/PRs from PR #10 onward.

### Session 1 (continued) — 2026-06-29 — M3 complete

Built the MinIO upload path (PRs #15-#17):

- Engine `upload`: readiness/preflight (reuses doctor's pure check), set_alias (login), set_public,
  setup (mb + public grant + no-prefix warning), test_connection, and a streamed `mirror` publish;
  all through `mc`/`mcli`. `run_refresh` now uploads once after indexing when ready, clearing
  `.needs_upload` on success. 51 engine tests pass.
- CLI `ijsi s3 [status|login|setup|test|sync]` (hidden secret via rpassword). Verified live:
  `s3 status`/`s3 test` connected through `mcli` to the owner's configured MinIO.
- GUI: Tauri s3 commands + refresh `noUpload`; MinIO page with the live readiness checklist,
  credentials/bucket forms, test/setup/re-upload actions. `pnpm build` passes.

### Session 1 (continued) — 2026-06-29 — M4 complete

Built the intellij.yaml PR flow (PRs #18-#20):

- Engine `intellij_yaml`: extract (awk state machine) + merge (fixed point: merge(merge(x))==merge(x))
  + unignore. `pr`: write_merged, the off/leave/pr modes, and the idempotent worktree PR flow
  (no-op when current, reuse an OPEN PR, throwaway detached worktree at origin/<branch>, never touch
  the user's checkout). Wired into the pipeline after indexing. 61 engine tests pass.
- GUI: Tauri `intellij_yaml_diff`; the DiffModal (origin vs generated, per-line highlight); PR URLs
  in repo status messages rendered as clickable links (opener plugin). `pnpm build` + Tauri build pass.

### Session 1 (continued) — 2026-06-29 — M5 complete

Built the installer/onboarding (PRs #21-#22):

- Engine `installer`: detect the OS package manager (brew/winget/scoop/choco/apt/dnf/pacman/zypper/
  apk); report missing git/gh/composer/MinIO-client with a ready-to-run install command per tool
  (Linux system PMs elevated via pkexec then sudo); streamed install. JetBrains IDEs are never
  installed - the report exposes hasJetbrainsIde + the Toolbox URL. 64 engine tests pass.
- GUI: Tauri installer_report/install_tool; the Setup page with per-dependency Install buttons,
  streamed output, and an "Open JetBrains Toolbox" prompt when no IDE is found.

### Session 1 (continued) — 2026-06-29 — M6 core + M7

- M6 polish: maintenance actions (PR #23), refresh cancellation (PR #24), desktop notifications
  (PR #25). Deferred: light theme, system tray, adaptive layout.
- M7 packaging (PR #26): CI workflow (fmt + clippy + tests + frontend + debug app build) and a
  release workflow (tauri-action matrix: macOS arm64/x64, Linux, Windows), bundle metadata, and
  docs/RELEASE.md. Release build verified locally (9 min, ~15 MB). Codebase made rustfmt-clean and
  clippy-clean (0 warnings).

The roadmap M0-M7 is now addressed; remaining items are the deferred polish noted in Current status.
