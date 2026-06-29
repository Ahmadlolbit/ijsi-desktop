# ijsi-qt — Build Brief for a Native Qt/QML + Kirigami Port

> **Purpose of this document.** This is a self-contained specification for
> rebuilding the `ijsi` Bash tool (see [`src/ijsi`](src/ijsi) and
> [`README.md`](README.md)) as a native desktop application. Hand it to an
> implementer (human or Claude) in a fresh repository and build the app to the
> spec below. The goal is **exact feature parity** with the Bash tool plus a
> markedly **better developer experience** (a real GUI, concurrent indexing,
> live progress, inline diffs, secure credential storage, notifications).
>
> Where this brief says "port exactly", reproduce the Bash behaviour bit-for-bit
> (especially the fingerprint and anti-loop logic) — those invariants are what
> make the tool correct.

---

## 1. What the app does (one paragraph)

`ijsi-qt` manages JetBrains **shared indexes** for a folder of forked PHP/Laravel
API repositories. For each repo it fast-forwards the default branch, runs
`composer install`, generates a PhpStorm shared index, and uploads it to a MinIO
(S3-compatible) bucket. It writes each repo an `intellij.yaml` and lands it via a
GitHub pull request. Developers then download the prebuilt index instead of
re-analysing the project (and `vendor/`) locally. Re-indexing happens only when a
repo's content fingerprint changes.

Read the **"Why this makes `vendor/` stop being re-analysed"** and **"When it
re-indexes"** sections of `README.md` before implementing — the native app must
preserve that exact contract.

---

## 2. Tech stack

| Concern | Choice | Notes |
|--------|--------|-------|
| UI toolkit | **Qt 6.6+** with **QtQuick/QML** | declarative UI |
| Component set | **Kirigami 2** | page stack, cards, form layout, theming, mobile/desktop adaptive |
| Backend language | **C++17/20** | services + models exposed to QML |
| Build | **CMake** + `qt_add_qml_module` | |
| Async | `QThreadPool` / `QtConcurrent` + a job queue | indexing must not block the UI thread |
| Process exec | `QProcess` | for `git`, `composer`, the indexer CLI, `mc`, `gh` |
| Git | shell out to `git` via `QProcess` (parity-simplest) | libgit2 optional later; the Bash tool already shells to `git` |
| Config | `QSettings` (INI) **or** KConfig | mirror the Bash config keys |
| Secrets | **QtKeychain** (libsecret/kwallet backend) | do **not** store the S3 secret in the config file |
| GitHub | `gh` CLI via `QProcess` (parity) **or** GitHub REST via `QNetworkAccessManager` | prefer `gh` to match the Bash tool's auth model |
| Notifications | `KNotification` (or `QSystemTrayIcon`) | on refresh complete / failures |
| i18n | `qsTr()` throughout | |

> **Acceptable alternative:** **PySide6 + Kirigami** if the implementer prefers
> Python. Keep the same architecture (services, models, signals). C++ is the
> recommended default for a polished Kirigami app.

---

## 3. Feature-parity matrix (Bash → native)

| Bash feature | Native equivalent |
|---|---|
| `ijsi` (no args) → TUI | Main window (Kirigami page stack) |
| `refresh` | "Refresh" button → enqueues all eligible repos |
| `refresh --force` | "Force re-index" action (toolbar / per-repo) |
| `refresh --only a,b` | Multi-select repos → "Index selected" |
| `refresh --no-upload` | "Index without upload" toggle |
| `s3 login / setup / test / status / sync` | **MinIO** settings page with the same actions |
| `config show/edit/init` | **Settings** page (form), `config` file still written for the Bash tool's sake (optional) |
| `list` | The repo list (always visible) |
| `logs` | **Logs** page + per-repo log viewer |
| `reset-state [name]` | "Forget index state" (global + per-repo context menu) |
| `prune-logs` / `clear-cache` | Maintenance section in Settings |
| `check` / `doctor` | "Health check" panel (tools, PhpStorm, MinIO readiness) |
| Fingerprint gating | `FingerprintService` — **port exactly** |
| `intellij.yaml` PR flow | `PrService` — **port exactly** |
| `INTELLIJ_YAML_VCS = pr/leave/off` | Setting with the same three modes |
| Refresh lock (`flock`) | In-process mutex + single job queue (no concurrent refreshes) |

