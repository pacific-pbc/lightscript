//! S1-13 with lsc (L6.3): tests/cancellation.rs's programs, built by lsc,
//! the self-hosted compiler, natively, give the `.out` beside each program,
//! the output the Rust lsc's builds gave. lsc2's code for them is
//! compiler/lsc/lower_cancel.lsc,
//! and for the Readers', Writers' and prompts' calls
//! compiler/lsc/lower_streams.lsc. The stream programs run on arm64 Linux
//! too, through QEMU (`on_arm64`).
//!
//! One program is not here. unrun.lsc needs `main` to run while another
//! task computes, and in a program lsc builds it does not: the task that
//! computes runs to its next wait first (L6.3, Nov 5; lsc before S1-13
//! does the same), so the spinner starts its children before `main`
//! asks it to stop.
//!
//! tests/compiler_lsc_cancellation holds the cases that the change's
//! review found (L6.3, Nov 5), each with lsc's output as its `.out`, and
//! the stream cases: reader_stop, streams.lsc's Reader half, and the
//! `main`s that stop with Writers that hold bytes.

#[path = "cancellation/support.rs"]
mod support;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/lsc.rs"]
mod shared_lsc;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::lsc;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use support::*;

/// lsc's native build of `source`, as `name`.
fn built(name: &str, source: &str) -> PathBuf {
    built_with(name, source, &[])
}

