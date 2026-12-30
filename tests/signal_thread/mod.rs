//! Linux: holds a native program's M13 signal thread (`signalMain` in
//! runtime/signals.lsc) in a ptrace stop. A program that holds `signals`
//! blocks SIGHUP, SIGINT and SIGTERM on every thread but that one, which
//! waits for them in `sigsuspend`. While it is held, a signal sent to the
//! program stays pending, untaken, as it does on a loaded machine when that
//! thread has not run yet; the rest of the program runs on.
//!
//! A ptrace tracer is a thread: `Held::hold`, `Held::release` and the drop
//! of a `Held` must all run on one thread. The test process is the
//! program's parent, as Yama's ptrace_scope 1 requires.

#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

const PTRACE_DETACH: i32 = 17;
const PTRACE_SEIZE: i32 = 0x4206;
const PTRACE_INTERRUPT: i32 = 0x4207;
const WALL: i32 = 0x4000_0000;
const SIGINT_BIT: u64 = 1 << (2 - 1);

unsafe extern "C" {
    fn ptrace(request: i32, ...) -> i64;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
}

/// A thread's state letter and blocked set, from /proc; `None` once it has
/// ended.
fn thread_state(pid: u32, tid: i32) -> Option<(char, u64)> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/task/{tid}/status")).ok()?;
    let field = |name: &str| status.lines().find_map(|line| line.strip_prefix(name)).map(str::trim);
    let state = field("State:")?.chars().next()?;
    let blocked = u64::from_str_radix(field("SigBlk:")?, 16).ok()?;
    Some((state, blocked))
}

/// The one thread of `pid` that does not block SIGINT: the signal thread,
/// in `sigsuspend`.
fn signal_thread(pid: u32) -> i32 {
    let start = Instant::now();
    loop {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(format!("/proc/{pid}/task")).unwrap() {
            let Ok(tid) = entry.unwrap().file_name().to_string_lossy().parse::<i32>() else { continue };
            if thread_state(pid, tid).is_some_and(|(_, blocked)| blocked & SIGINT_BIT == 0) {
                found.push(tid);
            }
        }
        if let [tid] = found.as_slice() {
            return *tid;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{pid} has no single signal thread: {found:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub struct Held {
    pid: u32,
    tid: i32,
    attached: bool,
}

impl Held {
    /// Stops `pid`'s signal thread. `None` when this machine refuses ptrace
    /// (EPERM) and neither `CI` nor `LSC_CI_HOME` is set and non-empty; on CI
    /// that fails instead.
    pub fn hold(pid: u32) -> Option<Held> {
        let tid = signal_thread(pid);
        // SAFETY: ptrace(2) with integer arguments; no memory is passed.
        if unsafe { ptrace(PTRACE_SEIZE, tid, 0usize, 0usize) } != 0 {
            let error = std::io::Error::last_os_error();
            assert!(
                error.raw_os_error() == Some(1) && !crate::ci::on_ci(),
                "PTRACE_SEIZE of {pid}'s signal thread {tid}: {error}"
            );
            eprintln!("this machine refuses ptrace ({error}): the signal thread runs freely");
            return None;
        }
        let held = Held { pid, tid, attached: true };
        // SAFETY: as above.
        let interrupted = unsafe { ptrace(PTRACE_INTERRUPT, tid, 0usize, 0usize) };
        assert_eq!(interrupted, 0, "PTRACE_INTERRUPT: {}", std::io::Error::last_os_error());
        let mut status = 0;
        // SAFETY: `status` is a valid i32 for the call's duration.
        let waited = unsafe { waitpid(tid, &mut status, WALL) };
        assert_eq!(waited, tid, "waitpid: {}", std::io::Error::last_os_error());
        assert_eq!(status & 0xff, 0x7f, "the signal thread did not stop: {status:#x}");
        Some(held)
    }

    /// Lets the thread run, and waits until it sleeps in `sigsuspend` again,
    /// having taken any signal that was pending, or until the program has
    /// ended.
    pub fn release(mut self) {
        self.detach();
        let start = Instant::now();
        loop {
            match thread_state(self.pid, self.tid) {
                Some(('S', blocked)) if blocked & SIGINT_BIT == 0 => return,
                Some(('Z' | 'X', _)) | None => return,
                _ => {}
            }
            assert!(start.elapsed() < Duration::from_secs(10), "the signal thread never waited again");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn detach(&mut self) {
        if std::mem::replace(&mut self.attached, false) {
            // SAFETY: as in `hold`; the thread is in its ptrace stop.
            unsafe { ptrace(PTRACE_DETACH, self.tid, 0usize, 0usize) };
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.detach();
    }
}