Everything the Bash v4 tool **dropped** stays dropped: no multi-IDE detection,
no local test server, no `boost`, no systemd units.

---

## 4. Architecture

```
┌────────────────────────── QML / Kirigami UI ──────────────────────────┐
│  RepoListView · SettingsPage · MinioPage · LogsPage · HealthPanel      │
└───────▲───────────────────────────────────────────────────▲──────────┘
        │ bindings / signals                                  │ actions
┌───────┴──────────────── C++ backend (exposed to QML) ──────┴──────────┐
│  AppController          (orchestrates a refresh, owns the JobQueue)    │
│  RepoListModel : QAbstractListModel   (rows = Repo, live status)       │
│  ConfigStore            (QSettings + QtKeychain)                        │
│  Services (run on worker threads, emit progress signals):              │
│     RepoScanner   – discover repos under REPOS_DIR                      │
│     GitService    – fetch / default-branch / ff-merge / worktree        │
│     ComposerService – composer install                                 │
│     IndexerService  – ij-shared-indexes-tool-cli + parse intellij.yaml │
│     UploadService   – mc mirror / preflight / setup                    │
│     PrService       – build branch in worktree, push, gh pr            │
│     FingerprintService – the re-index gate                             │
└────────────────────────────────────────────────────────────────────────┘
```

- **AppController** is the single entry point QML calls (`refresh()`,
  `refreshSelected()`, `forceAll()`, `cancel()`). It feeds a **JobQueue**.
- **JobQueue** runs repos with bounded concurrency (default = `cpus-2`, min 1).
  Each repo is one `RepoJob` going through the pipeline below; jobs are
  independent and run in parallel (unlike the Bash tool, which is serial — this
  is a key DX win).
- Services are stateless and emit `progress(repoId, phase, line)` /
  `finished(repoId, result)` signals consumed by `RepoListModel`.

### RepoJob pipeline (per repo)

```
SCAN → FETCH → FAST_FORWARD → FINGERPRINT ─(unchanged & !force)→ UP_TO_DATE
                                   │ changed/force
                                   ▼
                              COMPOSER_INSTALL → INDEX → (mark needs_upload)
                                   ▼
                              WRITE+MERGE intellij.yaml → PR (per mode)
─ after all jobs ─► UPLOAD (mc mirror, once) ─► clear needs_upload
```

A failed phase marks the repo `FAILED` and stops that repo's pipeline; other
repos continue.

---

## 5. Domain model

```cpp
enum class RepoStatus {
    Unknown, UpToDate, NeedsIndex, Updating, ComposerInstalling,
    Indexing, Uploading, PrOpen, Skipped, Failed
};

struct Repo {
    QString name;            // basename of the repo dir
    QString path;            // absolute path
    QString defaultBranch;   // resolved (origin/HEAD → main → master)
    QString headShort;       // current short SHA
    RepoStatus status;
    QString fingerprint;     // last stored, from state dir
    QString message;         // human status line (e.g. "could not fast-forward")
    QString lastLogPath;
    QString prUrl;           // if a PR is open
    bool selected;           // for "index selected"
};
```

**Discovery (`RepoScanner`):** a subdirectory of `REPOS_DIR` is a repo iff it
contains `.git/` **and** (`composer.json` **or** `artisan`). De-duplicate, sort
by name. (Same predicate as Bash `is_repo`.)

---

## 6. Fingerprint — **port exactly**

The re-index gate. Compute `sha256` over the concatenation of:

