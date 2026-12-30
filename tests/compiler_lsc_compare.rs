//! lsc against itself on the test programs, where the stage 2 gate of
//! the project plan, part 3, item 8.2 held it to the Rust `lsc`.
//! Those comparisons, of tests/programs' runs and of tests/errors' and
//! tests/help's error and `help:` lines, went with the Rust lsc's sources.
//! On x86_64 Linux:
//!
//! 1. lsc refuses every program in tests/errors with `check --dev`, and
//!    lsc2 as lsc2 builds itself, the compiler that ships as `lsc`, checks
//!    each one as lsc's first stage does.
//! 2. Every program in tests/programs that lsc builds, built again with
//!    `--regalloc off`, which keeps every value in its frame slot, behaves
//!    as it does with lsc's register allocator: the same stdout, stderr
//!    and exit status, and lsc builds it either way. This part runs in
//!    `REGALLOC_SHARDS` tests, and again for arm64 Linux where arm64 code
//!    runs; it has no list of programs that differ. For x86_64 code alone (the
//!    arm64 test builds each program twice), each is built a third time
//!    with `--reached-only`, the cut `lsc test` and `lsc run --dev` build
//!    with (compiler/lsc/reach.lsc): lsc
//!    builds it, and it behaves as the whole build does, so a function the
//!    cut drops that the program needs fails here, not in a test's build.
//! 3. A program built for arm64 Linux whose starts fail leaves no process
//!    behind.
//! 4. Every program in tests/programs that lsc builds, built again with
//!    `--inline off`, which keeps every call of a small leaf function a
//!    call (compiler/codegen/inline.lsc), behaves as it does with the
//!    inliner, as lsc builds by default: the same stdout, stderr and exit
//!    status, and lsc builds it either way. It runs in `INLINE_SHARDS`
//!    tests on x86_64 Linux, and again for arm64 Linux where arm64 code
//!    runs, since later inliner changes alter what it copies. No list of
//!    programs that differ.
//! 5. Every program in tests/programs that lsc builds, built again with
//!    `LSC_REUSE_VALUES=off`, which turns off lsc's value reuse
//!    (compiler/lsc/lsc_switches.lsc, `withLoweringSwitchesFromEnv`),
//!    behaves as it does with reuse on, as lsc builds by default: the same
//!    stdout, stderr and exit status, and lsc builds it either way. This
//!    part runs in `REUSE_SHARDS` tests, on x86_64 code alone, with no list
//!    of programs that differ. Each
//!    build writes its own file, and that form of lsc keeps no cache, so
//!    one build cannot stand in for the other. A positive control shows
//!    the off build is other code.
//! 6. Every program in tests/programs that lsc builds, built again with
//!    `LSC_BORROW_FIELDS=off`, which copies each `x = p.f` local as before
//!    (compiler/lsc/borrow_fields.lsc), behaves as it does with field locals borrowed, as lsc
//!    builds by default, and as it does with `LSC_BORROW_FIELDS=check`,
//!    which copies and stops the program where a field changed under a
//!    local the rule would borrow: the same stdout, stderr and exit status,
//!    and lsc builds it all three ways. `LSC_BORROW_ELEMENTS`, the element
//!    locals' switch (`x = r.get(i) ?: fallback`),
//!    takes the same mode in each build, so the three builds compare both
//!    kinds of borrow. This part runs in `BORROW_SHARDS` tests, on x86_64
//!    code alone, with no list of programs that differ.

// Every test runs on x86_64 Linux alone (`on_x86_64_linux`).
#![cfg_attr(not(all(target_os = "linux", target_arch = "x86_64")), allow(dead_code, unused_imports))]

#[path = "support/comments.rs"]
mod comments;

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

// lsc, built once per test run and shared with the other lsc test
// binaries, under tests/support/lsc.rs's CPU limit. A failed build's
// report fails each later caller at once.
use shared_lsc::{cpu_limit, lsc};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for this test binary's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-compare")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// The `.lsc` files of tests/`dir`, relative to the repository, sorted,
/// leaving out tests/help's `.fixed.lsc` twins, which compile.
fn sources(dir: &str) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(root().join("tests").join(dir))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "lsc"))
        .filter(|path| !path.to_string_lossy().ends_with(".fixed.lsc"))
        .map(|path| format!("tests/{dir}/{}", path.file_name().unwrap().to_str().unwrap()))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no programs in tests/{dir}");
    files
}

/// The CPU time one compile or check, or one run of a program built with
/// the allocator, may take (a `--regalloc off` build's run has
/// `REGALLOC_OFF_RUN_LIMIT`); a build takes 1.5 to 3 s. By the clock, 10
/// times that on a quiet box, which a loaded box stretches
/// (tests/cpu_limit/). A plain 20 s clock failed in each of 18 full runs
/// on a build host at load 100 to 240 on Nov 2, on Rust `lsc build --dev` runs of
/// unrelated programs. tests/programs/tasks-reserve-helpers.lsc, one of the
/// heavier task programs (64 spinning tasks), runs in 0.80 to 0.82 s of CPU
/// with two workers and up to 0.99 s with the default count (a PR build host,
/// load 30 to 100, Nov 24 2026).
const RUN_LIMIT: Duration = Duration::from_secs(20);

/// The CPU time one run of a program built with `--regalloc off` may take,
/// in place of `RUN_LIMIT`: that build keeps every value in its frame slot,
/// so it runs slower than the allocator's build of the same program, and
/// the slowest known such run takes 16 s alone (`QUIET_SLOWEST_OFF_RUN`).
/// 120 s holds `cpu_limit::LOADED_SMT_FACTOR` (6) times that quiet run
/// (96 s), with room to spare, the room tests/cpu_limit/ asks of a limit
/// on a loaded CI host (`the_off_run_limit_leaves_room_on_a_loaded_smt_host`).
/// What it prevents: a hung or runaway program holding the shard. When a
/// run passes it, the test fails, naming the program, its build and the
/// CPU time it took (`within_limit_of`); the kernel stops a run still
/// going one second past it. A run blocked with no CPU stops at the clock
/// backstop, `cpu_limit::wall_limit` of it (600 s of a quiet box).
/// tests/programs/tasks-reserve-helpers.lsc's off build takes 0.97 to 1.30 s
/// (a PR build host, Nov 24 2026).
const REGALLOC_OFF_RUN_LIMIT: Duration = Duration::from_secs(120);

/// The CPU time the slowest known run of a `--regalloc off` build takes
/// alone, rounded: tests/programs/heap-class-blocks-whole.lsc's, 15.8 to
/// 16.0 s on a quiet PR build host on Nov 19 2026 (main 8e220ad7,
/// `LSC_CPU_WORKERS=2` as in CI's full runs), seven times its
/// allocator build's 2.2 s. It is the only off run known to have passed
/// `RUN_LIMIT`: 20.87 to 20.99 s on a CI host in our CI's runs of main
/// 620a0dde and b17297ac. Measure again when a program's off run grows.
const QUIET_SLOWEST_OFF_RUN: Duration = Duration::from_secs(16);

/// Runs `command` in the repository, with no stdin, failing the test if it
/// takes more than `RUN_LIMIT` of CPU time, or its clock backstop.
fn within_limit(command: &mut Command, what: &str) -> Output {
    within_limit_of(command, what, RUN_LIMIT)
}

/// `within_limit`, with `limit` of CPU time in place of `RUN_LIMIT`.
fn within_limit_of(command: &mut Command, what: &str, limit: Duration) -> Output {
    cpu_limit::run(command.current_dir(root()).stdin(Stdio::null()), limit)
        .unwrap_or_else(|error| panic!("{what} {error}"))
}

