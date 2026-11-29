//! `lsc fix` must preserve every golden program's output and exit status,
//! keep each line break, and find nothing to change the second time.

mod cpu_limit;

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/pick_jobs.rs"]
mod pick_jobs;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn lsc() -> Command {
    Command::new(lsc_test_compiler::path())
}

/// The most CPU time one command here takes on a quiet host, cold: lsc
/// build --dev of tests/programs/root-names-capability.lsc, 8.9 s on a build host
/// with an empty cache and the CPU workers the cargo runner gave a run of
/// 2 to 8 cores at one test thread, and 6.9 s on another with LSC_CPU_WORKERS
/// 2 (Nov 22 2026; a scan-flake investigation). The next largest build took 4.3 s, a fix
/// 5.0 s and a program's run 3.0 s.
const QUIET_LARGEST: Duration = Duration::from_secs(9);

/// The CPU time a command may take: at least `cpu_limit::LOADED_SMT_FACTOR`
/// times `QUIET_LARGEST`, as the other suites keep for a loaded CI host with
/// two threads per core (`the_limit_leaves_room_on_a_loaded_smt_host`). It
/// was 20 s, about 2.2 times the largest command, and our CI's runs failed
/// here with small programs over it (21 to 43 s, Nov 18 to 22 2026). One at
/// 1791141a was a 20.9 s build at load 278 on a run that reserved 32 CPUs.
const LIMIT: Duration = Duration::from_secs(60);

/// Runs `command`, failing if it takes more than `LIMIT` of CPU time, or
/// `cpu_limit::wall_limit` of that by the clock (tests/cpu_limit/). The
/// error names the command, its arguments and the CPU workers it ran with
/// (`LSC_CPU_WORKERS`, as the test process has it: the run's, the cargo
/// runner's or pick_jobs.rs's), and the host's load then, so a failure says
/// whether a build, a run or a fix took it (a scan-flake investigation).
fn within_limit(command: &mut Command) -> Result<Output, String> {
    cpu_limit::run(command, LIMIT).map_err(|error| {
        let program = command.get_program().to_string_lossy().into_owned();
        let args: Vec<String> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        let workers = std::env::var("LSC_CPU_WORKERS").unwrap_or_else(|_| "unset".to_string());
        let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
        format!(
            "command `{program} {}` (LSC_CPU_WORKERS {workers}, load {}) {error}",
            args.join(" "),
            load.split_whitespace().take(3).collect::<Vec<_>>().join(" ")
        )
    })
}

fn directive(source: &str, key: &str) -> Vec<String> {
    let key = format!(" {key}:");
    source
        .lines()
        .filter_map(|line| comments::directive(line, &key))
        .map(|rest| rest.strip_prefix(' ').unwrap_or(rest).to_string())
        .collect()
}

fn build_and_run(source: &Path, executable: &Path) -> Result<Output, String> {
    // A `// build:` line's flags, such as `--memory 8_mib`, as
    // tests/golden.rs passes them.
    let text = std::fs::read_to_string(source).map_err(|error| error.to_string())?;
    let flags: Vec<String> = directive(&text, "build")
        .iter()
        .flat_map(|line| line.split_whitespace().map(str::to_string))
        .collect();
    let build =
        within_limit(lsc().args(["build", "--dev"]).args(flags).arg(source).arg("-o").arg(executable))?;
    if !build.status.success() {
        return Err(format!("build failed:\n{}", String::from_utf8_lossy(&build.stderr)));
    }
    within_limit(&mut Command::new(executable))
}

/// Runs `check` over `items` on a worker pool sized to the box (capped at
/// 16, and at the jobs the host picker reserved for the run, each case holding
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

/// Fixes one fixture and checks that `lsc fix` preserves its output and
/// exit status. Each fixture gets its own copy and its own "before"/"after"
/// executable paths (derived from the file stem) so concurrent fixtures
/// never write the same path.
fn check_one(path: &Path, temp_dir: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    let source = std::fs::read_to_string(path).unwrap();
    let copy = temp_dir.join(path.file_name().unwrap());
    std::fs::write(&copy, &source).unwrap();
    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
    let before_exe = temp_dir.join(format!("{stem}-before"));
    let after_exe = temp_dir.join(format!("{stem}-after"));

    // Each fixture is a separate program with its own main function.
    let fixed = within_limit(lsc().arg("fix").arg(&copy));
    assert_eq!(std::fs::read_to_string(path).unwrap(), source, "changed {}", path.display());
    match fixed {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            failures.push(format!(
                "{}: fix failed:\n{}",
                path.display(),
                String::from_utf8_lossy(&output.stderr)
            ));
            return failures;
        }
        Err(error) => {
            failures.push(format!("{}: fix failed: {error}", path.display()));
            return failures;
        }
    }
    // A fix changes only the text it rewrites, so every line break stays
    // where it was and a second fix finds nothing to change, whether or not
    // the fixture is in `lsc fmt` form (58 of 281 were not, Nov 3 2026).
    let fixed_text = std::fs::read_to_string(&copy).unwrap();
    let breaks = |text: &str| text.match_indices('\n').count();
    if breaks(&fixed_text) != breaks(&source) || fixed_text.ends_with('\n') != source.ends_with('\n') {
        failures.push(format!("{}: fix moved a line break:\n{fixed_text}", path.display()));
    }
    match within_limit(lsc().args(["fix", "--check"]).arg(&copy)) {
        Ok(output) if output.status.success() => {}
        Ok(output) => failures.push(format!(
            "{}: a second fix would change it:\n{}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        )),
        Err(error) => failures.push(format!("{}: fix --check failed: {error}", path.display())),
    }

    let before = build_and_run(path, &before_exe);
    let after = build_and_run(&copy, &after_exe);
    let expected = directive(&source, "expect");
    let expected_exit =
        directive(&source, "exit").first().map(|value| value.parse::<i32>().unwrap()).unwrap_or(0);
    for (stage, result) in [("before fix", &before), ("after fix", &after)] {
        match result {
            Err(error) => failures.push(format!("{} ({stage}): {error}", path.display())),
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let actual: Vec<_> = stdout.lines().collect();
                if actual != expected || output.status.code() != Some(expected_exit) {
                    failures.push(format!(
                        "{} ({stage}): expected {expected:?} (exit {expected_exit}), \
                         got {actual:?} (exit {:?})\nstderr: {}",
                        path.display(),
                        output.status.code(),
                        String::from_utf8_lossy(&output.stderr)
                    ));
                }
            }
        }
    }
    if let (Ok(before), Ok(after)) = (before, after) {
        let before_lines: Vec<_> = before.stdout.split(|byte| *byte == b'\n').collect();
        let after_lines: Vec<_> = after.stdout.split(|byte| *byte == b'\n').collect();
        if before_lines != after_lines || before.status != after.status {
            failures.push(format!(
                "{}: fix changed output or exit status: before {:?} ({:?}), after {:?} ({:?})",
                path.display(),
                String::from_utf8_lossy(&before.stdout),
                before.status,
                String::from_utf8_lossy(&after.stdout),
                after.status
            ));
        }
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), source, "changed {}", path.display());
    failures
}

