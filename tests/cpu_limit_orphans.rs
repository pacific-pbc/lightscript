//! A child that tests/cpu_limit's `run` starts ends with the test process
//! that started it, so a killed test leaves nothing behind. Arm64 programs
//! that compiler_lsc2_compare ran through QEMU, deadlocked with every signal
//! but SIGKILL blocked, outlived their killed tests by hours (Nov 6: 18 on
//! one build host, 24 on another). And a child that `run_group` starts takes the
//! children it started with it, when it ends and when it passes its clock
//! limit: the forks of those QEMU runs still outlived them. Linux
//! only: macOS has no `PR_SET_PDEATHSIG`.
#![cfg(target_os = "linux")]

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The file the helper's child writes its process id to; set only when
/// `a_child_ends_with_the_test_process_that_started_it` runs the helper.
const PID_FILE: &str = "LSC_CPU_LIMIT_ORPHAN_PID_FILE";

/// The helper, which does nothing unless `PID_FILE` is set: it starts a
/// child through `cpu_limit::run` that writes its process id and sleeps,
/// and waits for it, until its own process is killed.
#[test]
fn helper_starts_a_child_and_waits() {
    let Some(file) = std::env::var_os(PID_FILE) else {
        return;
    };
    let _ = cpu_limit::run(
        Command::new("sh")
            .arg("-c")
            .arg("echo $$ > \"$0.tmp\" && mv \"$0.tmp\" \"$0\" && exec sleep 600")
            .arg(&file)
            .stdin(Stdio::null()),
        Duration::from_secs(60),
    );
}

/// Whether process `pid` is still running: it is in /proc and not a
/// zombie waiting for its new parent to reap it.
fn running(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit_once(") ").is_none_or(|(_, rest)| !rest.starts_with('Z')),
        Err(_) => false,
    }
}

#[test]
fn a_child_ends_with_the_test_process_that_started_it() {
    let directory = fresh_directory();
    let file = directory.join("pid");
    let mut helper = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "helper_starts_a_child_and_waits", "--nocapture", "--test-threads", "1"])
        .env(PID_FILE, &file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = wait_for_pid(&file);
    helper.kill().unwrap();
    helper.wait().unwrap();
    let killed = Instant::now();
    while running(pid) {
        if killed.elapsed() > Duration::from_secs(30) {
            kill_our_sleep(pid);
            panic!("the child {pid} of a killed test process was still running 30 s later");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_dir_all(&directory).ok();
}

/// The shell line for a child that starts a grandchild, `sleep 600`, writes
/// the grandchild's process id to the file `$0`, and then runs `rest`.
fn grandchild_then(rest: &str) -> String {
    format!("sleep 600 >/dev/null 2>&1 & echo $! > \"$0.tmp\" && mv \"$0.tmp\" \"$0\" && {rest}")
}

/// Waits up to 30 s for the grandchild `pid` to end; if it has not, kills
/// it, and only it, and fails.
fn assert_ends(pid: i32, what: &str) {
    let started = Instant::now();
    while running(pid) {
        if started.elapsed() > Duration::from_secs(30) {
            kill_our_sleep(pid);
            panic!("the grandchild {pid} of {what} was still running 30 s later");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Kills process `pid` if it is still the `sleep 600` these tests started,
/// by its command line: a pid read from a file could have gone to another
/// process since.
fn kill_our_sleep(pid: i32) {
    if std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| line == b"sleep\x00600\x00") {
        let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).status();
    }
}

/// A run that `run_group` stops at its clock limit kills the children its
/// child started too. `die_with_parent` does not reach them, as a
/// fork clears it, and `run`'s kill reaches the child alone.
#[test]
fn a_timed_out_group_leaves_nothing_behind() {
    let directory = fresh_directory();
    let file = directory.join("pid");
    // A limit of 0.5 s of CPU gives a clock limit of 5 s on a quiet box;
    // the shell writes the pid within milliseconds, then sleeps.
    let result = cpu_limit::run_group(
        Command::new("sh").arg("-c").arg(grandchild_then("exec sleep 600")).arg(&file).stdin(Stdio::null()),
        Duration::from_millis(500),
    );
    let error = result.expect_err("a child that sleeps for 600 s ran to its end within a 5 s clock limit");
    assert!(error.contains("by the clock"), "{error}");
    let text = std::fs::read_to_string(&file).expect("the child wrote no process id before its clock limit");
    assert_ends(text.trim().parse().unwrap(), "a child stopped at its clock limit");
    std::fs::remove_dir_all(&directory).ok();
}

/// A child that `run_group` ran to its end leaves no children running
/// either, and its output is what it wrote.
#[test]
fn a_group_whose_child_ended_leaves_nothing_behind() {
    let directory = fresh_directory();
    let file = directory.join("pid");
    let output = cpu_limit::run_group(
        Command::new("sh").arg("-c").arg(grandchild_then("echo done")).arg(&file).stdin(Stdio::null()),
        Duration::from_secs(60),
    )
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "done\n");
    let text = std::fs::read_to_string(&file).unwrap();
    assert_ends(text.trim().parse().unwrap(), "a child that ended");
    std::fs::remove_dir_all(&directory).ok();
}

/// `run_group_leftovers` names what the child left running in its group
/// when it ended, here the grandchild `sleep 600`, still running 2 s later
/// (`LEFTOVER_SETTLE`), and still kills it; a child that leaves nothing
/// gives an empty list.
#[test]
fn run_group_leftovers_names_what_the_child_left() {
    let directory = fresh_directory();
    let file = directory.join("pid");
    let (output, left) = cpu_limit::run_group_leftovers(
        Command::new("sh").arg("-c").arg(grandchild_then("echo done")).arg(&file).stdin(Stdio::null()),
        Duration::from_secs(60),
    )
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let pid: i32 = std::fs::read_to_string(&file).unwrap().trim().parse().unwrap();
    // By pid: until it runs `sleep`, the grandchild's name is the shell's.
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].starts_with(&format!("{pid} (")), "{left:?}");
    assert_ends(pid, "a child that ended");
    let (alone, none) = cpu_limit::run_group_leftovers(
        Command::new("sh").arg("-c").arg("echo alone").stdin(Stdio::null()),
        Duration::from_secs(60),
    )
    .unwrap();
    assert_eq!(String::from_utf8_lossy(&alone.stdout), "alone\n");
    assert_eq!(none, Vec::<String>::new());
    std::fs::remove_dir_all(&directory).ok();
}

/// A new, empty directory under the temporary directory that no earlier
/// run made: a run that was killed leaves its directory and pid file, and
/// a later run that read that pid could kill a process it never started.
fn fresh_directory() -> std::path::PathBuf {
    let mut attempt = 0u32;
    loop {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let directory = std::env::temp_dir()
            .join(format!("lsc-cpu-limit-orphans-{}-{nanos}-{attempt}", std::process::id()));
        match std::fs::create_dir(&directory) {
            Ok(()) => return directory,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && attempt < 100 => attempt += 1,
            Err(error) => panic!("cannot make {}: {error}", directory.display()),
        }
    }
}

/// The process id the helper's child writes to `file`, once it has.
fn wait_for_pid(file: &Path) -> i32 {
    let started = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(file)
            && let Ok(pid) = text.trim().parse::<i32>()
        {
            return pid;
        }
        assert!(started.elapsed() < Duration::from_secs(120), "the helper's child wrote no process id");
        std::thread::sleep(Duration::from_millis(20));
    }
}
