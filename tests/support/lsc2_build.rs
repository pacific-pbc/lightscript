//! lsc2, built once per test run and shared: test suites
//! share lsc2 builds through this helper. When each built lsc2 on its own
//! with `lsc build compiler/lsc2`, about 170 s and 1.2 GB, a `cargo test`
//! run, which runs the binaries one after another, paid for seven builds,
//! and a `cargo nextest` run, one process per test, for 47, up to 16 at
//! once. Now the first of them builds lsc2 into `CARGO_TARGET_TMPDIR`,
//! under a name keyed by a hash of what goes into it: the compiler that
//! builds it (`stage_1_compiler`; a seed's semantic digest, else a release's
//! code digest, which leave its commit out, else its bytes), the path and bytes of each file under its
//! sources, and the build's arguments. The other binaries,
//! and the tests of another worktree that shares the target directory, run
//! that file while the key holds. tests/support/shared_build.rs holds the
//! lock, the key, the kept report of a failed build and the CPU limit.
//!
//! Since Nov 22 2026 `lsc2()` is bound to its home, as CI's chain and a
//! release are: it carries lsc's files
//! and the runtime units checked, so a build decodes them rather than
//! type-checking them each time. `lsc2_unbound()`, the seed's build it is
//! made from, reads lsc's files from the checkout, for the tests that
//! change them in a home of their own.
//!
//! The compiler comes at run time: `LSC_TEST_SEED`, else the checkout's
//! `.lsc-seed/lsc` when it is the pinned release (our CI's Mac confinement
//! step and our CI's seeded Mac uploads put it there), else the `lsc` on `PATH`. The Rust `lsc` that cargo
//! built, which came between `LSC_TEST_SEED` and the `lsc` on `PATH`, and
//! the key of its sources (build.rs's `LSC_COMPILER_KEY`) are gone with
//! its sources and build.rs.
//!
//! Five modules load this file: tests/support/lsc2.rs, for the tests that
//! run lsc2; tests/support/lsc_test_compiler.rs, whose `path()` runs lsc2's
//! stage 2 where `LSC_TEST_COMPILER` names no `lsc` under test;
//! tests/own_form_prod.rs, for `HOST_TARGET`; tests/support_lsc2_seed.rs,
//! which tests the seed choice; and tests/scratch_dirs.rs (`mod build`),
//! which tests `homed_scratch` and `sweep_homes` and builds no lsc2. It sets nothing in the test process's
//! environment (lsc2.rs's tests/support/pick_jobs.rs does, before `main`),
//! so the many suites that load lsc_test_compiler.rs run as they did. A
//! suite that loads both builds nothing twice: the second finds the first's
//! build under its key.
// Each module that loads this file uses a part of it.
#![allow(dead_code)]

#[path = "shared_build.rs"]
mod shared_build;

// tests/scratch_dirs.rs loads its own copy too.
#[path = "scratch_dirs.rs"]
#[allow(clippy::duplicate_mod)]
mod scratch_dirs;

/// tests/cpu_limit/, for the binaries that limit their own children, such
/// as compiler_lsc2_n6 and n9; the others leave it unused.
#[allow(unused_imports)]
pub use shared_build::cpu_limit;

/// A build put where a test runs it, never written into a file that is
/// there (shared_build.rs), for tests/support/patched_runtime.rs.
#[allow(unused_imports)]
pub use shared_build::{place, place_by_copy};

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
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

/// The directories, relative to the repository, that lsc2 is built from:
/// compiler/ holds lsc2 and the packages it imports, lib/ holds its sha256
/// package (compiler/lsc2/package.lsc), and runtime/ holds the units it
/// compiles. Our CI's ahead build names the lsc2 it builds for main's new
/// trees by them (its `lsc2AheadTestsSources`, which its test holds to
/// this line).
const SOURCES: [&str; 3] = ["compiler", "lib", "runtime"];

/// The variable that names a prebuilt `lsc` to build stage 1 with in place
/// of the `lsc` on `PATH`: a release that can build
/// compiler/lsc2, such as the one release-hashes/bootstrap.pin names. It
/// pins the compiler, as our CI does with its seed, `<root>/lsc2/seed`, on
/// every part.
pub const SEED: &str = "LSC_TEST_SEED";