/// The golden programs, tests/programs/*.lsc, sorted by path.
fn programs() -> Vec<PathBuf> {
    let programs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs");
    let mut paths: Vec<_> = std::fs::read_dir(&programs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "lsc"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no fixtures in {}", programs.display());
    paths
}

/// How many tests share the fixing of the golden programs, so that nextest
/// runs them at once: as one test it took 471 s in our CI's main run of
/// 1379bffb on Nov 7 2026, on the runner whose slice took longest. Each
/// `fixing_every_program_shard_*` test below takes one shard; there are
/// `SHARDS` of them. Their names keep `every_program`, which the old
/// red-main guard's `corpusTest` counted as a test of many programs
/// (that function went later).
///
/// As 4 shards, shard 0 took 226 to 320 s in our CI's runs of main
/// 4bbb3b3f, bbfe4ae4 and abfd3e49 on Nov 9 2026, among the longest
/// tests of each run (188 s on a build host at 12 jobs: 127 programs of up to
/// 30 s each, about 2,150 s in all, which the shard runs
/// `run_in_parallel`), and the other shards 106 to 165 s. As 12, each
/// holds about 42 programs, a third as many.
const SHARDS: usize = 12;

/// Every `SHARDS`th golden program from the `shard`th.
fn programs_of_shard(shard: usize) -> Vec<PathBuf> {
    programs().into_iter().skip(shard).step_by(SHARDS).collect()
}

/// `lsc fix` preserves the output and exit status of every `SHARDS`th
/// golden program from the `shard`th, keeps each line break, and finds
/// nothing to change the second time (`check_one`). Each shard fixes its
/// copies in a temporary directory of its own.
fn fixing_shard_preserves_output(shard: usize) {
    pin_umask();
    let paths = programs_of_shard(shard);
    assert!(!paths.is_empty(), "shard {shard} of {SHARDS} holds no programs");

    let temporary = TempDir(target_tmpdir().join(format!("m21-fix-programs-{}-{shard}", std::process::id())));
    std::fs::create_dir_all(&temporary.0).unwrap();

    let failures = run_in_parallel(&paths, |path| check_one(path, &temporary.0));
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

macro_rules! fixing_every_program_shards {
    ($($test:ident: $shard:literal),* $(,)?) => {
        /// The shards that a `fixing_every_program_shard_*` test fixes.
        const FIXING_SHARDS: &[usize] = &[$($shard),*];
        $(
            #[test]
            fn $test() {
                fixing_shard_preserves_output($shard);
            }
        )*
    };
}

fixing_every_program_shards!(
    fixing_every_program_shard_0: 0,
    fixing_every_program_shard_1: 1,
    fixing_every_program_shard_2: 2,
    fixing_every_program_shard_3: 3,
    fixing_every_program_shard_4: 4,
    fixing_every_program_shard_5: 5,
    fixing_every_program_shard_6: 6,
    fixing_every_program_shard_7: 7,
    fixing_every_program_shard_8: 8,
    fixing_every_program_shard_9: 9,
    fixing_every_program_shard_10: 10,
    fixing_every_program_shard_11: 11,
);

/// The `fixing_every_program_shard_*` tests take each program once: one
/// test for each shard of `0..SHARDS`, and those shards hold each program
/// once.
#[test]
fn the_shards_take_each_program_once() {
    assert_eq!(FIXING_SHARDS, (0..SHARDS).collect::<Vec<_>>());
    let mut taken: Vec<PathBuf> = FIXING_SHARDS.iter().flat_map(|&shard| programs_of_shard(shard)).collect();
    taken.sort_unstable();
    assert_eq!(taken, programs());
}

/// Sets this test process's umask to 022, which its children inherit: the
/// expected outputs print file modes made under 022, and a box may run with
/// another umask (one host uses 077). `tests/m11.rs` sets it per child.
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

/// `LIMIT` leaves the largest command room on a loaded CI host with two
/// threads per core (`cpu_limit::LOADED_SMT_FACTOR`), where the old 20 s
/// failed builds of small programs.
#[test]
fn the_limit_leaves_room_on_a_loaded_smt_host() {
    let factor = cpu_limit::LOADED_SMT_FACTOR;
    assert!(
        LIMIT >= QUIET_LARGEST * factor,
        "LIMIT is {LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST:?} the largest command takes on a quiet one"
    );
}
