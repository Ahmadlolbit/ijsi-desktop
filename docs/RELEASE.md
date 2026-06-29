# RELEASE.md — building and releasing ijsi-desktop

## Prerequisites

- **Rust** (stable) and **Node 20+** with **pnpm**.
- Platform build dependencies for Tauri 2:
  - **Linux:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`,
    `librsvg2-dev`, `libsoup-3.0-dev`, `patchelf`, a C toolchain.
  - **macOS:** Xcode command-line tools.
  - **Windows:** the Microsoft C++ Build Tools and WebView2 (preinstalled on Windows 10/11).

## Develop

```sh
pnpm install
pnpm tauri dev      # launches the app with hot-reload
```

## Build locally

```sh
# Desktop app installers -> src-tauri/target/release/bundle/
pnpm tauri build

# Headless CLI -> target/release/ijsi
cargo build --release -p ijsi-cli
```

`pnpm tauri build` produces the installers your OS can make: AppImage / `.deb` / `.rpm` on Linux
(the `.deb`/`.rpm` steps need `dpkg-deb`/`rpmbuild`), `.dmg`/`.app` on macOS, and `.msi`/NSIS on
Windows. To limit targets, use e.g. `pnpm tauri build --bundles appimage`.

## Continuous integration

`.github/workflows/ci.yml` runs on every push/PR to `main`: format check, clippy, `cargo test`,
the frontend build, and a debug app build (on Linux).

## Cutting a release

1. Bump the version in `src-tauri/tauri.conf.json` and the workspace `Cargo.toml`.
2. Commit, then tag and push:
   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```
3. `.github/workflows/release.yml` builds installers on macOS (Apple Silicon + Intel), Linux, and
   Windows via `tauri-apps/tauri-action`, and attaches them to a **draft** GitHub release. Review
   the draft, then publish it.

## Code signing (optional, later)

macOS notarization and Windows Authenticode signing are configured via secrets passed to
`tauri-action`. Until set up, releases ship unsigned (users may see an OS warning on first run).