/// The folder at the checkout's top (`CARGO_MANIFEST_DIR`) whose `lsc`
/// (`SEED_FILE`) is the stage-1 compiler when `LSC_TEST_SEED` is unset or
/// empty. Its layout is our CI scheduler's (`seedDirName`),
/// whose seeded uploads to a Mac put the pin's
/// `aarch64-apple-darwin` lsc there, and our CI's Mac confinement step
/// puts the same file there (its `darwinConfineSeed`), since neither sets `LSC_TEST_SEED` and the Mac's
/// own `lsc` can predate what compiler/lsc2 needs (row 61 on a macOS CI host,
/// Nov 25 2026: `unexpected argument label image`).
pub const SEED_DIR: &str = ".lsc-seed";

/// The stage-1 compiler in `SEED_DIR`. It is used only when its sha256 is
/// the pin's line for this host's target (`PIN_TARGET`); one that is not
/// stops the test, never falls back.
pub const SEED_FILE: &str = ".lsc-seed/lsc";

/// The pin whose line for `PIN_TARGET` a `SEED_FILE` must match.
const PIN: &str = "release-hashes/bootstrap.pin";

/// The pin's key for the host the tests run on, as the release names its
/// targets (our CI's `lsc2PinTargets`); `None` on a
/// host with no release, where a `SEED_FILE` stops the test.
pub const PIN_TARGET: Option<&str> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("aarch64-apple-darwin")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("aarch64-unknown-linux-gnu")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("x86_64-unknown-linux-gnu")
} else {
    None
};

/// The sha256 that `pin`, a bootstrap.pin's text, gives for `target`: its
/// `<target> = "<64 lowercase hex>"` line, as the release bot writes it,
/// else `None`. tests/support_lsc2_seed.rs tests it.
pub fn pinned_sha256(pin: &str, target: &str) -> Option<String> {
    pin.lines().find_map(|line| {
        let (key, value) = line.trim().split_once(" = ")?;
        let value = value.strip_prefix('"')?.strip_suffix('"')?;
        let hex =
            value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        (key == target && hex).then(|| value.to_string())
    })
}

/// The checkout's `SEED_FILE` as an absolute path, or `None` when there is
/// none (`seed_file_in` for this checkout and `PIN_TARGET`).
fn seed_file() -> Option<String> {
    seed_file_in(Path::new(env!("CARGO_MANIFEST_DIR")), PIN_TARGET)
}

/// `SEED_FILE` in the checkout at `root`, as an absolute path, or `None`
/// when `SEED_DIR` is not there, or holds no `lsc` (nothing at that name,
/// not even a link). A `SEED_DIR` that is no folder (a link included), or
/// an `lsc` in it that is no regular file (a link included), that its owner
/// can't run, or whose sha256 is not `root`'s pin's line for `target`
/// (`None`: a host with no release) stops the test, naming why.
/// tests/support_lsc2_seed.rs tests each case.
pub fn seed_file_in(root: &Path, target: Option<&str>) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.join(SEED_DIR);
    match std::fs::symlink_metadata(&dir) {
        Ok(metadata) => assert!(metadata.is_dir(), "{} is there but is not a folder", dir.display()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => panic!("{}: {error}", dir.display()),
    }
    let file = root.join(SEED_FILE);
    let metadata = match std::fs::symlink_metadata(&file) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => panic!("{}: {error}", file.display()),
    };
    assert!(metadata.is_file(), "{} is there but is not a regular file", file.display());
    assert!(
        metadata.permissions().mode() & 0o100 != 0,
        "{} is there but its owner can't run it",
        file.display()
    );
    let Some(target) = target else {
        panic!("{} is there, but this host has no target in {PIN} to check it against", file.display())
    };
    let pin = std::fs::read_to_string(root.join(PIN)).unwrap_or_else(|error| panic!("{PIN}: {error}"));
    let Some(want) = pinned_sha256(&pin, target) else {
        panic!("{} is there, but {PIN} gives no sha256 for {target}", file.display())
    };
    let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    let have = shared_build::sha256::hex(&shared_build::sha256::digest(&bytes));
    assert_eq!(
        have,
        want,
        "{} has sha256 {have}, not the {target} sha256 {PIN} gives: remove it, or put the pinned release there",
        file.display()
    );
    let absolute = std::path::absolute(&file).unwrap();
    Some(
        absolute.into_os_string().into_string().unwrap_or_else(|_| panic!("{} is not UTF-8", file.display())),
    )
}

