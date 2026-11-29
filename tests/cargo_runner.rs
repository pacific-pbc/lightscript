//! The Linux runner in .cargo/config.toml, through which cargo test,
//! cargo run and nextest start each program: it raises the soft open-file
//! limit to the hard one, at most 65536, never lowers it, and execs the
//! program with the same arguments and status. An ssh session on the build
//! hosts starts at a soft 1024, and on Nov 9 2026 a `cargo test` typed in
//! one on a CI host failed 48 times with "Too many open files".

#![cfg(target_os = "linux")]

use std::process::{Command, Output};

/// The highest soft limit the runner raises to.
const CAP: u64 = 65536;

/// .cargo/config.toml as this test was built with it.
const CONFIG: &str = include_str!("../.cargo/config.toml");

/// The variables that replace the runner on the build hosts' two triples.
const RUNNER_VARIABLES: [&str; 2] =
    ["CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER", "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER"];

/// The runner's script: the TOML literal string (between single quotes)
/// that ends the line `runner = ["/bin/sh", "-c", '...']`.
fn script() -> &'static str {
    let prefix = "runner = [\"/bin/sh\", \"-c\", '";
    let line = CONFIG
        .lines()
        .find(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!(".cargo/config.toml has no line starting {prefix}"));
    let rest = line.strip_prefix(prefix).unwrap();
    rest.strip_suffix("']").unwrap_or_else(|| panic!("the runner line doesn't end with ']: {line}"))
}

/// This process's soft and hard open-file limits, from the "Max open
/// files" line of /proc/self/limits.
fn own_limits() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/self/limits").unwrap();
    let line = text.lines().find(|line| line.starts_with("Max open files")).unwrap();
    let mut numbers = line["Max open files".len()..]
        .split_whitespace()
        .map(|word| word.parse::<u64>().unwrap_or_else(|_| panic!("a limit that isn't a number: {line}")));
    (numbers.next().unwrap(), numbers.next().unwrap())
}

/// The runner, as cargo starts it, around `program`: `/bin/sh -c <script>
/// <program> <args>`, after `setup`, shell that sets the limits it starts
/// at.
fn through_runner(setup: &str, program: &[&str]) -> Output {
    let starts = format!("{setup} exec \"$@\"");
    Command::new("/bin/sh")
        .args(["-c", &starts, "setup", "/bin/sh", "-c", script()])
        .args(program)
        .output()
        .unwrap()
}

/// The soft and hard limits the program the runner starts sees, after
/// `setup`; the runner must say nothing on stderr.
fn limits_seen(setup: &str) -> String {
    let shown = through_runner(setup, &["/bin/sh", "-c", "echo \"$(ulimit -Sn) $(ulimit -Hn)\""]);
    let stderr = String::from_utf8_lossy(&shown.stderr);
    assert!(
        shown.status.success() && stderr.is_empty(),
        "after {setup}: {:?}, stderr:\n{stderr}",
        shown.status
    );
    String::from_utf8(shown.stdout).unwrap().trim().to_string()
}

/// Started at a soft 1024 under this process's hard limit, as an ssh
/// session on the build hosts starts, the program sees min(hard, 65536).
#[test]
fn a_low_soft_limit_rises_to_the_hard_one_up_to_65536() {
    let (_, hard) = own_limits();
    if hard < 1024 {
        eprintln!("skipped: this process's hard open-file limit is {hard}, under 1024");
        return;
    }
    assert_eq!(limits_seen("ulimit -Sn 1024 &&"), format!("{} {hard}", hard.min(CAP)));
}

/// A hard limit under the cap is the soft one the program gets, and a soft
/// limit already at the hard one stays, with nothing on stderr.
#[test]
fn a_hard_limit_under_65536_is_the_soft_one() {
    let (_, hard) = own_limits();
    if hard < 4096 {
        eprintln!("skipped: this process's hard open-file limit is {hard}, under 4096");
        return;
    }
    assert_eq!(limits_seen("ulimit -Sn 256 && ulimit -Hn 4096 &&"), "4096 4096");
    assert_eq!(limits_seen("ulimit -Sn 256 && ulimit -Hn 256 &&"), "256 256");
}