/// lsc's build of `source` with `flags`, such as `--target arm64-linux`,
/// as `name`: a dev build, since the cases print, which lsc's own form, a
/// prod build without `--dev`, refuses.
fn built_with(name: &str, source: &str, flags: &[&str]) -> PathBuf {
    let dir = fresh(&format!("{name}-lsc"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out = Command::new(lsc())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg("--dev")
        .args(flags)
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .checked_output();
    assert!(out.status.success(), "{name}: lsc build: {}{}", text(&out.stdout), text(&out.stderr));
    exe
}

/// Builds tests/cancellation/`name`.lsc with lsc2, natively, as
/// `support::build` does with lsc.
fn build_lsc(name: &str) -> (PathBuf, String) {
    let (source, expected) = program(name);
    (built(name, &source), expected)
}

/// Builds tests/compiler_lsc_cancellation/`name`.lsc with lsc, natively.
fn build_case(name: &str) -> (PathBuf, String) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_cancellation");
    let source = std::fs::read_to_string(dir.join(format!("{name}.lsc"))).unwrap();
    let expected = std::fs::read_to_string(dir.join(format!("{name}.out"))).unwrap();
    (built(name, &source), expected)
}

/// How long a case whose memory is measured may run: its rounds' waits
/// take a timer tick each, and a loaded host stretches them (`LIMIT`'s
/// 15 s was too short at a load of 300 on a 48-core host, Nov 5).
const CASE_LIMIT: Duration = Duration::from_secs(120);

/// Runs `exe`, failing after `CASE_LIMIT`, with the peak of its resident
/// memory in bytes, as /proc gives it every 10 ms (0 off Linux).
fn run_peak(exe: &Path) -> (Output, u64) {
    let mut child =
        Command::new(exe).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let status_file = format!("/proc/{}/status", child.id());
    // Drain both pipes while waiting, so a child that fills one does not
    // block.
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let start = Instant::now();
    let mut peak = 0;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > CASE_LIMIT {
            child.kill().ok();
            child.wait().ok();
            panic!("{exe:?} took longer than {CASE_LIMIT:?}");
        }
        if let Ok(status) = std::fs::read_to_string(&status_file)
            && let Some(kib) = status
                .lines()
                .find_map(|line| line.strip_prefix("VmRSS:"))
                .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        {
            peak = peak.max(kib * 1024);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    (Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }, peak)
}

/// The resident memory that a case may hold: lsc's and lsc2's builds of
/// each hold under 1 MB (a 48-core host, Nov 5).
const CASE_CAP: u64 = 8 << 20;

/// A case whose run gives its `.out`, succeeds, and holds at most `cap`
/// bytes of resident memory, where a leak of what each round makes would
/// hold far more.
fn expect_case_within(name: &str, cap: u64) {
    let (exe, expected) = build_case(name);
    let (out, peak) = run_peak(&exe);
    assert_eq!(text(&out.stdout), expected, "{name}: stderr: {}", text(&out.stderr));
    assert!(out.status.success(), "{name}: {:?}: {}", out.status, text(&out.stderr));
    assert!(peak <= cap, "{name}: held {peak} bytes, over {cap}");
}

/// A program whose run gives its `.out` and succeeds.
fn expect_lsc(name: &str, args: &[&str]) {
    let (exe, expected) = build_lsc(name);
    expect(&exe, args, &expected);
}

#[test]
fn a_task_stops_at_its_next_wait() {
    expect_lsc("cancel", &[]);
}

#[test]
fn within_bounds_a_call() {
    expect_lsc("within", &[]);
}

#[test]
fn a_failure_stops_the_other_tasks() {
    expect_lsc("grouped", &[]);
}

#[test]
fn a_stop_reaches_the_tasks_a_block_end_waits_for() {
    expect_lsc("joins", &[]);
}

#[test]
fn a_stop_ends_a_list_methods_closure_calls() {
    expect_lsc("closures", &[]);
}

#[test]
fn a_generator_stops_with_its_task() {
    expect_lsc("generators", &[]);
}

#[test]
fn a_generator_stops_the_tasks_it_started() {
    expect_lsc("generator_tasks", &[]);
}

#[test]
fn a_stopped_or_met_deadline_holds_nothing() {
    expect_lsc("deadlines", &[]);
}

#[test]
fn a_service_method_that_stops_stops_its_caller() {
    expect_lsc("services", &[]);
}

#[test]
fn a_parallel_map_worker_that_stops_stops_its_caller() {
    expect_lsc("parallel_map_stop", &[]);
}

#[test]
fn a_parallel_map_whose_caller_stops_fills_its_list() {
    expect_lsc("parallel_map_unrun", &[]);
}

#[test]
fn a_stop_ends_a_connect() {
    expect_lsc("connect", &[]);
}

/// `main` that waits for a stopped task's value stops: `CancelledError:
/// cancelled` on standard error, and status 1.
#[test]
fn main_stops_as_cancelled() {
    let (exe, expected) = build_lsc("main");
    let out = run(Command::new(&exe), LIMIT);
    assert_eq!(text(&out.stdout), expected);
    assert_eq!(text(&out.stderr), "CancelledError: cancelled\n");
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn a_stopped_task_kills_its_child() {
    expect_lsc("kill", &[]);
}

#[test]
fn a_stopped_task_kills_its_childs_group() {
    expect_lsc("kill_group", &[]);
}

#[test]
fn a_stopped_task_kills_an_exited_childs_group() {
    expect_lsc("kill_group_exited", &[]);
}

#[test]
fn a_stopped_task_holds_no_descriptor() {
    let port = free_port().to_string();
    expect_lsc("leaks", &[descriptor_dir(), &port]);
}

/// S2-02: a stop ends a wait in `w.next()` and `w.next(timeout_ms:)` on a
/// watch the task started and on one it shares, and the shared watch
/// gives events after.
#[test]
fn a_stop_ends_a_wait_on_a_watch() {
    let dir = fresh("watched-lsc");
    expect_lsc("watch", &[dir.to_str().unwrap(), descriptor_dir()]);
}

/// A program of the 2026-11 release with its own `within`, `cancel` and
/// `stop`, as `lsc fix` leaves it (tests/cancellation/own_names.lsc): its
/// `within` is `myWithin`, a built-in name now; `a.cancel()` is the
/// plain call `cancel(a)`, since the task's own `cancel` wins; and
/// `b.stop()` still calls the program's `stop`, which a task does not have.
/// Each keeps what it did, beside the built-in `within`.
#[test]
fn own_within_cancel_and_stop_keep_their_calls() {
    expect_lsc("own_names", &[]);
}

/// A scheduled `main` that binds a result after each of `n` waits, as
/// tests/cancellation.rs's `sequential_waits`, with a task so that lsc
/// checks for a stop after each wait.
fn sequential_waits(n: usize) -> String {
    let mut source = String::from(
        "fn get[fs.read](p: str) -> str:\n  t <= fs.readTextStrict(p)\n  if t is str: return t\n  \"\"\n\nfn main[fs, log, task]():\n  h = task get(\"/tmp/h\")\n  mut acc: List<str> = []\n",
    );
    for i in 0..n {
        source += &format!("  s{i} <= get(\"/tmp/f{i}\")\n  now acc.push(s{i})\n");
    }
    source + "  z <= h\n  log(f'${acc.length()}')\n"
}

/// The bytes of lsc's native build of `source`.
fn built_bytes(name: &str, source: &str) -> u64 {
    std::fs::metadata(built(name, source)).unwrap().len()
}

/// A stop's cleanup is shared, as lsc's is (tests/cancellation.rs,
/// `a_stops_cleanup_grows_with_the_waits_not_their_square`): each check
/// jumps into one chain of releases, newest first, so the program grows
/// with its waits, not with their square. Before the chain, lsc's builds
/// for 100, 200 and 400 waits took 0.75, 2.1 and 6.9 MB (a 48-core host, Nov 5).
#[test]
fn a_stops_cleanup_grows_with_the_waits_not_their_square() {
    let bytes: Vec<u64> =
        [100, 200, 400].iter().map(|&n| built_bytes(&format!("waits-{n}"), &sequential_waits(n))).collect();
    let first = bytes[1] - bytes[0];
    let second = bytes[2] - bytes[1];
    // Linear growth adds twice as much for the second 200 waits as for the
    // first 100; quadratic growth adds six times as much.
    assert!(second < first * 3, "lsc's builds for 100, 200 and 400 waits: {bytes:?} bytes");
}

/// A dropped call of a `cancel` that is not a Task's, an interface's,
/// releases the result. lsc's build holds under 1 MB; lsc2's held 75 MB,
/// each round's 4 KB text, before the fix (a 48-core host, Nov 5).
#[test]
fn an_interface_cancel_releases_its_result() {
    expect_case_within("interface_cancel", CASE_CAP);
}

/// A task whose call is a closure's stops as a function's task does.
#[test]
fn a_closure_task_stops() {
    let (exe, expected) = build_case("closure_task");
    expect(&exe, &[], &expected);
}

/// A task stopped while a wait's later value waits releases the tasks its
/// earlier values started, in a plain wait and a grouped one. lsc's build
/// holds under 1 MB; lsc2's held 42 MB before the fix (a 48-core host, Nov 5).
#[test]
fn a_stop_during_a_waits_values_releases_their_tasks() {
    expect_case_within("grouped_operands", CASE_CAP);
}

/// A service's helper that changes a field of the `mut` state's struct
/// through the field and stops at a wait before the change leaves the
/// field in place: the service serves the next call with the whole list.
/// A take with no wait between still moves the field (compiler/lsc/
/// lower_moves.lsc, item 3). A take across the wait is an error in both
/// compilers (tests/errors/mut-field-taken-across-a-wait.lsc).
#[test]
fn a_stop_leaves_a_mut_parameters_field_in_place() {
    let (exe, expected) = build_case("taken_across_stop");
    expect(&exe, &[], &expected);
}

/// The wider field take: a `mut` parameter's field copied out with
/// `p = v.items`, then stored into with a value that waits, where the
/// method stops. Neither check refuses the shape (it isn't the narrow
/// take), so lowering must copy the field rather than take it
/// (compiler/lsc/lower_moves.lsc, `takesField`'s `mayStop` through the
/// store), and the service serves the next call with the whole list.
#[test]
fn a_stop_in_a_wide_takes_store_leaves_the_field_in_place() {
    let (exe, expected) = build_case("taken_store_waits");
    expect(&exe, &[], &expected);
}

/// Takes of a `mut` parameter's field across a stop that
/// both checks pass, as only code generation finds it: a call of a waiting
/// closure by its name and a `collect` of a waiting sequence, in programs
/// that start no task, and a wait in the operands of a call that `task`
/// starts. lsc2's check passes each, and its native build refuses each,
/// as lsc's did (compiler/lsc/stop_takes.lsc, `stopTakeBuildCheck` and
/// `refuseTakenOut`); and it builds a call of a closure that does not
/// wait, though an earlier block bound its name to one that does.
#[test]
fn takes_across_a_stop_that_code_generation_finds_are_refused_as_lsc_refuses_them() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = fresh("taken-across");
    for (case, refused) in [
        ("taken_across_called", true),
        ("taken_across_collect", true),
        ("taken_across_spawn", true),
        ("taken_across_shadowed", false),
    ] {
        let source = root.join(format!("tests/compiler_lsc_cancellation/{case}.lsc"));
        for verb in ["check", "build"] {
            let mut command = Command::new(lsc());
            command.current_dir(&root).arg(verb).arg(&source);
            if verb == "build" {
                command.arg("-o").arg(dir.join(format!("{case}-lsc")));
            }
            let output = command.checked_output();
            if verb == "check" || !refused {
                assert!(output.status.success(), "{case}: lsc {verb}: {}", text(&output.stderr));
            } else {
                assert!(!output.status.success(), "{case}: lsc built it");
                assert!(
                    text(&output.stderr).contains("error: `items` takes `v.items` out of `v`"),
                    "{case}: {}",
                    text(&output.stderr)
                );
            }
        }
    }
}

/// A program whose only task is a `within(...)`'s builds and runs.
#[test]
fn within_alone_builds() {
    let (exe, expected) = build_case("within_only");
    expect(&exe, &[], &expected);
}

/// `task(stack: n)` with S1-13's forms: under `within(...)` it sizes the
/// call's own task (`lsc_task_spawn_within_sized`), and with `task f(x)!`
/// the task whose error the block's end returns (L6.1 met L6.3).
#[test]
fn a_sized_task_within_or_bubbling_runs() {
    let (exe, expected) = build_case("sized");
    expect(&exe, &[], &expected);
}

/// A module whose own `cancel` cannot take a Task calls the built-in
/// `h.cancel()` there, as lsc does. lsc2 stood aside at it until
/// S2-15's linker names (`builtin_names`) came to lsc2.
#[test]
fn a_modules_own_cancel_leaves_the_built_in() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let main = root.join("tests/compiler_lsc_cancellation/own_cancel_module/main.lsc");
    let exe = fresh("own_cancel_module-lsc").join("own_cancel_module");
    let out =
        Command::new(lsc()).current_dir(&root).arg("--dev").arg(&main).arg("-o").arg(&exe).checked_output();
    assert!(out.status.success(), "lsc build: {}{}", text(&out.stdout), text(&out.stderr));
    expect(&exe, &[], "cancelled\n");
}

