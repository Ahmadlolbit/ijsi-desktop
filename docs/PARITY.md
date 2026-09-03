# PARITY.md — behaviours ported exactly from the `ijsi` oracle

The Bash script at `reference/ijsi` (v4.0.0) is the **reference oracle**. This document
distills the behaviours the Rust engine must reproduce, with pointers to the oracle's
functions. When prose here and the oracle disagree, the oracle wins — but if the oracle does
something clearly wrong, flag it in a PR and fix deliberately (the owner approved that).

Legend: "(oracle: `fn`)" points at the Bash function implementing the behaviour.

---

## 1. Configuration and precedence (oracle: `load_config`, `apply_env_and_defaults`)

Effective value = **defaults < config file < `IJSI_<KEY>` environment override**. Mirror the
Bash config keys so the two tools coexist on one machine. Keys:

`REPOS_DIR`, `CACHE_DIR`, `CLI` (indexer), `MC` (MinIO client), `COMPOSER`, `TOOLBOX_APPS`,
`PHPSTORM_IDE` (generalize to per-IDE; "auto" or absolute path), `DEFAULT_BRANCH`,
`INTELLIJ_YAML_VCS` (`pr|leave|off`), `S3_ALIAS`, `S3_ENDPOINT`, `S3_BUCKET`, `S3_PREFIX`,
`PUBLIC_BASE_URL`.

Defaults: `REPOS_DIR=$HOME/Main`, `CACHE_DIR=$HOME/.cache/ij-shared-indexes`,
`TOOLBOX_APPS=$HOME/.local/share/JetBrains/Toolbox/apps`, `S3_ALIAS=ijsi`,
`CLI=ij-shared-indexes-tool-cli`, `COMPOSER=composer`, `INTELLIJ_YAML_VCS=pr`.
**`MC` default must probe both `mc` and `mcli`** (Arch ships `mcli`). The Bash default is
`mc`; our port improves this by detecting either.

Derived dirs under `CACHE_DIR`: `tool-data/` (DATA_DIR), `state/` (STATE_DIR), `logs/`,
`configs/`, `pr-worktrees/`. The config file is written with mode 0600 and never contains the
S3 secret. We additionally use the OS keychain for our own copy of secrets.

## 2. IDE resolution (oracle: `resolve_phpstorm`) — generalized

Oracle: explicit absolute path wins; else "auto" searches `TOOLBOX_APPS`,
`~/.local/share/JetBrains`, `/opt` for `phpstorm.sh` (deepest `find`, `sort -V | tail -1`),
then returns `dirname(dirname(found))` as the IDE home. The IDE home must contain
`product-info.json` (validated in `index_repo`).

**Generalization for this port:** detect ALL JetBrains IDEs, not just PhpStorm. Each IDE has
a launcher script (`phpstorm.sh`, `idea.sh`, `pycharm.sh`, `webstorm.sh`, `goland.sh`,
`rubymine.sh`, `clion.sh`, `rider.sh`, `datagrip.sh`, `rustrover.sh`, ...) and a
`product-info.json`. Per-OS install locations:
- Linux: Toolbox apps dir, `~/.local/share/JetBrains`, `/opt`, snap/flatpak.
- macOS: `/Applications/*.app/Contents`, Toolbox under `~/Library/Application Support/JetBrains/Toolbox/apps`.
- Windows: Toolbox under `%LOCALAPPDATA%/JetBrains/Toolbox/apps`, `%ProgramFiles%/JetBrains`.

The shared-indexes CLI takes `--ij <IDE_HOME>`; any installed JetBrains IDE home works.
Choice of IDE can be global (configured) or, ideally, per-project by language. If **no IDE is
found**, the app opens the JetBrains Toolbox website (do not auto-install an IDE).

## 3. Repository discovery (oracle: `is_repo`, `iter_repos`, `repo_id_for`)

Oracle predicate: a direct subdir of `REPOS_DIR` is a repo iff it has `.git/` AND
(`composer.json` OR `artisan`). De-duplicate, sort by name.

