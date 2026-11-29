//! A program built once per test run and shared by each test process that
//! runs it. A `cargo test` run runs the test
//! binaries one after another, and a `cargo nextest` run runs each test in a
//! process of its own, so a program that each binary or test built for
//! itself was built many times over. Now the first process that asks builds
//! it into `CARGO_TARGET_TMPDIR`, under a name keyed by a hash of what goes
//! into it: the compiler that builds it (a release lsc2's code digest, which
//! leaves its commit out, else its bytes: `code_digest`; a seed's semantic
//! digest first, `sem_digest`, `key_by_semantic_digest`), the path and bytes
//! of each file under its sources, and its other inputs, such as the
//! build's arguments. The key is the sha256 of that written out as text
//! (`key_text`), so another program can name a build as a test names it:
//! Our CI's ahead build of a new tree's lsc2 does.
//! The other processes, and the tests of another worktree that shares the
//! target directory, run that file while the key holds. tests/support/lsc2.rs
//! builds lsc2 this way, and tests/ot_lsc_common/ the vectors program of
//! lib/ot.
//!
//! A file lock makes a second process wait for a build in progress, then find
//! its file, rather than start a build of its own. A build goes to a
//! directory of its own and is renamed into place, so no test runs a partial
//! file, and a build that wrote no bytes fails. A kept build found empty
//! is built again, never run (`usable`), and a test puts a build where it
//! runs it with `place`, which never writes into a file that is there.
//! A build that fails leaves its report under the key instead, and
//! each later process of the same run fails with that report rather than
//! build again (`FAILED_FOR`). A
//! build runs under a limit of CPU time (tests/cpu_limit/), so a hung build
//! cannot hold the lock for good. A build that runs out of time runs once
//! more before it fails (`OUT_OF_TIME_TRIES`).

#[path = "../cpu_limit/mod.rs"]
pub mod cpu_limit;

// Many test files load their own copy too.
#[path = "sha256.rs"]
#[allow(clippy::duplicate_mod)]
pub mod sha256;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// A program for `build` to build.
pub struct Program<'a> {
    /// The directory under `CARGO_TARGET_TMPDIR` that holds the program's
    /// builds, and the start of each build's file name.
    pub name: &'a str,
    /// The compiler that builds the program: its code digest, where it is a
    /// release lsc2 (`code_digest`), else its bytes, goes into the key; a
    /// seed that carries a semantic digest, its semantic digest first
    /// (`key_by_semantic_digest`). (A
    /// key of the Rust `lsc`'s sources stood for its bytes until that
    /// compiler went.)
    pub compiler: &'a str,
    /// The directories and files, relative to the repository, that the
    /// program is built from.
    pub sources: &'a [&'a str],
    /// The other text that goes into the build: its arguments, and any
    /// source that the test writes.
    pub inputs: &'a [&'a str],
    /// The CPU time a build may take.
    pub limit: Duration,
    /// Writes what the build needs into the directory it is given, and
    /// returns the command that builds the program there, as a file named
    /// `name`.
    pub command: &'a dyn Fn(&Path) -> Command,
}

/// How long a build stays after its last use, when a build for other sources
/// replaces it: another worktree may still run it.
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// How long a failed build's report stands for its key: the processes of
/// one test run that wait on the lock fail with it, and a later run builds
/// again. Under nextest a report stands only for the run that wrote it
/// (`RUN`): on Nov 6 one stage-2 build of lsc2 ran out of its heap on one
/// CI host (main@395a15ed), though the same build passed on the other
/// three. For this half hour its report failed our CI's rerun of the test
/// alone, so that run was red rather than flaky, and a test of the next
/// main run on that host.
const FAILED_FOR: Duration = Duration::from_secs(30 * 60);

/// How many times a build runs in all when each one runs out of time
/// (`cpu_limit::ran_out_of_time`): its clock limit or its CPU limit,
/// which a loaded box stretches. On Nov 8 2026 the shared lsc2 build of
/// a suite passed its clock limit at a load of up to 135 on a
/// 48-core host, and its report failed 557 tests. A build that failed any
/// other way, such as a compile error, runs once: it would fail again.
/// The processes that wait on the lock wait through the second try.
const OUT_OF_TIME_TRIES: u32 = 2;

/// The variable that names the `cargo nextest run` a test process is part
/// of: each run, a rerun of one test among them, sets a new one. Under
/// `cargo test` it is unset, and a report stands for `FAILED_FOR`.
const RUN: &str = "NEXTEST_RUN_ID";