/// A wait's calls release their operands' copies and new values once the
/// wait ends. lsc's build leaked each round's two 4 KB texts while a
/// review fix dropped the operands' pins (L6.3, Nov 5).
#[test]
fn a_waits_operands_are_released() {
    expect_case_within("wait_operands", CASE_CAP);
}

/// S2-02: a task's own `w.next(timeout_ms: t)` times out on a quiet
/// directory, and its own `w.next()` gives null once the watch is closed.
#[test]
fn a_task_waits_on_a_watch() {
    let (exe, expected) = build_case("watch_next_task");
    expect(&exe, &[], &expected);
}

/// S2-02: `task fs.watch(".")` starts and closes a watch natively, and the
/// node target refuses it (`compiler/lsc/js_gen.lsc`, `FsWatch`).
#[test]
fn a_task_starts_a_watch_natively_and_is_refused_on_node() {
    let (exe, expected) = build_case("watch_task");
    let watch_dir = fresh("watch_task-run");
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&watch_dir);
    let ran = run(cmd, LIMIT);
    assert_eq!(text(&ran.stdout), expected, "stderr: {}", text(&ran.stderr));
    assert!(ran.status.success(), "{:?}: {}", ran.status, text(&ran.stderr));

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("tests/compiler_lsc_cancellation/watch_task.lsc");
    let dir = fresh("watch_task-node");
    let script = dir.join("watch_task.mjs");
    let want = "`task` on method `fs.watch`: not yet on the node target";

    let check = Command::new(lsc())
        .current_dir(&root)
        .args(["check", "--target", "node"])
        .arg(&source)
        .checked_output();
    assert!(!check.status.success(), "watch_task: node check accepted `task fs.watch`");
    assert!(text(&check.stderr).contains(want), "watch_task: node check: {}", text(&check.stderr));

    let out = Command::new(lsc())
        .current_dir(&root)
        .args(["build", "--target", "node", "--main"])
        .arg(&source)
        .arg("-o")
        .arg(&script)
        .checked_output();
    assert!(!out.status.success(), "watch_task: node build accepted `task fs.watch`");
    assert!(text(&out.stderr).contains(want), "watch_task: node build: {}", text(&out.stderr));
    assert!(!script.exists(), "watch_task: node build wrote {}", script.display());
}

