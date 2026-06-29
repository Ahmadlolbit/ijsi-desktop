//! Subprocess execution with merged, streamed output at low priority (PARITY 13).
//!
//! Heavy worker processes (dependency install, the indexer) run at lower priority where the OS
//! allows, and their combined stdout+stderr is streamed line by line so the caller can both append
//! to a per-repo log and emit live progress. stdout and stderr are merged at the OS level (a
//! single pipe) so line order matches the oracle's `>> log 2>&1`, keeping the indexer's contiguous
//! `intellij.yaml` block intact for later extraction.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{CoreError, Result};

/// Outcome of a streamed command.
#[derive(Debug, Clone, Copy)]
pub struct ProcResult {
    pub success: bool,
    pub code: Option<i32>,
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

/// Run `program args` in `cwd`, streaming each merged output line to `sink` (newline stripped).
/// Returns whether the process exited successfully.
pub fn run_streamed(
    program: &str,
    args: &[&str],
    cwd: Option<&Path>,
    low_priority: bool,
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

    let mut child = cmd.spawn().map_err(|e| CoreError::Process {
        cmd: prog.clone(),
        message: e.to_string(),
    })?;
    // Drop the parent's command (and thus its copies of the pipe write ends) so the reader sees
    // EOF once the child exits.
    drop(cmd);

    let buf = BufReader::new(reader);
    for line in buf.lines() {
        let line = line.map_err(|e| CoreError::Process {
            cmd: prog.clone(),
            message: format!("read: {e}"),
        })?;
        sink(&line);
    }

    let status = child.wait().map_err(|e| CoreError::Process {
        cmd: prog.clone(),
        message: e.to_string(),
    })?;
    Ok(ProcResult {
        success: status.success(),
        code: status.code(),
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
    fn wrap_low_priority_passthrough_when_disabled() {
        let (p, a) = wrap_low_priority("composer", &["install"], false);
        assert_eq!(p, "composer");
        assert_eq!(a, vec!["install"]);
    }
}