/// The first line of a failure report: the run that wrote it.
fn run_line() -> String {
    format!("run: {}\n", std::env::var(RUN).unwrap_or_default())
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The file in a program's directory that asks our CI's prepare to keep
/// the directory from run to run (the CI service's
/// `prepareScript`): the prepare clears the rest of a lane's
/// `CARGO_TARGET_TMPDIR` before each run. tests/support/tsc.rs writes the
/// same file into its unpacked TypeScript's folder.
pub const KEEP_MARKER: &str = ".keep-across-runs";

/// The keyed build of `program`, which this process builds if no process
/// built it before, and whether this process built it. The program's
/// directory gets `KEEP_MARKER`, so our CI keeps it between runs.
pub fn build(program: &Program) -> (PathBuf, bool) {
    build_in(program, true)
}

/// `build`, without `KEEP_MARKER`: for tests of shared_build itself
/// (tests/shared_build_tries.rs), whose directories are scratch.
#[allow(dead_code)]
pub fn build_unkept(program: &Program) -> (PathBuf, bool) {
    build_in(program, false)
}

fn build_in(program: &Program, keep: bool) -> (PathBuf, bool) {
    let directory = target_tmpdir().join(program.name);
    std::fs::create_dir_all(&directory).unwrap();
    if keep {
        // A marker that can't be written costs only a rebuild next run.
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(directory.join(KEEP_MARKER))
            .ok();
    }
    let key = key(program);
    let built = directory.join(format!("{}-{key:016x}", program.name));
    let failed = directory.join(format!("failed-{key:016x}"));
    // The kernel drops the lock when `lock` drops, or when the process ends,
    // however it ends.
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join("lock"))
        .unwrap();
    lock.lock().unwrap();
    if built.exists() && !usable(&built) {
        // An empty build is no build: a PR build host ran an empty lsc2-unbound
        // in 435 tests on Nov 25 2026 (`place`), and our CI keeps this
        // directory from run to run (`KEEP_MARKER`), so it is built again.
        let line = format!("{}: {} is empty, so it is built again\n", program.name, built.display());
        std::io::stderr().write_all(line.as_bytes()).unwrap();
        std::fs::remove_file(&built).unwrap();
    }
    if built.exists() {
        // A use counts as an access, so that `remove_unused` keeps the
        // file. Its modification time stays: a test may key a cache on the
        // file's identity, as tests/compiler_lsc2_build_cache.rs does with
        // lsc2's, and another test's use must not change it.
        let used = std::fs::FileTimes::new().set_accessed(SystemTime::now());
        std::fs::File::open(&built).unwrap().set_times(used).unwrap();
        return (built, false);
    }
    // A failure of this run's build: one older than `FAILED_FOR`, or one
    // another nextest run wrote, may have been a passing cause, such as a
    // loaded box or a heap that ran out by a little, so this process builds
    // again.
    if younger_than(&failed, FAILED_FOR) {
        let written = std::fs::read_to_string(&failed).unwrap_or_default();
        if let Some(report) = written.strip_prefix(&run_line()) {
            panic!(
                "{report}\n(the build failed in another test process; {} keeps the report)",
                failed.display()
            );
        }
    }
    let started = Instant::now();
    let building = directory.join(format!("building-{}", std::process::id()));
    let mut tries = 0;
    loop {
        tries += 1;
        std::fs::create_dir_all(&building).unwrap();
        let mut command = (program.command)(&building);
        command.stdin(Stdio::null());
        // A build killed by a fault signal is reported like any failed
        // build, so the processes waiting on it fail with the report too,
        // and the report starts with `cpu_limit::FAULT_MARKER`'s line, so
        // each of those tests counts as a crash in CI.
        let result = cpu_limit::run_keeping_faults(&mut command, program.limit);
        let report = match &result {
            Ok(output) if output.status.success() && usable(&building.join(program.name)) => break,
            Ok(output) if output.status.success() => format!(
                "{command:?}: {:?}, but it wrote no {} or an empty one\nstdout:\n{}\nstderr:\n{}",
                output.status,
                program.name,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
            Ok(output) => format!(
                "{}{command:?}: {:?}\nstdout:\n{}\nstderr:\n{}",
                cpu_limit::fault_line(command.get_program(), &output.status)
                    .map(|line| line + "\n")
                    .unwrap_or_default(),
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
            // The error first: one that starts with `FAULT_MARKER` keeps it
            // at the start of a line, where our CI finds it
            // (the CI service's `crashedTests`).
            Err(error) => format!("{error}\n{command:?}"),
        };
        std::fs::remove_dir_all(&building).ok();
        let out_of_time = cpu_limit::ran_out_of_time(&result);
        if out_of_time && tries < OUT_OF_TIME_TRIES {
            let line =
                format!("{}: the build ran out of time, so it runs once more: {report}\n", program.name);
            std::io::stderr().write_all(line.as_bytes()).unwrap();
            continue;
        }
        let report = if out_of_time {
            format!("{report}\n(it ran out of time on each of {tries} tries)")
        } else {
            report
        };
        // The report stays under the key, so that the processes waiting on
        // the lock fail with it rather than build again, one after another.
        std::fs::write(&failed, run_line() + &report).unwrap();
        panic!("{report}");
    }
    // On the disk before its name is: a crash after the rename can't leave
    // the name on a file whose bytes never got there.
    std::fs::File::open(building.join(program.name)).unwrap().sync_all().unwrap();
    std::fs::rename(building.join(program.name), &built).unwrap();
    std::fs::remove_file(&failed).ok();
    std::fs::remove_dir_all(&building).unwrap();
    // Straight to stderr, past the test harness's capture of `eprintln!`, so
    // that a run shows each build.
    let line = format!("{}: built {} in {} s\n", program.name, built.display(), started.elapsed().as_secs());
    std::io::stderr().write_all(line.as_bytes()).unwrap();
    remove_unused(&directory, &built, program.name);
    (built, true)
}

/// Whether `path` is a build a test may run: a file with bytes in it.
pub fn usable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
}

/// `from`, a build, at `to`, as a hard link, else a copy, made under a
/// name of its own beside `to` and renamed over it, so `to` is never
/// opened for writing. Until Nov 25 2026 a test linked a build into its
/// home with `hard_link(from, to)`, and where that failed, copied it with
/// `std::fs::copy(from, to)`. On a PR build host two tests of tests/fs_watch.rs
/// made the same home at once, so one's link failed for the other's
/// (EEXIST), and its copy opened that link, `from` itself, with
/// O_TRUNC: lsc2-unbound became an empty file under all of its 159 names
/// at 1:18 PM ET, a test running it at that moment got ETXTBSY, and 435
/// later tests ENOEXEC. Nothing here writes into a file that is there, so
/// a race like that one fails the test loudly, if at all, and no build is
/// harmed. A `to` that is `from` already is left as it is.
#[allow(dead_code)]
pub fn place(from: &Path, to: &Path) {
    place_by(from, to, true)
}

/// `place`, with no hard link: always the copy, for a home whose build
/// must be a file of its own (tests/support/patched_runtime.rs,
/// `runtime_home` on macOS, where a link's own path can name another home)
/// and as where `from` is on another file system (tests/shared_build_tries.rs).
#[allow(dead_code)]
pub fn place_by_copy(from: &Path, to: &Path) {
    place_by(from, to, false)
}

fn place_by(from: &Path, to: &Path, link: bool) {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let source = std::fs::metadata(from).unwrap();
    assert!(
        source.is_file() && source.len() > 0,
        "{} is no build to place: empty or not a file",
        from.display()
    );
    if let Ok(there) = std::fs::symlink_metadata(to)
        && there.dev() == source.dev()
        && there.ino() == source.ino()
    {
        return;
    }
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let placing = to.with_file_name(format!(".placing-{}-{n}", std::process::id()));
    // One a killed process of the same id left: a name, never a build.
    let _ = std::fs::remove_file(&placing);
    if !(link && std::fs::hard_link(from, &placing).is_ok()) {
        let mut reader = std::fs::File::open(from).unwrap();
        let mut writer =
            std::fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&placing).unwrap();
        std::io::copy(&mut reader, &mut writer).unwrap();
        writer.set_permissions(std::fs::Permissions::from_mode(source.mode() & 0o7777)).unwrap();
        writer.sync_all().unwrap();
        let copied = writer.metadata().unwrap().len();
        assert_eq!(copied, source.len(), "copying {} to {}", from.display(), placing.display());
    }
    std::fs::rename(&placing, to).unwrap();
}

