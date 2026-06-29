# PROGRESS.md — ijsi-desktop

Living log of what is done and what is next. Update at the end of every working session.
Newest session on top. Status of milestones is tracked in `PLAN.md`.

## Current status

- Milestone: **M0 (Foundation)** — in progress.
- Repo: https://github.com/Ahmadlolbit/ijsi-desktop (private, MIT, owner Ahmadlolbit).
- Next concrete step: scaffold the Cargo workspace + Tauri 2 app + React/Tailwind/shadcn
  frontend that builds and launches an empty window (`pnpm tauri dev`). Then begin M1.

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
- Wrote planning docs on branch `docs/planning-foundation`: CLAUDE.md, docs/PARITY.md,
  docs/ARCHITECTURE.md, docs/PLAN.md, docs/PROGRESS.md. (This PR.)

Next session: open and merge the planning-docs PR if not already merged, then land the
workspace + Tauri scaffold PR (M0 final item), then start M1 (read-only fleet view).