1. `repo=<absolute real path>`
2. `ide=<PhpStorm home>`
3. `baseurl=<public base url>`
4. `sha256(<PhpStorm home>/product-info.json)` if present
5. `git -C <repo> ls-tree -r origin/<branch>`, **filtered to drop the line whose
   path is `intellij.yaml`** (the path is the field after the tab). This folds in
   every tracked blob's object-id, i.e. content hash, *except* `intellij.yaml`.
6. `sha256(composer.lock)` and `sha256(composer.json)` from the working tree.

Store the hex digest at `<STATE_DIR>/<sanitized-name>.sha256`. A repo is
**up-to-date** iff the stored file equals the freshly computed digest and force
is off.

**Why excluding `intellij.yaml` matters:** the app's own PRs only ever change
`intellij.yaml`, so merging them must not change the fingerprint — otherwise
every merge would trigger a re-index loop. A new Composer package changes
`composer.lock`, which *does* change the fingerprint → re-index. This is the
single most important invariant; add a unit test for both cases (see §13).

---

## 7. Git operations — **port exactly**

- **Default branch** (`GitService::defaultBranch`): `DEFAULT_BRANCH` setting wins;
  else `git symbolic-ref --short refs/remotes/origin/HEAD` (try `git remote
  set-head origin -a` once if unset); else `origin/main`, else `origin/master`,
  else `main`.
- **Update** (`GitService::fastForward`): discard the local `intellij.yaml`
  (`git checkout -- intellij.yaml`) so it can't block the merge; `checkout
  <branch>` if not already on it; `git merge --ff-only origin/<branch>`. **On any
  failure, do not mutate further — mark the repo `Skipped` with "could not
  fast-forward (dirty or diverged)".** Never force-reset the user's repo.
- **Fetch** happens before fingerprint/update: `git fetch --prune origin`. On
  failure → `Skipped` ("git fetch failed").

---

## 8. `intellij.yaml`: extract, merge, PR — **port exactly**

- **Extract** the `sharedIndex:` / `sharedIndexes:` / `consents:` / `indexLookup:`
  block from the indexer's stdout (reproduce the `awk` logic in the Bash
  `extract_intellij_yaml`).
- **Merge** into the repo's existing `intellij.yaml`: keep all top-level keys
  except the four shared-index keys we manage, then append the freshly generated
  block (reproduce `merge_intellij_yaml`). This preserves a team's other
  `intellij.yaml` sections.
- **VCS modes** (`INTELLIJ_YAML_VCS`):
  - `off` — write the file, touch nothing.
  - `leave` — write the file; ensure it is not git-excluded (strip
    `/intellij.yaml` from `.git/info/exclude`); the user commits it.
  - `pr` (default) — the PR flow below.
- **PR flow** (`PrService`) — idempotent & non-disturbing:
  1. Require `gh` available and `gh repo view` succeeds (GitHub remote + auth).
     Otherwise emit a non-fatal note and skip.
  2. If the generated content equals `origin/<branch>:intellij.yaml` → nothing to
     do.
  3. If it equals `origin/ijsi/intellij-yaml:intellij.yaml` → branch already
     current; just ensure a PR exists.
  4. Otherwise: create a **throwaway git worktree** at `origin/<branch>`, force a
     branch `ijsi/intellij-yaml`, copy the file in, `git add -f`, commit
     "intellij.yaml fix" (with `commit.gpgsign=false`), force-push, then remove
     the worktree. **The repo's own checkout/branch is never touched.**
  5. Reuse an open PR (`gh pr view ijsi/intellij-yaml`) or create one titled
     **"intellij.yaml fix"**, base `<branch>`, head `ijsi/intellij-yaml`.
- **DX add:** show a **diff preview** (`origin/<branch>:intellij.yaml` vs
  generated) in the UI before the push, and surface the resulting PR URL as a
  clickable link on the repo row.

---

## 9. Indexer / Composer / Upload — exact external invocations

Reuse the same commands the Bash tool runs (nice/ionice equivalent: run worker
processes at lower priority where the OS allows):

```
composer install --no-interaction --no-progress --prefer-dist      (cwd = repo)

