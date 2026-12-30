//! A child killed by a fault signal fails the test that ran it, with a
//! line that starts `crashed by a fault signal:`, which our CI reads: a
//! crash is never a flake, so the run fails whatever the test's rerun
//! says (CI's results reader,
//! `crashedTests`). tests/cpu_limit's `run`, `timed` and `backstopped`,
//! and `checked_output`, check every child they run. SIGKILL, SIGTERM, SIGINT,
//! SIGHUP and SIGXCPU are no crash: budgets, time limits and
//! tests/cleanups.rs send them on purpose. A guard keeps the test files
//! that run lsc, lsc2 and the programs they build from running a child
//! with a bare `.output().unwrap()` or `.status().unwrap()`, which checks for no crash
//! (`no_bare_output_runs_in_the_lsc_test_files`).

#[path = "cpu_limit/mod.rs"]
mod cpu_limit;

use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::Duration;

use cpu_limit::{CheckedOutput, CheckedStatus};

/// `sh` that sends itself SIGNAL, by name, with no core file.
fn killed_by(signal: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", &format!("ulimit -c 0; kill -{signal} $$")]);
    command
}

#[test]
#[should_panic(expected = "crashed by a fault signal: sh died by SIGSEGV")]
fn run_fails_a_test_whose_child_died_by_sigsegv() {
    let _ = cpu_limit::run(&mut killed_by("SEGV"), Duration::from_secs(10));
}

#[test]
#[should_panic(expected = "crashed by a fault signal: sh died by SIGBUS")]
fn run_group_fails_a_test_whose_child_died_by_sigbus() {
    let _ = cpu_limit::run_group(&mut killed_by("BUS"), Duration::from_secs(10));
}

#[test]
#[should_panic(expected = "crashed by a fault signal: sh died by SIGABRT")]
fn checked_output_fails_a_test_whose_child_died_by_sigabrt() {
    killed_by("ABRT").checked_output();
}

#[test]
#[should_panic(expected = "crashed by a fault signal: sh died by SIGSEGV")]
fn checked_status_fails_a_test_whose_child_died_by_sigsegv() {
    killed_by("SEGV").checked_status();
}

#[test]
#[should_panic(expected = "crashed by a fault signal: sh died by SIGILL")]
fn timed_fails_a_test_whose_child_died_by_sigill() {
    let _ = cpu_limit::timed(&mut killed_by("ILL"));
}

#[test]
#[should_panic(expected = "crashed by a fault signal: sh died by SIGFPE")]
fn backstopped_fails_a_test_whose_child_died_by_sigfpe() {
    let _ = cpu_limit::backstopped(&mut killed_by("FPE"), Duration::from_secs(10));
}

/// `backstopped` reads its child's pipes while the child runs: a child
/// that writes 1 MiB to each, far past the 64 KiB a quiet box's pipe
/// holds, ends by itself and every byte comes back. Read only after the
/// child ended, as tests/web.rs's `invoke` did before Nov 30, 2026, the
/// child would block on its first full pipe until the backstop killed it.
#[test]
fn backstopped_reads_more_than_a_pipe_holds() {
    let mut command = Command::new("sh");
    command.args(["-c", "head -c 1048576 /dev/zero; head -c 1048576 /dev/zero >&2"]);
    let output = cpu_limit::backstopped(&mut command, Duration::from_secs(60));
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(output.stdout.len(), 1 << 20);
    assert_eq!(output.stderr.len(), 1 << 20);
}