/// The flags of the `// build:` lines of `path`, relative to the
/// repository, such as `--memory 8_mib --stack 4_mib`, after
/// `--dev`: the programs print, which lsc's own form, a prod build without
/// it, refuses. lsc takes them before the path.
fn build_flags(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root().join(path)).unwrap();
    std::iter::once("--dev".to_string())
        .chain(
            text.lines()
                .filter_map(|line| comments::directive(line, " build:"))
                .flat_map(|flags| flags.split_whitespace().map(str::to_string)),
        )
        .collect()
}

/// Runs `failure` on each of `paths` on a worker pool sized to the box (at
/// most 16, and no more than the jobs the host reserved:
/// `shared_lsc::reserved_jobs`), and returns each failure it gives, in the
/// order of `paths`.
fn failures_of<F>(paths: &[String], failure: F) -> Vec<String>
where
    F: Fn(&str) -> Option<String> + Sync,
{
    let workers = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(16)
        .min(shared_lsc::reserved_jobs());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(usize, String)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(path) = paths.get(index) else { break };
                    let _slot = shared_lsc::run_slot();
                    if let Some(failure) = failure(path) {
                        results.lock().unwrap().push((index, failure));
                    }
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, failure)| failure).collect()
}

/// How `expected` and `actual`, two runs of one program, differ in stdout,
/// stderr and exit status, each part named by `want` and `got`; empty
/// where they do not.
fn differences(want: &str, expected: &Output, got: &str, actual: &Output) -> Vec<String> {
    let mut differences = Vec::new();
    for (what, left, right) in
        [("stdout", &expected.stdout, &actual.stdout), ("stderr", &expected.stderr, &actual.stderr)]
    {
        if left != right {
            differences.push(format!(
                "{what}\n--- {want}\n{}--- {got}\n{}",
                String::from_utf8_lossy(left),
                String::from_utf8_lossy(right)
            ));
        }
    }
    if expected.status != actual.status {
        differences
            .push(format!("{want}'s program ends with {}, {got}'s with {}", expected.status, actual.status));
    }
    differences
}

