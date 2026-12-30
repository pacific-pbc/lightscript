//! A program started and held as its exec ends, before it runs a line of
//! its own, so a test can rename another file over its path while it runs
//! (as an install or an autoroll does) and only then let it go: the kernel
//! then names its file "<path> (deleted)" in /proc/<pid>/exe from its
//! first instruction on, with no race against how fast it starts.
//!
//! The hold is ptrace's: the child asks to be traced (PTRACE_TRACEME) just
//! before its exec, so the kernel stops it with SIGTRAP once the exec is
//! done, and the test detaches (PTRACE_DETACH), which lets it run on with
//! no signal. Where the host refuses ptrace (Yama's ptrace_scope 3, or a
//! seccomp filter), `held` gives `None` and the test says it skipped,
//! unless `CI` or `LSC_CI_HOME` is set and non-empty (as our CI sets them for
//! every test part and the Bazel lane): then `held` panics instead, so a
//! runner that refuses ptrace can't pass these tests silently (nextest hides
//! a passing test's output).
#![allow(dead_code)]

// support/ci.rs, loaded once at each test binary's crate root.
use crate::ci;

use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};

unsafe extern "C" {
    fn ptrace(request: i32, ...) -> i64;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
}

const PTRACE_TRACEME: i32 = 0;
const PTRACE_DETACH: i32 = 17;
const SIGTRAP: i32 = 5;

/// Whether a refusal of ptrace must fail the test (`CI` or `LSC_CI_HOME` is
/// set and non-empty).
fn required() -> bool {
    ci::on_ci()
}

/// Says the test skipped, or, where ptrace is required, panics.
fn refused(why: &str, required: bool) {
    assert!(!required, "{why}, and `CI` or `LSC_CI_HOME` is set");
    eprintln!("skip: {why}");
}

/// `command`, started with its output piped and held at the end of its
/// exec; `between` runs while it is held, with its pid; then it runs to
/// its end: its output. `None` where ptrace is refused and neither `CI` nor
/// `LSC_CI_HOME` is set and non-empty (with either set and non-empty, a
/// refusal panics). A start that meets "Text file
/// busy" (another test's fork still holds a copy open for writing) is
/// tried again.
pub fn held(command: &mut Command, between: impl FnOnce(u32)) -> Option<Output> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Safety: the hook makes one system call, which is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if ptrace(PTRACE_TRACEME, 0i32, 0usize, 0usize) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = None;
    for _ in 0..100 {
        match command.spawn() {
            Ok(started) => {
                child = Some(started);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            Err(e) if e.raw_os_error() == Some(1) => {
                refused(&format!("this host refuses ptrace (PTRACE_TRACEME: {e})"), required());
                return None;
            }
            Err(e) => panic!("{:?} did not start: {e}", command.get_program()),
        }
    }
    let child = child.expect("the program's file stayed busy");
    let pid = child.id() as i32;
    let mut status = 0i32;
    // Safety: `status` is a live i32; the pid is this process's child.
    let waited = unsafe { waitpid(pid, &mut status, 0) };
    assert_eq!(waited, pid, "waitpid: {}", std::io::Error::last_os_error());
    let stopped = status & 0xff == 0x7f && (status >> 8) & 0xff == SIGTRAP;
    assert!(stopped, "the child was not held at its exec: wait status {status:#x}");
    between(child.id());
    // Safety: the child is traced by this process and stopped.
    let detached = unsafe { ptrace(PTRACE_DETACH, pid, 0usize, 0usize) };
    assert_eq!(detached, 0, "PTRACE_DETACH: {}", std::io::Error::last_os_error());
    Some(child.wait_with_output().unwrap())
}

/// Whether the kernel names process `pid`'s file deleted: renamed over or
/// removed since it started.
pub fn named_deleted(pid: u32) -> bool {
    let link = std::fs::read_link(format!("/proc/{pid}/exe")).unwrap();
    link.to_string_lossy().ends_with(" (deleted)")
}

#[cfg(test)]
mod tests {
    #[test]
    #[should_panic(expected = "and `CI` or `LSC_CI_HOME` is set")]
    fn a_refusal_fails_where_ptrace_is_required() {
        super::refused("this host refuses ptrace (test)", true);
    }

    #[test]
    fn a_refusal_skips_where_ptrace_is_not_required() {
        super::refused("this host refuses ptrace (test)", false);
    }
}