/// A hash of what goes into `program`: the first 16 hex digits of the
/// sha256 of `key_text`.
fn key(program: &Program) -> u64 {
    key_under(&root(), program)
}

/// `key`, with `program`'s sources under `root` in place of this
/// repository (tests/shared_build_tries.rs).
pub fn key_under(root: &Path, program: &Program) -> u64 {
    let hex = sha256::hex(&sha256::digest(key_text(root, program).as_bytes()));
    u64::from_str_radix(&hex[..16], 16).unwrap()
}

/// What goes into `program`, written out, one item a line:
///
/// 1. `lsc shared build key 2`, the text's version;
/// 2. for a seed (`key_by_semantic_digest`), `compiler sem-digest <64 hex>`,
///    its semantic digest (`sem_digest`), where it carries one; else, and
///    for every other compiler, `compiler code-digest <64 hex>`, a release
///    lsc2's code digest (`code_digest`), else `compiler sha256 <64 hex>`,
///    of the compiler's bytes;
/// 3. `file <64 hex> <path>`: each file under its sources, the sha256 of
///    its bytes and its path relative to `root`, `/` between the folders,
///    in the order of the paths' bytes;
/// 4. `input <n> <text>`: each input in order, its length in bytes first.
///
/// Our CI's ahead build writes the same text for main's new trees before
/// a run tests them, so the lsc2 it builds is the file the tests look for
/// (the CI service's `lsc2AheadTestsKeyText`); one vector,
/// pinned in tests/shared_build_tries.rs and the CI service's ahead test,
/// holds the two to the same text. Until Nov 22 2026 the key was Rust's
/// `DefaultHasher` over the same things and the legacy variables `CC`,
/// `LSC_LD_LLD` and `LSC_OBJCOPY`, which no shared build reads, and no
/// other program could compute it.
pub fn key_text(root: &Path, program: &Program) -> String {
    let compiler = std::fs::read(program.compiler).unwrap();
    let mut text = String::from("lsc shared build key 2\n");
    let by_sem = if keyed_by_semantic_digest(program.compiler) { sem_digest(&compiler) } else { None };
    if let Some(digest) = by_sem {
        text.push_str(&format!("compiler sem-digest {}\n", String::from_utf8_lossy(digest)));
    } else if let Some(digest) = code_digest(&compiler) {
        text.push_str(&format!("compiler code-digest {}\n", String::from_utf8_lossy(digest)));
    } else {
        text.push_str(&format!("compiler sha256 {}\n", sha256::hex(&sha256::digest(&compiler))));
    }
    let mut files = Vec::new();
    for source in program.sources {
        walk(root, Path::new(source), &mut files);
    }
    let mut paths: Vec<String> = files
        .iter()
        .map(|file| file.to_str().unwrap_or_else(|| panic!("{} is not UTF-8", file.display())).to_string())
        .collect();
    paths.sort();
    for path in paths {
        let bytes = std::fs::read(root.join(&path)).unwrap();
        text.push_str(&format!("file {} {path}\n", sha256::hex(&sha256::digest(&bytes))));
    }
    for input in program.inputs {
        text.push_str(&format!("input {} {input}\n", input.len()));
    }
    text
}