/// A child over its CPU limit is reported with its user and system time
/// apart, and on Linux the host's load (cpu_limit's `over_limit_detail`),
/// after the words our CI reads (`of CPU time, over`): a child over by
/// system time on a loaded host can then be told from one that spun. The
/// shell spins to the kernel's RLIMIT_CPU, its 1 s limit plus 1 s, well
/// inside its 10 s clock limit.
#[test]
fn a_child_over_its_cpu_limit_is_reported_with_user_and_system_time_apart() {
    let mut spin = Command::new("sh");
    spin.args(["-c", "while :; do :; done"]);
    let why = match cpu_limit::run(&mut spin, Duration::from_secs(1)) {
        Ok(output) => panic!("the spin ended within its limit: {:?}", output.status),
        Err(why) => why,
    };
    assert!(why.contains(" of CPU time, over 1s (user "), "no user time after the limit: {why}");
    assert!(why.contains(", system "), "no system time: {why}");
    assert!(cpu_limit::ran_out_of_time(&Err(why.clone())), "not read as a time-out: {why}");
    if Path::new("/proc/loadavg").exists() {
        assert!(why.contains("; load ") && why.contains(" cores"), "no host load on Linux: {why}");
    }
    // On Linux, what the child was doing as it neared its limit, at half
    // and at 80% of it: the shell's one thread, running, with its CPU, and
    // the process's faults and switches.
    if Path::new("/proc/self/task").exists() {
        assert!(why.contains("; at 50% of the limit: "), "no first snapshot on Linux: {why}");
        assert!(why.contains("; at 80% of the limit: "), "no second snapshot on Linux: {why}");
        assert!(why.contains(" (sh) user "), "the shell's process: {why}");
        assert!(why.contains("minor faults ") && why.contains(", switches "), "faults and switches: {why}");
        assert!(why.contains("1x sh R syscall running"), "the spinning shell's thread: {why}");
    }
}

/// The snapshots walk the child's descendants: `lsc run --dev` starts the
/// program, or `node`, as its own child, and the time may be spent there
/// rather than in lsc itself.
/// Here the child is a shell that waits on a spinning shell. The outer shell
/// alone never reaches half its limit, so a walk that missed the grandchild
/// (a kernel without `/proc/<pid>/task/<tid>/children`) would take no
/// snapshot. The grandchild is killed at its 2 s RLIMIT_CPU (soft and hard
/// are equal, so by SIGKILL), and the outer shell's wait4 time then counts
/// it.
#[test]
fn the_over_limit_snapshots_name_a_spinning_grandchild() {
    if !Path::new("/proc/self/task").exists() {
        return;
    }
    let mut spin = Command::new("sh");
    spin.args(["-c", "sh -c 'while :; do :; done'; exit 0"]);
    let why = match cpu_limit::run(&mut spin, Duration::from_secs(1)) {
        Ok(output) => panic!("the spin ended within its limit: {:?}", output.status),
        Err(why) => why,
    };
    let (_, half) =
        why.split_once("; at 50% of the limit: ").unwrap_or_else(|| panic!("no first snapshot: {why}"));
    let (half, most) =
        half.split_once("; at 80% of the limit: ").unwrap_or_else(|| panic!("no second snapshot: {why}"));
    for (at, snapshot) in [("50%", half), ("80%", most)] {
        assert_eq!(snapshot.matches(" (sh) user ").count(), 2, "both shells at {at}: {why}");
        assert!(snapshot.contains("1x sh R syscall running"), "the spinning grandchild at {at}: {why}");
    }
}

/// SIGKILL, which no shell can ignore, ends the child and is no crash. The
/// other signals are checked by number, not sent: a shell started under
/// `nohup`, or in the background, ignores SIGHUP or SIGINT and would not
/// end.
#[test]
fn other_signals_are_no_crash() {
    let output = killed_by("KILL").checked_output();
    assert_eq!(output.status.signal(), Some(9), "SIGKILL ended sh");
    // SIGHUP, SIGINT, SIGKILL, SIGTERM, SIGXCPU.
    for signal in [1, 2, 9, 15, 24] {
        assert_eq!(cpu_limit::fault_signal(&ExitStatus::from_raw(signal)), None, "signal {signal}");
    }
    // SIGILL, SIGTRAP, SIGABRT, SIGFPE, SIGSEGV.
    for signal in [4, 5, 6, 8, 11] {
        assert!(cpu_limit::fault_signal(&ExitStatus::from_raw(signal)).is_some(), "signal {signal}");
    }
}

