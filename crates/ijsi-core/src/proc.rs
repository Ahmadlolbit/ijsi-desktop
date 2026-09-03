//! Subprocess execution with merged, streamed output at low priority (PARITY 13).
//!
//! Heavy worker processes (dependency install, the indexer) run at lower priority where the OS
//! allows, and their combined stdout+stderr is streamed line by line so the caller can both append
//! to a per-repo log and emit live progress. stdout and stderr are merged at the OS level (a
//! single pipe) so line order matches the oracle's `>> log 2>&1`, keeping the indexer's contiguous
//! `intellij.yaml` block intact for later extraction.
//!
//! The controlled variant supports cancellation and a timeout: the child (and, on unix, its whole
//! process group - the indexer is a launcher script whose JVM must not be orphaned) is killed as
//! soon as the flag flips or the deadline passes.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::error::{CoreError, Result};

/// Outcome of a streamed command.
#[derive(Debug, Clone, Copy)]
pub struct ProcResult {
    pub success: bool,
    pub code: Option<i32>,
    /// The process was killed because the caller's cancel flag flipped.
    pub cancelled: bool,
    /// The process was killed because it outlived the timeout.
    pub timed_out: bool,
}

/// Wrap a command to run at low priority on unix (`nice -n 10 [ionice -c2 -n7] <cmd>`), matching
/// the oracle's `run_low_priority`. Falls back to the bare command when the helpers are absent or
/// the OS is not unix (Windows priority handling is a later refinement).
fn wrap_low_priority(program: &str, args: &[&str], low: bool) -> (String, Vec<String>) {
    if low && cfg!(unix) && which::which("nice").is_ok() {
        let mut chain = vec!["-n".to_string(), "10".to_string()];
        if which::which("ionice").is_ok() {
            chain.extend(["ionice", "-c2", "-n7"].iter().map(|s| s.to_string()));
        }
        chain.push(program.to_string());
        chain.extend(args.iter().map(|s| s.to_string()));
        return ("nice".to_string(), chain);
    }
    (
        program.to_string(),
        args.iter().map(|s| s.to_string()).collect(),
    )
}

/// Kill the child and, on unix, its whole process group (the child is spawned as a group leader,
/// so an indexer launcher's JVM dies with it instead of being orphaned).
fn kill_child(child: &mut Child) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let _ = child.kill();
}

/// Run `program args` in `cwd`, streaming each merged output line to `sink` (newline stripped).
/// Not cancellable; see [`run_streamed_controlled`].
pub fn run_streamed(
    program: &str,
    args: &[&str],
    cwd: Option<&Path>,
    low_priority: bool,
    sink: impl FnMut(&str),
) -> Result<ProcResult> {
    run_streamed_controlled(program, args, cwd, low_priority, None, None, sink)
}

/// Run `program args`, streaming output, killing the child when `cancel` flips or `timeout`
/// elapses. On a kill, `success` is false and the corresponding flag is set.
pub fn run_streamed_controlled(
    program: &str,
    args: &[&str],
    cwd: Option<&Path>,
    low_priority: bool,
    cancel: Option<&AtomicBool>,
    timeout: Option<Duration>,
    mut sink: impl FnMut(&str),
) -> Result<ProcResult> {
    let (prog, full_args) = wrap_low_priority(program, args, low_priority);

    let (reader, writer) = os_pipe::pipe().map_err(|e| CoreError::Process {
        cmd: prog.clone(),
        message: format!("pipe: {e}"),
    })?;
    let writer_err = writer.try_clone().map_err(|e| CoreError::Process {
        cmd: prog.clone(),
        message: format!("pipe clone: {e}"),
    })?;

    let mut cmd = Command::new(&prog);
    cmd.args(&full_args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::from(writer));
    cmd.stderr(Stdio::from(writer_err));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd.spawn().map_err(|e| CoreError::Process {
        cmd: prog.clone(),
        message: e.to_string(),
    })?;
    // Drop the parent's command (and thus its copies of the pipe write ends) so the reader sees
    // EOF once the child exits.
    drop(cmd);

    // A dedicated reader thread turns the blocking pipe into a channel the control loop can poll
    // alongside the cancel flag and the deadline.
    let (tx, rx) = mpsc::channel::<std::io::Result<String>>();
    let reader_thread = std::thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let started = Instant::now();
    let mut cancelled = false;
    let mut timed_out = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(line)) => sink(&line),
            Ok(Err(e)) => {
                let _ = reader_thread.join();
                let _ = child.wait();
                return Err(CoreError::Process {
                    cmd: prog.clone(),
                    message: format!("read: {e}"),
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let should_cancel = !cancelled && cancel.is_some_and(|c| c.load(Ordering::Relaxed));
                if should_cancel {
                    cancelled = true;
                    kill_child(&mut child);
                }
                let should_time_out =
                    !cancelled && !timed_out && timeout.is_some_and(|t| started.elapsed() > t);
                if should_time_out {
                    timed_out = true;
                    kill_child(&mut child);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = reader_thread.join();

    let status = child.wait().map_err(|e| CoreError::Process {
        cmd: prog.clone(),
        message: e.to_string(),
    })?;
    Ok(ProcResult {
        success: status.success() && !cancelled && !timed_out,
        code: status.code(),
        cancelled,
        timed_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn streams_merged_stdout_and_stderr() {
        let mut lines = Vec::new();
        let r = run_streamed(
            "sh",
            &["-c", "printf 'out1\\nout2\\n'; printf 'err1\\n' 1>&2"],
            None,
            false,
            |l| lines.push(l.to_string()),
        )
        .unwrap();
        assert!(r.success);
        assert!(lines.contains(&"out1".to_string()));
        assert!(lines.contains(&"out2".to_string()));
        assert!(lines.contains(&"err1".to_string()));
    }

    #[test]
    #[cfg(unix)]
    fn reports_failure_exit_code() {
        let r = run_streamed("sh", &["-c", "exit 7"], None, false, |_| {}).unwrap();
        assert!(!r.success);
        assert_eq!(r.code, Some(7));
    }

    #[test]
    #[cfg(unix)]
    fn cancel_kills_a_running_child_quickly() {
        use std::sync::Arc;

        let cancel = Arc::new(AtomicBool::new(false));
        let flipper = {
            let cancel = Arc::clone(&cancel);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                cancel.store(true, Ordering::Relaxed);
            })
        };

        let started = Instant::now();
        let r = run_streamed_controlled(
            "sh",
            &["-c", "sleep 30"],
            None,
            false,
            Some(&cancel),
            None,
            |_| {},
        )
        .unwrap();
        flipper.join().unwrap();

        assert!(r.cancelled);
        assert!(!r.success);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "kill must not wait for the child's natural exit"
        );
    }

    #[test]
    #[cfg(unix)]
    fn timeout_kills_a_running_child() {
        let started = Instant::now();
        let r = run_streamed_controlled(
            "sh",
            &["-c", "sleep 30"],
            None,
            false,
            None,
            Some(Duration::from_millis(300)),
            |_| {},
        )
        .unwrap();
        assert!(r.timed_out);
        assert!(!r.success);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn wrap_low_priority_passthrough_when_disabled() {
        let (p, a) = wrap_low_priority("composer", &["install"], false);
        assert_eq!(p, "composer");
        assert_eq!(a, vec!["install"]);
    }
}
