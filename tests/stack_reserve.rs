//! The stack-call reserve check (runtime/tasks.lsc, `stackReserveFill`):
//! a segment call's own work on the caller's full segment must stay in the
//! reserve under the stack limit (`stackReserve`, 1,024 bytes until a later
//! change made it 2,048). Before the fix it did not: on arm64
//! its frames ran past the segment's start into the mapping below, a
//! SIGSEGV where that was unmapped (tasks-segment-release, 243 of 500 runs on
//! a PR build host) and silent corruption where it was not
//! (tasks-spare-dynamic, at exit in 60 of 60 runs on another PR build host).
//!
//! Each test builds tests/programs/tasks-segment-release.lsc and
//! tasks-spare-dynamic.lsc, the programs whose deep calls take the deepest
//! paths of the segment take and give-back, and tasks-reserve-helpers.lsc,
//! which drives the other sites (below), and runs them with
//! `LSC_STACK_RESERVE_CHECK` at 1 (the check) and at 2 (the check with no
//! spares kept, so every segment goes back through the release path). The
//! runtime fills the caller's segment with a pattern before each segment
//! call, up to the stack pointer at the fill's own switch to the worker's
//! stack, and stops the program, with a line that names the overrun, when
//! the call's work came within 256 bytes of the segment's data base or
//! changed its header. A run must exit 0, print what the program expects
//! and give the check's line at exit, `lsc: stack reserve checks=<n>
//! deepest=<n> least-room=<n>`, with at least one check (the segment-call
//! programs; `HELPERS` is held to its site lines instead). The test prints
//! that line: `deepest` is the most the work used under `stackCall`'s stack
//! pointer and `least-room` the least it left above a data base, each
//! measured from the lowest word the work overwrote (or, where it overwrote
//! none, from the fill's own stack pointer, as deep as that path went; the
//! fill leaves no band unfilled on any target), so a run shows the
//! reserve's real margin.
//!
//! The other runtime helpers a task's code calls on its own segment and
//! that switch away or call out from there are checked the same way, each
//! a site of its own with a line of its own at exit, `lsc: stack reserve
//! <site> checks=<n> deepest=<n> least-room=<n> past-window=<n>`:
//! `safe-point` (`lsc_safe_point`'s switch away), `system-call`
//! (`lsc_system_call`, a call on an I/O thread), `worker-call`
//! (`lsc_system_call_worker`), `yield` (`lsc_task_yield`, and
//! `lsc.task_follow` after a follow), `park` (`lsc_task_park`),
//! `channel-turn` (`lsc.task_channel_turn`) and
//! `event-wait` (the `event` hook, `lsc.event_wait_until` and
//! `lsc.event_wait_any`). A site also stops the program when it uses more
//! than 768 bytes under its stack pointer, the reserve less the floor.
//! tests/programs/tasks-reserve-helpers.lsc calls each from a sweep of stack
//! depths, with two CPU workers (`LSC_CPU_WORKERS`) so that its spinning
//! tasks wait for them and its yields and safe points switch, and a gated
//! phase of senders (`turnsAfter`) makes its channel turns switch; each
//! of those sites must see at least one check, and none may reach past the
//! fill's window.
//!
//! The stop itself is tested too: at `LSC_STACK_RESERVE_CHECK=3`, a setting
//! for this test alone, the budget is 0, so the first site checked stops
//! the program. That run of `HELPERS` must exit 1 with the stop's line,
//! `lsc: stack call reserve overrun: room=<n> used=<n> header=ok
//! at=worker-call`: its `main` calls `fs.info` before it makes anything,
//! so the stop leaves no directory behind.
//!
//! tasks-wide-slow-path.lsc checks the reserve's other user (item 6
//! of the reserve change): a checked entry's slow path, whose frame holds its function's
//! arguments, runs in the reserve above `stackCall`'s work. Its 53
//! parameters (its depth and 52 more), the most lsc2 lets a function take, make the largest slow
//! path a program can have, and the check stops it if that path and the
//! call's work leave less than the floor above the data base.
//!
//! On the host's own target always, and on arm64 Linux through QEMU where
//! the kernel runs arm64 code (`LSC_ARM64_RUNS` makes a refusal a failure,
//! as on one of our build hosts).
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The programs, in tests/programs.
const PROGRAMS: [&str; 4] =
    ["tasks-segment-release", "tasks-spare-dynamic", "tasks-reserve-helpers", "tasks-wide-slow-path"];