/// A soft limit above the cap, as a CI host's ssh wrapper sets (and the deleted merge queue did)
/// (the hard one, 524288 on the build hosts), is never lowered.
#[test]
fn a_soft_limit_above_65536_is_never_lowered() {
    let (_, hard) = own_limits();
    if hard < 100_000 {
        eprintln!("skipped: this process's hard open-file limit is {hard}, under 100000");
        return;
    }
    assert_eq!(limits_seen("ulimit -Sn 100000 &&"), format!("100000 {hard}"));
}

/// The program gets its arguments as cargo passed them, and the runner
/// ends with its status.
#[test]
fn the_program_gets_its_arguments_and_the_runner_its_status() {
    let ran = through_runner(
        "",
        &["/bin/sh", "-c", "printf '%s|' \"$0\" \"$@\"; exit 7", "zero", "a b", "'c'", "", "$HOME"],
    );
    assert_eq!(ran.status.code(), Some(7), "stderr:\n{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "zero|a b|'c'||$HOME|");
}

/// This test itself, when cargo or nextest started it (cargo sets `CARGO`,
/// nextest `NEXTEST`), runs at min(hard, 65536) or above: at a soft 1024
/// in an ssh session, that holds only through the runner. Under Bazel, or
/// a binary run by hand, nothing raises it, and a CARGO_TARGET_<triple>_RUNNER
/// variable replaces the runner, so the test says so and passes.
#[test]
fn cargo_started_this_test_at_the_raised_limit() {
    if std::env::var_os("CARGO").is_none() && std::env::var_os("NEXTEST").is_none() {
        eprintln!("skipped: neither cargo nor nextest started this test (no CARGO or NEXTEST variable)");
        return;
    }
    for name in RUNNER_VARIABLES {
        if std::env::var_os(name).is_some() {
            eprintln!("skipped: {name} replaces the runner in .cargo/config.toml");
            return;
        }
    }
    let (soft, hard) = own_limits();
    let want = hard.min(CAP);
    assert!(
        soft >= want,
        "this test started at a soft open-file limit of {soft} (hard {hard}), under {want}: cargo or nextest \
         started it without the runner in .cargo/config.toml, which raises it"
    );
}

/// The variables the runner's share reads or sets (.cargo/config.toml,
/// "Under a host job reservation"), which each case below sets itself.
const SHARE_VARIABLES: [&str; 7] = [
    "PICK_JOBS",
    "NEXTEST_TEST_THREADS",
    "RUST_TEST_THREADS",
    "LSC_CPU_WORKERS",
    "PICK_SHARED_WORKERS",
    "NEXTEST_RUN_ID",
    "TMPDIR",
];

/// A fresh folder of this test's own, under the target directory.
fn fresh(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("cargo_runner-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A test binary as cargo test and nextest start it, under a `deps`
/// folder: a link to /bin/sh there.
fn test_binary(name: &str) -> std::path::PathBuf {
    let deps = fresh(name).join("deps");
    std::fs::create_dir_all(&deps).unwrap();
    let sh = deps.join("sh");
    std::os::unix::fs::symlink("/bin/sh", &sh).unwrap();
    sh
}

/// What `program` (a shell) sees through the runner with `env` set and
/// the rest of `SHARE_VARIABLES` removed: `LSC_CPU_WORKERS`,
/// `PICK_SHARED_WORKERS` (each `unset` where it is) and its own pid,
/// joined by spaces. The runner must say nothing on stderr.
fn shared_through_runner(program: &std::path::Path, env: &[(&str, &str)]) -> String {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script()]).arg(program);
    command.args(["-c", "echo \"${LSC_CPU_WORKERS-unset} ${PICK_SHARED_WORKERS-unset} $$\""]);
    for name in SHARE_VARIABLES {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    let shown = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&shown.stderr);
    assert!(
        shown.status.success() && stderr.is_empty(),
        "with {env:?}: {:?}, stderr:\n{stderr}",
        shown.status
    );
    String::from_utf8(shown.stdout).unwrap().trim().to_string()
}

/// `shared_through_runner` without the pid.
fn workers_through_runner(program: &std::path::Path, env: &[(&str, &str)]) -> String {
    let said = shared_through_runner(program, env);
    said.rsplit_once(' ').map_or(said.clone(), |(shares, _)| shares.to_string())
}

/// Under a reservation a test binary gets its share of the pick's cores as
/// `LSC_CPU_WORKERS`, at least 2 (momentum audit 2026-11-09T1553Z, F3),
/// with `PICK_SHARED_WORKERS` naming what the runner set; a value the run
/// gave stays, and a program outside a deps folder (cargo run's) or a run
/// without a plain `PICK_JOBS` gets nothing.
#[test]
fn a_test_binary_gets_its_share_of_the_pick() {
    let test = test_binary("share");
    let cases: [(&[(&str, &str)], &str); 14] = [
        (&[("PICK_JOBS", "16"), ("NEXTEST_TEST_THREADS", "16")], "2 2"),
        (&[("PICK_JOBS", "31"), ("NEXTEST_TEST_THREADS", "31")], "2 2"),
        (&[("PICK_JOBS", "16")], "2 2"),
        (&[("PICK_JOBS", "16"), ("NEXTEST_TEST_THREADS", "4")], "4 4"),
        (&[("PICK_JOBS", "16"), ("NEXTEST_TEST_THREADS", "7")], "2 2"),
        (&[("PICK_JOBS", "64"), ("RUST_TEST_THREADS", "4")], "16 16"),
        (&[("PICK_JOBS", "64"), ("NEXTEST_TEST_THREADS", "32"), ("RUST_TEST_THREADS", "4")], "2 2"),
        (&[("PICK_JOBS", "64"), ("NEXTEST_TEST_THREADS", "08"), ("RUST_TEST_THREADS", "4")], "16 16"),
        (&[("PICK_JOBS", "16"), ("LSC_CPU_WORKERS", "7")], "7 unset"),
        (&[("PICK_JOBS", "16"), ("LSC_CPU_WORKERS", "")], "2 2"),
        (&[], "unset unset"),
        (&[("PICK_JOBS", "0")], "unset unset"),
        (&[("PICK_JOBS", "016")], "unset unset"),
        (&[("PICK_JOBS", "1234567")], "unset unset"),
    ];
    for (env, want) in cases {
        assert_eq!(workers_through_runner(&test, env), want, "{env:?}");
    }
    assert_eq!(
        workers_through_runner(std::path::Path::new("/bin/sh"), &[("PICK_JOBS", "16")]),
        "unset unset"
    );
    // A program in a folder below one named deps, such as a target folder
    // under a checkout in a deps folder, is not a test binary.
    let nested = test.parent().unwrap().join("bin");
    std::fs::create_dir_all(&nested).unwrap();
    std::os::unix::fs::symlink("/bin/sh", nested.join("sh")).unwrap();
    assert_eq!(workers_through_runner(&nested.join("sh"), &[("PICK_JOBS", "16")]), "unset unset");
}

/// In a nextest run under a reservation, the runner registers the test
/// process by its pid in the run's slot folder, which exec keeps, after
/// removing the files of processes that have ended; with a run id that
/// isn't a plain name, a relative TMPDIR or no reservation it writes
/// nothing (tests/support/pick_jobs.rs, item 4).
#[test]
fn a_test_binary_registers_in_its_nextest_runs_folder() {
    let test = test_binary("register");
    let tmp = fresh("register-tmp");
    let tmpdir = tmp.to_str().unwrap();
    let tests = tmp.join("lsc-pick-jobs-run-1").join("tests");
    std::fs::create_dir_all(&tests).unwrap();
    // A pid past any pid_max: its process has ended.
    std::fs::write(tests.join("4294967295"), "").unwrap();
    let env = [("PICK_JOBS", "16"), ("NEXTEST_RUN_ID", "run-1"), ("TMPDIR", tmpdir)];
    let said = shared_through_runner(&test, &env);
    let pid = said.rsplit(' ').next().unwrap();
    let mut names: Vec<String> =
        std::fs::read_dir(&tests).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, [pid.to_string()], "the folder after {said}");
    for env in [
        [("PICK_JOBS", "16"), ("NEXTEST_RUN_ID", "../up"), ("TMPDIR", tmpdir)],
        [("PICK_JOBS", "16"), ("NEXTEST_RUN_ID", "run-2"), ("TMPDIR", "relative")],
        [("PICK_JOBS", "x"), ("NEXTEST_RUN_ID", "run-3"), ("TMPDIR", tmpdir)],
    ] {
        shared_through_runner(&test, &env);
    }
    let mut made: Vec<String> =
        std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    made.sort();
    assert_eq!(made, ["lsc-pick-jobs-run-1"], "only run-1's folder");
    std::fs::remove_dir_all(&tmp).unwrap();
}
