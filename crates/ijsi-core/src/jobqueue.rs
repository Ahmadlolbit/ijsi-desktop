//! The refresh job queue and per-repo pipeline (PARITY 11).
//!
//! Unlike the serial bash tool, repos run in parallel with bounded concurrency
//! (`max(1, cpus - 2)`). Each repo goes through fetch -> fast-forward -> fingerprint gate ->
//! dependency install -> index -> write state + mark needs_upload -> intellij.yaml merge + VCS
//! handling. After all repos, a single MinIO upload publishes the generated indexes. A failed
//! phase marks that repo and stops only its pipeline; the others continue. Progress is reported
//! through a `ProgressEvent` callback so the CLI can print and the GUI can stream live updates.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;

use crate::config::Config;
use crate::ecosystem::Ecosystem;
use crate::error::{CoreError, Result};
use crate::ide::{self, Ide};
use crate::model::RepoStatus;
use crate::{deps, fingerprint, git, indexer, last_run, pr, proc, scan, upload};

/// In-process refresh gate: two overlapping `run_refresh` calls (e.g. a double-triggered GUI
/// command) must never run concurrently (PARITY 11).
static REFRESH_GATE: Mutex<()> = Mutex::new(());

/// A small counting semaphore gating the indexer phase. All index runs share one
/// `--data-directory`; until the JetBrains tool is verified safe for concurrent writers there,
/// generation is serialized by default (`index_concurrency = 1`).
struct Semaphore {
    permits: Mutex<usize>,
    cv: Condvar,
}

struct SemaphorePermit<'a>(&'a Semaphore);

impl Semaphore {
    fn new(permits: usize) -> Semaphore {
        Semaphore {
            permits: Mutex::new(permits),
            cv: Condvar::new(),
        }
    }

    /// Take a permit, or give up when `cancel` flips while waiting.
    fn acquire(&self, cancel: &AtomicBool) -> Option<SemaphorePermit<'_>> {
        let mut permits = self.permits.lock().unwrap();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if *permits > 0 {
                *permits -= 1;
                return Some(SemaphorePermit(self));
            }
            let (guard, _) = self
                .cv
                .wait_timeout(permits, Duration::from_millis(100))
                .unwrap();
            permits = guard;
        }
    }
}

impl Drop for SemaphorePermit<'_> {
    fn drop(&mut self) {
        *self.0.permits.lock().unwrap() += 1;
        self.0.cv.notify_one();
    }
}

/// Options for a refresh run (mirrors `refresh [--force] [--only a,b] [--no-upload]`).
#[derive(Debug, Clone, Default)]
pub struct RefreshOptions {
    pub force: bool,
    pub only: Option<Vec<String>>,
    /// Match `only` entries against the exact basename instead of the oracle's substring match.
    /// The GUI's "index selected" sends exact names; without this, selecting "api" would also
    /// index "api-billing".
    pub only_exact: bool,
    pub no_upload: bool,
}

/// A live progress update for one repo. `status` is the current state; `line` carries a streamed
/// log line; `done` marks the terminal event, then `message`/`log_path` are set.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub repo_id: String,
    pub status: RepoStatus,
    pub line: Option<String>,
    pub message: Option<String>,
    pub done: bool,
    pub log_path: Option<String>,
}

/// Aggregate result of a refresh.
#[derive(Debug, Default, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshSummary {
    pub total: usize,
    pub indexed: usize,
    pub up_to_date: usize,
    pub skipped: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, Copy)]
enum Outcome {
    Indexed,
    UpToDate,
    Skipped,
    Failed,
}

impl RefreshSummary {
    fn record(&mut self, outcome: Outcome) {
        self.total += 1;
        match outcome {
            Outcome::Indexed => self.indexed += 1,
            Outcome::UpToDate => self.up_to_date += 1,
            Outcome::Skipped => self.skipped += 1,
            Outcome::Failed => self.failed += 1,
        }
    }
}

/// True if the repo basename matches any name in `only`. The oracle's `match_only` accepts exact
/// or substring matches; `exact` restricts to exact basenames (used by GUI selection). Matching is
/// on the basename only, never the full path.
fn match_only(path: &Path, only: &[String], exact: bool) -> bool {
    let base = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    only.iter()
        .any(|n| !n.is_empty() && (base == *n || (!exact && base.contains(n.as_str()))))
}