/// The program that drives the helper sites, and the sites it must reach.
const HELPERS: &str = "tasks-reserve-helpers";
const HELPER_SITES: [&str; 7] =
    ["safe-point", "system-call", "worker-call", "yield", "park", "channel-turn", "event-wait"];

/// Every site the stop's line may name: the stack call, then the helpers.
const ALL_SITES: [&str; 8] =
    ["stack-call", "safe-point", "system-call", "worker-call", "yield", "park", "channel-turn", "event-wait"];

/// Whether `line` is the stop's: `lsc: stack call reserve overrun:
/// room=<n> used=<n> header=ok at=<site>`, with `<site>` one of
/// `ALL_SITES`, and `site` itself where given.
fn is_stop_line(line: &str, site: Option<&str>) -> bool {
    fn number(text: &str) -> Option<&str> {
        let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        (end > 0).then(|| &text[end..])
    }
    let Some(rest) = line.strip_prefix("lsc: stack call reserve overrun: room=") else { return false };
    let Some(rest) = number(rest).and_then(|rest| rest.strip_prefix(" used=")) else { return false };
    let Some(rest) = number(rest).and_then(|rest| rest.strip_prefix(" header=ok at=")) else { return false };
    ALL_SITES.contains(&rest) && site.is_none_or(|site| site == rest)
}

/// The check's settings: 1 checks, 2 checks with no spares kept.
const MODES: [&str; 2] = ["1", "2"];

/// How long a run may take: QEMU runs a program some seven times slower
/// than the host does (tests/compiler_lsc2_n9.rs, `ARM64_RUN_LIMIT`), and
/// these take 0.02 to 1.5 s each on the host (measured Nov 26 2026 on
/// a PR build host, all four programs at modes 1 and 2: the slowest,
/// `tasks-reserve-helpers`, took 1.49 s at mode 1 and 1.51 s at mode 2).
const RUN_LIMIT: Duration = Duration::from_secs(60);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// tests/programs/`name`.lsc built for dev, for `target` where given: the
/// executable's path.
fn build(name: &str, target: Option<&str>) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stack_reserve");
    std::fs::create_dir_all(&directory).unwrap();
    let executable = directory.join(format!("{name}-{}", target.unwrap_or("host")));
    let mut command = Command::new(lsc_test_compiler::path());
    command.current_dir(root()).args(["build", "--dev"]);
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    let built = command
        .arg(format!("tests/programs/{name}.lsc"))
        .arg("-o")
        .arg(&executable)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}", String::from_utf8_lossy(&built.stderr));
    executable
}