**Generalization:** a repo is a candidate iff it has `.git/` AND any recognized project
manifest (see Ecosystems below) — or, as a looser fallback, just `.git/`. Keep the
sort + de-dup. Preserve the **collision-resistant repo id**:
`sanitize(basename) + "-" + first8(sha256(absolute_real_path))`, where `sanitize` maps any
run of chars outside `[A-Za-z0-9._-]` to a single `-`. The id keys the state file and PR
worktree, so two repos differing only in punctuation never collide.

## 4. Ecosystems / dependency install (oracle: `composer install`) — generalized

Oracle runs, at repo cwd: `composer install --no-interaction --no-progress --prefer-dist`,
under low priority. **Generalize** to detect the project type by manifest and run the right
install, all at low priority, output captured to the per-repo log:

| Manifest | Ecosystem | Install command (baseline) |
|---|---|---|
| composer.json | PHP | composer install --no-interaction --no-progress --prefer-dist |
| package.json (+lock) | JS/TS | pnpm install / npm ci / yarn install (match the lockfile) |
| requirements.txt / pyproject.toml | Python | pip install -r ... / poetry install |
| go.mod | Go | go mod download |
| build.gradle(.kts) / pom.xml | JVM | gradle dependencies / mvn -q dependency:resolve |
| Gemfile | Ruby | bundle install |
| Cargo.toml | Rust | cargo fetch |

The fingerprint must fold in the ecosystem's **lock + manifest** (see below), generalizing
the oracle's `composer.lock`/`composer.json`. A failed install marks the repo Failed and
stops that repo's pipeline.

## 5. Git operations (oracle: `repo_default_branch`, `update_repo`)

**Default branch:** `DEFAULT_BRANCH` setting wins; else `git symbolic-ref --short -q
refs/remotes/origin/HEAD` (if empty, try `git remote set-head origin -a` once, then re-read);
else `origin/main` if present, else `origin/master`, else literal `main`. Strip the `origin/`
prefix.

**Fetch first:** `git fetch --prune origin`. On failure -> Skipped ("git fetch failed").

**Fast-forward update (must be non-destructive):**
1. Only proceed if the repo is **already on** the default branch (`git symbolic-ref --short -q
   HEAD` equals branch). Otherwise Skipped — never switch the user's branch.
2. `git checkout -- intellij.yaml` to discard our own regenerated file so it can't block the ff
   (ignore errors).
