# ijsi-desktop

A native, cross-platform desktop app (macOS, Windows, Linux) for managing JetBrains
**shared indexes** across a fleet of forked repositories. It is a ground-up port of the
[`ijsi`](reference/ijsi) Bash tool with a real GUI, parallel indexing, live progress,
inline `intellij.yaml` diffs, secure credential storage, and desktop notifications.

> Status: early development, private. Built session by session with small, reviewed PRs.

## What it does

For each repository under a watched folder, ijsi-desktop:

1. fetches and fast-forwards the default branch,
2. installs project dependencies (per ecosystem),
3. generates a JetBrains shared index with the IDE's shared-indexes CLI, and
4. uploads the index to a MinIO / S3-compatible bucket,

then lands an `intellij.yaml` via a GitHub pull request so teammates download the prebuilt
index instead of re-analysing the project (and its dependencies) locally. Re-indexing only
happens when a repository's content **fingerprint** changes.

Unlike the original Bash tool, this is **not PHP-only** — it targets every JetBrains IDE and
detects the right dependency manager per project. It can also install missing command-line
dependencies for you, and points you to the JetBrains Toolbox when no IDE is found.

## Tech stack

- **Tauri 2** desktop shell (system webview; small binaries; all three desktop OSes).
- **Rust** workspace: a shared `ijsi-core` engine, a headless `ijsi` CLI, and the Tauri backend.
- **React + TypeScript + Vite**, styled with **Tailwind CSS + shadcn/ui**.

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the design and
[`docs/PARITY.md`](docs/PARITY.md) for the behaviours ported exactly from the Bash oracle.

## Documentation

- [`CLAUDE.md`](CLAUDE.md) — project guide and working conventions.
- [`docs/PLAN.md`](docs/PLAN.md) — milestones and roadmap.
- [`docs/PROGRESS.md`](docs/PROGRESS.md) — what is done and what is next.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — system design.
- [`docs/PARITY.md`](docs/PARITY.md) — exact behaviours carried over from `ijsi`.
- [`docs/CONSUMER.md`](docs/CONSUMER.md) — what teammates do so their IDE uses the indexes.
- [`docs/examples/`](docs/examples) — systemd user units for a nightly scheduled refresh.
- [`reference/`](reference) — the original `ijsi` Bash script (the reference oracle) and the
  original `NativeApp.md` build brief.

## License

[MIT](LICENSE) (c) 2026 Ahmad.
