//! An lsc2 command a test owns, and the process helpers it uses:
//! tests/compiler_lsc2_run.rs and tests/compiler_lsc2_test.rs, whose tests
//! of the compiler children that `lsc2Pair` runs (the build, then the
//! check only where the build fails) hold each child stopped (SIGSTOP) to
//! see which runs and in what order. The externs here have
//! the run test's own signatures, so clippy's
//! `clashing_extern_declarations` holds.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

unsafe extern "C" {
    safe fn kill(pid: i32, signum: i32) -> i32;
    #[link_name = "signal"]
    safe fn signal_default(signum: i32, handler: usize) -> usize;
    fn syscall(number: std::ffi::c_long, ...) -> std::ffi::c_long;
}

/// SIGKILL to the process group `group`, through tests/cpu_limit/mod.rs's
/// `kill_group`, which refuses a group of 1 or less.
pub fn kill_group(group: u32) {
    crate::cpu_limit::kill_group(group as i32);
}

/// `signal` to process `pid`, as kill(2): true where it was sent.
pub fn signal_pid(pid: i32, signal: i32) -> bool {
    kill(pid, signal) == 0
}

/// The children of `parent` by `pgrep -P`, none where it can't run.
fn pgrep_children(parent: u32) -> Vec<i32> {
    let pgrep = Command::new("pgrep").arg("-P").arg(parent.to_string()).output();
    let Ok(output) = pgrep else { return Vec::new() };
    String::from_utf8_lossy(&output.stdout).lines().filter_map(|line| line.trim().parse().ok()).collect()
}

/// A handle on the process `pid` (pidfd_open(2), number 434 on x86_64
/// Linux) if it is `parent`'s child, or None. A signal through the handle
/// reaches that process alone, never one that takes its pid after its
/// reap, which a `kill(pid, ...)` could reach. lsc2 reaps its program on a
/// thread of its own (runtime/processes.lsc), so a pid from `pgrep -P` may
/// be free, or another's, by the time the handle is taken. The handle comes
/// first; then /proc says whose child the process with that pid is; then a
/// signal 0 through the handle finds its process not yet reaped. A pid
/// isn't given out again before its process is reaped, so the process /proc
/// spoke of was the handle's.
pub fn child_handle(parent: u32, pid: i32) -> Option<std::os::fd::OwnedFd> {
    let flags: std::ffi::c_long = 0;
    // SAFETY: pidfd_open takes a pid and flags 0, and returns a new
    // descriptor or -1 (`syscall` is declared above).
    let fd = unsafe { syscall(434, std::ffi::c_long::from(pid), flags) };
    if fd < 0 {
        return None;
    }
    // SAFETY: the descriptor is new, and this handle alone owns it.
    let handle: std::os::fd::OwnedFd = unsafe { std::os::fd::FromRawFd::from_raw_fd(fd as i32) };
    // /proc/<pid>/stat: the pid, the name in parentheses, the state, then
    // the parent's pid. The name may hold spaces and parentheses, so the
    // fields after it start at its last `)`.
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let ppid: u32 = stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()?;
    (ppid == parent && signal_handle(&handle, 0)).then_some(handle)
}

/// pidfd_send_signal(2) (number 424): `signal` to the process `handle`
/// names; false once it has ended and been reaped.
pub fn signal_handle(handle: &std::os::fd::OwnedFd, signal: i32) -> bool {
    let fd = std::os::fd::AsRawFd::as_raw_fd(handle);
    let flags: std::ffi::c_long = 0;
    // SAFETY: pidfd_send_signal takes the descriptor, a signal, no info
    // and flags 0.
    unsafe {
        syscall(
            424,
            std::ffi::c_long::from(fd),
            std::ffi::c_long::from(signal),
            std::ptr::null::<u8>(),
            flags,
        ) == 0
    }
}

/// The command line of process `pid`, its words joined by spaces, or ""
/// once it has gone.
pub fn command_line(pid: i32) -> String {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|bytes| String::from_utf8_lossy(&bytes).replace('\0', " "))
        .unwrap_or_default()
}