/// The bare runs that the files `no_bare_output_runs_in_the_lsc_test_files`
/// reads may keep: each runs a tool that is not lsc, lsc2 or a program
/// they built, whose crash is no bug of ours. Each entry is the file, a
/// piece of the first line of the run's statement, and why. Each must
/// name exactly one run, so the list cannot go stale or cover a new run.
const BARE_RUNS_ALLOWED: [(&str, &str, &str); 17] = [
    ("tests/compiler_lsc_checked_bounds.rs", "-print-prog-name=llvm-objdump", "clang names its llvm-objdump"),
    (
        "tests/compiler_lsc_checked_bounds.rs",
        "let dump = Command::new(llvm_objdump())",
        "llvm-objdump lists lsc's code (`function_code`)",
    ),
    ("tests/compiler_lsc_code_shapes.rs", "-print-prog-name=llvm-objdump", "clang names its llvm-objdump"),
    (
        "tests/compiler_lsc_code_shapes.rs",
        "let dump = objdump.output().unwrap();",
        "llvm-objdump lists lsc's code (`mnemonics`)",
    ),
    ("tests/compiler_lsc_home.rs", r#"Command::new("codesign")"#, "Apple's codesign checks a signature"),
    (
        "tests/compiler_lsc_lock_wait.rs",
        r#"let out = gdb.output().expect("gdb runs");"#,
        "gdb reads lsc_lock's kill-switch word in lsc's program at main",
    ),
    (
        "tests/compiler_lsc_lock_wait.rs",
        r#"Command::new("objdump")"#,
        "GNU objdump disassembles lsc_lock's fast path in lsc's code",
    ),
    ("tests/compiler_lsc_n5.rs", r#"Command::new("objdump")"#, "GNU objdump lists lsc's code"),
    ("tests/compiler_lsc_no_traps.rs", "-print-prog-name=llvm-objdump", "clang names its llvm-objdump"),
    ("tests/compiler_lsc_run.rs", r#"Command::new("pgrep")"#, "pgrep lists the children a program left"),
    ("tests/compiler_lsc_secrets.rs", "-print-prog-name=llvm-objdump", "clang names its llvm-objdump"),
    (
        "tests/compiler_lsc_secrets.rs",
        "let output = command.arg(program).output().unwrap();",
        "llvm-objdump lists lsc's code (`function_at`)",
    ),
    (
        "tests/compiler_lsc_strip.rs",
        "succeeded(tool, &command.output().unwrap());",
        "strip, objcopy and llvm-objcopy strip lsc's program",
    ),
    (
        "tests/compiler_lsc_unwind.rs",
        r#"Command::new("gdb")"#,
        "gdb unwinds lsc's program through its .eh_frame",
    ),
    (
        "tests/compiler_lsc_unwind.rs",
        r#"Command::new("objdump")"#,
        "GNU objdump finds the stop addresses in lsc's code",
    ),
    (
        "tests/compiler_lsc_unwind.rs",
        r#"Command::new("readelf")"#,
        "readelf lists the program's symbols and unwind sections",
    ),
    (
        "tests/compiler_lsc_update.rs",
        r#"Command::new("/usr/bin/ssh-keygen")"#,
        "OpenSSH's ssh-keygen prints a release key's fingerprint",
    ),
];

/// The runs whose crash by a fault signal a bare `.unwrap()` or `.expect(`
/// lets pass: `.output()` (`checked_output`) and `.status()`
/// (`checked_status`). A `.status()` the test maps, as a tool probe does
/// (`.status().map(..)`), keeps no verdict a crash could hide in, and is
/// not counted as bare.
const RUNS: [&str; 2] = [".output()", ".status()"];

/// The bare runs in `text`, a test file's source: each line, numbered
/// from 1, where a `.output()` or `.status()` meets `.unwrap()` or `.expect(` on the same
/// line or the next, with the first line of its statement, trimmed (the
/// line above those that start with `.`). Comment lines are skipped.
fn bare_runs(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut runs = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let code = line.trim();
        if code.starts_with("//") {
            continue;
        }
        let same_line = RUNS
            .iter()
            .any(|run| code.contains(&format!("{run}.unwrap()")) || code.contains(&format!("{run}.expect(")));
        let next_line = RUNS.iter().any(|run| code.ends_with(run))
            && lines.get(index + 1).is_some_and(|next| {
                let next = next.trim();
                next.starts_with(".unwrap()") || next.starts_with(".expect(")
            });
        if !same_line && !next_line {
            continue;
        }
        let mut first = index;
        while first > 0 && lines[first].trim().starts_with('.') {
            first -= 1;
        }
        runs.push((index + 1, lines[first].trim().to_string()));
    }
    runs
}

#[test]
fn bare_runs_finds_both_forms_and_nothing_else() {
    let text = "\
let a = Command::new(lsc()).arg(x).output().unwrap();
let b = Command::new(lsc())
    .arg(x)
    .output()
    .unwrap();
let c = Command::new(lsc()).arg(x).output().expect(\"lsc\");
let d = Command::new(lsc()).arg(x).checked_output();
let e = Command::new(lsc()).arg(x).status().expect(\"lsc\");
let f = Command::new(lsc())
    .arg(x)
    .status()
    .unwrap();
let g = Command::new(lsc()).arg(x).checked_status();
let h = Command::new(tool).arg(\"--version\").status().map(|s| s.success()).unwrap_or(false);
// a bare `.output().unwrap()` in a comment
match command.output() {
    other => return other.unwrap(),
}
";
    let found = bare_runs(text);
    assert_eq!(
        found,
        [
            (1, "let a = Command::new(lsc()).arg(x).output().unwrap();".to_string()),
            (4, "let b = Command::new(lsc())".to_string()),
            (6, "let c = Command::new(lsc()).arg(x).output().expect(\"lsc\");".to_string()),
            (8, "let e = Command::new(lsc()).arg(x).status().expect(\"lsc\");".to_string()),
            (11, "let f = Command::new(lsc())".to_string()),
        ]
    );
}

/// Mutation row: a `.status()` run left bare fails the lint. Each
/// `checked_status()` in the files the lint reads is put back as a bare
/// `.status().expect(..)`, and `bare_runs` must then find it, one run for
/// one, so a lint that scanned only `.output()` runs would fail here.
#[test]
fn a_bare_status_run_is_found_where_checked_status_was() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut mutated = 0;
    for name in ["compiler_lsc_lock_wait.rs", "compiler_lsc_unwind.rs", "compiler_lsc_n7.rs"] {
        let text = std::fs::read_to_string(tests.join(name)).unwrap();
        let checked = text.matches(".checked_status()").count();
        assert!(checked > 0, "{name} runs no `checked_status`; pick another file");
        let before = bare_runs(&text).len();
        let bare = text.replace(".checked_status()", ".status().expect(\"runs\")");
        let after = bare_runs(&bare).len();
        assert_eq!(after, before + checked, "{name}: a bare `.status()` run went unseen");
        mutated += checked;
    }
    assert!(mutated >= 3, "too few runs mutated: {mutated}");
}

/// A test file that runs lsc, lsc2 or a program they built runs each
/// child through `checked_output`, `checked_status` or a `cpu_limit` run,
/// never a bare `.output().unwrap()` or `.status().unwrap()`, which lets a
/// crash by a fault signal pass as an
/// ordinary failure that a rerun clears. It
/// reads tests/golden*.rs and tests/compiler_lsc_*.rs; the tools that
/// are not ours are listed in `BARE_RUNS_ALLOWED`. A `.output()` whose
/// `Result` the test handles, as a retry while a new program is busy
/// (ETXTBSY) does, is not bare, and checks its output with `check_fault`.
#[test]
fn no_bare_output_runs_in_the_lsc_test_files() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files: Vec<String> = std::fs::read_dir(&tests)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".rs"))
        .filter(|name| name.starts_with("golden") || name.starts_with("compiler_lsc_"))
        .collect();
    files.sort();
    assert!(files.len() >= 40, "too few test files read: {files:?}");
    let mut bare = Vec::new();
    let mut allowed = [0; BARE_RUNS_ALLOWED.len()];
    for name in &files {
        let file = format!("tests/{name}");
        let text = std::fs::read_to_string(tests.join(name)).unwrap();
        for (line, statement) in bare_runs(&text) {
            let listed = BARE_RUNS_ALLOWED
                .iter()
                .position(|(path, piece, _)| *path == file && statement.contains(piece));
            match listed {
                Some(index) => allowed[index] += 1,
                None => bare.push(format!("{file}:{line}: {statement}")),
            }
        }
    }
    assert!(
        bare.is_empty(),
        "bare `.output()` or `.status()` runs with `.unwrap()` or `.expect(`: use `.checked_output()` \
         or `.checked_status()` (tests/cpu_limit/mod.rs, `CheckedOutput`, `CheckedStatus`), so a \
         crash by a fault signal fails the test with the line our CI reads; or, for a tool that is not \
         lsc, lsc2 or a program they built, list it in BARE_RUNS_ALLOWED with why:\n{}",
        bare.join("\n")
    );
    for ((file, piece, _), count) in BARE_RUNS_ALLOWED.iter().zip(allowed) {
        assert_eq!(count, 1, "BARE_RUNS_ALLOWED's `{piece}` in {file} names one run; it matched {count}");
    }
}