/// The first file named `lsc` that a directory of `PATH` holds and may run,
/// as an absolute path: on a build host, ~/lanes/bin/lsc, the newest
/// release, which moves as releases land, so a run that must not move sets
/// `LSC_TEST_SEED`.
fn lsc_on_path() -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).map(|directory| directory.join("lsc")).find(|file| {
        std::fs::metadata(file)
            .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
    })?;
    std::path::absolute(found).ok()?.into_os_string().into_string().ok()
}

/// The compiler that builds stage 1, as an absolute path: the file
/// `LSC_TEST_SEED` names when it is set and not empty, else the checkout's
/// `SEED_FILE` when it is there (`seed_file`, which checks it against the
/// pin), else the `lsc` on `PATH` (`lsc_on_path`). Its semantic digest, else its
/// code digest, keys the build where it is a release, else its bytes
/// (shared_build.rs, `key_by_semantic_digest`, `sem_digest`, `code_digest`),
/// so the key changes only with the release's tokens. The lsc2 this tree
/// builds from it, stage 1 and stage 2, is keyed by its code digest. A seed
/// that names no file stops the test, and so do a `SEED_FILE` that is not
/// the pin's and finding none of the three, naming the variable.
fn stage_1_compiler() -> &'static str {
    let seed = chosen_seed();
    // A seed is keyed by its semantic digest (shared_build.rs); the lsc2
    // this tree builds, stage 1 and stage 2, by its code digest.
    shared_build::key_by_semantic_digest(seed);
    seed
}

/// The path `stage_1_compiler` names.
fn chosen_seed() -> &'static str {
    static PREBUILT: OnceLock<Option<String>> = OnceLock::new();
    let seed = || match std::env::var_os(SEED) {
        Some(named) if !named.is_empty() => {
            let absolute = std::path::absolute(&named).unwrap();
            assert!(absolute.is_file(), "{SEED}={} names no file", absolute.display());
            Some(absolute.into_os_string().into_string().unwrap_or_else(|_| panic!("{SEED} is not UTF-8")))
        }
        _ => seed_file(),
    };
    if let Some(seed) = PREBUILT.get_or_init(seed) {
        return seed.as_str();
    }
    static ON_PATH: OnceLock<Option<String>> = OnceLock::new();
    let Some(on_path) = ON_PATH.get_or_init(lsc_on_path) else {
        panic!(
            "set {SEED} to a prebuilt lsc that builds compiler/lsc2, such as the release \
             release-hashes/bootstrap.pin names: no directory of PATH holds an lsc"
        )
    };
    on_path.as_str()
}

/// The arguments of `lsc` that build lsc2, before `-o <file>`: no heap
/// cap, so the build gets runtime/heap.lsc's growable default, as every
/// stage of the release does (the release tool's `stageWords`; the release heap-cap design);
/// and a stack arena of 1 GiB. This stage 1 builds lsc2 again (`lsc2_stage_2`,
/// tests/compiler_lsc2_n12.rs and compiler_lsc2_home.rs). Until Nov 7 it
/// had a cap: its build ran out of a 4 GiB heap on one of our CI's four
/// hosts at main@395a15ed (Nov 6), in `withCheckedEntries`
/// (compiler/lsc2/stacks.lsc), and on a quieter build host it needed between 3
/// and 3.5 GiB of that heap though it peaked at 2.8 GiB resident, so it
/// got 8 GiB; the release's arm64 builds ran out of 4 GiB too. A
/// cap that lsc2's own build can outgrow as lsc2 grows only fails the
/// tests, so no stage has one now. lsc2 starts processes for `lsc2 run`,
/// so the tasks unit's scheduler runs it, and with the hosted default
/// stacks its deep recursion maps and unmaps a segment each time it
/// crosses one's end: about twice the time by the clock. Our CI's ahead build
/// builds with the same arguments (its `lsc2AheadTestsArgs`, which its
/// test holds to this line).
const BUILD: [&str; 4] = ["build", "compiler/lsc2", "--stack", "1_gib"];