/// Run a refresh over all eligible repos with bounded concurrency. `cancel` lets a caller stop the
/// run: queued repos are not started and a running repo stops at its next phase boundary.
pub fn run_refresh(
    config: &Config,
    opts: &RefreshOptions,
    cancel: &AtomicBool,
    on_event: impl Fn(ProgressEvent) + Sync,
) -> Result<RefreshSummary> {
    // No overlapping refreshes: an in-process gate (double GUI trigger), then the oracle's
    // cross-process flock on <cache>/refresh.lock so the GUI, the CLI, and a scheduled run can
    // never race each other's git updates, indexer data dir, or upload (PARITY 11).
    let _in_process = match REFRESH_GATE.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            return Err(CoreError::Busy(
                "a refresh is already running in this app".to_string(),
            ));
        }
    };

    fs::create_dir_all(config.state_dir()).ok();
    fs::create_dir_all(config.log_dir()).ok();
    fs::create_dir_all(config.data_dir()).ok();

    let lock_path = Path::new(&config.cache_dir).join("refresh.lock");
    let lock_file = File::create(&lock_path).map_err(|e| CoreError::io(&lock_path, e))?;
    let mut file_lock = fd_lock::RwLock::new(lock_file);
    let _cross_process = file_lock.try_write().map_err(|_| {
        CoreError::Busy(
            "another ijsi process holds the refresh lock (refresh.lock) - is a CLI or scheduled run active?"
                .to_string(),
        )
    })?;

    let ides = ide::discover(config);
    let mut paths = scan::discover_filtered(config)?;
    if let Some(only) = &opts.only {
        paths.retain(|p| match_only(p, only, opts.only_exact));
    }

    let queue = Arc::new(Mutex::new(paths.into_iter().collect::<VecDeque<_>>()));
    let summary = Arc::new(Mutex::new(RefreshSummary::default()));

    let cpus = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    let workers = if config.max_jobs > 0 {
        config.max_jobs as usize
    } else {
        cpus.saturating_sub(2).max(1)
    };
    let index_gate =
        (config.index_concurrency > 0).then(|| Semaphore::new(config.index_concurrency as usize));

    let ides_ref = &ides;
    let on_event_ref = &on_event;
    let index_gate_ref = index_gate.as_ref();

    thread::scope(|s| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let summary = Arc::clone(&summary);
            s.spawn(move || loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let path = {
                    let mut q = queue.lock().unwrap();
                    q.pop_front()
                };
                let Some(path) = path else { break };
                let outcome = run_one(
                    config,
                    &path,
                    ides_ref,
                    opts,
                    cancel,
                    index_gate_ref,
                    on_event_ref,
                );
                summary.lock().unwrap().record(outcome);
            });
        }
    });

    let mut summary = Arc::try_unwrap(summary)
        .map(|m| m.into_inner().unwrap())
        .unwrap_or_default();

    // After all repos: upload once (PARITY 11) when not suppressed, not cancelled, and something is
    // pending.
    if !opts.no_upload
        && !cancel.load(Ordering::Relaxed)
        && (summary.indexed > 0 || config.needs_upload_marker().exists())
    {
        run_upload(config, &on_event, &mut summary);
    }

    Ok(summary)
}