3. `git merge --ff-only origin/<branch>`. On any failure -> Skipped ("not on branch, or
   dirty/diverged"). **Never** force-reset the user's repo.

## 6. Fingerprint (oracle: `repo_fingerprint`) — THE critical invariant

Compute `sha256` over the concatenation (in this exact order) of:

1. `ide=<IDE_HOME>\n`
2. `baseurl=<BASE_URL>\n` (the public base url; may be empty)
3. if `<IDE_HOME>/product-info.json` exists: `sha256sum < product-info.json` (hash of contents
   via stdin, so the path is not embedded)
4. the committed tree listing: `git -C <repo> ls-tree -r origin/<branch>`, **with the line
   whose tab-separated path field (`$2` under `-F'\t'`, i.e. the part after the tab) equals
   `intellij.yaml` dropped**. ls-tree lines are `<mode> <type> <objectid>\t<path>`; dropping
   the `intellij.yaml` row is what prevents a re-index loop from our own PRs. If `ls-tree`
   errors, abort (do not silently produce a partial fingerprint).
5. for each of `composer.lock`, `composer.json` (generalize: the ecosystem lock then manifest)
   present in the **working tree**: `sha256sum < file`.

Then `sha256sum` the whole stream and take the hex digest (`awk '{print $1}'`). Store at
`<STATE_DIR>/<repo_id>.sha256`.

A repo is **up to date** iff force is off AND the stored file exists AND its contents equal the
freshly computed digest. Required tests (see `docs/PLAN.md` testing):
- (a) an `intellij.yaml`-only change does NOT change the fingerprint;
- (b) a `composer.lock` (ecosystem lock) change DOES;
- (c) a tracked source-file change DOES;
- (d) digest is stable across runs and independent of the absolute repo path.

## 7. intellij.yaml extract (oracle: `extract_intellij_yaml`)

From the indexer's stdout log, capture the contiguous YAML block starting at the first
top-level key in {`sharedIndex`, `sharedIndexes`, `consents`, `indexLookup`} and continuing
while lines are "yaml-ish" (indented, a `- ` list item, or a top-level `key:`). Stop when:
a column-0 key NOT in that managed set appears, a non-yaml log line appears, or after the
2nd consecutive blank line. Success requires the output to be non-empty AND contain one of the
four managed top-level keys.

## 8. intellij.yaml merge (oracle: `merge_intellij_yaml`) — must be a fixed point

Merge the generated block into the repo's existing `intellij.yaml`:
- Copy the existing file, **dropping** the four managed top-level sections
  (`sharedIndex`, `sharedIndexes`, `consents`, `indexLookup`) and their bodies. A column-0
  comment (`#...`) starts a fresh section (stops dropping).
- **Buffer blank lines** and only emit them once a real line follows (drops trailing blanks).
  This makes the merge idempotent: `merge(merge(x)) == merge(x)`, so repeated runs do not
  accrete blank lines and push needless PRs.
- Separate preserved content from the appended generated block with exactly **one** blank line.

`unignore_intellij_yaml` (oracle): if `.git/info/exclude` contains a line exactly
`/intellij.yaml`, remove just that line (leave the rest), so the file becomes committable
again. Only touches the local exclude file.

## 9. intellij.yaml VCS modes + PR flow (oracle: `handle_intellij_yaml`, `open_intellij_pr`)

`INTELLIJ_YAML_VCS`:
- `off` — write the file, touch nothing.
- `leave` — write the file; run `unignore_intellij_yaml`; the user commits it.
- `pr` (default) — `unignore_intellij_yaml`, then the PR flow:

PR flow (idempotent, non-disturbing):
1. Require `gh` present and `gh repo view` succeeds in the repo (GitHub remote + auth). Else
   emit a non-fatal note and skip.
2. If generated content == `origin/<branch>:intellij.yaml` -> nothing to do.
3. `git fetch origin ijsi/intellij-yaml`; if generated == `origin/ijsi/intellij-yaml:intellij.yaml`
   the branch is already current; skip the push, just ensure a PR exists.
4. Otherwise build the commit in a **throwaway DETACHED worktree** at `origin/<branch>**
   (path `<PRWT_DIR>/<repo_id>`; `worktree prune` + `rm -rf` first; `worktree add -f --detach`):
   copy the generated file in, `git add -f intellij.yaml`; if nothing staged, remove worktree
   and stop. Commit with `-c commit.gpgsign=false` (and a fallback `user.name=ijsi
   user.email=ijsi@localhost` if the repo has no identity), message exactly **"intellij.yaml
   fix"**. Force-push `HEAD:refs/heads/ijsi/intellij-yaml`. Remove the worktree (always). The
   repo's own checkout/branch is never touched.
5. Only an **OPEN** PR counts as already-open (a merged/closed one must not suppress a new
   one): `gh pr view ijsi/intellij-yaml --json state -q .state`. If not OPEN, `gh pr create
   --base <branch> --head ijsi/intellij-yaml --title "intellij.yaml fix" --body <body>`.

DX additions for the GUI: show the diff (`origin/<branch>:intellij.yaml` vs generated) before
pushing, and surface the resulting PR URL as a clickable link on the repo row.

## 10. MinIO / S3 (oracle: `s3_*`, `mc_*`, `cmd_s3_*`)

- **Public base URL** (`s3_public_base_url`): `PUBLIC_BASE_URL` wins (trailing slash trimmed);
  else, only if `S3_ENDPOINT` is set, `endpoint[/bucket][/prefix]`. Never emit a host-less
  `/bucket`.
- **Upload target** (`s3_target`): `<S3_ALIAS>/<S3_BUCKET>[/<S3_PREFIX>]`.
- **Alias set** (`mc_set_alias`): `mc alias set <alias> <endpoint> <access> <secret>`, fallback
  legacy `mc config host add ...`. Secret stored only in the client's store.
- **Public grant** (`mc_set_public`): try `mc anonymous set download <target>`, then
  `mc policy set download`, then `mc policy download`.
- **Setup** (`cmd_s3_setup`): `mc mb --ignore-existing <alias>/<bucket>`, then grant public on
  target. Warn loudly if no prefix is set (whole bucket becomes public/listable).
- **Preflight** (`s3_preflight`) returns one line per problem; ready iff all hold: client found,
  alias configured, bucket set, public base URL has a `scheme://`.
- **Publish** (`s3_publish`): require `DATA_DIR/server` to exist; run preflight; then
  `mc mirror --overwrite <DATA_DIR/server> <target>` at low priority. mirror is incremental.
- **needs_upload flag**: file `<STATE_DIR>/.needs_upload`. Set (touch) after any successful
  index. Cleared only after a successful mirror. So an interrupted upload retries next run.
- Subcommands to mirror in the UI: status, login, setup, sync/publish, test.

## 11. Refresh orchestration + locking (oracle: `do_refresh_cli`, `with_refresh_lock`)

Oracle is **serial**; our port runs repos **in parallel** with a bounded job queue
(default concurrency = `cpus - 2`, min 1). Per-repo pipeline and result codes
(`index_repo`): `3=indexed, 0=up-to-date, 4=skipped, 1=failed`. After all repos, if not
`--no-upload` and (any indexed OR `.needs_upload` exists), run one upload; on failure count it
as a failure and keep `.needs_upload`.

Pipeline order per repo: validate IDE/`product-info.json` -> `git fetch --prune` ->
resolve branch -> `update_repo` (ff-only) -> compute fingerprint -> up-to-date gate (unless
force) -> open per-repo log -> dependency install -> generate index -> write state file +
touch `.needs_upload` -> extract+merge intellij.yaml -> handle VCS mode. A failed phase marks
the repo and stops only that repo; others continue.

**Lock:** the oracle uses a non-blocking `flock` on `<CACHE_DIR>/refresh.lock` (returns "busy"
if held). The port implements both an in-process gate and the same cross-process file lock at
the same path, so the GUI, the CLI, a scheduled run, and even the bash tool sharing the cache
dir refuse to overlap.

## 12. Indexer invocation (oracle: `index_repo`)

`<CLI> indexes --ij <IDE_HOME> --project <repo> --base-url <BASE_URL> --data-directory
<DATA_DIR>/tool-data-equivalent`. (Oracle passes `--data-directory "$DATA_DIR"`.) The CLI also
accepts a JSON config per its schema; the subcommand form is what the oracle uses and we mirror
it. After a successful index: warn if the generated `intellij.yaml` does not reference the
public base URL. Capture composer/indexer output to `<LOG_DIR>/<repo_id>-<timestamp>-XXXXXX.log`
(unique suffix to avoid same-second collisions appending to a prior log).

## 13. Low-priority execution (oracle: `run_low_priority`)

Run heavy worker processes at lower priority where the OS allows:
- Linux: `nice -n 10 ionice -c2 -n7 <cmd>` (fallback `nice -n 10` if no ionice).
- macOS: `nice -n 10` (no ionice; consider `taskpolicy -b`).
- Windows: spawn with BELOW_NORMAL_PRIORITY_CLASS.

## 14. Maintenance + doctor (oracle: `cmd_reset_state`, `cmd_clear_cache`, `cmd_prune_logs`,
`cmd_check`, `cmd_list`, `cmd_logs`)

- reset-state: delete all `*.sha256` (or one repo's, resolved by name fragment).
- clear-cache: remove `CACHE_DIR` and recreate the dir skeleton.
- prune-logs: keep newest N logs (default 100), delete the rest.
- doctor/check: report tool presence (indexer, dependency managers, gh, MinIO client found as
  mc or mcli, low-priority tools), IDE home(s), repo count, branch mode, intellij.yaml mode,
  MinIO readiness (preflight), cache path. This is the data behind the GUI Health panel and
  the installer's "what's missing" view.