/// S1-13 with Readers (S1-16): a read that a stop ends, by `within`,
/// `h.cancel()` and a failing `!` sibling, and a `for` loop over
/// `r.lines()` that `h.cancel()` ends, give the Reader back with the bytes
/// it read, so the next calls read the line the child ends 2 s later.
/// The hidden `stream` module's calls make no stop check of their own, and
/// its `stopping()` reads the task's request (compiler/lsc/lower_streams.lsc).
/// Before, lsc stood aside at any Reader in a program that starts a task.
#[test]
fn a_stopped_read_gives_its_reader_back() {
    let (exe, expected) = build_case("reader_stop");
    expect(&exe, &[], &expected);
}

/// S1-13 with Readers and Writers (S1-16, S2-06): a Reader's and a
/// Writer's call that a stop ends while it waits for its Stream gives the
/// Reader or the Writer back, as tests/cancellation.rs's test of the same
/// name has lsc do. A Writer's write of the Stream that the stop ends gives
/// how many bytes it wrote (compiler/lsc/lower_streams.lsc,
/// `writeSomeBody`). Before, lsc2 stood aside at a Writer in a program
/// that starts a task.
#[test]
fn a_stopped_stream_call_gives_its_reader_or_writer_back() {
    expect_lsc("streams", &[]);
}