/// The children of `pid`, read from each of its threads' `children` file
/// in /proc, which needs no `pgrep` start, so a child that lives a few
/// milliseconds is still seen; `pgrep -P` where the kernel has no such
/// file.
pub fn children_now(pid: u32) -> Vec<i32> {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else { return pgrep_children(pid) };
    let mut found = Vec::new();
    for task in tasks.flatten() {
        match std::fs::read_to_string(task.path().join("children")) {
            Ok(listed) => found.extend(listed.split_whitespace().filter_map(|word| word.parse::<i32>().ok())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return pgrep_children(pid),
            Err(_) => {}
        }
    }
    found
}

/// An lsc2 command (`lsc2 run`, `lsc2 test`) a test started in a process
/// group of its own, with SIGINT at its default (a test run from a shell
/// job that ignores SIGINT would else pass the ignore on), its standard
/// output and error to files in `dir`, and handles on the children of it
/// that the test stopped. It also holds a guard, a `sleep` in lsc2's group
/// whose parent is the test, so the group is never orphaned when lsc2
/// ends (`spawn_guarded`). lsc2 is never reaped while it is owned, so its
/// group's number stays its own. On drop, Owned sends SIGKILL to lsc2's
/// process group and each retained child handle, waits up to 10 seconds to
/// reap lsc2, then kills and reaps the guard; `finish` kills the group once
/// lsc2 has ended, then reaps lsc2 and the guard. Test programs run in separate process groups and
/// rely on testShell's watchdog after lsc2 dies.
pub struct Owned {
    lsc2: Option<std::process::Child>,
    guard: Option<std::process::Child>,
    pub handles: Vec<std::os::fd::OwnedFd>,
    pub out: PathBuf,
    err: PathBuf,
    word: &'static str,
    gone_at_exit: Vec<bool>,
    program: std::ffi::OsString,
}

/// SIGSTOP and SIGCONT on Linux, x86_64 and arm64 alike.
pub const SIGSTOP: i32 = 19;
pub const SIGCONT: i32 = 18;

/// The state letter of process `pid` in /proc/<pid>/stat (`T` stopped,
/// `Z` ended and not reaped), or ' ' where it is gone.
pub fn state_of(pid: &str) -> char {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return ' ' };
    let rest = stat.rsplit_once(')').map(|(_, rest)| rest).unwrap_or("");
    rest.trim_start().chars().next().unwrap_or(' ')
}

/// The pid a pidfd names, from /proc/self/fdinfo.
pub fn handle_pid(handle: &std::os::fd::OwnedFd) -> String {
    let fd = std::os::fd::AsRawFd::as_raw_fd(handle);
    let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{fd}")).unwrap_or_default();
    info.lines().find_map(|l| l.strip_prefix("Pid:")).unwrap_or("").trim().to_string()
}

impl Owned {
    /// `command`, an lsc2 `word` (`run`, `test`), started and owned, with
    /// its guard (`spawn_guarded`, `sleep 3600`).
    pub fn spawn(command: &mut Command, dir: &Path, word: &'static str) -> Owned {
        Owned::spawn_guarded(command, dir, word, &mut Command::new("sleep"), &["3600"])
    }

