//! Golden tests: every program in tests/programs/ compiles, runs, and
//! prints the lines of its `// expect:` comments. Every program in
//! tests/errors/ fails to compile with one error line for each of its
//! `// error:` comments, in order, each holding that comment's message.
//! The poisoned run of tests/programs built them with the Rust lsc's
//! library and went with its sources when it was deleted;
//! tests/compiler_lsc2_checked_runs.rs builds them with lsc2's
//! `--checked-heap`, which poisons each freed block the same way.

mod cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

/// How much CPU time one child may take: a range analysis that does not
/// reach its fixed point must fail CI, not hang it. Of the programs whose
/// cost was measured against it: tests/programs/tasks-reserve-helpers.lsc,
/// one of the heavier task programs (64 spinning tasks), took 0.80 to 0.82 s
/// of CPU with two workers and 0.94 to 0.99 s with the default count, on
/// a PR build host at load 30 to 100 on Nov 24 2026.
const LIMIT: Duration = Duration::from_secs(20);

/// Runs `cmd`, failing the test if it takes more than `LIMIT` of CPU time,
/// or `cpu_limit::wall_limit` of that by the clock (tests/cpu_limit/).
fn within_limit(cmd: &mut Command, path: &Path) -> std::process::Output {
    cpu_limit::run(cmd, LIMIT).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

fn sources(dir: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(dir);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "lsc"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in {}", dir.display());
    files
}

fn directive(source: &str, key: &str) -> Vec<String> {
    let key = format!(" {key}:");
    source
        .lines()
        .filter_map(|l| comments::directive(l, &key))
        .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
        .collect()
}

/// The `lsc build` flags of a program's `// build:` line, such as
/// `--memory 8_mib --stack 4_mib` placed before its path.
fn build_flags(source: &str) -> Vec<String> {
    directive(source, "build").iter().flat_map(|line| line.split_whitespace().map(str::to_string)).collect()
}

/// Runs `check` over `items` on a worker pool sized to the box (capped at
/// 16, and at the jobs the host reserved for the run, each case holding
/// one of the run's slots while it runs: tests/support/pick_jobs.rs), and
/// returns every failure message, in the same order `items` is in, so the
/// output is deterministic when `items` is pre-sorted by path.
fn run_in_parallel<T, F>(items: &[T], check: F) -> Vec<String>
where
    T: Sync,
    F: Fn(&T) -> Vec<String> + Sync,
{
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(16)
        .min(pick_jobs::reserved_jobs());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let checked = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, Vec<String>)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else { break };
                    let messages = {
                        let _slot = pick_jobs::run_slot();
                        check(item)
                    };
                    checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if !messages.is_empty() {
                        results.lock().unwrap().push((index, messages));
                    }
                }
            });
        }
    });
    // Every file on the list is checked exactly once. The list is the one the
    // serial loop read; a file the listing filter skips is not on it.
    assert_eq!(checked.into_inner(), items.len(), "not every corpus file was checked");
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().flat_map(|(_, messages)| messages).collect()
}

/// How many tests share each run over tests/programs, so that nextest runs
/// them at once, and our CI's partition by count (`--partition slice:k/n`)
/// puts them on different runners. As one test each,
/// `programs_print_expected_output` took 335 s (and the Rust lsc's
/// poisoned run 313 s, and its `generated_code_has_no_traps` 224 s, gone
/// with it) in our CI's run of main 1379bffb on Nov 7 2026, under the load
/// of a 32-thread Rust slice: they set the floor of a run. Each test that
/// `shard_tests!` writes below takes one shard of one run; each run has
/// `SHARDS` of them.
const SHARDS: usize = 3;

/// Every `SHARDS`th program of tests/programs, from the `shard`th, in the
/// sorted order `sources` gives. The shards of one run name each program
/// once, so they write no file in common, though they share a folder.
fn shard_of(shard: usize) -> Vec<PathBuf> {
    sources("programs").into_iter().skip(shard).step_by(SHARDS).collect()
}

/// Writes one `#[test]` for each `fn <test>: <run>(<shard>)`, which runs
/// `<run>` over shard `<shard>` of tests/programs, and `SHARD_TESTS`, which
/// lists each as (`<run>`, `<shard>`) for `the_shards_take_each_program_once`.
/// Each line names its test after `fn `, so a search for the test's name
/// finds it.
macro_rules! shard_tests {
    ($(fn $test:ident: $run:ident($shard:literal)),* $(,)?) => {
        /// Each shard test, as the run it takes part in and its shard.
        const SHARD_TESTS: &[(&str, usize)] = &[$((stringify!($run), $shard)),*];
        $(
            #[test]
            fn $test() {
                $run($shard);
            }
        )*
    };
}

shard_tests!(
    fn programs_print_expected_output_shard_0: programs_print_expected_output(0),
    fn programs_print_expected_output_shard_1: programs_print_expected_output(1),
    fn programs_print_expected_output_shard_2: programs_print_expected_output(2),
);

/// Each run over tests/programs that `shard_tests!` splits.
const SHARDED_RUNS: [&str; 1] = ["programs_print_expected_output"];

