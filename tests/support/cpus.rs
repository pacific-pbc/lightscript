//! The CPUs this process may use, and `taskset` to pin a test's work to
//! some of them, for tests that need a few CPUs shared by busy work or
//! count the CPUs they may use: tests/many_waiters.rs,
//! tests/proc_start_busy.rs, tests/lazy_memory.rs, tests/e2_allocator.rs
//! and tests/compiler_lsc_test.rs use it. Linux only, for /proc.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::process::Command;

/// The CPUs this process may use, in order, from /proc/self/status's
/// `Cpus_allowed_list` ("0-15" or "0,2,4-7"); None where it cannot read
/// the list or a part of it is not a CPU or a range.
pub fn allowed() -> Option<Vec<usize>> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_list(status.lines().find_map(|line| line.strip_prefix("Cpus_allowed_list:"))?)
}

/// A CPU list as the kernel writes it ("0-15" or "0,2,4-7"), each CPU in
/// order; None where a part is not a CPU or a range.
pub fn parse_list(list: &str) -> Option<Vec<usize>> {
    let mut cpus = Vec::new();
    for part in list.trim().split(',') {
        let (first, last) = match part.split_once('-') {
            Some((first, last)) => (first.parse::<usize>().ok()?, last.parse::<usize>().ok()?),
            None => (part.parse::<usize>().ok()?, part.parse::<usize>().ok()?),
        };
        cpus.extend(first..=last);
    }
    Some(cpus)
}

/// How many CPUs this process may use (`allowed`).
pub fn count() -> Option<usize> {
    allowed().map(|cpus| cpus.len())
}

/// The first `n` CPUs this process may use, as a list for `taskset -c`;
/// fewer where it has fewer, and None where it cannot read them.
pub fn first_cpus(n: usize) -> Option<String> {
    let cpus: Vec<String> = allowed()?.into_iter().take(n).map(|cpu| cpu.to_string()).collect();
    if cpus.is_empty() { None } else { Some(cpus.join(",")) }
}

/// The first `n` CPUs this process may use, as `first_cpus` gives them,
/// or None where it has fewer than `n`.
pub fn exactly_first_cpus(n: usize) -> Option<String> {
    if allowed()?.len() < n { None } else { first_cpus(n) }
}

/// A command pinned to `cpus` by `taskset`, or the command as it is where
/// there is no CPU list.
pub fn pinned(cpus: Option<&str>, program: impl AsRef<OsStr>) -> Command {
    match cpus {
        Some(cpus) => {
            let mut cmd = Command::new("taskset");
            cmd.arg("-c").arg(cpus).arg(program);
            cmd
        }
        None => Command::new(program),
    }
}

/// Whether `taskset` runs here.
pub fn have_taskset() -> bool {
    Command::new("taskset").arg("-V").output().is_ok_and(|out| out.status.success())
}

/// Whether `taskset` starts here: `taskset -V` runs, whatever its status.
pub fn taskset_starts() -> bool {
    Command::new("taskset").arg("-V").output().is_ok()
}

/// Whether a file named `taskset` is in one of PATH's directories, without
/// running it.
pub fn taskset_on_path() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| dir.join("taskset").is_file())
}