/// S1-13 with `stdio.prompt` (S2-06): a prompt that a stop ends gives the
/// prompts' turn back, and the next prompt reads on from the part of the
/// line it read, as with lsc.
#[test]
fn a_stopped_prompt_gives_its_turn_and_its_line_back() {
    let (exe, expected) = build_lsc("prompt");
    expect_prompts(&exe, &expected, LIMIT);
}

/// A Writer's write of a slow pipe that a failing `!` sibling stops keeps
/// the bytes it did not write, and a later flush, or the write at exit,
/// writes them: every line whose `writeLine` returned arrives, as with lsc.
#[test]
fn a_stopped_writer_write_keeps_the_bytes_it_did_not_write() {
    let (exe, expected) = build_lsc("writer_stop");
    expect(&exe, &[], &expected);
    expect_every_accepted_line(Command::new(&exe), "lsc", LIMIT);
}

/// S1-13 with S2-06: a `main` that stops at a wait still writes what its
/// Writers hold, about 2 MB, more than a pipe holds, before it fails as
/// `CancelledError` with status 1, as lsc's root does
/// (src/codegen/entry.rs, `stopped`): with a union result
/// (main_stop_flush.lsc), with a status (main_stop_status.lsc), with no
/// result (main_stop_unit.lsc) and with an error struct of its own
/// (main_stop_error.lsc). The
/// function that stands for `main` clears the stop request before the
/// exit flush, so the flush's writes wait for the reader rather than give
/// up (compiler/lsc/lower_streams.lsc, `flushAfterStop`).
#[test]
fn a_main_that_stops_still_writes_what_its_writers_hold() {
    for (name, stderr) in MAIN_STOPS {
        let exe = built(name, &case_source(name));
        expect_main_stop(name, &exe, stderr, LIMIT);
    }
}

/// The cases of `a_main_that_stops_still_writes_what_its_writers_hold`,
/// each with its standard error.
const MAIN_STOPS: [(&str, &str); 4] = [
    ("main_stop_flush", "held on stderr\nCancelledError: cancelled\n"),
    ("main_stop_status", "CancelledError: cancelled\n"),
    ("main_stop_unit", "CancelledError: cancelled\n"),
    ("main_stop_error", "CancelledError: cancelled\n"),
];

/// tests/compiler_lsc_cancellation/`name`.lsc.
fn case_source(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_cancellation");
    std::fs::read_to_string(dir.join(format!("{name}.lsc"))).unwrap()
}

/// Runs a `MAIN_STOPS` case within `limit`: the lines its Writer held on
/// standard output, `stderr` on standard error, and status 1.
fn expect_main_stop(name: &str, exe: &Path, stderr: &str, limit: Duration) {
    let held: String = (0..40000).map(|i| format!("line {i}, held in the Writer until the exit\n")).collect();
    let out = run(Command::new(exe), limit);
    let stdout = text(&out.stdout);
    assert!(
        stdout == held,
        "{name}: {} of the {} bytes held came out; stderr: {}",
        stdout.len(),
        held.len(),
        text(&out.stderr)
    );
    assert_eq!(text(&out.stderr), stderr, "{name}");
    assert_eq!(out.status.code(), Some(1), "{name}");
}