/// The text before the place where `lsc2 build --home` writes a release
/// lsc2's code digest (compiler/lsc2/home.lsc, `codeRegion`).
const CODE_DIGEST_MARK: &[u8] = b"lsc-code-digest ";

/// The text before the place where it writes the semantic digest
/// (compiler/lsc2/home.lsc, `semRegion`): 16 bytes, two spaces after the
/// word.
const SEM_DIGEST_MARK: &[u8] = b"lsc-sem-digest  ";

/// The compilers `key_text` names by their semantic digest: the seeds
/// (tests/support/lsc2_build.rs, `stage_1_compiler`). A compiler built from
/// this tree, as stage 2 and `lsc_test_compiler::path()` are, keeps its code
/// digest, the digest of its image: a codegen fault in the lsc2 that this
/// tree's sources make shows in its bytes and not in its tokens, so a
/// build it makes is never taken for the build of another image of the
/// same tokens.
static SEEDS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Names `compiler`, a seed, as a compiler `key_text` keys by its semantic
/// digest.
// A binary that loads this file and builds no lsc2 from a seed never calls it.
#[allow(dead_code)]
pub fn key_by_semantic_digest(compiler: &str) {
    let mut seeds = SEEDS.lock().unwrap();
    if !seeds.iter().any(|seed| seed == compiler) {
        seeds.push(compiler.to_string());
    }
}

fn keyed_by_semantic_digest(compiler: &str) -> bool {
    SEEDS.lock().unwrap().iter().any(|seed| seed == compiler)
}