/// The CPU time a build may take. One took about 170 s when
/// tests/compiler_lsc2_n6.rs and n7.rs gave their own builds 300 s, and
/// lsc2 grew since. On Oct 13, main's build took 221 s with a release lsc
/// on a quiet build host, and 255 s with the dev-profile lsc that CI runs, on
/// another at load 42. On a CI host, two builds took 340 s to 345 s.
/// The build is not serial: it links in parts, so on Nov 3 it took 333 s
/// of CPU in 157 s by the clock on a quiet build host, and 462 s of CPU on a
/// loaded one in wave 2, where hyperthreads that share a core each run
/// slower. The limit was 1200 s, over three times a quiet build's, until
/// lsc2 grew past it under load: on Nov 6 a build took 1480 s of CPU on a
/// loaded build host, so 24 n13 tests failed there though the same head passed
/// on a CI host, and another branch's compare shards hit it on another CI host. So
/// the limit is 2400 s, about 1.6 times that loaded build. It limits the
/// stage-2 build (`lsc2_stage_2`) too. A build that spins stops by the clock
/// first: `cpu_limit::WALL_MAX`, 600 s of a quiet box, which a loaded box
/// stretches (`cpu_limit::Backstop`), as it does a build that hangs blocked.
const BUILD_LIMIT: Duration = Duration::from_secs(2400);

/// lsc2 as the seed builds it, bound to no home: it reads lsc's files,
/// runtime/ among them, from the checkout above its executable
/// (compiler/lsc2/home.lsc), and so type-checks every runtime unit it
/// links in every build. Built with `stage_1_compiler` (the seed, else
/// `PATH`'s `lsc`) once for every test binary that shares this target
/// directory, this compiler and these sources; its key is the one `lsc2()`
/// had until it was bound, as the key
/// text holds no name. For the tests that need an lsc2 that reads a home
/// on disk: one that puts a copy in a home of its own with a changed
/// runtime/ (tests/compiler_lsc2_secrets.rs's `patched_lsc2`), runs a copy
/// outside any checkout, or tests the home and its binding themselves
/// (tests/compiler_lsc2_home.rs). `lsc2()` builds from it.
pub fn lsc2_unbound() -> &'static Path {
    static UNBOUND: OnceLock<PathBuf> = OnceLock::new();
    UNBOUND.get_or_init(|| {
        let compiler = stage_1_compiler();
        let command = |building: &Path| {
            let mut command = Command::new(compiler);
            command
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .args(BUILD)
                .arg("-o")
                .arg(building.join("lsc2-unbound"));
            command
        };
        let program = shared_build::Program {
            name: "lsc2-unbound",
            compiler,
            sources: &SOURCES,
            inputs: &BUILD,
            limit: BUILD_LIMIT,
            command: &command,
        };
        in_this_home(&shared_build::build(&program).0)
    })
}

/// What a bound lsc2 carries beyond `SOURCES`: the two docs files of its
/// home (compiler/lsc2/home_file.lsc, `homeFiles`), so a change to them
/// changes the key. Our CI's ahead build names the bound lsc2 by the same
/// list (its `lsc2AheadTestsBoundSources`, which its test holds to this
/// line).
const BOUND_SOURCES: [&str; 5] = ["compiler", "docs/lightscript.md", "docs/reference.md", "lib", "runtime"];

/// The word that writes the home, before `-o <home>`: with no `--commit`,
/// so the home names no commit (40 zeros, a build that is not a release),
/// which keeps the key stable from commit to commit and `--version`
/// printing `lsc 0.1.0` (compiler/lsc2/driver.lsc, `versionLine`), as the
/// unbound lsc2 printed. Stage 1 of CI's chain passes `--commit <sha>`
/// (CI's lsc2 suite, `lsc2StageStepsIn`).
const WRITE_HOME: [&str; 1] = ["--write-home"];