ij-shared-indexes-tool-cli indexes \
    --ij <PHPSTORM_HOME> --project <repo> \
    --base-url <PUBLIC_BASE_URL> --data-directory <CACHE_DIR>/tool-data

mc mirror --overwrite <CACHE_DIR>/tool-data/server <alias>/<bucket>[/<prefix>]
mc alias set <alias> <endpoint> <access> <secret>          (credential storage)
mc mb --ignore-existing <alias>/<bucket>                   (s3 setup)
mc anonymous set download <target>                         (public grant)
```

- **Public base URL**: `PUBLIC_BASE_URL` if set, else `endpoint[/bucket][/prefix]`
  (reproduce `s3_public_base_url`).
- **Preflight** before any upload (reproduce `s3_preflight`): mc present, alias
  configured, bucket set, public URL non-empty. Block upload with a clear,
  itemised message otherwise; offer an "index without upload" path.
- **`needs_upload` flag**: set after any successful index; cleared only after a
  successful `mc mirror`, so an interrupted upload retries next run.
- Capture each repo's `composer` + indexer output to
  `<CACHE_DIR>/logs/<name>-<timestamp>.log` and show it in the Logs page.

---

## 10. Configuration & secrets

Mirror the Bash config keys (so the two tools can coexist on one machine):
`REPOS_DIR`, `PHPSTORM_IDE` (with `auto` Toolbox detection), `DEFAULT_BRANCH`,
`INTELLIJ_YAML_VCS`, `CLI`, `COMPOSER`, `MC`, `CACHE_DIR`, `S3_ALIAS`,
`S3_ENDPOINT`, `S3_BUCKET`, `S3_PREFIX`, `PUBLIC_BASE_URL`.

- Store non-secret config in `QSettings`/KConfig.
- **Store the S3 secret key in QtKeychain**, never on disk in plaintext. (When
  using `mc` for upload, the secret is also held by `mc` in `~/.mc/config.json`;
  treat `mc`'s alias store as the source of truth for the secret, the keychain as
  the app's own copy if you implement direct S3.)
- Provide a **PhpStorm auto-detect** that scans the Toolbox apps dir for
  `phpstorm.sh` and resolves the install dir (reproduce `resolve_phpstorm`).

---

## 11. UI screens (Kirigami)

Adaptive `Kirigami.ApplicationWindow` with a global drawer / page stack.

### 11.1 Repositories (home)

```
┌ ijsi ───────────────────────────────────────[ Refresh ][ Force ][⋯]─┐
│ Repos: 7 in ~/Main      MinIO: ✓ ready      Branch: auto             │
├──────────────────────────────────────────────────────────────────────┤
│ ☑ api-billing     main@a1b2c3   ● Up to date        [logs] [↻] [PR ↗] │
│ ☑ api-identity    main@d4e5f6   ◐ Indexing… 62% ▓▓▓▓▓▓░░░░  [cancel]  │
│ ☐ api-orders      main@99aa00   ▲ Needs index                         │
│ ☐ api-legacy      main@—        ⚠ Skipped: diverged                   │
│ ☐ api-payments    main@bb11cc   ✖ Failed: composer install  [logs]    │
├──────────────────────────────────────────────────────────────────────┤
│ [Index selected]  [Index without upload]      ⟳ 2 running · 1 queued  │
└──────────────────────────────────────────────────────────────────────┘
```

- Status chips with colour + icon per `RepoStatus`. Per-row progress bar while
  indexing. Row context menu: *Index now*, *Force re-index*, *Forget state*,
  *Open log*, *Open PR*, *Reveal in files*.
- Search/filter field; select-all; "index selected".

### 11.2 Settings (Kirigami `FormLayout`)

Fields for every config key in §10, with a folder picker for `REPOS_DIR`, an
`auto`/browse control for `PHPSTORM_IDE`, and a 3-way selector for
`INTELLIJ_YAML_VCS`. Maintenance buttons: *Forget all index state*, *Prune logs*,
*Clear cache*.

### 11.3 MinIO

Endpoint / bucket / prefix / public-URL fields; **Login** (stores creds), **Test
connection**, **Create bucket + make public** (setup), **Re-upload now** (sync),
and a live readiness panel (the preflight checklist).

### 11.4 Logs

List of recent run logs (newest first) + a viewer pane; per-repo "Open log".

### 11.5 Health (a card on home, or its own page)

The `check`/`doctor` output: indexer CLI / composer / gh / PhpStorm / whiptail-
equivalent (n/a) presence, repo count, MinIO readiness, cache path.

---

## 12. Developer-experience wins over the Bash tool

These are the point of the rewrite — implement them:

1. **Parallel indexing** with a bounded job queue (Bash is serial).
2. **Live per-repo progress** and phase labels; cancel an individual job or all.
3. **At-a-glance status** for every repo without running anything (fingerprint is
   checked on scan, so rows show *Up to date* / *Needs index* immediately).
4. **Inline `intellij.yaml` diff** before opening a PR, and a clickable PR link.
5. **Secure secret storage** (QtKeychain) instead of plaintext-adjacent stores.
6. **Desktop notifications** on completion / failures.
7. **One-click MinIO setup** with a readiness checklist that turns green.
8. **Search/filter + multi-select** for large fleets.
9. **No lost output** — every run's logs are retained and browsable in-app.
10. **Adaptive UI** (Kirigami) that also works on a small window.

---

## 13. Testing

- **Unit tests (critical):** `FingerprintService` — (a) merging an
  `intellij.yaml`-only change does **not** change the fingerprint; (b) a
  `composer.lock` change **does**; (c) a source-file change does. Reproduce the
  Bash integration test (sandbox with stubbed `git` remote, `composer`, indexer
  CLI, `gh`) as a Qt test fixture.
- **Service tests:** `GitService::fastForward` skips on dirty/diverged;
  `PrService` is idempotent (second run with identical content opens no second
  PR and pushes nothing); upload preflight blocks correctly.
- **UI smoke:** QML loads, RepoListModel populates from a fixture `REPOS_DIR`.

The Bash `src/ijsi` is the **reference oracle** — when in doubt about a behaviour,
match what it does.

---

## 14. Packaging & repo layout

```
ijsi-qt/
├── CMakeLists.txt
├── src/
│   ├── main.cpp
│   ├── AppController.{h,cpp}
│   ├── RepoListModel.{h,cpp}
│   ├── ConfigStore.{h,cpp}
│   └── services/ {RepoScanner,GitService,ComposerService,
│                  IndexerService,UploadService,PrService,FingerprintService}.{h,cpp}
├── qml/
│   ├── Main.qml
│   ├── pages/ {Repositories,Settings,Minio,Logs}.qml
│   └── components/ {RepoRow,StatusChip,DiffView}.qml
├── tests/
└── NativeApp.md   ← (this file)
```

- Ship as **Flatpak** (KDE runtime gives Kirigami) and/or **AppImage**.
- License/attribution as the author prefers.

---

## 15. Suggested milestones

1. **M1 – Read-only fleet view:** scan `REPOS_DIR`, show repos + computed status
   (fingerprint check), Settings page. No mutations.
2. **M2 – Indexing pipeline:** GitService + ComposerService + IndexerService +
   JobQueue with live progress; logs.
3. **M3 – Upload:** MinIO page, preflight, `mc mirror`, `needs_upload` retry.
4. **M4 – PR flow:** `intellij.yaml` extract/merge + worktree PR + diff preview.
5. **M5 – Polish:** notifications, keychain, search/filter, packaging, tests.

---

### Appendix A — status → colour/icon suggestions

| Status | Icon | Colour |
|---|---|---|
| UpToDate | ● check | green |
| NeedsIndex | ▲ up-arrow | amber |
| Updating / Indexing / Uploading | ◐ spinner | blue |
| PrOpen | ↗ merge | teal |
| Skipped | ⚠ | grey |
| Failed | ✖ | red |