/// The shard tests take each program once in each run: every run has one
/// test for each shard of `0..SHARDS` and no other, and those shards hold
/// each program of tests/programs once.
#[test]
fn the_shards_take_each_program_once() {
    let mut runs: Vec<&str> = SHARD_TESTS.iter().map(|(run, _)| *run).collect();
    runs.sort_unstable();
    runs.dedup();
    let mut sharded = SHARDED_RUNS.to_vec();
    sharded.sort_unstable();
    assert_eq!(runs, sharded);
    for run in SHARDED_RUNS {
        let shards: Vec<usize> =
            SHARD_TESTS.iter().filter(|(name, _)| *name == run).map(|(_, shard)| *shard).collect();
        assert_eq!(shards, (0..SHARDS).collect::<Vec<_>>(), "the shards of {run}");
    }
    let mut taken: Vec<PathBuf> = (0..SHARDS).flat_map(shard_of).collect();
    taken.sort();
    assert_eq!(taken, sources("programs"));
}

/// Every program of shard `shard` (`shard_of`) builds, runs, and prints the
/// lines of its `// expect:` comments, with the exit status of its `// exit:`
/// comment or 0.
fn programs_print_expected_output(shard: usize) {
    pin_umask();
    let out_dir = target_tmpdir().join("programs");
    std::fs::create_dir_all(&out_dir).unwrap();
    let paths = shard_of(shard);
    let failures = run_in_parallel(&paths, |path| {
        let mut failures = Vec::new();
        let source = std::fs::read_to_string(path).unwrap();
        let expected = directive(&source, "expect");
        let exe = out_dir.join(path.file_stem().unwrap());
        let build = within_limit(
            lsc().args(["build", "--dev"]).args(build_flags(&source)).arg(path).arg("-o").arg(&exe),
            path,
        );
        if !build.status.success() {
            failures.push(format!(
                "{}: build failed:\n{}",
                path.display(),
                String::from_utf8_lossy(&build.stderr)
            ));
            return failures;
        }
        // Limited by CPU time, and with the empty stdin that
        // `Command::output` gave: a program that waits for good must fail
        // its test, not hold its shard until our CI's one-hour job limit,
        // as unix-sockets.lsc's server, left in accept by a client that lost
        // the race to its listen, did twice on Nov 9.
        let run = within_limit(Command::new(&exe).stdin(Stdio::null()), path);
        let stdout = String::from_utf8_lossy(&run.stdout);
        let actual: Vec<&str> = stdout.lines().collect();
        let want_status = directive(&source, "exit").first().map(|s| s.parse::<i32>().unwrap());
        if actual != expected || run.status.code() != Some(want_status.unwrap_or(0)) {
            failures.push(format!(
                "{}: expected {:?} (exit {:?}), got {:?} (exit {:?})\nstderr: {}",
                path.display(),
                expected,
                want_status.unwrap_or(0),
                actual,
                run.status.code(),
                String::from_utf8_lossy(&run.stderr)
            ));
        }
        failures
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn errors_report_expected_message() {
    let paths = sources("errors");
    let failures = run_in_parallel(&paths, |path| {
        let mut failures = Vec::new();
        let source = std::fs::read_to_string(path).unwrap();
        let expected = directive(&source, "error");
        assert!(!expected.is_empty(), "{}: an `// error:` line", path.display());
        let check = within_limit(lsc().args(["check", "--dev"]).arg(path), path);
        let stderr = String::from_utf8_lossy(&check.stderr);
        // lsc prints each bounds and overflow proof error it finds
        // so a file lists each error line it expects.
        let errors: Vec<&str> = stderr.lines().filter(|line| line.contains(": error: ")).collect();
        let matched = errors.len() == expected.len()
            && errors.iter().zip(&expected).all(|(line, want)| line.contains(want.as_str()));
        if check.status.success() || !matched {
            failures.push(format!(
                "{}: expected errors {:?}, got status {:?}, stderr:\n{}",
                path.display(),
                expected,
                check.status.code(),
                stderr
            ));
        }
        failures
    });
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// `# expect: 3` is `// expect: 3`, and a `###`, `#!` or `##` line, or a
/// `#` after code, names no directive.
#[test]
fn hash_comments_read_as_slashes() {
    let key = " expect: ";
    assert_eq!(comments::directive("// expect: 3", key), Some("3"));
    assert_eq!(comments::directive("# expect: 3", key), Some("3"));
    assert_eq!(comments::directive("#! expect: 3", key), None);
    assert_eq!(comments::directive("###", key), None);
    assert_eq!(comments::directive("## expect: 3", key), None);
    assert_eq!(comments::directive("x # expect: 3", key), None);
    assert!(comments::is_comment("# a"));
    assert!(comments::is_comment("// a"));
    assert!(comments::is_comment("###"));
    assert!(!comments::is_comment("x = 1"));
    assert_eq!(comments::before_comment("x = 1  # a"), "x = 1  ");
    assert_eq!(comments::before_comment("x = 1  // a"), "x = 1  ");
    assert_eq!(comments::before_comment("s = raw#'a#b'# + 1"), "s = raw#'a#b'# + 1");
    assert_eq!(comments::before_comment("# all"), "");
}

/// Sets this test process's umask to 022, which its children inherit: the
/// expected outputs print file modes made under 022, and a box may run with
/// another umask (one uses 077). `tests/m11.rs` sets it per child.
fn pin_umask() {
    #[cfg(target_os = "macos")]
    type Mode = u16;
    #[cfg(not(target_os = "macos"))]
    type Mode = u32;
    unsafe extern "C" {
        fn umask(mask: Mode) -> Mode;
    }
    // SAFETY: umask(2) only sets the process's file mode creation mask.
    unsafe {
        umask(0o022);
    }
}