/// The lines tests/programs/`name`.lsc expects, from its `// expect:`
/// lines.
fn expected(name: &str) -> String {
    let source = std::fs::read_to_string(root().join(format!("tests/programs/{name}.lsc"))).unwrap();
    source
        .lines()
        .filter_map(|line| line.strip_prefix("// expect: "))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// `executable` with the check at `mode`, within `RUN_LIMIT`, with two CPU
/// workers for `HELPERS`.
fn run(executable: &Path, name: &str, mode: &str) -> Output {
    let mut command = Command::new(executable);
    if name == HELPERS {
        command.env("LSC_CPU_WORKERS", "2");
    }
    let mut child = command
        .current_dir(root())
        .env("LSC_STACK_RESERVE_CHECK", mode)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > RUN_LIMIT {
            let _ = child.kill();
            panic!("{} ran past {RUN_LIMIT:?} with LSC_STACK_RESERVE_CHECK={mode}", executable.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

/// Runs each program at each mode: each must exit 0, print what it expects
/// and give the check's lines, which are printed: the segment-call line
/// with at least one check for the segment-call programs, and each helper
/// site's line with at least one check and none past the window for
/// `HELPERS`. Then `HELPERS` runs at 3, the budget of 0, and must stop with
/// status 1 and the stop's line at its first site, `worker-call`
/// (`is_stop_line`).
fn check_all(target: Option<&str>, built: impl Fn(&str) -> Option<PathBuf>) {
    let mut failures = Vec::new();
    for name in PROGRAMS {
        let Some(executable) = built(name) else { return };
        let expected = expected(name);
        for mode in MODES {
            let output = run(&executable, name, mode);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let what = format!("{name} ({}) with LSC_STACK_RESERVE_CHECK={mode}", target.unwrap_or("host"));
            if !output.status.success() {
                failures.push(format!("{what} ended with {}:\n{}", output.status, stderr.trim_end()));
                continue;
            }
            if stdout != expected {
                failures.push(format!("{what} printed {stdout:?}, not {expected:?}"));
                continue;
            }
            for line in stderr.lines().filter(|line| line.starts_with("lsc: stack reserve ")) {
                eprintln!("{what}: {line}");
            }
            if name == HELPERS {
                for site in HELPER_SITES {
                    let prefix = format!("lsc: stack reserve {site} checks=");
                    match stderr.lines().find(|line| line.starts_with(&prefix)) {
                        None => failures
                            .push(format!("{what} gave no {site} line at exit:\n{}", stderr.trim_end())),
                        Some(line) if line.starts_with(&format!("{prefix}0 ")) => {
                            failures.push(format!("{what} made no {site} call the check saw: {line}"))
                        }
                        Some(line) if !line.ends_with(" past-window=0") => {
                            failures.push(format!("{what} reached past the fill's window: {line}"))
                        }
                        Some(_) => {}
                    }
                }
            } else {
                match stderr.lines().find(|line| line.starts_with("lsc: stack reserve checks=")) {
                    None => {
                        failures.push(format!("{what} gave no check line at exit:\n{}", stderr.trim_end()))
                    }
                    Some(line) if line.starts_with("lsc: stack reserve checks=0 ") => {
                        failures.push(format!("{what} made no segment call the check saw: {line}"))
                    }
                    Some(_) => {}
                }
            }
        }
        if name == HELPERS {
            let output = run(&executable, name, "3");
            let stderr = String::from_utf8_lossy(&output.stderr);
            let what = format!("{name} ({}) with LSC_STACK_RESERVE_CHECK=3", target.unwrap_or("host"));
            match stderr.lines().find(|line| is_stop_line(line, Some("worker-call"))) {
                Some(line) if output.status.code() == Some(1) => eprintln!("{what}: {line}"),
                _ => failures.push(format!(
                    "{what} ended with {}, not 1 with the stop's line at=worker-call:\n{}",
                    output.status,
                    stderr.trim_end()
                )),
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn a_segment_call_stays_in_its_reserve() {
    check_all(None, |name| Some(build(name, None)));
}

/// The same on arm64 Linux, through QEMU where binfmt_misc hands the kernel
/// arm64 code, whose frames are larger than x86_64's.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn a_segment_call_stays_in_its_reserve_on_arm64() {
    check_all(Some("arm64-linux"), |name| {
        let executable = build(name, Some("arm64-linux"));
        if let Some(error) = refused(&executable) {
            let skip = error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none();
            assert!(skip, "{name}: arm64 run: {error}");
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
            return None;
        }
        Some(executable)
    });
}

/// The error the kernel gives for a run of `executable` here, or None where
/// it runs, as tests/compiler_lsc2_cancellation.rs finds it. A file another
/// test's fork still holds open for writing is busy (ETXTBSY) for a moment,
/// so that one is tried again.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn refused(executable: &Path) -> Option<std::io::Error> {
    let mut tries = 0;
    loop {
        let spawned =
            Command::new(executable).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        match spawned {
            Ok(mut child) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(error) if error.raw_os_error() == Some(26) && tries < 100 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Some(error),
        }
    }
}