/// The arguments with which `lsc2_unbound()` builds lsc2 again bound to the
/// home it wrote, before `--home <home> -o <file>`: as CI's chain and
/// the release tool build stage 2 (`build --home <home>
/// --embedded-units required --target <t> compiler/lsc2`, `stageWords`),
/// so it carries this checkout's runtime units checked and decodes them
/// rather than checking them in each build, and with `BUILD`'s stack arena.
/// Our CI's ahead build binds with the same words
/// (its `lsc2AheadTestsBindArgs`, with our CI's own target word for
/// `HOST_TARGET`; its test holds it to this line).
const BIND: [&str; 8] =
    ["build", "--embedded-units", "required", "--target", HOST_TARGET, "compiler/lsc2", "--stack", "1_gib"];

/// The shell steps of a bound build, run in the checkout, as our CI's
/// ahead build runs them (its `lsc2AheadTestsBuildScript`): `$1` writes the home `$2` with the `$4`
/// words after `$4` (`WRITE_HOME`, every word the key holds), then builds
/// the bound lsc2 `$3` with the words after those and `--home $2`; the home
/// and its `.units` stay in the build's own directory, which
/// shared_build.rs removes. `exec`, so the build's own exit or fault signal
/// is the command's.
const BOUND_SCRIPT: &str = "c=\"$1\"; h=\"$2\"; o=\"$3\"; k=\"$4\"; shift 4\nw=(\"${@:1:$k}\"); shift \"$k\"\n\"$c\" \"${w[@]}\" -o \"$h\" || exit $?\nexec \"$c\" \"$@\" --home \"$h\" -o \"$o\"\n";

/// The command that writes a home with `compiler` into `building`
/// (`WRITE_HOME`, all of it) and builds `name` there bound to it with
/// `words`.
fn bound_command(compiler: &Path, building: &Path, name: &str, words: &[&str]) -> Command {
    let mut command = Command::new("/bin/bash");
    command
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg("-c")
        .arg(BOUND_SCRIPT)
        .arg("lsc2-bound")
        .arg(compiler)
        .arg(building.join("home"))
        .arg(building.join(name))
        .arg(WRITE_HOME.len().to_string())
        .args(WRITE_HOME)
        .args(words);
    command
}

/// lsc2 bound to its home, as CI's chain and a release build it: `lsc2_unbound()` writes the home
/// (`WRITE_HOME`) and builds lsc2 again with `--home` (`BIND`). It reads
/// lsc's files from the home it carries, never from the disk, and decodes
/// the runtime units it carries checked for `HOST_TARGET` rather than
/// type-checking them in each build: about 1.2 s of a 1.4 s build of a
/// small program on a build host (Nov 22 2026), in each of the
/// thousands of builds compiler_lsc2_checked_runs, compare and n9 make.
/// `LSC_EMBEDDED_UNITS=off` in a test's environment makes it check them
/// live again. Built once for every test binary that shares this target
/// directory, keyed by the seed (as `lsc2_unbound()`, whose own key's
/// inputs this one's hold), `BOUND_SOURCES` and `BUILD`, `WRITE_HOME` and
/// `BIND` in that order; the unbound build is made only where this key
/// has no build, so a run that finds the bound file (our CI places it on
/// its runners) builds nothing.
/// One more lsc2 build than before where it has none: about 60 s of wall
/// and 600 s of CPU on a loaded PR build host with 15 cores (Nov 22 2026).
pub fn lsc2() -> &'static Path {
    static LSC2: OnceLock<PathBuf> = OnceLock::new();
    LSC2.get_or_init(|| {
        let compiler = stage_1_compiler();
        let command = |building: &Path| bound_command(lsc2_unbound(), building, "lsc2", &BIND);
        let inputs: Vec<&str> = BUILD.iter().chain(&WRITE_HOME).chain(&BIND).copied().collect();
        let program = shared_build::Program {
            name: "lsc2",
            compiler,
            sources: &BOUND_SOURCES,
            inputs: &inputs,
            limit: BUILD_LIMIT,
            command: &command,
        };
        in_this_home(&shared_build::build(&program).0)
    })
}