/// The semantic digest that the release lsc2 `compiler` carries: the sha256 of
/// the tokens of its sources and carried files, with the comments nothing
/// reads and the spacing within a line left out
/// (compiler/lsc2/sem_digest.lsc). Two seeds that differ only by a comment
/// of lsc's own sources have the same one and build the same lsc2, so
/// keying by it builds lsc2 once for them, where the code digest, which
/// hashes the image, gave each its own key. Found as `code_digest` finds
/// the code's: none for a seed built before it (zeros, or no place), so
/// the code digest keys it then.
fn sem_digest(compiler: &[u8]) -> Option<&[u8]> {
    marked_digest(compiler, SEM_DIGEST_MARK)
}

/// The code digest that the release lsc2 `compiler` carries: the sha256 of its code and of the
/// files it carries, not of the commit it names. A seed is a release, so a stamped stage 2:
/// the release bot moves the bootstrap pin at every release, and
/// the next release of the same code differs from the last only in the
/// commit its home names and the sha256 of that home bound into its code.
/// Two such seeds build the same lsc2, as lsc2's own build cache holds
/// (compiler/lsc2/build_cache.lsc, `ownIdentity`), and the builds here,
/// made without `--home`, name no commit, so keying by this digest builds
/// lsc2 once for them, not once per release on each host (on Nov 21 2026,
/// 17 of 20 main runs on our CI rebuilt it, about 55 s each). Read as
/// lsc-fleet reads it (tools/lsc-follow/fleet/common/closure.lsc,
/// `codeDigestOf`): the 64 lowercase hex digits after `CODE_DIGEST_MARK`,
/// once or repeated, past the zeros of a build with no home. None where
/// `compiler` holds none, only the zeros, or two that differ: its bytes
/// key it then.
fn code_digest(compiler: &[u8]) -> Option<&[u8]> {
    marked_digest(compiler, CODE_DIGEST_MARK)
}

/// The 64 lowercase hex digits after `mark`, once or repeated, past zeros;
/// None where there are none or two that differ.
fn marked_digest<'a>(compiler: &'a [u8], mark: &[u8]) -> Option<&'a [u8]> {
    let mut found: Option<&[u8]> = None;
    let mut from = 0;
    let width = mark.len();
    while let Some(at) = compiler[from..].windows(width).position(|w| w == mark) {
        let start = from + at + width;
        from = start;
        let Some(digest) = compiler.get(start..start + 64) else { continue };
        let hex = digest.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b));
        if !hex || digest.iter().all(|&b| b == b'0') {
            continue;
        }
        match found {
            Some(earlier) if earlier != digest => return None,
            _ => found = Some(digest),
        }
    }
    found
}

/// Each file under `relative`, a directory relative to `root`, as a path
/// relative to `root`; `relative` itself when it is a file.
fn walk(root: &Path, relative: &Path, files: &mut Vec<PathBuf>) {
    if root.join(relative).is_file() {
        files.push(relative.to_path_buf());
        return;
    }
    for entry in std::fs::read_dir(root.join(relative)).unwrap() {
        let path = relative.join(entry.unwrap().file_name());
        if root.join(&path).is_dir() {
            walk(root, &path, files);
        } else {
            files.push(path);
        }
    }
}

/// Whether `path` exists and changed less than `age` ago.
fn younger_than(path: &Path, age: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|elapsed| elapsed < age)
}

/// Whether `path` exists and was used less than `age` ago: changed, or
/// opened by `build`, which marks a use in the access time.
fn used_within(path: &Path, age: Duration) -> bool {
    std::fs::metadata(path)
        .ok()
        .and_then(|metadata| {
            let modified = metadata.modified().ok()?;
            Some(metadata.accessed().map_or(modified, |accessed| accessed.max(modified)))
        })
        .and_then(|used| used.elapsed().ok())
        .is_some_and(|elapsed| elapsed < age)
}

/// Deletes each build of `name` but `keep`, each failed build's report, and
/// each directory of a build that did not finish, that no test used for
/// `KEEP`, so that each edit to the sources does not leave a build behind
/// for good. The caller holds the lock, so no build is in progress.
fn remove_unused(directory: &Path, keep: &Path, name: &str) {
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        let file = entry.file_name().to_string_lossy().to_string();
        if path == keep || used_within(&path, KEEP) {
            continue;
        }
        if file.starts_with(&format!("{name}-")) || file.starts_with("failed-") {
            std::fs::remove_file(&path).ok();
        } else if file.starts_with("building-") {
            std::fs::remove_dir_all(&path).ok();
        }
    }
}