/// The single post-refresh upload step. Reports through the same progress channel using the
/// reserved repo id "upload"; the GUI shows it as a global note rather than a repo row.
fn run_upload(
    config: &Config,
    on_event: &(impl Fn(ProgressEvent) + Sync),
    summary: &mut RefreshSummary,
) {
    let ready = upload::readiness(config);
    if !ready.ready {
        on_event(ProgressEvent {
            repo_id: "upload".to_string(),
            status: RepoStatus::Skipped,
            line: None,
            message: Some(format!(
                "upload skipped (not ready): {}",
                ready.problems.join("; ")
            )),
            done: true,
            log_path: None,
        });
        return;
    }

    on_event(ProgressEvent {
        repo_id: "upload".to_string(),
        status: RepoStatus::Uploading,
        line: None,
        message: Some("uploading indexes to MinIO".to_string()),
        done: false,
        log_path: None,
    });

    let result = upload::publish(config, |line| {
        on_event(ProgressEvent {
            repo_id: "upload".to_string(),
            status: RepoStatus::Uploading,
            line: Some(line.to_string()),
            message: None,
            done: false,
            log_path: None,
        });
    });

    match result {
        Ok(()) => {
            on_event(ProgressEvent {
                repo_id: "upload".to_string(),
                status: RepoStatus::UpToDate,
                line: None,
                message: Some("upload complete".to_string()),
                done: true,
                log_path: None,
            });
        }
        Err(e) => {
            summary.failed += 1;
            on_event(ProgressEvent {
                repo_id: "upload".to_string(),
                status: RepoStatus::Failed,
                line: None,
                message: Some(format!("upload failed: {e}")),
                done: true,
                log_path: None,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_one(
    config: &Config,
    path: &Path,
    ides: &[Ide],
    opts: &RefreshOptions,
    cancel: &AtomicBool,
    index_gate: Option<&Semaphore>,
    on_event: &(dyn Fn(ProgressEvent) + Sync),
) -> Outcome {
    let repo_id = scan::repo_id(path);
    let ecosystem = Ecosystem::detect(path);
    let cancelled = || cancel.load(Ordering::Relaxed);

    let emit = |status: RepoStatus, message: Option<String>| {
        on_event(ProgressEvent {
            repo_id: repo_id.clone(),
            status,
            line: None,
            message,
            done: false,
            log_path: None,
        });
    };
    let terminal = |status: RepoStatus, message: &str, log_path: Option<String>| {
        last_run::write(config, &repo_id, status, message, log_path.as_deref());
        on_event(ProgressEvent {
            repo_id: repo_id.clone(),
            status,
            line: None,
            message: Some(message.to_string()),
            done: true,
            log_path,
        });
    };

    if cancelled() {
        terminal(RepoStatus::Skipped, "cancelled", None);
        return Outcome::Skipped;
    }

    // 1) fetch
    emit(RepoStatus::Updating, None);
    if git::fetch(path).is_err() {
        terminal(
            RepoStatus::Skipped,
            "git fetch failed (no network or remote?)",
            None,
        );
        return Outcome::Skipped;
    }

    // 2) fast-forward
    let branch = git::default_branch(config, path);
    if let Err(e) = git::fast_forward(path, &branch) {
        terminal(RepoStatus::Skipped, &e.to_string(), None);
        return Outcome::Skipped;
    }

    // 3) resolve the IDE: explicit config path wins, else by ecosystem (PARITY 2). It must
    // carry a product-info.json to index.
    let ide = ide::choose(config, ides, ecosystem);
    let ide_home = match ide {
        Some(i) if Path::new(&i.home).join("product-info.json").is_file() => {
            std::path::PathBuf::from(&i.home)
        }
        Some(i) => {
            terminal(
                RepoStatus::Skipped,
                &format!(
                    "IDE at {} has no product-info.json - check the ide setting",
                    i.home
                ),
                None,
            );
            return Outcome::Skipped;
        }
        None => {
            terminal(
                RepoStatus::Skipped,
                "no JetBrains IDE found for this project",
                None,
            );
            return Outcome::Skipped;
        }
    };

    // 4) fingerprint gate
    let fp = match fingerprint::compute(config, path, &branch, Some(&ide_home), ecosystem) {
        Ok(f) => f,
        Err(_) => {
            terminal(
                RepoStatus::Skipped,
                "could not compute fingerprint (git error?)",
                None,
            );
            return Outcome::Skipped;
        }
    };
    if !opts.force && fingerprint::read_stored(config, &repo_id).as_deref() == Some(fp.as_str()) {
        terminal(RepoStatus::UpToDate, "up to date", None);
        return Outcome::UpToDate;
    }

    // 5) open the per-repo log
    let log_path = indexer::new_log_path(config, &repo_id);
    let mut logf = match File::create(&log_path) {
        Ok(f) => f,
        Err(e) => {
            terminal(
                RepoStatus::Failed,
                &format!("could not open log: {e}"),
                None,
            );
            return Outcome::Failed;
        }
    };
    let log_path_str = log_path.to_string_lossy().into_owned();

    // 6) dependency install - skipped when the artifact dir exists and the lock/manifest hash
    // matches the last successful install (a composer install on a big monolith is minutes).
    let deps_hash = deps::dependency_state_hash(path, ecosystem);
    let deps_state = deps::state_file(config, &repo_id);
    if deps::artifacts_fresh(path, ecosystem, &deps_state, deps_hash.as_deref()) {
        let _ = writeln!(logf, "===== dependencies unchanged - install skipped =====");
    } else if let Some(cmd) = deps::install_command(config, path, ecosystem) {
        emit(RepoStatus::InstallingDeps, None);
        let _ = writeln!(
            logf,
            "===== dependency install: {} {} =====",
            cmd.program,
            cmd.args.join(" ")
        );
        let arg_refs: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let ok = {
            let sink = |line: &str| {
                let _ = writeln!(logf, "{line}");
                on_event(ProgressEvent {
                    repo_id: repo_id.clone(),
                    status: RepoStatus::InstallingDeps,
                    line: Some(line.to_string()),
                    message: None,
                    done: false,
                    log_path: None,
                });
            };
            proc::run_streamed_controlled(
                &cmd.program,
                &arg_refs,
                Some(path),
                true,
                Some(cancel),
                None,
                sink,
            )
        };
        match ok {
            Ok(r) if r.cancelled => {
                terminal(RepoStatus::Skipped, "cancelled", Some(log_path_str));
                return Outcome::Skipped;
            }
            Ok(r) if r.success => {
                if let Some(h) = &deps_hash {
                    let _ = fs::write(&deps_state, h);
                }
            }
            _ => {
                terminal(
                    RepoStatus::Failed,
                    "dependency install failed (see log)",
                    Some(log_path_str),
                );
                return Outcome::Failed;
            }
        }
    }

    if cancelled() {
        terminal(RepoStatus::Skipped, "cancelled", None);
        return Outcome::Skipped;
    }

    // 7) index, gated so at most index_concurrency generations share the data dir at once
    let _permit = match index_gate {
        Some(gate) => {
            emit(
                RepoStatus::Indexing,
                Some("waiting for an indexer slot".to_string()),
            );
            match gate.acquire(cancel) {
                Some(permit) => Some(permit),
                None => {
                    terminal(RepoStatus::Skipped, "cancelled", None);
                    return Outcome::Skipped;
                }
            }
        }
        None => None,
    };
    emit(RepoStatus::Indexing, None);
    let _ = writeln!(logf, "\n===== shared-index generation =====");
    let indexed = {
        let sink = |line: &str| {
            let _ = writeln!(logf, "{line}");
            on_event(ProgressEvent {
                repo_id: repo_id.clone(),
                status: RepoStatus::Indexing,
                line: Some(line.to_string()),
                message: None,
                done: false,
                log_path: None,
            });
        };
        indexer::run_index(config, path, &ide_home, Some(cancel), sink)
    };
    match indexed {
        Ok(r) if r.cancelled => {
            terminal(RepoStatus::Skipped, "cancelled", Some(log_path_str));
            return Outcome::Skipped;
        }
        Ok(r) if r.success => {}
        _ => {
            terminal(
                RepoStatus::Failed,
                "indexing failed (see log)",
                Some(log_path_str),
            );
            return Outcome::Failed;
        }
    }

    // 8) record state + mark needs_upload (cleared only after a successful upload). A failed
    // state write is not fatal but must be visible: it means a needless re-index on every run.
    let mut final_msg = String::from("indexed (pending upload)");
    if let Err(e) = fs::write(fingerprint::state_file(config, &repo_id), &fp) {
        final_msg.push_str(&format!(
            "; WARNING: could not store the fingerprint ({e}) - this repo will re-index every run"
        ));
    }
    let _ = File::create(config.needs_upload_marker());

    // 9) intellij.yaml: extract from the log, merge, and land per the VCS mode. Every failure in
    // this tail is non-fatal (the index is valid) but is surfaced in the terminal message.
    match std::fs::read_to_string(&log_path) {
        Ok(log_text) => match pr::write_merged(path, &log_text) {
            Ok(true) => {
                // The oracle warns when the generated file does not reference the public base
                // URL - the IDE would download from the wrong place (PARITY 12).
                if let Some(base) = config.public_base_url() {
                    let references_base =
                        pr::generated_yaml(path).is_some_and(|y| y.contains(&base));
                    if !references_base {
                        final_msg.push_str(
                            "; WARNING: intellij.yaml does not reference the public base URL",
                        );
                    }
                }
                match pr::handle(config, path, &repo_id, &branch) {
                    Ok(Some(res)) => {
                        final_msg.push_str("; ");
                        final_msg.push_str(&res.message);
                        if let Some(url) = res.url {
                            final_msg.push_str(" (");
                            final_msg.push_str(&url);
                            final_msg.push(')');
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        final_msg.push_str(&format!("; intellij.yaml VCS step failed: {e}"));
                    }
                }
            }
            Ok(false) => {
                final_msg.push_str("; WARNING: no intellij.yaml block found in the indexer output");
            }
            Err(e) => {
                final_msg.push_str(&format!("; WARNING: could not write intellij.yaml: {e}"));
            }
        },
        Err(e) => {
            final_msg.push_str(&format!("; WARNING: could not read the run log: {e}"));
        }
    }

    terminal(RepoStatus::UpToDate, &final_msg, Some(log_path_str));
    Outcome::Indexed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Serializes tests that exercise the process-global refresh gate.
    static GATE_TESTS: Mutex<()> = Mutex::new(());

    #[test]
    fn match_only_uses_basename_exact_or_substring() {
        let p = PathBuf::from("/repos/api-billing");
        assert!(match_only(&p, &["api-billing".to_string()], false));
        assert!(match_only(&p, &["billing".to_string()], false));
        assert!(!match_only(&p, &["orders".to_string()], false));
        assert!(!match_only(&p, &["".to_string()], false));
    }

    #[test]
    fn match_only_exact_never_matches_substrings() {
        let p = PathBuf::from("/repos/api-billing");
        assert!(match_only(&p, &["api-billing".to_string()], true));
        assert!(!match_only(&p, &["api".to_string()], true));
        assert!(!match_only(&p, &["billing".to_string()], true));
    }

    #[test]
    fn semaphore_serializes_when_one_permit() {
        let sem = Arc::new(Semaphore::new(1));
        let cancel = Arc::new(AtomicBool::new(false));
        let concurrent = Arc::new(Mutex::new((0usize, 0usize))); // (current, peak)

        let mut handles = Vec::new();
        for _ in 0..4 {
            let sem = Arc::clone(&sem);
            let cancel = Arc::clone(&cancel);
            let concurrent = Arc::clone(&concurrent);
            handles.push(thread::spawn(move || {
                let permit = sem.acquire(&cancel).unwrap();
                {
                    let mut c = concurrent.lock().unwrap();
                    c.0 += 1;
                    c.1 = c.1.max(c.0);
                }
                thread::sleep(Duration::from_millis(20));
                concurrent.lock().unwrap().0 -= 1;
                drop(permit);
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(
            concurrent.lock().unwrap().1,
            1,
            "never more than one holder"
        );
    }

    #[test]
    fn semaphore_acquire_gives_up_on_cancel() {
        let sem = Semaphore::new(1);
        let cancel = AtomicBool::new(false);
        let held = sem.acquire(&cancel).unwrap();
        cancel.store(true, Ordering::Relaxed);
        assert!(sem.acquire(&cancel).is_none(), "cancelled waiters bail out");
        drop(held);
    }

    #[test]
    fn summary_records_outcomes() {
        let mut s = RefreshSummary::default();
        s.record(Outcome::Indexed);
        s.record(Outcome::UpToDate);
        s.record(Outcome::Skipped);
        s.record(Outcome::Failed);
        s.record(Outcome::Indexed);
        assert_eq!(s.total, 5);
        assert_eq!(s.indexed, 2);
        assert_eq!(s.up_to_date, 1);
        assert_eq!(s.skipped, 1);
        assert_eq!(s.failed, 1);
    }

    #[test]
    fn refresh_refuses_to_run_while_the_file_lock_is_held() {
        let _serial = GATE_TESTS.lock().unwrap();
        let d = tempfile::tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        c.repos_dir = d.path().join("none").to_string_lossy().into_owned();
        c.cache_dir = d.path().join("cache").to_string_lossy().into_owned();
        std::fs::create_dir_all(&c.cache_dir).unwrap();

        let lock_path = std::path::Path::new(&c.cache_dir).join("refresh.lock");
        let held = std::fs::File::create(&lock_path).unwrap();
        let mut held_lock = fd_lock::RwLock::new(held);
        let _guard = held_lock.try_write().unwrap();

        let cancel = AtomicBool::new(false);
        let err = run_refresh(&c, &RefreshOptions::default(), &cancel, |_| {}).unwrap_err();
        assert!(
            err.to_string().contains("refresh lock"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn empty_repos_dir_yields_zero_summary() {
        let _serial = GATE_TESTS.lock().unwrap();
        let d = tempfile::tempdir().unwrap();
        let mut c = Config::defaults().unwrap();
        c.repos_dir = d.path().join("none").to_string_lossy().into_owned();
        c.cache_dir = d.path().join("cache").to_string_lossy().into_owned();
        let cancel = AtomicBool::new(false);
        let summary = run_refresh(&c, &RefreshOptions::default(), &cancel, |_| {}).unwrap();
        assert_eq!(summary.total, 0);
    }
}