/// What needs an x86_64 Linux machine: running what lsc writes.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod on_x86_64_linux {
    use super::*;

    /// Sets this process's umask to 022, which its children inherit, as
    /// tests/golden.rs does: some programs print the modes of files they make.
    fn pin_umask() {
        unsafe extern "C" {
            fn umask(mask: u32) -> u32;
        }
        // SAFETY: umask(2) only sets the process's file mode creation mask.
        unsafe {
            umask(0o022);
        }
    }

    /// Every program in tests/errors, checked (`check --dev`, as tests/
    /// golden.rs checks it) by lsc as lsc builds itself, the compiler
    /// that ships as `lsc` (`lsc_stage_2`), gives what lsc2's first stage
    /// (`lsc`) gives, which refuses it: the same stdout, stderr and exit
    /// status. A difference is lsc compiling its own checker wrong: lsc's
    /// `?:` took an error struct for `null`, so stage 2 dropped each bounds
    /// and overflow proof error its checker recorded, and accepted 45 of
    /// these programs. No list: the two stages always agree.
    #[test]
    fn lsc_built_by_lsc_checks_as_lsc_does() {
        let stage_2 = shared_lsc::lsc_stage_2();
        let failures = failures_of(&sources("errors"), |path| {
            let check = |compiler: &Path, what: &str| {
                within_limit(
                    Command::new(compiler).args(["check", "--dev"]).arg(path),
                    &format!("{what} {path}"),
                )
            };
            let one = check(lsc(), "lsc check --dev");
            // Each program in tests/errors is an error, so `check` must
            // refuse it.
            if one.status.success() {
                return Some(format!(
                    "{path}: lsc check --dev accepts it:\n{}",
                    String::from_utf8_lossy(&one.stderr)
                ));
            }
            let two = check(stage_2, "lsc built by lsc, check --dev");
            if one.status == two.status && one.stdout == two.stdout && one.stderr == two.stderr {
                return None;
            }
            Some(format!(
                "{path}: lsc built by lsc checks it otherwise\n--- lsc ({})\n{}{}--- lsc built by lsc ({})\n{}{}",
                one.status,
                String::from_utf8_lossy(&one.stdout),
                String::from_utf8_lossy(&one.stderr),
                two.status,
                String::from_utf8_lossy(&two.stdout),
                String::from_utf8_lossy(&two.stderr)
            ))
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    /// How many tests share part 2, so that nextest runs them at once: as
    /// one test, `lsc_programs_behave_the_same_with_the_register_allocator_off`,
    /// it took 170.7 s in CI's run of main 2eb844b2 on Nov 7 2026, and
    /// 211.2 s in its run of 1379bffb. Alone on a build host at 16 CPUs it took 228
    /// s, as long as the Rust lsc's comparison then took (230 s), so a load
    /// that stretched that to 550 s would stretch it as far; each of 4
    /// shards took 58 to 60 s there. Each
    /// `lsc_programs_behave_the_same_with_the_register_allocator_off_shard_*`
    /// test below takes one shard; there are `REGALLOC_SHARDS` of them: 8
    /// since Nov 19 2026, when the 4 took a median 5.1 to 7.9 minutes each
    /// in CI's green whole-suite runs from 6:30 to 9:36 AM ET (13 runs).
    const REGALLOC_SHARDS: usize = 8;

    /// Every `shards`th program of tests/programs (`sources`) from the
    /// `shard`th.
    fn programs_of_shard(shards: usize, shard: usize) -> Vec<String> {
        sources("programs").into_iter().skip(shard).step_by(shards).collect()
    }

    /// Every `REGALLOC_SHARDS`th program in tests/programs from the
    /// `shard`th that lsc builds, built four ways: with the register
    /// allocator, as lsc builds by default; with `--regalloc off`; and,
    /// where both of those build, with `--reached-only` (the cut) and with
    /// `--frame-region off`. lsc builds all
    /// four, and they print the same and end the same. Each
    /// shard builds in a scratch directory of its own.
    fn programs_of_shard_behave_the_same_with_the_register_allocator_off(shard: usize) {
        pin_umask();
        let paths = programs_of_shard(REGALLOC_SHARDS, shard);
        assert!(!paths.is_empty(), "shard {shard} of {REGALLOC_SHARDS} holds no programs");
        let directory = scratch(&format!("regalloc-{shard}"));
        let failures = failures_of(&paths, |path| {
            let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let on = directory.join(format!("{name}.on"));
            let off = directory.join(format!("{name}.off"));
            let flags = build_flags(path);
            let built_on = within_limit(
                Command::new(lsc()).args(&flags).arg(path).arg("-o").arg(&on),
                &format!("lsc {path}"),
            );
            let built_off = within_limit(
                Command::new(lsc()).args(["--regalloc", "off"]).args(&flags).arg(path).arg("-o").arg(&off),
                &format!("lsc --regalloc off {path}"),
            );
            match (built_on.status.success(), built_off.status.success()) {
                (false, false) => return None,
                (true, true) => {}
                (true, false) => {
                    return Some(format!(
                        "{path}: lsc builds it, but not with `--regalloc off`:\n{}",
                        String::from_utf8_lossy(&built_off.stderr).trim_end()
                    ));
                }
                (false, true) => {
                    return Some(format!(
                        "{path}: lsc builds it with `--regalloc off`, but not with the allocator:\n{}",
                        String::from_utf8_lossy(&built_on.stderr).trim_end()
                    ));
                }
            }
            let expected = within_limit_of(
                &mut Command::new(&off),
                &format!("{path}, built with `--regalloc off`"),
                REGALLOC_OFF_RUN_LIMIT,
            );
            let actual = within_limit(&mut Command::new(&on), &format!("{path}, built with the allocator"));
            let allocator_differences = differences("`--regalloc off`", &expected, "the allocator", &actual);
            let mut said: Vec<String> = Vec::new();
            if !allocator_differences.is_empty() {
                said.push(format!("{path}: the allocator changes it:\n{}", allocator_differences.join("\n")));
            }
            // The cut build (`--reached-only`): it builds where the whole
            // one does, and runs the same.
            let cut = directory.join(format!("{name}.cut"));
            let built_cut = within_limit(
                Command::new(lsc()).arg("--reached-only").args(&flags).arg(path).arg("-o").arg(&cut),
                &format!("lsc --reached-only {path}"),
            );
            if !built_cut.status.success() {
                said.push(format!(
                    "{path}: lsc builds it, but not with `--reached-only` (compiler/lsc/reach.lsc):\n{}",
                    String::from_utf8_lossy(&built_cut.stderr).trim_end()
                ));
            } else {
                let cut_ran =
                    within_limit(&mut Command::new(&cut), &format!("{path}, built with `--reached-only`"));
                let cut_differences = differences("the whole build", &actual, "`--reached-only`", &cut_ran);
                if !cut_differences.is_empty() {
                    said.push(format!(
                        "{path}: `--reached-only` changes it:\n{}",
                        cut_differences.join("\n")
                    ));
                }
            }
            // The frame region off: the allocator
            // on in both builds, every frame at its function's entry in this
            // one. It builds where the default one does and runs the same, so
            // a frame region's error shows here apart from an allocation one.
            let whole = directory.join(format!("{name}.frames"));
            let built_whole = within_limit(
                Command::new(lsc())
                    .args(["--frame-region", "off"])
                    .args(&flags)
                    .arg(path)
                    .arg("-o")
                    .arg(&whole),
                &format!("lsc --frame-region off {path}"),
            );
            if !built_whole.status.success() {
                said.push(format!(
                    "{path}: lsc builds it, but not with `--frame-region off`:\n{}",
                    String::from_utf8_lossy(&built_whole.stderr).trim_end()
                ));
            } else {
                let whole_ran = within_limit(
                    &mut Command::new(&whole),
                    &format!("{path}, built with `--frame-region off`"),
                );
                let region_differences =
                    differences("`--frame-region off`", &whole_ran, "the frame region", &actual);
                if !region_differences.is_empty() {
                    said.push(format!(
                        "{path}: the frame region changes it:\n{}",
                        region_differences.join("\n")
                    ));
                }
            }
            (!said.is_empty()).then(|| said.join("\n\n"))
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    macro_rules! regalloc_shards {
        ($($test:ident: $shard:literal),* $(,)?) => {
            /// The shards that a
            /// `lsc_programs_behave_the_same_with_the_register_allocator_off_shard_*`
            /// test compares.
            const REGALLOC_SHARD_TESTS: &[usize] = &[$($shard),*];
            $(
                #[test]
                fn $test() {
                    programs_of_shard_behave_the_same_with_the_register_allocator_off($shard);
                }
            )*
        };
    }

    regalloc_shards!(
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_0: 0,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_1: 1,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_2: 2,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_3: 3,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_4: 4,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_5: 5,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_6: 6,
        lsc_programs_behave_the_same_with_the_register_allocator_off_shard_7: 7,
    );

    /// The `lsc_programs_behave_the_same_with_the_register_allocator_off_shard_*`
    /// tests take each program in tests/programs once: one test for each
    /// shard of `0..REGALLOC_SHARDS`, each shard holds a program, and those
    /// shards hold each program once.
    #[test]
    fn the_shards_take_each_program_once() {
        shards_take_each_program_once(REGALLOC_SHARD_TESTS, REGALLOC_SHARDS);
    }

    /// The shards of `tests`, of `shards` in all, take each program in
    /// tests/programs once: one test for each shard of `0..shards`, each
    /// shard holds a program, and those shards hold each program once.
    fn shards_take_each_program_once(tests: &[usize], shards: usize) {
        let all = sources("programs");
        assert_eq!(tests, (0..shards).collect::<Vec<_>>());
        assert!(
            tests.iter().all(|&shard| !programs_of_shard(shards, shard).is_empty()),
            "an empty shard of {shards}: {all:?}"
        );
        let mut taken: Vec<String> =
            tests.iter().flat_map(|&shard| programs_of_shard(shards, shard)).collect();
        taken.sort_unstable();
        assert_eq!(taken, all, "the {shards} shards do not take each program once");
    }

    /// `REGALLOC_OFF_RUN_LIMIT` leaves the slowest known `--regalloc off`
    /// run room on a loaded CI host with two threads per core
    /// (`cpu_limit::LOADED_SMT_FACTOR`), where `RUN_LIMIT`'s 20 s failed it
    /// on a CI host (main b17297ac, Nov 19 2026).
    #[test]
    fn the_off_run_limit_leaves_room_on_a_loaded_smt_host() {
        let factor = cpu_limit::LOADED_SMT_FACTOR;
        assert!(
            REGALLOC_OFF_RUN_LIMIT >= QUIET_SLOWEST_OFF_RUN * factor,
            "REGALLOC_OFF_RUN_LIMIT is {REGALLOC_OFF_RUN_LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_SLOWEST_OFF_RUN:?} the slowest known `--regalloc off` run takes alone"
        );
    }

    /// How many tests share part 5, as `REGALLOC_SHARDS` share part 2: 8,
    /// so that each takes about two thirds of a part 2 shard (two builds
    /// and two runs of each program, where part 2 has three of each).
    const REUSE_SHARDS: usize = 8;

    /// Every `REUSE_SHARDS`th program in tests/programs from the `shard`th
    /// that lsc builds, built twice: with value reuse on, as lsc builds
    /// by default, and with `LSC_REUSE_VALUES=off`. lsc builds both, and
    /// they print the same and end the same. Each build writes its own
    /// file in a scratch directory of the shard's own. This form,
    /// `lsc <flags> <path> -o <file>` (compiler/lsc/build.lsc), keeps no
    /// cache (`noUnitCache`), so neither build can be served from the
    /// other's; `value_reuse_off_changes_the_build_and_its_cache_key`
    /// checks that, and that the off build is other code.
    fn programs_of_shard_behave_the_same_with_value_reuse_off(shard: usize) {
        pin_umask();
        let paths = programs_of_shard(REUSE_SHARDS, shard);
        assert!(!paths.is_empty(), "shard {shard} of {REUSE_SHARDS} holds no programs");
        let directory = scratch(&format!("reuse-{shard}"));
        let failures = failures_of(&paths, |path| {
            let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let on = directory.join(format!("{name}.reuse-on"));
            let off = directory.join(format!("{name}.reuse-off"));
            let flags = build_flags(path);
            let built_on = within_limit(
                Command::new(lsc()).args(&flags).arg(path).arg("-o").arg(&on),
                &format!("lsc {path}"),
            );
            let built_off = within_limit(
                Command::new(lsc()).env("LSC_REUSE_VALUES", "off").args(&flags).arg(path).arg("-o").arg(&off),
                &format!("LSC_REUSE_VALUES=off lsc {path}"),
            );
            match (built_on.status.success(), built_off.status.success()) {
                (false, false) => return None,
                (true, true) => {}
                (true, false) => {
                    return Some(format!(
                        "{path}: lsc builds it, but not with `LSC_REUSE_VALUES=off`:\n{}",
                        String::from_utf8_lossy(&built_off.stderr).trim_end()
                    ));
                }
                (false, true) => {
                    return Some(format!(
                        "{path}: lsc builds it with `LSC_REUSE_VALUES=off`, but not with value reuse on:\n{}",
                        String::from_utf8_lossy(&built_on.stderr).trim_end()
                    ));
                }
            }
            let expected =
                within_limit(&mut Command::new(&off), &format!("{path}, built with `LSC_REUSE_VALUES=off`"));
            let actual = within_limit(&mut Command::new(&on), &format!("{path}, built with value reuse on"));
            let reuse_differences =
                differences("`LSC_REUSE_VALUES=off`", &expected, "value reuse on", &actual);
            (!reuse_differences.is_empty())
                .then(|| format!("{path}: value reuse changes it:\n{}", reuse_differences.join("\n")))
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    macro_rules! reuse_shards {
        ($($test:ident: $shard:literal),* $(,)?) => {
            /// The shards that a
            /// `lsc_programs_behave_the_same_with_value_reuse_off_shard_*`
            /// test compares.
            const REUSE_SHARD_TESTS: &[usize] = &[$($shard),*];
            $(
                #[test]
                fn $test() {
                    programs_of_shard_behave_the_same_with_value_reuse_off($shard);
                }
            )*
        };
    }

    reuse_shards!(
        lsc_programs_behave_the_same_with_value_reuse_off_shard_0: 0,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_1: 1,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_2: 2,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_3: 3,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_4: 4,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_5: 5,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_6: 6,
        lsc_programs_behave_the_same_with_value_reuse_off_shard_7: 7,
    );

    /// The `lsc_programs_behave_the_same_with_value_reuse_off_shard_*`
    /// tests take each program in tests/programs once
    /// (`shards_take_each_program_once`).
    #[test]
    fn the_reuse_shards_take_each_program_once() {
        shards_take_each_program_once(REUSE_SHARD_TESTS, REUSE_SHARDS);
    }

    /// How many tests share part 6: 8, as part 5, each with three builds
    /// and three runs of each program.
    const BORROW_SHARDS: usize = 8;

    /// Every `BORROW_SHARDS`th program in tests/programs from the `shard`th
    /// that lsc builds, built three times: with `LSC_BORROW_FIELDS`,
    /// `LSC_BORROW_ELEMENTS` and `LSC_BORROW_CHAINED` all `on`, as lsc
    /// builds by default, all `off`, and all `check`. lsc builds all three, and they print the
    /// same and end the same as the off build. As in part 5, each build
    /// writes its own file and this form of lsc keeps no cache.
    fn programs_of_shard_behave_the_same_with_borrow_fields(shard: usize) {
        pin_umask();
        let paths = programs_of_shard(BORROW_SHARDS, shard);
        assert!(!paths.is_empty(), "shard {shard} of {BORROW_SHARDS} holds no programs");
        let directory = scratch(&format!("borrow-{shard}"));
        let failures = failures_of(&paths, |path| {
            let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let flags = build_flags(path);
            let mut built = Vec::new();
            for mode in ["off", "on", "check"] {
                let out = directory.join(format!("{name}.borrow-{mode}"));
                let made = within_limit(
                    Command::new(lsc())
                        .env("LSC_BORROW_FIELDS", mode)
                        .env("LSC_BORROW_ELEMENTS", mode)
                        .env("LSC_BORROW_CHAINED", mode)
                        .args(&flags)
                        .arg(path)
                        .arg("-o")
                        .arg(&out),
                    &format!("the borrow switches {mode}: lsc {path}"),
                );
                built.push((mode, out, made));
            }
            let successes: Vec<bool> = built.iter().map(|(_, _, made)| made.status.success()).collect();
            if successes.iter().all(|ok| !ok) {
                return None;
            }
            if let Some((mode, _, made)) = built.iter().find(|(_, _, made)| !made.status.success()) {
                return Some(format!(
                    "{path}: lsc builds it with some borrow modes, but not with `{mode}`:\n{}",
                    String::from_utf8_lossy(&made.stderr).trim_end()
                ));
            }
            let expected = within_limit(
                &mut Command::new(&built[0].1),
                &format!("{path}, built with the borrow switches `off`"),
            );
            let mut found = Vec::new();
            for (mode, out, _) in &built[1..] {
                let actual = within_limit(
                    &mut Command::new(out),
                    &format!("{path}, built with the borrow switches `{mode}`"),
                );
                let got = format!("the borrow switches `{mode}`");
                found.extend(differences("the borrow switches `off`", &expected, &got, &actual));
            }
            (!found.is_empty())
                .then(|| format!("{path}: borrowed field locals change it:\n{}", found.join("\n")))
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    macro_rules! borrow_shards {
        ($($test:ident: $shard:literal),* $(,)?) => {
            /// The shards that a
            /// `lsc_programs_behave_the_same_with_borrow_fields_shard_*`
            /// test compares.
            const BORROW_SHARD_TESTS: &[usize] = &[$($shard),*];
            $(
                #[test]
                fn $test() {
                    programs_of_shard_behave_the_same_with_borrow_fields($shard);
                }
            )*
        };
    }

    borrow_shards!(
        lsc_programs_behave_the_same_with_borrow_fields_shard_0: 0,
        lsc_programs_behave_the_same_with_borrow_fields_shard_1: 1,
        lsc_programs_behave_the_same_with_borrow_fields_shard_2: 2,
        lsc_programs_behave_the_same_with_borrow_fields_shard_3: 3,
        lsc_programs_behave_the_same_with_borrow_fields_shard_4: 4,
        lsc_programs_behave_the_same_with_borrow_fields_shard_5: 5,
        lsc_programs_behave_the_same_with_borrow_fields_shard_6: 6,
        lsc_programs_behave_the_same_with_borrow_fields_shard_7: 7,
    );

    /// The `lsc_programs_behave_the_same_with_borrow_fields_shard_*` tests
    /// take each program in tests/programs once.
    #[test]
    fn the_borrow_shards_take_each_program_once() {
        shards_take_each_program_once(BORROW_SHARD_TESTS, BORROW_SHARDS);
    }

    /// Part 6's probe: `f`'s `x = s.names` borrows (nothing in its scope
    /// writes `names`), and the program prints the same either way.
    const BORROW_PROBE: &str = "struct S:\n  names: List<str>\n  count: int\n\nfn f(mut s: S) -> int:\n  x = s.names\n  now s.count = x.length()\n  x.length().add(s.count, saturate)\n\nfn main[log]():\n  mut s = S(names: [\"a\", \"b\", \"c\"], count: 0)\n  log(f(mut s))\n  log(s.count)\n";

    /// Part 6's positive control (as part 5's): in
    /// part 6's form of lsc (no cache), the probe builds to the same bytes
    /// twice with field locals borrowed, to other bytes with
    /// `LSC_BORROW_FIELDS=off` and to others again with `check`, so the
    /// switch reaches the lowering and part 6 compares other code; all three
    /// print the same.
    #[test]
    fn borrow_fields_change_the_build() {
        pin_umask();
        let directory = scratch("borrow-probe");
        let source = directory.join("borrow_probe.lsc");
        std::fs::write(&source, BORROW_PROBE).unwrap();
        let build = |out: &str, mode: Option<&str>| {
            let path = directory.join(out);
            let mut command = Command::new(lsc());
            if let Some(mode) = mode {
                command.env("LSC_BORROW_FIELDS", mode);
            }
            let built = within_limit(
                command.arg("--dev").arg(&source).arg("-o").arg(&path),
                &format!("lsc {out} of the borrow probe"),
            );
            assert!(
                built.status.success(),
                "lsc does not build the borrow probe as {out}:\n{}",
                String::from_utf8_lossy(&built.stderr)
            );
            (std::fs::read(&path).unwrap(), path)
        };
        let (on_bytes, on_path) = build("on", None);
        let (again_bytes, _) = build("on-again", Some("on"));
        let (off_bytes, off_path) = build("off", Some("off"));
        let (check_bytes, check_path) = build("check", Some("check"));
        assert!(on_bytes == again_bytes, "two borrowing builds of the probe differ in their bytes");
        assert!(
            on_bytes != off_bytes,
            "`LSC_BORROW_FIELDS=off` builds the probe to the same bytes as on: it no longer reaches the lowering"
        );
        assert!(
            check_bytes != off_bytes && check_bytes != on_bytes,
            "`LSC_BORROW_FIELDS=check` builds the probe to the bytes of another mode: its check no longer reaches the lowering"
        );
        let off_ran = within_limit(
            &mut Command::new(&off_path),
            "the borrow probe, built with `LSC_BORROW_FIELDS=off`",
        );
        for (mode, path) in [("on", &on_path), ("check", &check_path)] {
            let ran = within_limit(
                &mut Command::new(path),
                &format!("the borrow probe, built with `LSC_BORROW_FIELDS={mode}`"),
            );
            let found = differences("`LSC_BORROW_FIELDS=off`", &off_ran, &format!("`{mode}`"), &ran);
            assert!(found.is_empty(), "borrowed field locals change the probe:\n{}", found.join("\n"));
        }
        assert_eq!(String::from_utf8_lossy(&off_ran.stdout), "6\n3\n");
    }

    /// Part 6's element probe: `f`'s `e = s.items.get(i) ?: return 0`
    /// borrows (nothing in its scope writes `items`), and the program prints
    /// the same either way.
    const ELEMENT_PROBE: &str = "struct E:\n  name: str\n  tags: List<str>\n\nstruct S:\n  items: List<E>\n\nfn f(s: S, i: int) -> int:\n  e = s.items.get(i) ?: return 0\n  e.tags.length().add(e.name.length(), saturate)\n\nfn main[log]():\n  s = S(items: [E(name: \"ab\", tags: [\"x\", \"y\"])])\n  log(f(s, 0))\n  log(f(s, 3))\n";

    /// Part 6's positive control for `LSC_BORROW_ELEMENTS`, as
    /// `borrow_fields_change_the_build` is for `LSC_BORROW_FIELDS`: the
    /// element probe builds to the same bytes twice with element locals
    /// borrowed, to other bytes with `off` and to others again with
    /// `check`; all three print the same.
    #[test]
    fn borrow_elements_change_the_build() {
        pin_umask();
        let directory = scratch("element-probe");
        let source = directory.join("element_probe.lsc");
        std::fs::write(&source, ELEMENT_PROBE).unwrap();
        let build = |out: &str, mode: Option<&str>| {
            let path = directory.join(out);
            let mut command = Command::new(lsc());
            if let Some(mode) = mode {
                command.env("LSC_BORROW_ELEMENTS", mode);
            }
            let built = within_limit(
                command.arg("--dev").arg(&source).arg("-o").arg(&path),
                &format!("lsc {out} of the element probe"),
            );
            assert!(
                built.status.success(),
                "lsc does not build the element probe as {out}:\n{}",
                String::from_utf8_lossy(&built.stderr)
            );
            (std::fs::read(&path).unwrap(), path)
        };
        let (on_bytes, on_path) = build("on", None);
        let (again_bytes, _) = build("on-again", Some("on"));
        let (off_bytes, off_path) = build("off", Some("off"));
        let (check_bytes, check_path) = build("check", Some("check"));
        assert!(on_bytes == again_bytes, "two borrowing builds of the element probe differ in their bytes");
        assert!(
            on_bytes != off_bytes,
            "`LSC_BORROW_ELEMENTS=off` builds the element probe to the same bytes as on: it no longer reaches the lowering"
        );
        assert!(
            check_bytes != off_bytes && check_bytes != on_bytes,
            "`LSC_BORROW_ELEMENTS=check` builds the element probe to the bytes of another mode: its check no longer reaches the lowering"
        );
        let off_ran = within_limit(
            &mut Command::new(&off_path),
            "the element probe, built with `LSC_BORROW_ELEMENTS=off`",
        );
        for (mode, path) in [("on", &on_path), ("check", &check_path)] {
            let ran = within_limit(
                &mut Command::new(path),
                &format!("the element probe, built with `LSC_BORROW_ELEMENTS={mode}`"),
            );
            let found = differences("`LSC_BORROW_ELEMENTS=off`", &off_ran, &format!("`{mode}`"), &ran);
            assert!(found.is_empty(), "borrowed element locals change the probe:\n{}", found.join("\n"));
        }
        assert_eq!(String::from_utf8_lossy(&off_ran.stdout), "4\n0\n");
    }

    /// What lsc's build log (`LSC_RUN_CACHE_LOG=1`; build_cache.lsc,
    /// `buildCacheSays`) prints when `lsc build`'s cache gives back an
    /// executable, and when it has none and builds one.
    const CACHE_HIT: &str = "lsc build: cache hit";
    const CACHE_MISS: &str = "lsc build: cache miss";

    /// A program whose function `pick` computes values twice in one block,
    /// which value reuse (compiler/codegen/values.lsc, `reuseValues`)
    /// computes once: two reads of `xs[k]` (its buffer pointer and length,
    /// kind 1) and `k < n` twice (kind 3).
    const REUSE_PROBE: &str = "\
fn pick(xs: List<int>, k: int in 0..1000, n: int) -> int:
  if k < xs.length() and k < n:
    a = xs[k]
    b = xs[k]
    c = if k < n: 1 else: 0
    d = if k < n: 2 else: 0
    return a.add(b, wrap).add(c, wrap).add(d, wrap)
  0

fn main[log]():
  xs = [5, 7, 11]
  log(pick(xs, 1, 3))
  log(pick(xs, 2, 3))
";

    /// Whether `output`'s stderr holds the line `line`.
    fn logs(output: &Output, line: &str) -> bool {
        String::from_utf8_lossy(&output.stderr).lines().any(|said| said.trim_end() == line)
    }

    /// Part 5's positive control, so its shards cannot pass by comparing
    /// two reuse-on builds. In part 5's form
    /// (`lsc --dev <path> -o <file>`), `REUSE_PROBE` built with reuse on
    /// into two paths gives the same bytes, so a difference is no output
    /// name's, and built with `LSC_REUSE_VALUES=off` it gives other bytes,
    /// so the variable reaches the lowering; both print the same. That
    /// form keeps no cache: with a cache home of its own and
    /// `LSC_RUN_CACHE_LOG=1` it logs no `lsc build:` line and leaves the
    /// cache home empty. `lsc build`, which keeps one, logs `CACHE_MISS`
    /// for a first reuse-on build, `CACHE_HIT` for a second (so the texts
    /// are live), and `CACHE_MISS` again for the off build after both,
    /// whose bytes are not reuse on's: its key is its own.
    #[test]
    fn value_reuse_off_changes_the_build_and_its_cache_key() {
        pin_umask();
        let directory = scratch("reuse-probe");
        let source = directory.join("reuse_probe.lsc");
        std::fs::write(&source, REUSE_PROBE).unwrap();
        let cache = directory.join("cache");
        let build = |out: &str, subcommand: bool, reuse_off: bool| {
            let path = directory.join(out);
            let mut command = Command::new(lsc());
            command.env("LSC_RUN_CACHE_LOG", "1").env("XDG_CACHE_HOME", &cache);
            if reuse_off {
                command.env("LSC_REUSE_VALUES", "off");
            }
            if subcommand {
                command.arg("build");
            }
            let built = within_limit(
                command.arg("--dev").arg(&source).arg("-o").arg(&path),
                &format!("lsc {out} of the reuse probe"),
            );
            assert!(
                built.status.success(),
                "lsc does not build the reuse probe as {out}:\n{}",
                String::from_utf8_lossy(&built.stderr)
            );
            (built, std::fs::read(&path).unwrap(), path)
        };
        let said = |output: &Output| String::from_utf8_lossy(&output.stderr).into_owned();
        // Part 5's form: no cache, the same bytes to two paths, other bytes
        // with reuse off.
        let (on_log, on_bytes, on_path) = build("on", false, false);
        let (_, again_bytes, _) = build("on-again", false, false);
        let (off_log, off_bytes, off_path) = build("off", false, true);
        for (what, log) in [("reuse-on", &on_log), ("`LSC_REUSE_VALUES=off`", &off_log)] {
            assert!(
                !said(log).lines().any(|line| line.starts_with("lsc build:")),
                "part 5's form of lsc, a {what} build, logs a build cache line:\n{}",
                said(log)
            );
        }
        let cached: Vec<_> = std::fs::read_dir(&cache).map(|dir| dir.collect()).unwrap_or_default();
        assert!(cached.is_empty(), "part 5's form of lsc wrote to its cache home {}", cache.display());
        assert!(
            on_bytes == again_bytes,
            "two reuse-on builds of the probe, to two paths, differ in their bytes"
        );
        assert!(
            on_bytes != off_bytes,
            "`LSC_REUSE_VALUES=off` builds the probe to the same bytes as reuse on: it no longer reaches the lowering"
        );
        let on_ran = within_limit(&mut Command::new(&on_path), "the reuse probe, built with value reuse on");
        let off_ran =
            within_limit(&mut Command::new(&off_path), "the reuse probe, built with `LSC_REUSE_VALUES=off`");
        let probe_differences = differences("`LSC_REUSE_VALUES=off`", &off_ran, "value reuse on", &on_ran);
        assert!(
            probe_differences.is_empty(),
            "value reuse changes the probe:\n{}",
            probe_differences.join("\n")
        );
        assert_eq!(String::from_utf8_lossy(&on_ran.stdout), "17\n25\n");
        // `lsc build`, with its cache: the log texts are live, and reuse
        // off has a key of its own.
        let (first, build_on_bytes, _) = build("build-on", true, false);
        assert!(
            logs(&first, CACHE_MISS),
            "a first reuse-on `lsc build` logs no `{CACHE_MISS}`:\n{}",
            said(&first)
        );
        let (second, _, _) = build("build-on-again", true, false);
        assert!(
            logs(&second, CACHE_HIT),
            "a second reuse-on `lsc build` logs no `{CACHE_HIT}`:\n{}",
            said(&second)
        );
        let (built_off, build_off_bytes, _) = build("build-off", true, true);
        assert!(
            logs(&built_off, CACHE_MISS),
            "an `LSC_REUSE_VALUES=off` `lsc build` after two reuse-on ones logs no `{CACHE_MISS}`:\n{}",
            said(&built_off)
        );
        assert!(
            build_off_bytes != build_on_bytes,
            "an `LSC_REUSE_VALUES=off` `lsc build` gives reuse on's bytes"
        );
        let _ = std::fs::remove_dir_all(&cache);
    }

    /// How many tests share part 4 on x86_64, as `REGALLOC_SHARDS` share
    /// part 2: each builds and runs its programs twice, as part 2's do.
    const INLINE_SHARDS: usize = 8;

    /// Every `INLINE_SHARDS`th program in tests/programs from the `shard`th
    /// that lsc builds, built with the inliner, as lsc builds by default,
    /// and with `--inline off`: lsc builds both or neither, and they print
    /// the same and end the same. A difference is the inliner changing
    /// what a program does, such as a copy that reads a call's argument in
    /// place of its parameter (inline.lsc, `takenArguments`) where
    /// something writes it. Each shard builds in a scratch directory of its
    /// own.
    fn programs_of_shard_behave_the_same_with_the_inliner_off(shard: usize) {
        pin_umask();
        let paths = programs_of_shard(INLINE_SHARDS, shard);
        assert!(!paths.is_empty(), "shard {shard} of {INLINE_SHARDS} holds no programs");
        let directory = scratch(&format!("inline-{shard}"));
        let failures = failures_of(&paths, |path| {
            let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let on = directory.join(format!("{name}.on"));
            let off = directory.join(format!("{name}.off"));
            let flags = build_flags(path);
            let built_on = within_limit(
                Command::new(lsc()).args(&flags).arg(path).arg("-o").arg(&on),
                &format!("lsc {path}"),
            );
            // `--inline` comes with a build line's `--memory` and
            // `--stack`, in any order (compiler/lsc/main.lsc).
            let built_off = within_limit(
                Command::new(lsc()).args(&flags).args(["--inline", "off"]).arg(path).arg("-o").arg(&off),
                &format!("lsc --inline off {path}"),
            );
            match (built_on.status.success(), built_off.status.success()) {
                (false, false) => return None,
                (true, true) => {}
                (true, false) => {
                    return Some(format!(
                        "{path}: lsc builds it, but not with `--inline off`:\n{}",
                        String::from_utf8_lossy(&built_off.stderr).trim_end()
                    ));
                }
                (false, true) => {
                    return Some(format!(
                        "{path}: lsc builds it with `--inline off`, but not with the inliner:\n{}",
                        String::from_utf8_lossy(&built_on.stderr).trim_end()
                    ));
                }
            }
            let expected =
                within_limit(&mut Command::new(&off), &format!("{path}, built with `--inline off`"));
            let actual = within_limit(&mut Command::new(&on), &format!("{path}, built with the inliner"));
            let differences = differences("`--inline off`", &expected, "the inliner", &actual);
            (!differences.is_empty())
                .then(|| format!("{path}: the inliner changes it:\n{}", differences.join("\n")))
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    macro_rules! inline_shards {
        ($($test:ident: $shard:literal),* $(,)?) => {
            /// The shards that a
            /// `lsc_programs_behave_the_same_with_the_inliner_off_shard_*`
            /// test compares.
            const INLINE_SHARD_TESTS: &[usize] = &[$($shard),*];
            $(
                #[test]
                fn $test() {
                    programs_of_shard_behave_the_same_with_the_inliner_off($shard);
                }
            )*
        };
    }

    inline_shards!(
        lsc_programs_behave_the_same_with_the_inliner_off_shard_0: 0,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_1: 1,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_2: 2,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_3: 3,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_4: 4,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_5: 5,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_6: 6,
        lsc_programs_behave_the_same_with_the_inliner_off_shard_7: 7,
    );

    /// The `lsc_programs_behave_the_same_with_the_inliner_off_shard_*`
    /// tests take each program in tests/programs once.
    #[test]
    fn the_inline_shards_take_each_program_once() {
        let all = sources("programs");
        let (tests, shards) = (INLINE_SHARD_TESTS, INLINE_SHARDS);
        assert_eq!(tests, (0..shards).collect::<Vec<_>>());
        let mut taken: Vec<String> =
            tests.iter().flat_map(|&shard| programs_of_shard(shards, shard)).collect();
        taken.sort_unstable();
        assert_eq!(taken, all, "the {shards} inline shards do not take each program once");
    }

    /// The CPU time an arm64 program may take under QEMU, as
    /// tests/compiler_lsc_n9.rs allows its arm64 runs: emulation takes
    /// several times a native run's. tests/programs/tasks-reserve-helpers.lsc
    /// takes 2.01 to 2.44 s of it with the allocator and 3.64 to 5.08 s with
    /// `--regalloc off`, with two workers or the default count (a PR build
    /// host, load 30 to 100, Nov 24 2026).
    const ARM64_RUN_LIMIT: Duration = Duration::from_secs(60);

    /// The kernel's refusal to run `program` (ENOEXEC, os error 8), if it
    /// refuses, as tests/compiler_lsc_n9.rs finds it: `cpu_limit::run`
    /// spawns through glibc's `execvp`, which hands such a file to
    /// /bin/sh, so a plain spawn asks first. A program that starts is
    /// stopped at once; a spawn that finds the file busy (ETXTBSY) tries
    /// again.
    fn refused_by_the_kernel(program: &Path) -> Option<std::io::Error> {
        let mut tries = 0;
        loop {
            let spawned = Command::new(program)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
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
                Err(error) => return (error.raw_os_error() == Some(8)).then_some(error),
            }
        }
    }

    /// Part 2 for arm64 Linux: every program in tests/programs that lsc builds for
    /// `--target arm64-linux`, built with the allocator and with
    /// `--regalloc off`, which keeps values as lsc did before it, prints
    /// the same and ends the same, run natively or through QEMU where
    /// binfmt_misc hands it arm64 code. Where the kernel refuses arm64
    /// code (ENOEXEC) the test says it skips, unless `LSC_ARM64_RUNS` is
    /// set, as on a build host; each shard asks once, with its first program
    /// lsc builds. Like the arm64 inliner comparison, each shard takes
    /// every `REGALLOC_SHARDS`th program from the `shard`th on and builds
    /// in its own scratch directory, so nextest can run the shares at once.
    fn arm64_programs_of_shard_behave_the_same_with_the_register_allocator_off(shard: usize) {
        pin_umask();
        let directory = scratch(&format!("regalloc-arm64-{shard}"));
        let build = |path: &str, off: bool, out: &Path| {
            let mut command = Command::new(lsc());
            if off {
                command.args(["--regalloc", "off"]);
            }
            // lsc takes `--target` after a build line's `--memory`.
            command.args(build_flags(path)).args(["--target", "arm64-linux"]).arg(path).arg("-o").arg(out);
            within_limit(&mut command, &format!("lsc --target arm64-linux {path}"))
        };
        let programs = programs_of_shard(REGALLOC_SHARDS, shard);
        assert!(!programs.is_empty(), "arm64 shard {shard} of {REGALLOC_SHARDS} holds no programs");
        let probe = directory.join("probe");
        let Some(first) = programs.iter().find(|path| build(path, false, &probe).status.success()) else {
            panic!("lsc builds no program of arm64 shard {shard} for arm64 Linux");
        };
        if let Some(error) = refused_by_the_kernel(&probe)
            && std::env::var_os("LSC_ARM64_RUNS").is_none()
        {
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error}), as {first} shows");
            return;
        }
        let run = |program: &Path, what: &str| {
            // In a group of its own, which ends with it: QEMU's forks that
            // deadlocked outlived a killed run by hours.
            cpu_limit::run_group(
                Command::new(program).current_dir(root()).stdin(Stdio::null()),
                ARM64_RUN_LIMIT,
            )
            .map_err(|error| format!("{what} {error}"))
        };
        let failures = failures_of(&programs, |path| {
            let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let on = directory.join(format!("{name}.on"));
            let off = directory.join(format!("{name}.off"));
            let built_on = build(path, false, &on);
            let built_off = build(path, true, &off);
            match (built_on.status.success(), built_off.status.success()) {
                (false, false) => return None,
                (true, true) => {}
                (true, false) => {
                    return Some(format!(
                        "{path}: lsc builds it for arm64, but not with `--regalloc off`:\n{}",
                        String::from_utf8_lossy(&built_off.stderr).trim_end()
                    ));
                }
                (false, true) => {
                    return Some(format!(
                        "{path}: lsc builds it for arm64 with `--regalloc off`, but not with the allocator:\n{}",
                        String::from_utf8_lossy(&built_on.stderr).trim_end()
                    ));
                }
            }
            let expected = match run(&off, &format!("{path}, built for arm64 with `--regalloc off`,")) {
                Ok(output) => output,
                Err(why) => return Some(why),
            };
            let actual = match run(&on, &format!("{path}, built for arm64 with the allocator,")) {
                Ok(output) => output,
                Err(why) => return Some(why),
            };
            let differences = differences("`--regalloc off`", &expected, "the allocator", &actual);
            (!differences.is_empty()).then(|| {
                format!("{path}: the allocator changes its arm64 build:\n{}", differences.join("\n"))
            })
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    macro_rules! arm64_regalloc_shards {
        ($($test:ident: $shard:literal),* $(,)?) => {
            /// The shards that a
            /// `lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_*`
            /// test compares.
            const ARM64_REGALLOC_SHARD_TESTS: &[usize] = &[$($shard),*];
            $(
                #[test]
                fn $test() {
                    arm64_programs_of_shard_behave_the_same_with_the_register_allocator_off($shard);
                }
            )*
        };
    }

    arm64_regalloc_shards!(
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_0: 0,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_1: 1,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_2: 2,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_3: 3,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_4: 4,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_5: 5,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_6: 6,
        lsc_arm64_programs_behave_the_same_with_the_register_allocator_off_shard_7: 7,
    );

    /// The arm64 regalloc shards take each program in tests/programs
    /// once, and no shard is empty.
    #[test]
    fn the_arm64_regalloc_shards_take_each_program_once() {
        shards_take_each_program_once(ARM64_REGALLOC_SHARD_TESTS, REGALLOC_SHARDS);
    }

    /// Part 4 for arm64 Linux: every program in tests/programs that lsc
    /// builds for `--target arm64-linux`, built with the inliner and with
    /// `--inline off`, prints the same and ends the same, run natively or
    /// through QEMU where binfmt_misc hands it arm64 code. Where the kernel
    /// refuses arm64 code (ENOEXEC) the test says it skips, unless
    /// `LSC_ARM64_RUNS` is set; it asks once, with the first program lsc
    /// builds.
    ///
    /// Sharded as part 4 is on x86_64: under QEMU the whole list ran past
    /// nextest's 1,200 s limit on a one-job reservation (a PR build host,
    /// Nov 24 2026), and alone with 6 jobs took 414 s. Each
    /// `lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_*`
    /// test takes every `INLINE_SHARDS`th program from the `shard`th on, so
    /// each runs about an eighth of the list and stays under nextest's limit
    /// (116 to 360 s each on a PR build host with 8 jobs, Nov 24 2026).
    fn arm64_programs_of_shard_behave_the_same_with_the_inliner_off(shard: usize) {
        pin_umask();
        let directory = scratch(&format!("inline-arm64-{shard}"));
        let build = |path: &str, off: bool, out: &Path| {
            let mut command = Command::new(lsc());
            // `--inline` after a build line's `--memory`, and lsc takes
            // `--target` after both.
            command.args(build_flags(path));
            if off {
                command.args(["--inline", "off"]);
            }
            command.args(["--target", "arm64-linux"]).arg(path).arg("-o").arg(out);
            within_limit(&mut command, &format!("lsc --target arm64-linux {path}"))
        };
        let programs = programs_of_shard(INLINE_SHARDS, shard);
        assert!(!programs.is_empty(), "arm64 shard {shard} of {INLINE_SHARDS} holds no programs");
        let probe = directory.join("probe");
        let Some(first) = programs.iter().find(|path| build(path, false, &probe).status.success()) else {
            panic!("lsc builds no program of arm64 shard {shard} for arm64 Linux");
        };
        if let Some(error) = refused_by_the_kernel(&probe)
            && std::env::var_os("LSC_ARM64_RUNS").is_none()
        {
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error}), as {first} shows");
            return;
        }
        let run = |program: &Path, what: &str| {
            // In a group of its own, which ends with it.
            cpu_limit::run_group(
                Command::new(program).current_dir(root()).stdin(Stdio::null()),
                ARM64_RUN_LIMIT,
            )
            .map_err(|error| format!("{what} {error}"))
        };
        let failures = failures_of(&programs, |path| {
            let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let on = directory.join(format!("{name}.on"));
            let off = directory.join(format!("{name}.off"));
            let built_on = build(path, false, &on);
            let built_off = build(path, true, &off);
            match (built_on.status.success(), built_off.status.success()) {
                (false, false) => return None,
                (true, true) => {}
                (true, false) => {
                    return Some(format!(
                        "{path}: lsc builds it for arm64, but not with `--inline off`:\n{}",
                        String::from_utf8_lossy(&built_off.stderr).trim_end()
                    ));
                }
                (false, true) => {
                    return Some(format!(
                        "{path}: lsc builds it for arm64 with `--inline off`, but not with the inliner:\n{}",
                        String::from_utf8_lossy(&built_on.stderr).trim_end()
                    ));
                }
            }
            let expected = match run(&off, &format!("{path}, built for arm64 with `--inline off`,")) {
                Ok(output) => output,
                Err(why) => return Some(why),
            };
            let actual = match run(&on, &format!("{path}, built for arm64 with the inliner,")) {
                Ok(output) => output,
                Err(why) => return Some(why),
            };
            let differences = differences("`--inline off`", &expected, "the inliner", &actual);
            (!differences.is_empty())
                .then(|| format!("{path}: the inliner changes its arm64 build:\n{}", differences.join("\n")))
        });
        assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
    }

    macro_rules! arm64_inline_shards {
        ($($test:ident: $shard:literal),* $(,)?) => {
            /// The shards that a
            /// `lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_*`
            /// test compares.
            const ARM64_INLINE_SHARD_TESTS: &[usize] = &[$($shard),*];
            $(
                #[test]
                fn $test() {
                    arm64_programs_of_shard_behave_the_same_with_the_inliner_off($shard);
                }
            )*
        };
    }

    arm64_inline_shards!(
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_0: 0,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_1: 1,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_2: 2,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_3: 3,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_4: 4,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_5: 5,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_6: 6,
        lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_7: 7,
    );

    /// The `lsc_arm64_programs_behave_the_same_with_the_inliner_off_shard_*`
    /// tests take each program in tests/programs once.
    #[test]
    fn the_arm64_inline_shards_take_each_program_once() {
        let all = sources("programs");
        let (tests, shards) = (ARM64_INLINE_SHARD_TESTS, INLINE_SHARDS);
        assert_eq!(tests, (0..shards).collect::<Vec<_>>());
        let mut taken: Vec<String> =
            tests.iter().flat_map(|&shard| programs_of_shard(shards, shard)).collect();
        taken.sort_unstable();
        assert_eq!(taken, all, "the {shards} arm64 inline shards do not take each program once");
    }

    /// `lsc_arm64_failed_starts_leave_no_process_behind`'s program: eight
    /// starts of a program that is not there, as io-error-kinds' one. No
    /// `print`, so a prod build takes it too.
    const FAILED_STARTS: &str = "\
// Eight starts of a program that is not there (tests/compiler_lsc_compare.rs).
fn started[proc]():
  p <= proc.start(\"/nonexistent/program\", args: [])
  if p is IoError: return

fn main[proc]():
  await started()
  await started()
  await started()
  await started()
  await started()
  await started()
  await started()
  await started()
";

    /// How many runs of `FAILED_STARTS` go at once, and how many each of
    /// them makes, one after another.
    const FAILED_START_RUNS: usize = 16;
    const FAILED_START_ROUNDS: usize = 6;

    /// A program built for arm64 Linux whose starts fail, run through QEMU
    /// where binfmt_misc hands it arm64 code, leaves no process behind.
    /// The runtime's start is a CLONE_VFORK child, which QEMU's
    /// user mode runs as a plain fork. When its execve failed, the child's
    /// exit(2) took QEMU's `clone_lock`, which the fork inherits held when
    /// another thread was starting or ending one, and waited for it for
    /// ever with every signal but SIGKILL blocked: on a build host on Nov 8 2026,
    /// 160 runs of io-error-kinds, 32 at a time, left 42 such children, and
    /// earlier suites had left them there for days. The child now ends with
    /// exit_group(2) (runtime/linux.lsc, `cloneChildCall`). Each run is in
    /// a process group of its own (`cpu_limit::run_group_leftovers`), which
    /// names what is still running in it 2 s after the program ends, then
    /// kills it, so a failure leaves nothing running either. Where the kernel refuses
    /// arm64 code the test says it skips, unless `LSC_ARM64_RUNS` is set.
    #[test]
    fn lsc_arm64_failed_starts_leave_no_process_behind() {
        let directory = scratch("failed-starts-arm64");
        let source = directory.join("failed-starts.lsc");
        std::fs::write(&source, FAILED_STARTS).unwrap();
        let program = directory.join("failed-starts");
        let built = within_limit(
            Command::new(lsc()).args(["--target", "arm64-linux"]).arg(&source).arg("-o").arg(&program),
            "lsc --target arm64-linux failed-starts.lsc",
        );
        assert!(
            built.status.success(),
            "lsc does not build failed-starts.lsc for arm64 Linux:\n{}",
            String::from_utf8_lossy(&built.stderr)
        );
        if let Some(error) = refused_by_the_kernel(&program)
            && std::env::var_os("LSC_ARM64_RUNS").is_none()
        {
            eprintln!("skipping: this machine cannot run arm64 Linux code ({error})");
            return;
        }
        let failures: Vec<String> = std::thread::scope(|scope| {
            let runs: Vec<_> = (0..FAILED_START_RUNS)
                .map(|_| {
                    scope.spawn(|| {
                        let mut failures = Vec::new();
                        for _ in 0..FAILED_START_ROUNDS {
                            let mut command = Command::new(&program);
                            command.current_dir(root()).stdin(Stdio::null());
                            match cpu_limit::run_group_leftovers(&mut command, ARM64_RUN_LIMIT) {
                                Ok((output, left)) => {
                                    if !left.is_empty() {
                                        failures
                                            .push(format!("left running when it ended: {}", left.join(", ")));
                                    }
                                    if !output.status.success() {
                                        failures.push(format!(
                                            "ended with {}:\n{}",
                                            output.status,
                                            String::from_utf8_lossy(&output.stderr).trim_end()
                                        ));
                                    }
                                }
                                Err(why) => failures.push(why),
                            }
                        }
                        failures
                    })
                })
                .collect();
            runs.into_iter().flat_map(|run| run.join().unwrap()).collect()
        });
        assert!(
            failures.is_empty(),
            "{} failures in {} arm64 runs of failed-starts.lsc:\n{}",
            failures.len(),
            FAILED_START_RUNS * FAILED_START_ROUNDS,
            failures.join("\n")
        );
    }
}