    /// `spawn`, with `guard` and its `args` as the guard; the harness's own
    /// tests give one that cannot start or that ends at once.
    pub fn spawn_guarded(
        command: &mut Command,
        dir: &Path,
        word: &'static str,
        guard: &mut Command,
        args: &[&str],
    ) -> Owned {
        let out = dir.join("lsc2.out");
        let err = dir.join("lsc2.err");
        command.stdout(std::fs::File::create(&out).unwrap()).stderr(std::fs::File::create(&err).unwrap());
        std::os::unix::process::CommandExt::process_group(command, 0);
        // SAFETY: signal(2) is async-signal-safe, and only it runs between
        // fork and exec, after any step the caller's `command` already had
        // (`crashing`'s setrlimit(2): one system call that takes no lock and
        // allocates nothing, though POSIX's async-signal-safe list does not
        // name it).
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(command, || {
                signal_default(2, 0);
                Ok(())
            });
        }
        let program = command.get_program().to_owned();
        let started = command.spawn().unwrap();
        // Owned requires a live guard in lsc2's group through the
        // pre-cleanup observation; its parent is the test in another group
        // of the same session, preventing orphan-group SIGHUP/SIGCONT when
        // lsc2 exits. lsc2 is owned first,
        // so a guard that cannot start panics with lsc2 still cleaned up.
        let id = started.id() as i32;
        let mut owned = Owned {
            lsc2: Some(started),
            guard: None,
            handles: Vec::new(),
            out,
            err,
            word,
            gone_at_exit: Vec::new(),
            program,
        };
        guard.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        std::os::unix::process::CommandExt::process_group(guard, id);
        match guard.spawn() {
            Ok(child) => owned.guard = Some(child),
            Err(error) => panic!("Owned: the guard did not start: {error}"),
        }
        owned
    }

    /// Whether the guard has ended (the harness's own tests).
    pub fn guard_ended(&mut self) -> bool {
        self.guard.as_mut().is_some_and(|guard| matches!(guard.try_wait(), Ok(Some(_))))
    }

    /// Panics unless the guard is still running.
    pub fn assert_guard(&mut self) {
        let alive = self.guard.as_mut().is_some_and(|guard| matches!(guard.try_wait(), Ok(None)));
        assert!(alive, "Owned: the guard ended, so lsc2's group may have been orphaned");
    }

    pub fn pid(&self) -> u32 {
        self.lsc2.as_ref().unwrap().id()
    }

    /// Whether the child at `index` is stopped now.
    pub fn stopped(&self, index: usize) -> bool {
        state_of(&handle_pid(&self.handles[index])) == 'T'
    }

    /// Sends SIGSTOP to `handle`'s process and waits up to 1 s to see it
    /// stopped: false where it ended first or did not stop within 1 s.
    fn stop(handle: &std::os::fd::OwnedFd) -> bool {
        if !signal_handle(handle, SIGSTOP) {
            return false;
        }
        let pid = handle_pid(handle);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            match state_of(&pid) {
                'T' => return true,
                'Z' | ' ' => return false,
                _ => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        false
    }

    /// A handle on lsc2's next compiler child, by its index in `handles`:
    /// a child that runs lsc2's own executable with a first word that is
    /// not empty and not lsc2's own (`run`, `test`), and is not a child
    /// already held; None where lsc2 ends or `deadline` comes first.
    /// `child` stops each candidate, validates its executable and
    /// arguments while stopped, and resumes rejected candidates. It
    /// returns the child stopped; the test can then read its first word
    /// (`first_word`), resume it or end it.
    pub fn child(&mut self, deadline: Instant) -> Option<usize> {
        let parent = self.pid();
        let compiler = std::fs::read_link(format!("/proc/{parent}/exe")).ok()?;
        while Instant::now() < deadline {
            if self.exited() {
                return None;
            }
            for pid in children_now(parent) {
                // A child already held stays stopped. A held child's pid
                // is its own until it is reaped, which a signal 0 through
                // its handle finds.
                let pid_word = pid.to_string();
                if self.handles.iter().any(|h| handle_pid(h) == pid_word && signal_handle(h, 0)) {
                    continue;
                }
                // After stopping a candidate, read its executable and
                // command line; resume and skip it unless both identify a
                // compiler child. Stopped, it can no longer exec, so what
                // is read now is final.
                let Some(handle) = child_handle(parent, pid) else { continue };
                if !Owned::stop(&handle) {
                    continue;
                }
                let words = command_line(pid);
                let word = words.split(' ').nth(1);
                let ours = std::fs::read_link(format!("/proc/{pid}/exe")).ok().as_ref() == Some(&compiler);
                // Until it executes, a child started by vfork shows lsc2's
                // own command line, `run` or `test` and all; a program lsc2
                // runs is another executable. A program with no arguments
                // shows one word and a trailing space, so an empty second
                // word is no word. Under lsc2 test, holding a compiler
                // child stopped keeps the test's shell and program from
                // starting.
                let wanted = ours && word.is_some_and(|w| !w.is_empty()) && word != Some(self.word);
                if !wanted {
                    signal_handle(&handle, SIGCONT);
                    continue;
                }
                self.handles.push(handle);
                return Some(self.handles.len() - 1);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    }

    /// The first word after the program of the held child at `index`
    /// (`--warnings-to` for lsc2Pair's build, `--target` for a node
    /// test's build, `check` for the check), read while it is stopped, or
    /// "" once it has gone.
    pub fn first_word(&self, index: usize) -> String {
        let pid: i32 = handle_pid(&self.handles[index]).parse().unwrap_or(0);
        command_line(pid).split(' ').nth(1).unwrap_or("").to_string()
    }

    /// Panics where lsc2 starts another compiler child (`child`) before
    /// `wait` has passed or lsc2 has ended; `what` says which child the
    /// test held meanwhile. The child found stays held, so the drop ends
    /// it.
    pub fn assert_no_child(&mut self, wait: Duration, what: &str) {
        if let Some(index) = self.child(Instant::now() + wait) {
            panic!("{what}: lsc2 started a second compiler child, `{}`", self.first_word(index));
        }
    }

    pub fn resume(&self, index: usize) {
        signal_handle(&self.handles[index], SIGCONT);
    }

    /// Whether the child at `index` has signal `signal` pending, read from
    /// /proc: a stopped child keeps a SIGTERM pending until it resumes.
    pub fn pending(&self, index: usize, signal: i32) -> bool {
        let pid = handle_pid(&self.handles[index]);
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else { return false };
        let bit = 1u64 << (signal - 1);
        let masks = status.lines().filter_map(|l| l.strip_prefix("SigPnd:").or(l.strip_prefix("ShdPnd:")));
        masks.map(|mask| u64::from_str_radix(mask.trim(), 16).unwrap_or(0)).any(|m| m & bit != 0)
    }

    /// Whether the child has ended and been reaped: the observation saved
    /// by finish before cleanup, or its current state before finish. With
    /// the guard verified alive, lsc2's exit cannot trigger orphan-group
    /// SIGHUP/SIGCONT, so a held child is gone at that observation only if
    /// lsc2 ended it.
    pub fn gone(&self, index: usize) -> bool {
        match self.gone_at_exit.get(index) {
            Some(gone) => *gone,
            None => !signal_handle(&self.handles[index], 0),
        }
    }

    /// lsc2's output once it exits; a panic at `deadline`, after which the
    /// drop kills its process group, where the guard has ended
    /// (`assert_guard`), or where a fault signal killed lsc2
    /// (`cpu_limit::check_fault`). Its output is in files, so reading it
    /// never waits on a process that still holds a pipe.
    pub fn finish(&mut self, deadline: Instant, what: &str) -> Output {
        while !self.exited() {
            assert!(Instant::now() < deadline, "{what}: lsc2 still runs at its deadline");
            std::thread::sleep(Duration::from_millis(5));
        }
        // With the guard verified alive, lsc2's exit cannot trigger
        // orphan-group SIGHUP/SIGCONT.
        self.assert_guard();
        // After observing lsc2's exit, record which held children are gone
        // before killing the group.
        self.gone_at_exit = self.handles.iter().map(|handle| !signal_handle(handle, 0)).collect();
        // lsc2 has ended and is not reaped, so its group's number is still
        // its own: what it left in the group goes, then lsc2 is reaped.
        let mut child = self.lsc2.take().unwrap();
        kill_group(child.id());
        let status = child.wait().unwrap();
        if let Some(mut guard) = self.guard.take() {
            let _ = guard.kill();
            let _ = guard.wait();
        }
        let stdout = std::fs::read(&self.out).unwrap_or_default();
        let stderr = std::fs::read(&self.err).unwrap_or_default();
        let output = Output { status, stdout, stderr };
        // A crash is never a flake: a fault signal
        // that killed lsc2 fails the test, as in `cpu_limit::run`.
        crate::cpu_limit::check_fault(&self.program, &output);
        output
    }
}

impl Owned {
    /// Whether lsc2 has ended, leaving it unreaped (tests/cpu_limit/mod.rs's
    /// `exited`, waitid(2) with `WNOWAIT`), so its process id, its group's,
    /// stays its own until `finish` or the drop reaps it; a waitid error
    /// fails the test.
    pub fn exited(&self) -> bool {
        let Some(child) = self.lsc2.as_ref() else { return true };
        crate::cpu_limit::exited(child.id() as i32).unwrap_or_else(|error| panic!("waitid on lsc2: {error}"))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // lsc2 is reaped only below (or by `finish`, which clears it), so
        // while it is here its group's number is still its own.
        if let Some(child) = self.lsc2.as_ref() {
            kill_group(child.id());
        }
        for handle in &self.handles {
            signal_handle(handle, 9);
        }
        let mut ended = None;
        if let Some(mut child) = self.lsc2.take() {
            let _ = child.kill();
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(10) {
                match child.try_wait() {
                    Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                    Ok(Some(status)) => {
                        ended = Some(status);
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        if let Some(mut guard) = self.guard.take() {
            let _ = guard.kill();
            let _ = guard.wait();
        }
        // A crash is never a flake, on this path
        // too: once the guard is reaped, a fault signal that killed lsc2
        // before the kill above fails the test, or, while a panic already
        // unwinds (a failed assertion, `child` finding no child), is printed
        // with `FAULT_MARKER` beside it, since a second panic would abort.
        if let Some(status) = ended
            && let Some(line) = crate::cpu_limit::fault_line(&self.program, &status)
        {
            if std::thread::panicking() {
                eprintln!("{line}");
            } else {
                panic!("{line}");
            }
        }
    }
}

/// A padded program for the compiler children's tests: `head`, then 3000
/// small functions, so the check and the build each take a while.
pub fn padded(head: &str) -> String {
    let mut text = head.to_string();
    for n in 0..3000 {
        text.push_str(&format!("\npub fn pad{n}(x: int) -> int:\n  x.add({n}, wrap)\n"));
    }
    text
}
