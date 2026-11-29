//! A child process held still while a test reads its memory through
//! /proc, for the tests that look for secrets in a program's memory:
//! tests/l8_crypto.rs (`found_in_memory`) and tests/l8_tls_handshake.rs
//! (`occurrences`). A running program's threads may unmap memory between
//! the test's read of /proc/<pid>/maps and its read of that memory, as the
//! Rust lsc's build of tests/l8_crypto/secrets.lsc does after it prints
//! `ready`, and a range that could not be read could hide a copy of a
//! secret. Stopped, the program changes no mapping,
//! so each scan fails on any range it cannot read instead of skipping it.

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Process `pid`, a child of this one, stopped with SIGSTOP until this is
/// dropped, which continues it with SIGCONT, also when a check fails while
/// it is stopped. `new` returns once each of its threads has stopped, so
/// its mappings hold still while the test reads them.
pub struct Stopped(u32);

impl Stopped {
    // x86_64 and arm64 Linux number them alike.
    const SIGSTOP: i32 = 19;
    const SIGCONT: i32 = 18;

    pub fn new(pid: u32) -> Stopped {
        assert_eq!(unsafe { kill(pid as i32, Self::SIGSTOP) }, 0, "cannot stop process {pid}");
        let stopped = Stopped(pid);
        let start = std::time::Instant::now();
        loop {
            let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).unwrap();
            let all = tasks.into_iter().all(|task| {
                let stat = std::fs::read_to_string(task.unwrap().path().join("stat")).unwrap_or_default();
                // The state is the field after the command, which ends at the
                // last `)`: `T` stopped, or `t` held by a tracer, as a
                // thread of a program that strace follows shows its stop
                // (a Bazel trace tool runs the suite under strace).
                // Either way it runs no code.
                stat.rsplit_once(')').is_some_and(|(_, rest)| {
                    let state = rest.trim_start();
                    state.starts_with('T') || state.starts_with('t')
                })
            });
            if all {
                return stopped;
            }
            assert!(
                start.elapsed() < std::time::Duration::from_secs(30),
                "process {pid}'s threads did not stop"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

impl Drop for Stopped {
    fn drop(&mut self) {
        unsafe { kill(self.0 as i32, Self::SIGCONT) };
    }
}