/// Runs prompt.lsc's build `exe` with its input fed within `limit`: its
/// lines, each question on standard error, and success.
fn expect_prompts(exe: &Path, expected: &str, limit: Duration) {
    let out = run_fed(Command::new(exe), PROMPT_FIRST, PROMPT_LATER, limit);
    assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), PROMPT_QUESTIONS);
    assert!(out.status.success(), "{:?}", out.status);
}

/// The stream programs and cases on arm64 Linux, through QEMU, where the
/// kernel runs arm64 code (`LSC_ARM64_RUNS` makes a refusal a failure, as
/// on a build host).
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod on_arm64 {
    use super::*;

    /// How long an arm64 run may take: QEMU runs a program some seven
    /// times slower (tests/compiler_lsc_n9.rs, `ARM64_RUN_LIMIT`). The
    /// programs stop their tasks within a second or two.
    const ARM64_LIMIT: Duration = Duration::from_secs(60);

    /// lsc's arm64 Linux build of `source`, as `name`, or null where this
    /// machine cannot run arm64 code.
    fn built_arm64(name: &str, source: &str) -> Option<PathBuf> {
        let exe = built_with(&format!("{name}-arm64"), source, &["--target", "arm64-linux"]);
        if let Some(error) = refused(&exe) {
            let skip = error.raw_os_error() == Some(8) && std::env::var_os("LSC_ARM64_RUNS").is_none();
            assert!(skip, "{name}: arm64 run: {error}");
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
            return None;
        }
        Some(exe)
    }

    /// The error the kernel gives for a run of `exe` here, or null where it
    /// runs. A file another test's fork still holds open for writing is
    /// busy (ETXTBSY) for a moment, so that one is tried again.
    fn refused(exe: &Path) -> Option<std::io::Error> {
        let mut tries = 0;
        loop {
            let mut command = Command::new(exe);
            command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            match command.spawn() {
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

    /// tests/cancellation/`name`.lsc built for arm64, with its expected
    /// output.
    fn program_arm64(name: &str) -> Option<(PathBuf, String)> {
        let (source, expected) = program(name);
        Some((built_arm64(name, &source)?, expected))
    }

    /// Runs `exe` within `ARM64_LIMIT` and checks its output.
    fn expect_arm64(exe: &Path, expected: &str) {
        let out = run(Command::new(exe), ARM64_LIMIT);
        assert_eq!(text(&out.stdout), expected, "stderr: {}", text(&out.stderr));
        assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    }

    #[test]
    fn a_stopped_read_gives_its_reader_back_on_arm64() {
        let name = "reader_stop";
        let Some(exe) = built_arm64(name, &case_source(name)) else { return };
        let expected = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compiler_lsc_cancellation/reader_stop.out"),
        )
        .unwrap();
        expect_arm64(&exe, &expected);
    }

    #[test]
    fn a_stopped_stream_call_gives_its_reader_or_writer_back_on_arm64() {
        let Some((exe, expected)) = program_arm64("streams") else { return };
        expect_arm64(&exe, &expected);
    }

    #[test]
    fn a_stopped_prompt_gives_its_turn_and_its_line_back_on_arm64() {
        let Some((exe, expected)) = program_arm64("prompt") else { return };
        expect_prompts(&exe, &expected, ARM64_LIMIT);
    }

    #[test]
    fn a_stopped_writer_write_keeps_the_bytes_it_did_not_write_on_arm64() {
        let Some((exe, expected)) = program_arm64("writer_stop") else { return };
        expect_arm64(&exe, &expected);
        expect_every_accepted_line(Command::new(&exe), "lsc arm64", ARM64_LIMIT);
    }

    #[test]
    fn a_main_that_stops_still_writes_what_its_writers_hold_on_arm64() {
        for (name, stderr) in MAIN_STOPS {
            let Some(exe) = built_arm64(name, &case_source(name)) else { return };
            expect_main_stop(name, &exe, stderr, ARM64_LIMIT);
        }
    }
}