/// The arguments of lsc2 that build lsc2 again for the host the tests run
/// on, before `--home <home> -o <file>`: stage 2, as the release tool
/// builds the `lsc` it ships (`build --home <home> --embedded-units
/// required --target <t> compiler/lsc2`, `stageWords`), with no heap cap,
/// and `BUILD`'s stack arena, the arena that tests/compiler_lsc2_n12.rs
/// gives its stages. Like the release, it carries lsc's files and the
/// checked runtime units, from a home stage 1 writes (`WRITE_HOME`), as
/// our CI's `LSC_TEST_COMPILER`, its chain's stage 2, does; that home
/// names no commit, where the release's names its own.
const STAGE_2: [&str; 8] =
    ["build", "--embedded-units", "required", "--stack", "1_gib", "--target", HOST_TARGET, "compiler/lsc2"];

/// lsc2's own `--target` word for the host the tests run on, as
/// the release tool's `lsc2TargetWord` names each target it ships a
/// compiler for, so stage 2 runs where the tests run on those three hosts;
/// any other host gets `x86_64-linux`, as before, and stage 2 does not run
/// there. Until a later fix, stage 2 was always built for x86_64
/// Linux, so on a Mac a test whose `lsc_test_compiler::path()` fell back
/// to stage 2 (no `LSC_TEST_COMPILER`, no Rust `lsc`) could not execute
/// it. tests/compiler_lsc2_n12.rs, tests/stdio_terminal.rs,
/// tests/proc_exec_fork.rs, tests/proc_start_stdio_streams.rs,
/// tests/compiler_lsc2_runtime.rs, tests/os_sandbox.rs, tests/fs_watch.rs,
/// tests/own_form_prod.rs and tests/wait_clock.rs (through
/// tests/support/lsc_test_compiler.rs) use `HOST_TARGET` too.
pub const HOST_TARGET: &str = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "arm64-macos"
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    "arm64-linux"
} else {
    "x86_64-linux"
};

/// lsc2 as lsc2 builds itself (`lsc2()` builds it), for this host
/// (`HOST_TARGET`): the compiler that ships as `lsc`, bound to a home as it
/// ships. Built once for every test binary that shares this target
/// directory, keyed by stage 1's code digest, `BOUND_SOURCES`, `WRITE_HOME`
/// and `STAGE_2`'s arguments, so each host target gets its own build.
/// Stage 1 runs the checker as the compiler that built it (a release)
/// compiled it; stage 2 runs it as this checkout's lsc2 compiled it, so a
/// fault in that lsc2's own code generation shows only here. The
/// build runs with `LSC_CPU_WORKERS` set to `cpu_workers` where that is not
/// null (lsc2.rs's `lsc2_stage_2`), else with the test process's
/// environment.
pub fn lsc2_stage_2(cpu_workers: Option<usize>) -> &'static Path {
    static STAGE: OnceLock<PathBuf> = OnceLock::new();
    STAGE.get_or_init(|| {
        let stage_1 = lsc2();
        let command = |building: &Path| {
            let mut command = bound_command(stage_1, building, "lsc2-stage2", &STAGE_2);
            if let Some(workers) = cpu_workers {
                command.env("LSC_CPU_WORKERS", workers.to_string());
            }
            command
        };
        let inputs: Vec<&str> = WRITE_HOME.iter().chain(&STAGE_2).copied().collect();
        let program = shared_build::Program {
            name: "lsc2-stage2",
            compiler: stage_1.to_str().unwrap(),
            sources: &BOUND_SOURCES,
            inputs: &inputs,
            limit: BUILD_LIMIT,
            command: &command,
        };
        in_this_home(&shared_build::build(&program).0)
    })
}

/// The files lsc carries that lsc2 reads from its home (compiler/lsc2/
/// home.lsc, carried.lsc): the `lsc` library, the runtime's units, the
/// hidden modules and node runtime in compiler/lsc2/carried/, and docs/ for
/// `lsc doc`.
const HOME_PARTS: [&str; 4] = ["lib", "runtime", "compiler", "docs"];

/// The nearest directory above `executable` that holds
/// runtime/strings.lsc: the home lsc2 at `executable` finds
/// (compiler/lsc2/home.lsc, `homeDir`).
fn home_of(executable: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(executable).ok()?;
    real.ancestors().skip(1).find(|dir| dir.join("runtime/strings.lsc").is_file()).map(Path::to_path_buf)
}

