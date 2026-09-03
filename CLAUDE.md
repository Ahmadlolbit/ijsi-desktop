# CLAUDE.md — ijsi-desktop working guide

This file is the entry point for any session working on this repo. Read it first, then read
`docs/PROGRESS.md` to see where things stand.

## What this project is

A native, cross-platform (macOS, Windows, Linux) desktop application that ports the `ijsi`
Bash tool (`reference/ijsi`) to a real GUI. It manages JetBrains **shared indexes** across a
folder of forked repositories: fast-forward the default branch, install dependencies,
generate a shared index, upload it to MinIO/S3, and land an `intellij.yaml` via a GitHub PR.
Re-indexing is gated by a content **fingerprint**. Full background: `reference/NativeApp.md`.

This port deliberately goes beyond the original brief (decided with the owner, Ahmad):

- **Not PHP-only.** Target every JetBrains IDE; detect the dependency manager per project.
- **Beautiful on all three desktop OSes** (this is why we use Tauri, not Kirigami/Qt).
- **Install missing CLI dependencies** for the user (git, composer, gh, mc/mcli) via the OS
  package manager. If **no JetBrains IDE** is found, open the JetBrains Toolbox website
  instead of trying to install an IDE.
- The Rust engine is also a **headless `ijsi` CLI**, so the same logic is testable and scriptable.

## Golden rules (workflow)

1. **Small commits.** One logical change each. No giant dumps.
2. **Never push feature work straight to `main`.** Branch -> commit -> open a PR into `main`
   -> merge. `main` stays releasable.
3. **Every PR uses `.github/pull_request_template.md`** with a meaningful title and body.
4. **No emojis** anywhere: commits, PRs, code, comments, docs.
5. **No AI attribution.** Commits and PRs are authored as the owner (Ahmad) only. Never add a
   `Co-Authored-By: Claude` trailer, a "Generated with Claude Code" line, or any AI credit to
   commit messages or PR bodies. Use the owner's git identity and nothing else.
6. **Update `docs/PROGRESS.md`** whenever you finish or advance a milestone.
7. If you need the user to install something, **tell them** (do not silently assume).
8. The GitHub repo is already initialized (private, under `Ahmadlolbit`). Never re-init.

## Tech stack

- **Tauri 2** desktop shell.
- **Rust** Cargo workspace:
  - `crates/ijsi-core` — the engine (all parity logic; pure, unit-tested).
  - `crates/ijsi-cli` — headless CLI over the core.
  - `src-tauri` — Tauri commands/events bridging core to UI.
- **React + TypeScript + Vite**, **Tailwind CSS + shadcn/ui**.

Prerequisites depend on the machine:

- Arch box (original): Rust, Node + pnpm, webkit2gtk-4.1; `ij-shared-indexes-tool-cli` at
  `/usr/local/bin`; the MinIO client is `mcli` (not `mc`); working `ijsi` alias + buckets.
- Fedora box (current): Rust, Node + pnpm and 15 Toolbox IDEs are present, but the indexer
  CLI, a MinIO client, and the Tauri build headers are NOT. For the full app build:
  `sudo dnf install dbus-devel webkit2gtk4.1-devel gtk3-devel libsoup3-devel librsvg2-devel`.
  For real runs: install `ij-shared-indexes-tool-cli` (JetBrains download) and the `mc` binary
  from MinIO (no dnf package). Engine/CLI tests and `pnpm build` work without any of these.

## Repo layout (target)

```
ijsi-desktop/
├── CLAUDE.md                  this file
├── README.md  LICENSE  .gitignore
├── .github/pull_request_template.md
├── docs/      PLAN.md  PROGRESS.md  ARCHITECTURE.md  PARITY.md
├── reference/ ijsi (oracle)  NativeApp.md (brief)
├── Cargo.toml                 workspace root
├── crates/
│   ├── ijsi-core/            engine library
│   └── ijsi-cli/             headless CLI binary
├── src-tauri/                Tauri app (Rust side)
└── src/                      React + TS frontend
```

## Build / run / test (filled in as the scaffold lands)

- Frontend dev + app: `pnpm tauri dev`
- Build app: `pnpm tauri build`
- Core/CLI tests: `cargo test -p ijsi-core` / `cargo run -p ijsi-cli -- <args>`
- Frontend only: `pnpm dev`

(See `docs/PROGRESS.md` for the exact commands once each piece exists.)

## Correctness — read before touching engine logic

The behaviours in `docs/PARITY.md` must be preserved exactly. The most dangerous one: the
**fingerprint excludes `intellij.yaml`**, so the tool's own PRs never cause a re-index loop.
The `reference/ijsi` Bash script is the oracle — when in doubt, match what it does.