/// `built`, or a link to it whose home is this checkout. lsc2 reads lsc's
/// files from the checkout above its executable, and the shared build sits
/// in the target directory, which another worktree may own
/// (`CARGO_TARGET_DIR`), or which may sit in no checkout. There the tests
/// would read that worktree's files, or the working directory's. So the
/// link goes in a home made under `CARGO_TARGET_TMPDIR`, one per checkout,
/// whose lib/, runtime/, compiler/ and docs/ link to this checkout's.
fn in_this_home(built: &Path) -> PathBuf {
    let root = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
    if home_of(built).as_deref() == Some(root.as_path()) {
        return built.to_path_buf();
    }
    let home = made_home();
    link(built, &home.join("bin").join(built.file_name().unwrap()), &home)
}

/// `built`, an lsc2 of `in_this_home`, as a file named `lsc` in a directory
/// of its own in the same home: what `lsc_test_compiler::path()` gives, as
/// script-mode tests put its directory on `PATH` for `#!/usr/bin/env -S lsc
/// run`.
pub fn as_lsc(built: &Path) -> PathBuf {
    let home = made_home();
    let directory = home.join("as-lsc").join(built.file_name().unwrap());
    std::fs::create_dir_all(&directory).unwrap();
    link(built, &directory.join("lsc"), &home)
}

/// `linked`, a file in `home` that is `built`: a hard link, else a copy,
/// made under a name of its own and renamed into place
/// (shared_build.rs, `place`), so no test runs a partial file and none
/// writes into `built`. A `linked` that is another file, such as a link
/// to an earlier build of the same key that was found empty and built
/// again, is replaced.
fn link(built: &Path, linked: &Path, home: &Path) -> PathBuf {
    shared_build::place(built, linked);
    assert_eq!(home_of(linked).as_deref(), Some(home), "lsc2 at {} has another home", linked.display());
    linked.to_path_buf()
}

/// A new directory `name` of this test process in the home made for this
/// checkout, for a test that copies lsc2 or builds another stage of it:
/// an lsc2 there reads this checkout's files, as `lsc2()` does, where one
/// under `CARGO_TARGET_TMPDIR` would read the files of the worktree that
/// owns the target directory. It is removed when the test process exits
/// (tests/support/scratch_dirs.rs). First it sweeps, once a process each,
/// the scratch folder of every checkout's home under `lsc2-homes`, this
/// one's included, for the folders killed processes left
/// (`sweep_homes`), skipping a home or a scratch folder that is a link.
pub fn homed_scratch(name: &str) -> PathBuf {
    let home = made_home();
    // From `lsc2-homes` as made_home names it, not from the canonical
    // `home`, so a home that is a link is never followed out of it.
    sweep_homes(&target_tmpdir().join("lsc2-homes"));
    scratch_dirs::fresh(&home.join("scratch"), name)
}

/// `scratch_dirs::sweep_once` on the scratch folder of each home in
/// `homes`, unless `homes` is itself a link (then nothing is swept) or the
/// home is a link (then that home is skipped).
pub fn sweep_homes(homes: &Path) {
    if scratch_dirs::real_dir(homes)
        && let Ok(entries) = std::fs::read_dir(homes)
    {
        for entry in entries.flatten() {
            // `file_type` does not follow a link, so a linked home is skipped.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                scratch_dirs::sweep_once(&entry.path().join("scratch"));
            }
        }
    }
}

/// The home made for this checkout under `CARGO_TARGET_TMPDIR`, one per
/// checkout, whose lib/, runtime/, compiler/ and docs/ link to this
/// checkout's (`in_this_home`).
fn made_home() -> PathBuf {
    let root = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&root, &mut hasher);
    let home =
        target_tmpdir().join("lsc2-homes").join(format!("{:016x}", std::hash::Hasher::finish(&hasher)));
    std::fs::create_dir_all(home.join("bin")).unwrap();
    let home = std::fs::canonicalize(&home).unwrap();
    for part in HOME_PARTS {
        match std::os::unix::fs::symlink(root.join(part), home.join(part)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("linking {} into {}: {error}", part, home.display()),
        }
    }
    home
}
