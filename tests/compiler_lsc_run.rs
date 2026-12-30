//! `lsc run`:
//!
//! 1. The cache's settings: `LSC_RUN_CACHE=off`, a linked cache directory,
//!    a cache directory with a wider mode, a size limit, and no cache home
//!    under cargo.
//! 2. A cut or replaced entry is a miss; a SIGTERM or a SIGHUP to lsc
//!    reaches the program, and lsc then exits 1; `--opt-level` and
//!    `LSC_UNIT_CACHE` are refused with a message that says what to do;
//!    `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS` are ignored, with one
//!    warning line; and `--main-grants` lists `main`'s grants.
//! 3. Under `--os-sandbox`, neither a source edited during the
//!    build nor a wider-authority cached program widens the program's OS
//!    grants: it runs with the grants of the sources this run built from.
//!    Where the kernel has no Landlock, these skip with a line.
//! 4. A kept program runs under its own name, `<key>/<name>` in the cache,
//!    so its process is named after it rather than its key; so does a
//!    run with the cache off, and one with `--target node`.
//!
//! Its comparisons with `lsc run`, over tests/compiler_lsc_run's cases and
//! its script, went with the Rust lsc's sources.
//!
//! On x86_64 Linux only: lsc builds for it unless told otherwise, and on
//! macOS it builds no program that starts a process yet, lsc among them.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc.rs"]
mod shared_lsc;

#[path = "support/base64.rs"]
mod base64;
#[path = "support/sha256.rs"]
mod sha256;

#[path = "support/cache_seal.rs"]
mod cache_seal;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/owned.rs"]
mod owned;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

// The compiler children's tests' owned lsc and process helpers
// (tests/support/owned.rs).
use owned::{
    Owned, SIGCONT, SIGSTOP, child_handle, children_now, command_line, handle_pid, padded, signal_handle,
    state_of,
};
// The shared lsc's CPU limit (tests/support/lsc.rs).
use shared_lsc::cpu_limit;
use shared_lsc::cpu_limit::CheckedOutput;

/// The CPU time one run may take, its builds included: a miss of lsc
/// builds the program in one child, about 2 s, and checks it in a second
/// only where the build fails. It is
/// well over `cpu_limit::LOADED_SMT_FACTOR` times `QUIET_LARGEST`
/// (`the_limit_leaves_room_on_a_loaded_smt_host`), and still stops a run
/// that spins without end.
const LIMIT: Duration = Duration::from_secs(120);

/// The CPU time that the costliest run here took alone, with its cache
/// home empty as the test gives it: a miss of
/// `lsc run sandbox-hit-swapped/wide.lsc`, 3.3 s; every other run 3.2 s
/// or less. On a CI host (Intel Xeon Platinum 8375C, 32 cores, 64 threads) in a
/// 16-CPU scope at host loads of 0.3 to 1.3, Nov 12 2026, main da872373,
/// one test at a time with 2 CPU workers, as a CI test thread's share
/// gives (tests/support/pick_jobs.rs).
const QUIET_LARGEST: Duration = Duration::from_secs(4);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-run")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// This test process's own copy of the shared lsc. The run cache keys
/// lsc by its identity, modification time included, and each test
/// process that asks for the shared file touches it
/// (tests/support/shared_build.rs), so a test running beside this one
/// would make every build here a miss that is not kept.
fn lsc() -> &'static Path {
    static OWN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        // In the home made for this checkout, so the copy reads this
        // checkout's files wherever the target directory is.
        let copy = shared_lsc::homed_scratch("compiler-lsc-run-lsc").join("lsc-copy");
        std::fs::copy(shared_lsc::lsc(), &copy).unwrap();
        copy
    })
}

/// `bytes` as text, or, where they are not UTF-8, as a list of bytes.
fn text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => format!("(not UTF-8) {bytes:?}"),
    }
}

/// What a run printed and how it ended. Each stream's header gives its
/// length, and whether it is text: a stream that is not UTF-8 shows as a
/// list of bytes.
fn shown(output: &Output) -> String {
    let stream = |name: &str, bytes: &[u8]| match std::str::from_utf8(bytes) {
        Ok(text) => format!("--- {name}: {} bytes of text\n{text}", text.len()),
        Err(_) => format!("--- {name}: {} bytes, not UTF-8\n{bytes:?}\n", bytes.len()),
    };
    format!(
        "status {:?}\n{}{}",
        output.status.code(),
        stream("stdout", &output.stdout),
        stream("stderr", &output.stderr)
    )
}

/// The environment lsc runs in: `home` as the cache home, the cache log
/// on, the diagnostics log and the node-gap warnings off, and none of the
/// cache's other settings (`LSC_RUN_CACHE`, `LSC_RUN_CACHE_MAX_BYTES`,
/// `LSC_RUN_SCRIPT`). lsc warns of `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS`, which a
/// developer's shell may still set, and refuses `LSC_UNIT_CACHE`.
fn environment(command: &mut Command, home: &Path) {
    command
        .current_dir(root())
        .env("XDG_CACHE_HOME", home)
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_NODE_GAPS", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_CLANG_JOBS")
        .env_remove("LSC_CLANG_WAIT_SECS")
        .env_remove("LSC_UNIT_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_READ")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_BUILD_CACHE_READ")
        .env_remove("LSC_RUN_SCRIPT")
        .env_remove("LSC_REACHED_ONLY");
}

/// `compiler run <words>` from the repository's root with `input` on
/// standard input, `home` as the cache home, and `extra` set.
fn run(compiler: &Path, words: &[&str], home: &Path, input: &Path, extra: &[(&str, &str)]) -> Output {
    let mut command = Command::new(compiler);
    command.arg("run").args(words).stdin(std::fs::File::open(input).unwrap());
    environment(&mut command, home);
    for (name, value) in extra {
        command.env(name, value);
    }
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("run {}: {error}", words.join(" ")))
}

/// A file of standard input for the runs.
fn input(dir: &Path) -> PathBuf {
    let path = dir.join("stdin");
    std::fs::write(&path, "from stdin\n").unwrap();
    path
}

/// The run cache under the cache home `home`.
fn run_dir(home: &Path) -> PathBuf {
    home.join("lsc").join("run")
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

/// The kept programs of the cache under `home`: each file in a folder
/// named by a 64-digit key, `<key>/<name>` (compiler/lsc/run.lsc,
/// `runEntryPath`).
fn entries(home: &Path) -> Vec<PathBuf> {
    let Ok(listed) = std::fs::read_dir(run_dir(home)) else { return Vec::new() };
    let mut found: Vec<PathBuf> = Vec::new();
    for entry in listed {
        let folder = entry.unwrap().path();
        if folder.file_name().unwrap().len() != 64 || !folder.is_dir() {
            continue;
        }
        found.extend(std::fs::read_dir(&folder).unwrap().map(|program| program.unwrap().path()));
    }
    found.sort();
    found
}

/// The key folders of the cache under `home`, empty ones too, so a check
/// can see that an evicted entry's folder went whole.
fn key_folders(home: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(run_dir(home))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().unwrap().len() == 64 && path.is_dir())
        .collect()
}

/// The meta file of the kept program `program` (`entries`):
/// `<key>.<name>.meta`, beside its key's folder.
fn meta_of(program: &Path) -> PathBuf {
    let mut meta = program.parent().unwrap().as_os_str().to_owned();
    meta.push(".");
    meta.push(program.file_name().unwrap());
    meta.push(".meta");
    PathBuf::from(meta)
}

const HELLO: [&str; 2] = ["--dev", "tests/compiler_lsc_run/two"];

#[test]
fn the_caches_settings_take_effect() {
    let dir = scratch("settings");
    let stdin = input(&dir);
    // Each step runs lsc in a cache home of its own, and gives what it
    // printed.
    let each = |name: &str, step: &dyn Fn(&Path, &Path) -> Output| {
        shown(&step(lsc(), &dir.join(format!("{name}-lsc"))))
    };
    // Off.
    let off = each("off", &|compiler, home| run(compiler, &HELLO, home, &stdin, &[("LSC_RUN_CACHE", "off")]));
    assert!(off.contains("lsc run: cache off"), "{off}");
    assert!(!run_dir(&dir.join("off-lsc")).exists());
    // A linked cache directory is not used, and nothing is written through
    // the link.
    let linked = each("linked", &|compiler, home| {
        let elsewhere = home.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::create_dir_all(run_dir(home).parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&elsewhere, run_dir(home)).unwrap();
        run(compiler, &HELLO, home, &stdin, &[])
    });
    assert!(linked.contains("lsc run: building without the cache: "), "{linked}");
    assert!(std::fs::read_dir(dir.join("linked-lsc").join("elsewhere")).unwrap().next().is_none());
    // The cache and its entries are private, and a wider mode is made
    // private again on the next run, a hit.
    each("private", &|compiler, home| {
        let first = run(compiler, &HELLO, home, &stdin, &[]);
        assert_eq!(mode(&run_dir(home)), 0o700);
        assert_eq!(mode(run_dir(home).parent().unwrap()), 0o700);
        let [program] = &entries(home)[..] else { panic!("one entry") };
        assert_eq!(mode(program), 0o700);
        assert_eq!(mode(program.parent().unwrap()), 0o700);
        std::fs::set_permissions(run_dir(home), std::fs::Permissions::from_mode(0o755)).unwrap();
        let second = run(compiler, &HELLO, home, &stdin, &[]);
        assert_eq!(mode(&run_dir(home)), 0o700);
        Output {
            status: second.status,
            stdout: [first.stdout, second.stdout].concat(),
            stderr: [first.stderr, second.stderr].concat(),
        }
    });
    // A limit of 1 byte keeps only the newest entry.
    each("limit", &|compiler, home| {
        let first = run(compiler, &HELLO, home, &stdin, &[]);
        let before = entries(home);
        let words = ["--dev", "tests/compiler_lsc_run/echo.lsc", "a"];
        let second = run(compiler, &words, home, &stdin, &[("LSC_RUN_CACHE_MAX_BYTES", "1")]);
        let kept = entries(home);
        assert_eq!(kept.len(), 1);
        assert_ne!(kept, before);
        assert_eq!(key_folders(home).len(), 1, "an evicted entry's folder goes whole");
        Output {
            status: second.status,
            stdout: [first.stdout, second.stdout].concat(),
            stderr: [first.stderr, second.stderr].concat(),
        }
    });
    // Under cargo, which sets CARGO_PKG_NAME=lsc, no XDG_CACHE_HOME means
    // no cache, whatever HOME is.
    assert_eq!(std::env::var("CARGO_PKG_NAME").as_deref(), Ok("lsc"));
    each("cargo", &|compiler, home| {
        std::fs::create_dir_all(home).unwrap();
        let mut command = Command::new(compiler);
        command.arg("run").args(HELLO).stdin(Stdio::null());
        environment(&mut command, home);
        command.env_remove("XDG_CACHE_HOME").env("HOME", home).env("CARGO_PKG_NAME", "lsc");
        let output = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(!home.join(".cache").exists());
        output
    });
}

#[test]
fn a_cut_or_replaced_entry_is_a_miss() {
    let dir = scratch("corrupt");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let hello = |want: &str| {
        let output = run(lsc(), &HELLO, &home, &stdin, &[]);
        assert_eq!(text(&output.stdout), "one and two\n", "{}", text(&output.stderr));
        assert_eq!(text(&output.stderr), format!("lsc run: {want}\n"));
    };
    hello("cache miss");
    hello("cache hit");
    let [program] = &entries(&home)[..] else { panic!("one entry") };
    let length = std::fs::metadata(program).unwrap().len();
    // A program cut short. The hit has just run it, and on Linux 6.17 and
    // later its binary can still be denied for writing then, so the
    // cut half goes to a new file, with the program's mode, renamed over
    // it. The cache compares the program's whole identity, its size, inode
    // and modification time, as one line (compiler/lsc/cache.lsc,
    // `programIdentity`), so the cut is a miss, here with a new inode as well
    // as a new size and time; this step can't say which made it. The next
    // step keeps the size and changes the inode, and the same-inode cut is
    // tests/compiler_lsc_build_cache.rs's (`a_damaged_entry_is_a_miss`).
    let half = std::fs::read(program).unwrap()[..(length / 2) as usize].to_vec();
    let cut = program.with_extension("cut");
    std::fs::write(&cut, &half).unwrap();
    std::fs::set_permissions(&cut, std::fs::metadata(program).unwrap().permissions()).unwrap();
    std::fs::rename(&cut, program).unwrap();
    assert_eq!(std::fs::metadata(program).unwrap().len(), length / 2);
    hello("cache miss");
    assert_eq!(std::fs::metadata(program).unwrap().len(), length);
    // A program replaced by a copy of itself: a new inode.
    let copy = program.with_extension("copy");
    std::fs::copy(program, &copy).unwrap();
    std::fs::rename(&copy, program).unwrap();
    hello("cache miss");
    hello("cache hit");
    // A program with no `.meta` file, and a `.meta` file cut short.
    let meta = meta_of(program);
    std::fs::remove_file(&meta).unwrap();
    hello("cache miss");
    std::fs::write(&meta, "lsc2-run-cache 2\n").unwrap();
    hello("cache miss");
    // The Rust lsc's `.meta` file names its program by sha256: lsc2 does
    // not take it for its own.
    std::fs::write(&meta, format!("lsc-run-cache 1\n{}\n", "0".repeat(64))).unwrap();
    hello("cache miss");
    hello("cache hit");
}

/// A program that prints its own `/proc/self/comm`: the name the kernel
/// gave it at its exec, from its executable's file.
const COMM: &str = "fn main[fs.read, log]() -> null | IoError:\n  comm <= fs.readTextStrict(\"/proc/self/comm\")\n  log(comm!.trim())\n  null\n";

/// `lsc run <words>` from the folder `cwd`, with `home` as the cache home
/// and `input` on standard input.
fn run_in(cwd: &Path, words: &[&str], home: &Path, input: &Path) -> Output {
    let mut command = Command::new(lsc());
    command.arg("run").args(words).stdin(std::fs::File::open(input).unwrap());
    environment(&mut command, home);
    command.current_dir(cwd);
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("run {}: {error}", words.join(" ")))
}

/// A kept program's warnings from a run of another spelling or working
/// folder are moved to this run's folder, not checked again
/// (compiler/lsc/run.lsc, `runWarningsMoved`): the key is path-free, so
/// the sets differ only in how each run wrote the program's folder. Each
/// run prints the warnings a fresh build from its own folder prints, byte
/// for byte, and logs the move. Harm: a hit from another folder re-checked
/// the program (18 to 28 s for the CI service's langcheck), so a test's `lsc run`
/// of a tool could time out while it did.
#[test]
fn a_hit_from_another_folder_moves_the_kept_warnings() {
    let dir = scratch("moved-warnings");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let at = dir.join("loc");
    let other = dir.join("other");
    std::fs::create_dir_all(at.join("m")).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    // A warning on the root file (`read_value`) and one on a module.
    std::fs::write(
        at.join("main.lsc"),
        "import m\n\nfn read_value() -> int: 7\n\nfn main[log]():\n  log(m.there())\n  log(read_value())\n",
    )
    .unwrap();
    std::fs::write(
        at.join("m/m.lsc"),
        "pub struct S:\n  someField: int\n\npub fn there() -> str:\n  \"there\"\n",
    )
    .unwrap();
    let abs = at.join("main.lsc");
    let abs = abs.to_str().unwrap();
    let warnings = |out: &Output| -> Vec<String> {
        text(&out.stderr).lines().filter(|l| l.contains("warning:")).map(String::from).collect()
    };
    // What a fresh build prints for each (folder, spelling), in a cache of its own.
    let fresh = |cwd: &Path, path: &str, tag: &str| -> Vec<String> {
        let ran = run_in(cwd, &[path], &dir.join(format!("fresh-{tag}")), &stdin);
        assert!(ran.status.success(), "fresh {path}: {}", shown(&ran));
        let got = warnings(&ran);
        assert_eq!(got.len(), 2, "fresh {path}: {}", shown(&ran));
        got
    };
    let first = run_in(&dir, &["loc/main.lsc"], &home, &stdin);
    assert!(first.status.success(), "{}", shown(&first));
    assert!(text(&first.stderr).contains("lsc run: cache miss\n"), "{}", shown(&first));
    assert_eq!(warnings(&first), fresh(&dir, "loc/main.lsc", "a"));
    // The working folder, the absolute path and a `../` spelling move the
    // kept set. `./main.lsc` names the root file with its `./` and the
    // module without it, so it checks again, as before.
    for (cwd, path, tag, moved) in [
        (&at, "main.lsc", "b", true),
        (&dir, abs, "c", true),
        (&other, "../loc/main.lsc", "d", true),
        (&at, "./main.lsc", "e", false),
    ] {
        let ran = run_in(cwd, &[path], &home, &stdin);
        assert!(ran.status.success(), "{path}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "there\n7\n", "{path}: {}", shown(&ran));
        let said = text(&ran.stderr);
        assert!(said.starts_with("lsc run: cache hit\n"), "{path}: {}", shown(&ran));
        assert_eq!(
            said.contains("warnings: a kept set moved to this run's folder"),
            moved,
            "{path}: {}",
            shown(&ran)
        );
        assert_eq!(warnings(&ran), fresh(cwd, path, tag), "{path}");
    }
    // The moved set is kept: the same words again take it as it is.
    let again = run_in(&at, &["main.lsc"], &home, &stdin);
    assert!(text(&again.stderr).contains("lsc run: cache hit\n"), "{}", shown(&again));
    assert!(!text(&again.stderr).contains("warnings: a kept set moved"), "{}", shown(&again));
}

/// A program `lsc run` keeps runs under its own name, not its key's 64
/// digits, so `ps`, `top` and Activity Monitor name it, not just
/// `lsc` (Nov 11): the cache keeps it as `<key>/<name>`
/// (compiler/lsc/run.lsc, `runName`, `runEntryPath`). `x.lsc` runs as
/// `x`, `x/main.lsc` as `x`, each character of a name outside A-Z, a-z,
/// 0-9, `.`, `_` and `-` becomes `_`, and Linux keeps the name's first 15
/// bytes. The program prints its own `/proc/self/comm`, the name the
/// kernel gave the child of lsc at its exec, on a miss and on a hit.
#[test]
fn a_kept_program_runs_under_its_own_name() {
    let dir = scratch("named");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let program = COMM;
    let cases = [
        ("review.lsc", "review", "review"),
        ("run-host/main.lsc", "run-host", "run-host"),
        ("odd name+x.lsc", "odd_name_x", "odd_name_x"),
        ("a-rather-long-tool-name.lsc", "a-rather-long-tool-name", "a-rather-long-t"),
        // Non-ASCII: each character, not each byte, becomes one `_`.
        ("café.lsc", "caf_", "caf_"),
        ("日本語.lsc", "___", "___"),
    ];
    for (source, kept, comm) in cases {
        let path = dir.join("src").join(source);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, program).unwrap();
        let path = path.to_str().unwrap();
        for logged in ["cache miss", "cache hit"] {
            let ran = run(lsc(), &[path], &home, &stdin, &[]);
            assert!(ran.status.success(), "{source}, {logged}: {}", shown(&ran));
            assert_eq!(text(&ran.stdout), format!("{comm}\n"), "{source}, {logged}: {}", shown(&ran));
            assert!(text(&ran.stderr).contains(&format!("lsc run: {logged}\n")), "{source}: {}", shown(&ran));
        }
        assert!(
            entries(&home).iter().any(|program| program.file_name().unwrap() == kept),
            "{source}: {:?}",
            entries(&home)
        );
    }
    let mut names: Vec<String> = entries(&home)
        .iter()
        .map(|program| program.file_name().unwrap().to_str().unwrap().to_string())
        .collect();
    names.sort();
    let mut expected: Vec<&str> = cases.iter().map(|(_, kept, _)| *kept).collect();
    expected.sort();
    assert_eq!(names, expected);
}

/// A program that prints its own `/proc/self/comm`, then its own
/// `/proc/self/cmdline`, whose first word is the process's argv[0]: the
/// name `ps` and `top` show, then the words `ps -o args` shows.
const COMM_AND_ARGS: &str = "fn main[fs.read, log]() -> null | IoError:\n  comm <= fs.readTextStrict(\"/proc/self/comm\")\n  log(comm!.trim())\n  words <= fs.readTextStrict(\"/proc/self/cmdline\")\n  log(words!)\n  null\n";

/// Whether this run is on CI: `CI` or our CI's `LSC_CI_HOME` is set and
/// non-empty, matching `testing.onCi()` (`lib/testing/ci.lsc`).
fn on_ci() -> bool {
    ci::on_ci()
}

/// Whether `node` runs here. On CI (`on_ci`) the node runs must run: a
/// missing `node` fails rather than skips.
fn node_available() -> bool {
    ci::node_available()
}

/// The name in `/proc/self/comm` and the last part of argv[0], from what a
/// `COMM_AND_ARGS` run printed.
fn comm_and_argv0(ran: &Output) -> (String, String) {
    let printed = text(&ran.stdout);
    let (comm, words) = printed.split_once('\n').unwrap_or_else(|| panic!("two lines: {}", shown(ran)));
    let argv0 = words.split('\0').next().unwrap_or("");
    let last = argv0.rsplit('/').next().unwrap_or("");
    (comm.to_string(), last.to_string())
}

/// The two runs that keep no program in the run cache name the process
/// after the program too, so that Activity Monitor shows something more
/// specific than `lsc` for a program that lsc runs. With
/// `LSC_RUN_CACHE=off`, the program runs from `<scratch>/named/<name>`,
/// not `<scratch>/program` (compiler/lsc/run.lsc, `namedScratchProgram`);
/// with `--target node`, node sets `process.title` to the name before the
/// module loads (`nodeTitleWords`), which Linux shows as the process's
/// comm and argv[0] (on macOS, whether Activity Monitor shows it is not
/// yet checked). Each prints its own comm and argv[0]. The node half
/// skips with a line where `node` is not on PATH, and fails then on CI
/// (`node_available`).
#[test]
fn a_program_the_cache_keeps_no_copy_of_runs_under_its_own_name() {
    let node = node_available();
    if !node {
        eprintln!("skipping the --target node half: `node` does not run here");
    }
    let dir = scratch("named-unkept");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let cases = [
        ("review.lsc", "review"),
        ("run-host/main.lsc", "run-host"),
        ("odd name+x.lsc", "odd_name_x"),
        ("a-rather-long-tool-name.lsc", "a-rather-long-tool-name"),
    ];
    for (source, name) in cases {
        let path = dir.join("src").join(source);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, COMM_AND_ARGS).unwrap();
        let path = path.to_str().unwrap();
        // Linux keeps a comm of 15 bytes.
        let comm: String = name.chars().take(15).collect();
        let off = run(lsc(), &[path], &home, &stdin, &[("LSC_RUN_CACHE", "off")]);
        assert!(off.status.success(), "{source}, cache off: {}", shown(&off));
        assert_eq!(
            comm_and_argv0(&off),
            (comm.clone(), name.to_string()),
            "{source}, cache off: {}",
            shown(&off)
        );
        if !node {
            continue;
        }
        let ran = run(lsc(), &["--target", "node", path], &home, &stdin, &[]);
        assert!(ran.status.success(), "{source}, node: {}", shown(&ran));
        assert_eq!(comm_and_argv0(&ran), (comm, name.to_string()), "{source}, node: {}", shown(&ran));
    }
}

/// Where the path as written names nothing, as `main.lsc` run from its own
/// folder, the program takes its real path's name, the folder's. Two
/// copies of one `main.lsc` in folders of different names key the same
/// (the key holds each file's name from the program's folder, and this
/// program names no `callerLocation` and is no test build), so they share one kept
/// program, which runs under the name the first run gave it (run.lsc,
/// `runCacheHit`). A program that an older layout kept as `<key>`, a file,
/// gives way to `<key>/<name>` (`runEntryFolder`).
#[test]
fn a_kept_program_takes_its_folders_name_and_shares_its_key() {
    let dir = scratch("named-folders");
    let stdin = input(&dir);
    let home = dir.join("cache");
    for folder in ["one", "two"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join("main.lsc"), COMM).unwrap();
    }
    let said = |folder: &str, logged: &str, comm: &str| {
        let ran = run_in(&dir.join(folder), &["main.lsc"], &home, &stdin);
        assert!(ran.status.success(), "{folder}, {logged}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), format!("{comm}\n"), "{folder}, {logged}: {}", shown(&ran));
        assert_eq!(text(&ran.stderr), format!("lsc run: {logged}\n"), "{folder}: {}", shown(&ran));
    };
    said("one", "cache miss", "one");
    said("two", "cache hit", "one");
    let [program] = &entries(&home)[..] else { panic!("one entry: {:?}", entries(&home)) };
    assert_eq!(program.file_name().unwrap(), "one");
    // The older layout's file in the key folder's place, beside its meta
    // file: a miss, which keeps its build as `<key>/two`, then a hit.
    let folder = program.parent().unwrap().to_path_buf();
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, "an older lsc's program").unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    said("two", "cache miss", "two");
    said("two", "cache hit", "two");
    let [program] = &entries(&home)[..] else { panic!("one entry: {:?}", entries(&home)) };
    assert_eq!(program, &folder.join("two"));
}

unsafe extern "C" {
    safe fn kill(pid: i32, signum: i32) -> i32;
    #[link_name = "signal"]
    safe fn signal_default(signum: i32, handler: usize) -> usize;
    fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
}

/// `struct rlimit`, as tests/cpu_limit/mod.rs declares it. That module is
/// in this crate too (tests/support/lsc.rs loads it), and its `setrlimit`
/// must have this one's signature: two for one C function fail clippy's
/// `clashing_extern_declarations`, as a first CI run did. It isn't
/// shared from there: the module sits three private modules down
/// (`shared_lsc::build::shared_build::cpu_limit`), and a helper of its
/// own would be dead code in every other crate that loads it.
#[repr(C)]
struct Rlimit {
    current: u64,
    max: u64,
}

/// The pids of the children of `parent`.
fn children(parent: u32) -> Vec<i32> {
    let output = Command::new("pgrep").arg("-P").arg(parent.to_string()).output().unwrap();
    text(&output.stdout).lines().filter_map(|line| line.trim().parse().ok()).collect()
}

/// `children`, for cleanup: none where `pgrep` can't run, rather than a
/// panic, which in a `Drop` during a test's own panic would abort the run.
fn children_quietly(parent: u32) -> Vec<i32> {
    match Command::new("pgrep").arg("-P").arg(parent.to_string()).output() {
        Ok(output) => text(&output.stdout).lines().filter_map(|line| line.trim().parse().ok()).collect(),
        Err(_) => Vec::new(),
    }
}

#[test]
fn a_sigterm_to_lsc_reaches_the_program() {
    a_signal_to_lsc_reaches_the_program("sigterm", 15);
}

/// lsc forwards a SIGHUP with `proc.sendSignal(p, "hup")`, which
/// sends it only while the runtime has not reaped the program, never
/// through `/bin/kill <pid>` after a check (tests/proc_send_signal.rs has
/// the race itself).
#[test]
fn a_sighup_to_lsc_reaches_the_program() {
    a_signal_to_lsc_reaches_the_program("sighup", 1);
}

/// `signal`, sent to lsc2 alone while it runs a program that sleeps,
/// reaches the program, which it ends; lsc2 then exits 1, as lsc does.
fn a_signal_to_lsc_reaches_the_program(name: &str, signal: i32) {
    let mut asleep = asleep(name, signal);
    assert_eq!(kill(asleep.lsc.id() as i32, signal), 0);
    let status = asleep.ended(&format!("{name}: lsc still runs 10 s after signal {signal}"));
    assert!(!signal_handle(asleep.program(), 0), "{name}: the program {} outlived lsc", asleep.child);
    // A program that a signal ends makes `lsc2 run` exit 1, as lsc does.
    use std::os::unix::process::ExitStatusExt;
    assert_eq!((status.code(), status.signal()), (Some(1), None), "{name}");
    assert_eq!(asleep.stderr(), "lsc run: cache hit\n", "{name}");
}

/// A report of Nov 13 2026: a program that a signal ended, such as a
/// SIGSEGV, made `lsc run` exit 1 with nothing said, so a crash read as a
/// test that failed quietly. lsc still exits 1 for it,
/// and now names the signal on
/// its standard error (run.lsc, `signalLine`), but not for a stop that was
/// asked for: SIGKILL, the runtime's own stop, which says why itself (as a
/// deadlock does, tests/golden_node.rs), and SIGTERM, here sent to the
/// program, not to lsc.
#[test]
fn a_program_that_a_signal_ends_has_its_signal_named() {
    let segv =
        "lsc run: the program ended with status 139: signal 11 (SIGSEGV), unless it exited with 139 itself\n";
    for (name, signal, said) in [("sigsegv", 11, segv), ("sigkill", 9, ""), ("sigterm-program", 15, "")] {
        assert_eq!(a_signal_to_the_program(name, signal), format!("lsc run: cache hit\n{said}"), "{name}");
    }
}

/// The lines `lsc run` wrote to standard error that say how the program
/// ended (`signalLine`), without the cache's log lines.
fn ending_lines(output: &Output) -> String {
    text(&output.stderr)
        .lines()
        .filter(|line| line.starts_with("lsc run: the program ended"))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The statuses at the edges of the range `lsc run` reads
/// as a signal's, 129 to 192 (run.lsc, `programStatus`), from a program
/// that exits with them itself, natively and on node. `p.wait()` can't yet
/// tell a signal from an exit with the same status, so 129 and 192
/// exit 1, as a signal does, and 192, signal 64's, has its line; 129,
/// SIGHUP's, a stop that was asked for, has none. 128 and 193 are no
/// signal's and pass through. Once `p.wait()` can tell a signal from such an exit, `programStatus` reads the
/// signal, and 129 and 192 here should pass through too.
#[test]
fn a_status_at_the_edge_of_the_signal_range_is_read_as_its_side() {
    let node = node_available();
    if !node {
        eprintln!("skipping the --target node half: `node` does not run here");
    }
    let dir = scratch("status-edges");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let line_192 =
        "lsc run: the program ended with status 192: signal 64, unless it exited with 192 itself\n";
    for (status, code, said) in [(128, 128, ""), (129, 1, ""), (192, 1, line_192), (193, 193, "")] {
        let path = dir.join(format!("exits{status}.lsc"));
        std::fs::write(&path, format!("fn main() -> int in 0..255:\n  {status}\n")).unwrap();
        let path = path.to_str().unwrap();
        let native = run(lsc(), &[path], &home, &stdin, &[]);
        assert_eq!(
            (native.status.code(), ending_lines(&native)),
            (Some(code), said.to_string()),
            "{status}, native: {}",
            shown(&native)
        );
        if !node {
            continue;
        }
        let on_node = run(lsc(), &["--target", "node", path], &home, &stdin, &[]);
        assert_eq!(
            (on_node.status.code(), ending_lines(&on_node)),
            (Some(code), said.to_string()),
            "{status}, node: {}",
            shown(&on_node)
        );
    }
}

/// A `node` whose version probe a signal of its own ends
/// (here a stand-in that sends itself SIGSEGV) is a failed probe: `lsc
/// run --target node` says so and exits 1, as the Rust lsc's `check_node`
/// did, rather than passing the probe's 139 on as if lsc had been
/// stopped (run.lsc, `checkNode`).
#[test]
fn a_node_probe_that_a_signal_ends_is_a_failed_probe() {
    let dir = scratch("node-probe-signal");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("node"), "#!/bin/sh\nkill -SEGV $$\n").unwrap();
    std::fs::set_permissions(bin.join("node"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.join("hello.lsc");
    std::fs::write(&path, "fn main[log]():\n  log(\"hello\")\n").unwrap();
    let searched = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let ran =
        run(lsc(), &["--target", "node", path.to_str().unwrap()], &home, &stdin, &[("PATH", &searched)]);
    assert_eq!(ran.status.code(), Some(1), "{}", shown(&ran));
    assert!(
        text(&ran.stderr).contains("`node` ended with status 139 before it said its version"),
        "{}",
        shown(&ran)
    );
    assert_eq!(text(&ran.stdout), "", "{}", shown(&ran));
}

/// `signal`, sent to the program alone while `lsc run` runs it asleep:
/// lsc's standard error, once lsc exits 1.
fn a_signal_to_the_program(name: &str, signal: i32) -> String {
    let mut asleep = asleep(name, signal);
    assert!(signal_handle(asleep.program(), signal), "{name}: the program ended before its signal");
    let status = asleep.ended(&format!("{name}: lsc still runs 10 s after the program's signal"));
    use std::os::unix::process::ExitStatusExt;
    assert_eq!((status.code(), status.signal()), (Some(1), None), "{name}");
    asleep.stderr()
}

/// `lsc run` running a program that has said `sleeping` and sleeps 30 s,
/// with `signal` at its default in lsc and core dumps off: started by
/// `asleep`. The signal tests send a signal once the program has said
/// `sleeping`, so it runs its own code and not lsc's between fork and
/// exec; a fixed wait after it starts could come too soon on a loaded
/// host.
struct Asleep {
    lsc: std::process::Child,
    /// The program's pid, and a handle on it (`child_handle`), once
    /// `asleep` has found that lsc's one child is the program.
    child: i32,
    program: Option<std::os::fd::OwnedFd>,
    /// The thread that reads the program's first line.
    reader: Option<std::thread::JoinHandle<()>>,
    /// Whether `ended` has failed the test at lsc's fault signal, so the
    /// drop does not fail it again.
    reported: bool,
}

impl Asleep {
    /// The handle on the program, which `asleep` returns only with one.
    fn program(&self) -> &std::os::fd::OwnedFd {
        self.program.as_ref().unwrap()
    }

    /// lsc's exit status, once it exits; the test fails, saying `what`,
    /// if it still runs 10 s from now, and with `cpu_limit::FAULT_MARKER`'s
    /// line and lsc's standard error if a fault signal killed lsc, as
    /// `cpu_limit::run` and `Owned` fail every other lsc run the suite
    /// reaps (`cpu_limit::check_fault`). Before
    /// it reads that standard error it kills the program, which lsc
    /// started with its own standard streams and which would otherwise
    /// hold the pipe open for the rest of its 30 s sleep.
    fn ended(&mut self, what: &str) -> std::process::ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.lsc.try_wait().unwrap() {
                if let Some(line) = cpu_limit::fault_line(lsc().as_os_str(), &status) {
                    if let Some(program) = &self.program {
                        signal_handle(program, 9);
                    }
                    self.reported = true;
                    panic!("{line}\n--- stderr\n{}", self.stderr());
                }
                return status;
            }
            assert!(start.elapsed().as_secs() < 10, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// lsc's standard error, to its end, as text with any bytes that are
    /// not UTF-8 replaced, and a failed read named, so a crash's report
    /// never itself panics first.
    fn stderr(&mut self) -> String {
        let mut stderr = Vec::new();
        let read = match self.lsc.stderr.take() {
            Some(mut pipe) => std::io::Read::read_to_end(&mut pipe, &mut stderr).err(),
            None => None,
        };
        let mut text = String::from_utf8_lossy(&stderr).into_owned();
        if let Some(error) = read {
            text.push_str(&format!("\n(reading lsc's standard error failed: {error})"));
        }
        text
    }
}

/// However the test ends, from lsc's start on, the program and lsc get
/// SIGKILL and lsc is reaped, so a failure leaves neither asleep for the
/// rest of its 30 s.
/// - The program gets it through its handle, which reaches that process
///   alone, even after its end. Before `asleep` has one, and only while
///   lsc is not yet reaped, each child of lsc gets it through a handle
///   that `child_handle` found to be lsc's child's; any other pid gets
///   nothing.
/// - std's `kill` of a child it has reaped sends nothing (it keeps the
///   status). A `kill` that fails is let be: there's nothing more to do.
/// - Each wait is bounded, so cleanup never hangs a test: lsc is reaped
///   if it ends within 10 s, and the reader is joined if it ends within
///   5 s. It ends once nothing holds the program's standard output.
impl Drop for Asleep {
    fn drop(&mut self) {
        match &self.program {
            Some(program) => {
                signal_handle(program, 9);
            }
            // Only while lsc is not yet reaped: once it is, its pid may
            // name another process, whose children are not ours.
            None if matches!(self.lsc.try_wait(), Ok(None)) => {
                let parent = self.lsc.id();
                for child in children_quietly(parent) {
                    if let Some(handle) = child_handle(parent, child) {
                        signal_handle(&handle, 9);
                    }
                }
            }
            None => {}
        }
        let _ = self.lsc.kill();
        let start = Instant::now();
        while let Ok(None) = self.lsc.try_wait() {
            if start.elapsed() >= Duration::from_secs(10) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if let Some(reader) = self.reader.take() {
            let start = Instant::now();
            while !reader.is_finished() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(20));
            }
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
        // A crash is never a flake, on this path too: a fault signal that
        // killed lsc before the kill above (before the program said
        // `sleeping`, say, where `asleep`'s assertion unwinds through here)
        // fails the test, or, while a panic already unwinds, is printed
        // with `cpu_limit::FAULT_MARKER`, as `Owned`'s drop does.
        if !self.reported
            && let Ok(Some(status)) = self.lsc.try_wait()
            && let Some(line) = cpu_limit::fault_line(lsc().as_os_str(), &status)
        {
            if std::thread::panicking() {
                eprintln!("{line}");
            } else {
                panic!("{line}");
            }
        }
    }
}

/// A program that says `sleeping` and sleeps 30 s, unless it is given an
/// argument, as the warming build in `asleep_running` gives it.
const SLEEPS: &str = "fn main[args, clock, log]():\n  if args.list().length() == 0:\n    print(\"sleeping\")\n    <= clock.sleepMs(30000)\n";

/// Starts `lsc run` on `SLEEPS` in scratch folder `name`, and returns once
/// the program has said `sleeping` and is lsc's one child (`asleep_running`).
fn asleep(name: &str, signal: i32) -> Asleep {
    asleep_running(name, signal, SLEEPS)
}

/// A start that goes wrong leaves nothing asleep. The program says `awake` and its pid where `asleep_running`
/// waits for `sleeping`, so the start fails, and `Asleep`'s `Drop` must
/// stop the program, which would otherwise sleep 30 s.
#[test]
fn a_start_that_fails_leaves_nothing_asleep() {
    let awake = "fn main[args, clock, log, proc]():\n  if args.list().length() == 0:\n    print(\"awake \" + proc.selfPid().text())\n    <= clock.sleepMs(30000)\n";
    let failed = std::panic::catch_unwind(|| asleep_running("failed-start", 15, awake));
    let Err(payload) = failed else { panic!("a program that says `awake` started as if asleep") };
    let said = payload.downcast_ref::<String>().cloned().unwrap_or_default();
    let pid: i32 = said
        .split("awake ")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|digits| digits.parse().ok())
        .unwrap_or_else(|| panic!("no pid in the failure: {said:?}"));
    // Once lsc is gone, whoever adopted the program reaps it, so its
    // /proc entry goes, or for a moment shows it ended (Z).
    let start = Instant::now();
    let state = loop {
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|stat| {
            stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().next().map(String::from))
        });
        match state.as_deref() {
            None | Some("Z") | Some("X") => break state,
            Some(_) if start.elapsed() >= Duration::from_secs(5) => break state,
            Some(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    assert!(matches!(state.as_deref(), None | Some("Z") | Some("X")), "the program {pid} is still {state:?}");
}

/// Starts `lsc run` on the program `code`, which must say `sleeping`
/// first, in scratch folder `name`, and returns once it has said it and is
/// lsc's one child. Otherwise the test fails, and `Asleep`'s `Drop`, in
/// place from lsc's start, stops lsc and its children.
fn asleep_running(name: &str, signal: i32, code: &str) -> Asleep {
    let dir = scratch(name);
    let stdin = input(&dir);
    let home = dir.join("cache");
    // lsc runs from the repository's root, so it finds runtime/ there.
    let source = dir.join("sleep.lsc");
    std::fs::write(&source, code).unwrap();
    let path = source.to_string_lossy().to_string();
    let warm = run(lsc(), &["--dev", &path, "quick"], &home, &stdin, &[]);
    assert!(warm.status.success(), "{}", text(&warm.stderr));
    let mut command = Command::new(lsc());
    command.args(["run", "--dev", &path]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    environment(&mut command, &home);
    // lsc keeps a signal it started with ignored, as under `nohup`, and
    // takes no event for it, so it starts with `signal` at its default.
    // RLIMIT_CORE (4) of 0, which the program inherits, or no start, so a
    // SIGSEGV leaves no core file in the repository. A core_pattern that
    // pipes to a handler (`|...`) still starts the handler, which learns
    // this limit only through `%c`, where the pattern asks for it.
    // SAFETY: only signal(2) and setrlimit(2) run between fork and exec.
    // signal(2) is async-signal-safe; POSIX's list does not name
    // setrlimit(2), but on Linux it is one system call whose libc wrapper
    // takes no lock and allocates nothing, so it is safe there too.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut command, move || {
            signal_default(signal, 0);
            if setrlimit(4, &Rlimit { current: 0, max: 0 }) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut asleep =
        Asleep { lsc: command.spawn().unwrap(), child: 0, program: None, reader: None, reported: false };
    // The program's first line, read on a thread so a program that never
    // says it fails the test in 60 s rather than hanging it.
    let stdout = asleep.lsc.stdout.take().unwrap();
    let (said, heard) = std::sync::mpsc::channel();
    asleep.reader = Some(std::thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::BufRead::read_line(&mut std::io::BufReader::new(stdout), &mut line);
        let _ = said.send(line);
    }));
    let line = heard.recv_timeout(Duration::from_secs(60)).unwrap_or_default();
    assert_eq!(line, "sleeping\n", "{name}: the program never said it was sleeping");
    let parent = asleep.lsc.id();
    let found = children(parent);
    let [child] = found[..] else { panic!("{name}: lsc's children: {found:?}") };
    let Some(program) = child_handle(parent, child) else {
        panic!("{name}: {child}, which `pgrep -P` gave, is no longer lsc's child")
    };
    asleep.child = child;
    asleep.program = Some(program);
    assert_eq!(children(parent), [child], "{name}: lsc's children changed");
    asleep
}

/// The warning `lsc run` and `lsc test` print where `LSC_CLANG_JOBS` is
/// set, `LSC_CLANG_WAIT_SECS` is, or both are.
const JOBS_IGNORED: &str = "warning: LSC_CLANG_JOBS is ignored: lsc runs no clang; unset it\n";
const WAIT_IGNORED: &str = "warning: LSC_CLANG_WAIT_SECS is ignored: lsc runs no clang; unset it\n";
const BOTH_IGNORED: &str =
    "warning: LSC_CLANG_JOBS and LSC_CLANG_WAIT_SECS are ignored: lsc runs no clang; unset them\n";

#[test]
fn the_opt_level_flag_and_the_unit_cache_variable_are_refused() {
    let dir = scratch("gone");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let opt = "error: `--opt-level` is gone: lsc builds with its own code generator, which has no optimization levels; drop the flag\n";
    for words in [
        &["--opt-level", "2", "tests/compiler_lsc_run/echo.lsc"][..],
        &["--opt-level=0", "--dev", "tests/compiler_lsc_run/echo.lsc"][..],
    ] {
        let output = run(lsc(), words, &home, &stdin, &[]);
        assert_eq!(
            (output.status.code(), text(&output.stdout), text(&output.stderr)),
            (Some(1), String::new(), opt.to_string()),
            "{words:?}"
        );
    }
    let unit = "error: LSC_UNIT_CACHE is gone: it set the Rust lsc's lsc/units/ cache of the runtime units' IR, which lsc no longer keeps (lsc keeps their ops with the build cache, in lsc/build/); unset it\n";
    let output = run(lsc(), &HELLO, &home, &stdin, &[("LSC_UNIT_CACHE", "auto")]);
    assert_eq!(
        (output.status.code(), text(&output.stdout), text(&output.stderr)),
        (Some(1), String::new(), unit.to_string())
    );
    // With a clang variable set too, its warning comes first, then the
    // refusal.
    let output = run(lsc(), &HELLO, &home, &stdin, &[("LSC_UNIT_CACHE", "off"), ("LSC_CLANG_JOBS", "8")]);
    assert_eq!(
        (output.status.code(), text(&output.stdout), text(&output.stderr)),
        (Some(1), String::new(), format!("{JOBS_IGNORED}{unit}"))
    );
    // After the source, `--opt-level` is the program's.
    let output =
        run(lsc(), &["--dev", "tests/compiler_lsc_run/echo.lsc", "--opt-level", "2"], &home, &stdin, &[]);
    assert_eq!(text(&output.stdout), "--opt-level\n2\nfrom stdin\n", "{}", text(&output.stderr));
    assert_eq!(output.status.code(), Some(7));
}

/// `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS` capped the Rust lsc's clang
/// links and timed its wait for a slot. lsc runs no clang and no separate
/// link, so they have nothing to cap or wait for: `lsc run` ignores them,
/// set to anything, empty too. It says so in one warning line on its
/// standard error, which names the variables set and comes before anything
/// else, the cache's line and the program's own standard error among them.
/// The run is otherwise as without them: the same status, standard output
/// and standard error after the line (one environment serves both compilers while a consumer's pin moves from
/// the Rust lsc to lsc2).
#[test]
fn the_clang_variables_are_ignored_with_one_warning() {
    let dir = scratch("clang-variables");
    let stdin = input(&dir);
    let home = dir.join("cache");
    // A program that prints its argument and standard input and exits 7,
    // and, with no argument, one that fails with its own error on standard
    // error.
    for words in [
        &["--dev", "tests/compiler_lsc_run/echo.lsc", "a"][..],
        &["--dev", "tests/compiler_lsc_run/echo.lsc"][..],
    ] {
        // The first run keeps the program, so the second and each below hit.
        run(lsc(), words, &home, &stdin, &[]);
        let plain = run(lsc(), words, &home, &stdin, &[]);
        assert!(text(&plain.stderr).starts_with("lsc run: cache hit\n"), "{words:?}: {}", shown(&plain));
        for (set, warning) in [
            (&[("LSC_CLANG_JOBS", "8")][..], JOBS_IGNORED),
            (&[("LSC_CLANG_JOBS", "auto")][..], JOBS_IGNORED),
            (&[("LSC_CLANG_WAIT_SECS", "60")][..], WAIT_IGNORED),
            (&[("LSC_CLANG_JOBS", "2"), ("LSC_CLANG_WAIT_SECS", "60")][..], BOTH_IGNORED),
            (&[("LSC_CLANG_JOBS", ""), ("LSC_CLANG_WAIT_SECS", "")][..], BOTH_IGNORED),
        ] {
            let output = run(lsc(), words, &home, &stdin, set);
            assert_eq!(
                (output.status.code(), text(&output.stdout), text(&output.stderr)),
                (plain.status.code(), text(&plain.stdout), format!("{warning}{}", text(&plain.stderr))),
                "{words:?} with {set:?}"
            );
        }
    }
}

unsafe extern "C" {
    fn syscall(number: std::ffi::c_long, ...) -> std::ffi::c_long;
}

/// Whether this kernel has Landlock: the ABI version it gives
/// landlock_create_ruleset(NULL, 0, LANDLOCK_CREATE_RULESET_VERSION), call
/// 444 on x86_64, is 1 or more. The Rust lsc's library asked the same
/// (src/os_sandbox.rs, `landlock_abi`, before the Rust lsc's sources went). On CI
/// (`CI` or `LSC_CI_HOME` set and non-empty) a kernel without it fails the test rather
/// than skipping it, so the grants are never passed unchecked there.
fn landlock_here() -> bool {
    // SAFETY: the version query reads no memory (a null attribute of size
    // 0) and creates nothing.
    let abi = unsafe { syscall(444, std::ptr::null::<u8>(), 0usize, 1u32) };
    let found = abi > 0;
    assert!(found || !on_ci(), "this kernel has no Landlock, and `CI` or `LSC_CI_HOME` is set");
    found
}

/// `dir/work`, made: where a case's confined program writes, beside its
/// cache at `dir/cache`. A confined program's `fs.write` leaves out lsc's
/// folder and the folders on the way to it, so it makes no file in `dir`
/// itself.
fn work_dir(dir: &Path) -> PathBuf {
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    work
}

/// A program whose `main` lists `proc`, `log` and `files`, and prints
/// `said`, then starts /bin/sh to write `out`, and prints its status. 3000
/// small functions keep lsc's build child busy for a while.
fn edited_program(files: &str, said: &str, out: &Path) -> String {
    let mut text = format!(
        "fn main[proc, log, {files}]() -> null | IoError:\n  log(\"{said}\")\n  child <= proc.start(\"/bin/sh\", args: [\"-c\", \"echo x > {}\"])\n  code <= child!.wait()\n  log(code!)\n  null\n",
        out.display()
    );
    for n in 0..3000 {
        text.push_str(&format!("\npub fn pad{n}(x: int) -> int:\n  x.add({n}, wrap)\n"));
    }
    text
}

/// `lsc run --os-sandbox` starts the program with the grants its
/// own build wrote (`--main-grants`), never with those of another reading
/// of the sources: here the source changes from a `main` with `fs` to one with only
/// `fs.read` once the run has read it for its key. A passing run starts
/// one compiler child, the build (`lscPair`). The test stops and
/// validates it (`Owned::child`), then edits the source and resumes it.
/// Where the build child read the edited text, the program it built runs with that text's
/// grants, so its child's write is refused; with the cache on, the build
/// runs but is not kept; with it off, it runs the same. Where the build
/// child had already read the old text, its program runs with the old
/// text's grants, its own, and its child's write goes through. The test
/// checks and retries the old-source outcome, but fails if none of eight
/// attempts builds the edited source.
#[test]
fn a_source_edited_during_the_build_runs_with_the_built_programs_grants() {
    if !landlock_here() {
        eprintln!(
            "a_source_edited_during_the_build_runs_with_the_built_programs_grants: skipped: no Landlock"
        );
        return;
    }
    for cache in ["on", "off"] {
        let mut edited = None;
        for attempt in 0..8 {
            let dir = scratch(&format!("edited-{cache}-{attempt}"));
            let stdin = input(&dir);
            // Beside the cache, not in the folder that holds it: a confined
            // program makes no file on the way to lsc's folder.
            let out = work_dir(&dir).join("out.txt");
            let source = dir.join("edited.lsc");
            std::fs::write(&source, edited_program("fs", "wide", &out)).unwrap();
            let mut command = Command::new(lsc());
            command.args(["run", "--os-sandbox"]).arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
            environment(&mut command, &dir.join("cache"));
            if cache == "off" {
                command.env("LSC_RUN_CACHE", "off");
            }
            let mut run = Owned::spawn(&mut command, &dir, "run");
            let start = Instant::now();
            let build = run.child(start + owned_wall()).unwrap_or_else(|| panic!("{cache}: no build"));
            assert_eq!(run.first_word(build), "--warnings-to", "{cache}: the first compiler child");
            // By a rename, so the build reads one whole text or the other.
            let next = dir.join("edited.next");
            std::fs::write(&next, edited_program("fs.read", "narrow", &out)).unwrap();
            std::fs::rename(&next, &source).unwrap();
            run.resume(build);
            let ran = run.finish(start + owned_wall(), cache);
            if text(&ran.stdout).starts_with("wide\n") {
                // The build read the old text: its program holds `fs`, its
                // own build's grants, and its child's write goes through.
                assert!(ran.status.success(), "{cache}: {}", shown(&ran));
                assert_eq!(text(&ran.stdout), "wide\n0\n", "{cache}: {}", shown(&ran));
                let _ = std::fs::remove_file(&out);
                continue;
            }
            eprintln!("{cache}: a build of the edited text on attempt {}", attempt + 1);
            edited = Some((ran, out));
            break;
        }
        let (ran, out) = edited.unwrap_or_else(|| panic!("{cache}: never saw a build of the edited text"));
        let said = text(&ran.stdout);
        assert!(ran.status.success(), "{cache}: {}", shown(&ran));
        assert!(said.starts_with("narrow\n"), "{cache}: {}", shown(&ran));
        assert_ne!(said, "narrow\n0\n", "{cache}: the child wrote: {}", shown(&ran));
        assert!(!out.exists(), "{cache}: {}", shown(&ran));
        if cache == "on" {
            assert!(text(&ran.stderr).contains("cannot keep the build"), "{}", shown(&ran));
        }
    }
}

/// The clock budget of an owned run: `LIMIT` is CPU time, and nothing
/// measures what these runs take (most compile `padded` programs), so they
/// get `cpu_limit`'s clock allowance for it (`wall_limit`), on a plain clock
/// rather than `Backstop`'s.
fn owned_wall() -> Duration {
    cpu_limit::wall_limit(LIMIT)
}

/// `lsc run` of `source`, its cache under `home`, owned by the test.
fn owned_run(source: &Path, home: &Path, dir: &Path) -> Owned {
    let stdin = input(dir);
    let mut command = Command::new(lsc());
    command.arg("run").arg(source).stdin(std::fs::File::open(&stdin).unwrap());
    environment(&mut command, home);
    Owned::spawn(&mut command, dir, "run")
}

/// A passing `lsc run` miss starts one compiler child, the build, which
/// writes the check's warnings itself (run.lsc, `lscPair`,
/// `--warnings-to`); a `check` child beside each build held a second copy
/// of the program's front end. The build
/// is held stopped while the test watches for a second compiler child,
/// which never comes; the run then ends as it should.
#[test]
fn a_passing_run_starts_one_compiler_child() {
    let dir = scratch("one-child");
    let source = dir.join("one_child.lsc");
    std::fs::write(&source, padded("fn main[log]():\n  log(\"one\")\n")).unwrap();
    let mut run = owned_run(&source, &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + Duration::from_secs(60)).expect("lsc never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.assert_no_child(Duration::from_secs(2), "the build held");
    run.resume(build);
    run.assert_no_child(owned_wall(), "the build passed");
    let ran = run.finish(start + owned_wall(), "one child");
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "one\n", "{}", shown(&ran));
}

/// A program the check refuses fails the run with the check's error, as
/// when the check ran first: the build runs first and fails, then the
/// check runs in a child of its own, whose failure wins (run.lsc,
/// `lscPair`). The run runs nothing and keeps nothing: here a `print` in
/// a prod build, which the check refuses (run.lsc, `checkChild`). Each
/// child is held stopped when it starts, so the order is seen: the build
/// is gone by the time the check starts.
#[test]
fn a_failed_build_runs_the_check_whose_error_wins() {
    let dir = scratch("check-wins");
    let source = dir.join("check_wins.lsc");
    std::fs::write(&source, padded("fn main():\n  print(\"hi\")\n")).unwrap();
    let home = dir.join("cache");
    let mut run = owned_run(&source, &home, &dir);
    let start = Instant::now();
    let build = run.child(start + owned_wall()).expect("lsc never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.resume(build);
    let check = run.child(start + owned_wall()).expect("lsc never ran the check after the failed build");
    assert_eq!(run.first_word(check), "check", "the second compiler child is not the check");
    assert!(run.gone(build), "the check started before the build ended");
    run.resume(check);
    let ran = run.finish(start + owned_wall(), "failed check");
    assert!(!ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "", "{}", shown(&ran));
    assert!(text(&ran.stderr).contains("`print` is for dev builds"), "{}", shown(&ran));
    assert!(run.gone(check), "the check child outlived the run: {}", shown(&ran));
    assert!(kept_metas(&home).is_empty(), "a failed check kept a build: {}", shown(&ran));
}

/// A signal to lsc while its build runs stops the build, and the run
/// exits with the signal's status (`signalStatus`), runs nothing, starts
/// no check after it and keeps nothing. The build is held stopped until it
/// has the SIGTERM lsc sends it pending, so it does not end by itself
/// first. `main` lists `fs`, which it never uses, so the warning the build
/// writes for the check (`--warnings-to`) would show were it relayed after
/// the signal.
#[test]
fn a_signal_to_lsc_stops_its_build_and_starts_no_check() {
    let dir = scratch("build-signal");
    let source = dir.join("build_signal.lsc");
    std::fs::write(&source, padded("fn main[log, fs]():\n  log(\"ran\")\n")).unwrap();
    let home = dir.join("cache");
    let mut run = owned_run(&source, &home, &dir);
    let start = Instant::now();
    let build = run.child(start + owned_wall()).expect("lsc never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    assert_eq!(kill(run.pid() as i32, 2), 0);
    while !run.pending(build, 15) {
        assert!(start.elapsed() < owned_wall(), "lsc never passed SIGTERM to the build");
        std::thread::sleep(Duration::from_millis(5));
    }
    run.resume(build);
    run.assert_no_child(owned_wall(), "the signalled build");
    let ran = run.finish(start + owned_wall(), "signal");
    use std::os::unix::process::ExitStatusExt;
    assert_eq!((ran.status.code(), ran.status.signal()), (Some(130), None), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "", "{}", shown(&ran));
    assert!(!text(&ran.stderr).contains("never uses it"), "the check's warning was relayed: {}", shown(&ran));
    assert!(run.gone(build), "the build child outlived the run: {}", shown(&ran));
    assert!(kept_metas(&home).is_empty(), "a stopped run kept a build: {}", shown(&ran));
}

/// Whether `lsc` holds no descriptor on the pipe behind `child`'s standard
/// input, or that input is no pipe, or /proc can't say (the test then stops
/// lsc as before): lsc writes the build child its key on
/// that pipe right after the start and closes it (run.lsc, `pairChild`), and a child whose key never came waits on it.
fn child_input_written(lsc: &str, child: &str) -> bool {
    let Ok(input) = std::fs::read_link(format!("/proc/{child}/fd/0")) else { return true };
    let input = input.to_string_lossy().to_string();
    if !input.starts_with("pipe:") {
        return true;
    }
    let Ok(held) = std::fs::read_dir(format!("/proc/{lsc}/fd")) else { return true };
    !held
        .filter_map(|e| e.ok())
        .any(|e| std::fs::read_link(e.path()).map(|to| to.to_string_lossy() == input).unwrap_or(false))
}

/// A signal lsc takes once its build has ended still stops the run: no
/// program runs, no check starts and nothing is kept. lsc itself is held stopped while the build ends, then
/// SIGINT is queued for it before it resumes, so it reads the signal with
/// the build's status in. lsc is stopped only once it has written the
/// build child its key and closed that pipe (`child_input_written`): stopped
/// before, the child waited for its key with lsc stopped and never ended,
/// which hung this test to its timeout (our CI's quarantine, Nov 26 2026).
/// Each wait after the build child is seen has a budget of seconds, not
/// `owned_wall`'s, so a hang fails fast.
#[test]
fn a_signal_after_the_build_ended_still_stops_the_run() {
    let dir = scratch("signal-after-build");
    let source = dir.join("signal_after_build.lsc");
    std::fs::write(&source, padded("fn main[log]():\n  log(\"ran\")\n")).unwrap();
    let home = dir.join("cache");
    let mut run = owned_run(&source, &home, &dir);
    let start = Instant::now();
    let build = run.child(start + owned_wall()).expect("lsc never ran its build child");
    let lsc = run.pid().to_string();
    let child = handle_pid(&run.handles[build]);
    let quick = Instant::now();
    let budget = Duration::from_secs(120);
    while !child_input_written(&lsc, &child) {
        assert!(quick.elapsed() < budget, "lsc never wrote the build child its key");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(kill(run.pid() as i32, SIGSTOP), 0);
    while state_of(&lsc) != 'T' {
        assert!(quick.elapsed() < budget, "lsc never stopped");
        std::thread::sleep(Duration::from_millis(1));
    }
    run.resume(build);
    // lsc is stopped, so it does not reap the build: it ends as a zombie.
    while state_of(&child) != 'Z' {
        assert!(quick.elapsed() < budget, "the build never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(kill(run.pid() as i32, 2), 0);
    assert_eq!(kill(run.pid() as i32, SIGCONT), 0);
    run.assert_no_child(budget.saturating_sub(quick.elapsed()), "the build ended before the signal");
    let ran = run.finish(quick + budget, "signal after the build");
    use std::os::unix::process::ExitStatusExt;
    assert_eq!((ran.status.code(), ran.status.signal()), (Some(130), None), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "", "the program ran after the signal: {}", shown(&ran));
    assert!(kept_metas(&home).is_empty(), "a stopped run kept a build: {}", shown(&ran));
}

/// A build child that cannot start does not hide the check. The
/// build-start tests inject DriverError before spawning the build child
/// (`LSC_TEST_PAIR_BUILD_START=fail`, run.lsc, `pairChildOrRefused`), so
/// the check runs then, as after a failed build: where the check fails,
/// its error is what the run says; where it passes, the run fails with the start error. The hook needs the suites'
/// `LSC_TEST_COMPILER` too: `LSC_TEST_PAIR_BUILD_START` alone, as a stray
/// variable in an ordinary run, changes nothing and the program runs.
#[test]
fn a_build_that_cannot_start_leaves_the_check_first() {
    let passing = "fn main[log]():\n  log(\"ran\")\n";
    for (name, head, under_test, said) in [
        ("fails", "fn main():\n  print(\"hi\")\n", true, "`print` is for dev builds"),
        ("passes", passing, true, "cannot start lsc: refused for a test"),
        ("stray", passing, false, ""),
    ] {
        let dir = scratch(&format!("no-build-start-{name}"));
        let source = dir.join("no_build_start.lsc");
        std::fs::write(&source, padded(head)).unwrap();
        let home = dir.join("cache");
        let stdin = input(&dir);
        let mut command = Command::new(lsc());
        command.arg("run").arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
        environment(&mut command, &home);
        command.env("LSC_TEST_PAIR_BUILD_START", "fail");
        if under_test {
            command.env("LSC_TEST_COMPILER", lsc());
        } else {
            command.env_remove("LSC_TEST_COMPILER");
        }
        let mut run = Owned::spawn(&mut command, &dir, "run");
        let ran = run.finish(Instant::now() + owned_wall(), name);
        if !under_test {
            assert!(ran.status.success(), "{name}: {}", shown(&ran));
            assert!(text(&ran.stdout).contains("ran"), "{name}: {}", shown(&ran));
            assert!(!text(&ran.stderr).contains("refused for a test"), "{name}: {}", shown(&ran));
            continue;
        }
        assert!(!ran.status.success(), "{name}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "", "{name}: {}", shown(&ran));
        assert!(text(&ran.stderr).contains(said), "{name}: {}", shown(&ran));
        assert!(kept_metas(&home).is_empty(), "{name}: {}", shown(&ran));
    }
}

/// `Owned` ends what it owns: a program lsc runs that would never end,
/// dropped while it runs, goes with lsc's process group.
#[test]
fn an_owned_run_takes_its_program_with_it() {
    let dir = scratch("owned-program");
    let source = dir.join("forever.lsc");
    let forever =
        "fn main[log, clock]():\n  log(\"started\")\n  while true:\n    await clock.sleepMs(1000)\n";
    std::fs::write(&source, forever).unwrap();
    let run = owned_run(&source, &dir.join("cache"), &dir);
    let start = Instant::now();
    let program = loop {
        let said = std::fs::read_to_string(&run.out).unwrap_or_default();
        if said.contains("started") {
            break children_now(run.pid()).into_iter().next().expect("lsc runs no program");
        }
        assert!(start.elapsed() < owned_wall(), "the program never started");
        std::thread::sleep(Duration::from_millis(5));
    };
    let handle = child_handle(run.pid(), program).expect("no handle on the program");
    drop(run);
    let gone = Instant::now();
    while signal_handle(&handle, 0) && state_of(&program.to_string()) != 'Z' {
        assert!(gone.elapsed() < Duration::from_secs(10), "the program outlived its Owned");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// `Owned` ends what lsc leaves in its group once lsc has ended: a
/// program that starts a sleeper in the background and returns. The
/// sleeper outlives lsc in its group; `finish`, after lsc ends, and the
/// drop, after `child` returns early on a hit, kill it while lsc is still
/// unreaped.
#[test]
fn an_owned_run_ends_what_lsc_left_in_its_group() {
    let dir = scratch("owned-left");
    let source = dir.join("left.lsc");
    let pid_file = dir.join("sleeper.pid");
    let program = format!(
        "fn main[proc, log]() -> null | IoError:\n  child <= proc.start(\"/bin/sh\", args: [\"-c\", \"sleep 600 & echo $! > {}\"])\n  code <= child!.wait()\n  log(code!)\n  null\n",
        pid_file.display()
    );
    std::fs::write(&source, program).unwrap();
    let home = dir.join("cache");
    for phase in ["finish", "early drop"] {
        let _ = std::fs::remove_file(&pid_file);
        let mut run = owned_run(&source, &home, &dir);
        let start = Instant::now();
        if phase == "finish" {
            let ran = run.finish(start + owned_wall(), phase);
            assert!(ran.status.success(), "{phase}: {}", shown(&ran));
        } else {
            // A hit: lsc starts no compiler child, so `child` returns
            // None once it has ended. The drop case verifies that child
            // returned after lsc exited unreaped, then drops Owned and
            // checks that the sleeper ended.
            assert!(run.child(start + owned_wall()).is_none(), "{phase}: a hit ran a compiler child");
            assert!(run.exited(), "{phase}: child returned at its deadline, not at lsc's exit");
            assert!(run.handles.is_empty(), "{phase}: child held a child of a hit");
            drop(run);
        }
        let sleeper = std::fs::read_to_string(&pid_file).unwrap_or_default().trim().to_string();
        assert!(!sleeper.is_empty(), "{phase}: the program started no sleeper");
        while !matches!(state_of(&sleeper), ' ' | 'Z') {
            assert!(start.elapsed() < owned_wall(), "{phase}: the sleeper {sleeper} outlived lsc's group");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// The kept entries' meta files in the run cache under `home`.
fn kept_metas(home: &Path) -> Vec<PathBuf> {
    let Ok(listed) = std::fs::read_dir(home.join("lsc/run")) else { return Vec::new() };
    let mut metas: Vec<PathBuf> = listed
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "meta"))
        .collect();
    metas.sort();
    metas
}

/// On a cache hit, `lsc run --os-sandbox` runs the kept program
/// with the grants `main` lists in the sources this run read, never with
/// any a cache file holds:
/// 1. A source edited between runs runs with the new text's grants, with
///    the cache on (a miss, a miss, then a hit of the first text's entry)
///    and off (a build each time).
/// 2. A kept program changed on disk runs with no more than its sources'
///    `main` lists: here the entry built from a `main` with `fs` takes the
///    place of the one built from a `main` with only `fs.read`, and a run
///    of the narrow source starts it with the narrow grants, so its
///    child's write is refused.
/// 3. A kept program with a second name is built again, and runs.
#[test]
fn a_cache_hit_under_the_os_sandbox_runs_with_the_sources_grants() {
    if !landlock_here() {
        eprintln!("a_cache_hit_under_the_os_sandbox_runs_with_the_sources_grants: skipped: no Landlock");
        return;
    }
    let compiler = lsc();
    for cache in ["on", "off"] {
        let dir = scratch(&format!("sandbox-hit-{cache}"));
        let stdin = input(&dir);
        let home = dir.join("cache");
        let out = work_dir(&dir).join("out.txt");
        let source = dir.join("kept.lsc");
        let extra: &[(&str, &str)] = if cache == "off" { &[("LSC_RUN_CACHE", "off")] } else { &[] };
        for (files, said, logged) in [
            ("fs", "wide", "cache miss\n"),
            ("fs.read", "narrow", "cache miss\n"),
            ("fs", "wide", "cache hit\n"),
        ] {
            let _ = std::fs::remove_file(&out);
            std::fs::write(&source, edited_program(files, said, &out)).unwrap();
            let ran = run(compiler, &["--os-sandbox", source.to_str().unwrap()], &home, &stdin, extra);
            let printed = text(&ran.stdout);
            assert!(ran.status.success(), "{cache}, {said}: {}", shown(&ran));
            assert!(printed.starts_with(&format!("{said}\n")), "{cache}, {said}: {}", shown(&ran));
            let wide = files == "fs";
            assert_eq!(printed == format!("{said}\n0\n"), wide, "{cache}, {said}: {}", shown(&ran));
            assert_eq!(out.exists(), wide, "{cache}, {said}: {}", shown(&ran));
            if cache == "on" {
                assert!(text(&ran.stderr).contains(&format!("lsc run: {logged}")), "{said}: {}", shown(&ran));
            } else {
                assert!(!text(&ran.stderr).contains("cache hit"), "{said}: {}", shown(&ran));
            }
        }
    }

    let dir = scratch("sandbox-hit-swapped");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let out = work_dir(&dir).join("out.txt");
    let narrow = dir.join("narrow.lsc");
    let wide = dir.join("wide.lsc");
    std::fs::write(&narrow, edited_program("fs.read", "narrow", &out)).unwrap();
    std::fs::write(&wide, edited_program("fs", "wide", &out)).unwrap();
    // An entry for each, from runs without the flag, which is not in the
    // key.
    let mut kept_entries = Vec::new();
    for source in [&narrow, &wide] {
        let before = entries(&home);
        let plain = run(compiler, &[source.to_str().unwrap()], &home, &stdin, &[]);
        assert!(plain.status.success(), "{}", shown(&plain));
        let _ = std::fs::remove_file(&out);
        let made: Vec<PathBuf> = entries(&home).into_iter().filter(|p| !before.contains(p)).collect();
        assert_eq!(made.len(), 1, "{made:?}: {}", shown(&plain));
        kept_entries.push(made[0].clone());
    }
    // The wide entry, program and meta file, moved over the narrow one, as
    // a program that could write the cache could: the meta file records
    // the program's size, inode and modification time, which a move keeps,
    // and its status change time, which the move sets and the meta file is
    // made to name. Each entry's program is in its key's folder,
    // `<key>/<name>`, with meta `<key>.<name>.meta`.
    let (narrow_program, wide_program) = (&kept_entries[0], &kept_entries[1]);
    let (narrow_meta, wide_meta) = (meta_of(narrow_program), meta_of(wide_program));
    // The meta file's first warning names the sources it was built from as
    // written (compiler/lsc/run.lsc, `runSourcesWord`), and a hit with
    // warnings takes only its own: the swap writes the narrow run's there,
    // as such a program could.
    let words = |meta: &Path| {
        let kept = std::fs::read(meta).unwrap();
        let second = kept.iter().enumerate().filter(|(_, b)| **b == b'\n').nth(1).unwrap().0;
        let end = second + 1 + kept[second + 1..].iter().position(|b| *b == 0).unwrap();
        (kept[..=second].to_vec(), kept[second + 1..end].to_vec(), kept[end..].to_vec())
    };
    let (_, narrow_words, _) = words(&narrow_meta);
    let (head, _, rest) = words(&wide_meta);
    std::fs::rename(wide_program, narrow_program).unwrap();
    let head = {
        use std::os::unix::fs::MetadataExt;
        let info = std::fs::metadata(narrow_program).unwrap();
        let version = &head[..head.iter().position(|b| *b == b'\n').unwrap()];
        let identity = format!(
            "\n{} {} {} {}\n",
            info.size(),
            info.ino(),
            info.mtime() * 1_000_000_000 + info.mtime_nsec(),
            info.ctime() * 1_000_000_000 + info.ctime_nsec()
        );
        [version, identity.as_bytes()].concat()
    };
    std::fs::write(&wide_meta, [head, narrow_words, rest].concat()).unwrap();
    std::fs::rename(&wide_meta, &narrow_meta).unwrap();
    // And its seal made for it, as such a program could (compiler/lsc/cache.lsc,
    // `cacheSealedWrite`).
    cache_seal::reseal_record(&narrow_meta);
    let ran = run(compiler, &["--os-sandbox", narrow.to_str().unwrap()], &home, &stdin, &[]);
    let printed = text(&ran.stdout);
    assert!(ran.status.success(), "{}", shown(&ran));
    assert!(text(&ran.stderr).contains("lsc run: cache hit\n"), "{}", shown(&ran));
    assert!(printed.starts_with("wide\n"), "the swapped program did not run: {}", shown(&ran));
    assert_ne!(printed, "wide\n0\n", "it ran with the wide entry's grants: {}", shown(&ran));
    assert!(!out.exists(), "{}", shown(&ran));

    // A kept program with a second name, which the check just before its
    // start refuses (run.lsc, `keptAsChecked`: a confined start no longer
    // walks `run/` on Linux, runtime/sandbox.lsc `secondNamesSkipped`), is
    // built again from the sources and runs: lsc builds again when the
    // check finds it changed (run.lsc, `runKept`).
    // The wide source's entry, kept again by a run without the flag.
    let plain = run(compiler, &[wide.to_str().unwrap()], &home, &stdin, &[]);
    assert!(plain.status.success(), "{}", shown(&plain));
    std::fs::remove_file(&out).unwrap();
    let alias = dir.join("work/alias");
    std::fs::hard_link(wide_program, &alias).unwrap();
    // The link sets the program's status change time, which the meta file
    // records (compiler/lsc/cache.lsc, `programIdentity`), so the lookup
    // alone would miss: the meta file is made to name it again, as a
    // program that could write the cache could, so the lookup hits and the
    // check of one name just before the start is what refuses the kept
    // program.
    {
        use std::os::unix::fs::MetadataExt;
        let kept = std::fs::read(&wide_meta).unwrap();
        let first = kept.iter().position(|b| *b == b'\n').unwrap();
        let second = first + 1 + kept[first + 1..].iter().position(|b| *b == b'\n').unwrap();
        let info = std::fs::metadata(wide_program).unwrap();
        let identity = format!(
            "{} {} {} {}",
            info.size(),
            info.ino(),
            info.mtime() * 1_000_000_000 + info.mtime_nsec(),
            info.ctime() * 1_000_000_000 + info.ctime_nsec()
        );
        std::fs::write(&wide_meta, [&kept[..=first], identity.as_bytes(), &kept[second..]].concat()).unwrap();
        cache_seal::reseal_record(&wide_meta);
    }
    let ran = run(compiler, &["--os-sandbox", wide.to_str().unwrap()], &home, &stdin, &[]);
    assert!(ran.status.success(), "{}", shown(&ran));
    // The cache log names the program it refused (run.lsc, `keptChanged`),
    // and the rebuilt one is moved over it, so the link keeps the old file
    // alone.
    let lost = format!(
        "lsc run: cache miss: the kept program {} changed after its check, before it started\n",
        wide_program.display()
    );
    assert!(text(&ran.stderr).contains(&lost), "no `{}`: {}", lost.trim_end(), shown(&ran));
    assert_eq!(text(&ran.stdout), "wide\n0\n", "{}", shown(&ran));
    use std::os::unix::fs::MetadataExt;
    assert_eq!(alias.metadata().unwrap().nlink(), 1, "{}", shown(&ran));
}

/// lsc's own build form writes `main`'s list to `--main-grants <file>`,
/// one capability a line, and never over a file the build read, as it
/// never writes the program over one.
#[test]
fn main_grants_lists_main_and_never_writes_over_a_source() {
    let dir = scratch("main-grants");
    let source = "fn main[log, fs.read]():\n  log(\"a\")\n";
    std::fs::write(dir.join("a.lsc"), source).unwrap();
    let build = |words: &[&str]| {
        let mut command = Command::new(lsc());
        command.args(words);
        environment(&mut command, &dir.join("cache"));
        command.current_dir(&dir);
        cpu_limit::run(&mut command, LIMIT).unwrap()
    };
    let built = build(&["--main-grants", "grants", "a.lsc", "-o", "a"]);
    assert!(built.status.success(), "{}", shown(&built));
    assert_eq!(std::fs::read_to_string(dir.join("grants")).unwrap(), "log\nfs.read\n");
    let over = build(&["--main-grants", "a.lsc", "a.lsc", "-o", "b"]);
    assert_eq!(over.status.code(), Some(1), "{}", shown(&over));
    assert!(
        text(&over.stderr).contains("writing `--main-grants` to a.lsc would overwrite it"),
        "{}",
        shown(&over)
    );
    assert_eq!(std::fs::read_to_string(dir.join("a.lsc")).unwrap(), source);
    assert!(!dir.join("b").exists(), "{}", shown(&over));
    // `--main-grants-keyed`: once, only with `--main-grants`, and
    // a key of at least 32 bytes on standard input.
    for (words, said) in [
        (
            &["--main-grants", "g", "--main-grants-keyed", "--main-grants-keyed", "a.lsc", "-o", "c"][..],
            "`--main-grants-keyed` is given twice",
        ),
        (
            &["--main-grants-keyed", "a.lsc", "-o", "c"][..],
            "`--main-grants-keyed` needs `--main-grants <file>`",
        ),
    ] {
        let refused = build(words);
        assert!(!refused.status.success(), "{said}: {}", shown(&refused));
        assert!(text(&refused.stderr).contains(said), "{said}: {}", shown(&refused));
    }
    let keyed = |key: &str| {
        let mut command = Command::new(lsc());
        command.args(["--main-grants", "k", "--main-grants-keyed", "a.lsc", "-o", "k.out"]);
        environment(&mut command, &dir.join("cache"));
        command.current_dir(&dir);
        let input = dir.join("key");
        std::fs::write(&input, key).unwrap();
        command.stdin(std::fs::File::open(&input).unwrap());
        cpu_limit::run(&mut command, LIMIT).unwrap()
    };
    let short = keyed("0123456789abcdef\n");
    assert_eq!(short.status.code(), Some(1), "{}", shown(&short));
    assert!(
        text(&short.stderr)
            .contains("the key of `--main-grants-keyed` on standard input is shorter than 32 bytes"),
        "{}",
        shown(&short)
    );
    assert!(!dir.join("k").exists(), "{}", shown(&short));
    let signed = keyed("0123456789abcdef0123456789abcdef\n");
    assert!(signed.status.success(), "{}", shown(&signed));
    let lines = std::fs::read_to_string(dir.join("k")).unwrap();
    let mut lines = lines.lines();
    assert_eq!((lines.next(), lines.next()), (Some("log"), Some("fs.read")));
    let mac = lines.next().unwrap_or("");
    assert!(mac.starts_with("mac ") && mac.len() == 4 + 64, "{mac}");
}

/// `lsc check <words>` from the repository's root, as `environment`
/// runs lsc, with `extra` set and `unset` removed.
fn check_of(words: &[&str], home: &Path, extra: &[(&str, &str)], unset: &[&str]) -> Output {
    let mut command = Command::new(lsc());
    command.arg("check").args(words).stdin(Stdio::null());
    environment(&mut command, home);
    for (name, value) in extra {
        command.env(name, value);
    }
    for name in unset {
        command.env_remove(name);
    }
    cpu_limit::run(&mut command, LIMIT).unwrap()
}

/// lsc's own build form takes `--warnings-to <file>` once, before `--`
/// (build.lsc, `takeWarningsTo`): given twice, or with no file after it,
/// it is refused; it never writes over a file the build read (main.lsc);
/// a build that fails writes no file; one that passes writes the check's
/// warning lines, as `lsc check` prints them, there.
#[test]
fn warnings_to_writes_the_checks_warnings_and_refuses_what_it_cannot_take() {
    let dir = scratch("warnings-to");
    let source = "fn main[log, fs]():\n  log(\"a\")\n";
    std::fs::write(dir.join("a.lsc"), source).unwrap();
    std::fs::write(dir.join("bad.lsc"), "fn main[log, fs]():\n  log(1 + \"a\")\n").unwrap();
    let home = dir.join("cache");
    let build = |words: &[&str]| {
        let mut command = Command::new(lsc());
        command.args(words);
        environment(&mut command, &home);
        command.current_dir(&dir);
        cpu_limit::run(&mut command, LIMIT).unwrap()
    };
    let refused = |words: &[&str], said: &str| {
        let ran = build(words);
        assert!(!ran.status.success(), "{words:?}: {}", shown(&ran));
        assert!(text(&ran.stderr).contains(said), "{words:?}: {}", shown(&ran));
        assert!(!dir.join("w").exists() && !dir.join("v").exists(), "{words:?}: {}", shown(&ran));
        assert!(!dir.join("out").exists(), "{words:?}: {}", shown(&ran));
    };
    refused(
        &["--warnings-to", "w", "--warnings-to", "v", "a.lsc", "-o", "out"],
        "`--warnings-to` is given twice",
    );
    refused(
        &["a.lsc", "-o", "out", "--warnings-to"],
        "`--warnings-to` needs the file to write the build's warnings to",
    );
    refused(
        &["--warnings-to", "a.lsc", "a.lsc", "-o", "out"],
        "writing `--warnings-to` to a.lsc would overwrite it",
    );
    assert_eq!(std::fs::read_to_string(dir.join("a.lsc")).unwrap(), source);
    let failed = build(&["--warnings-to", "w", "bad.lsc", "-o", "out"]);
    assert!(!failed.status.success(), "{}", shown(&failed));
    assert!(!dir.join("w").exists(), "a failed build wrote its warnings: {}", shown(&failed));
    let built = build(&["--warnings-to", "w", "a.lsc", "-o", "out"]);
    assert!(built.status.success(), "{}", shown(&built));
    let mut command = Command::new(lsc());
    command.args(["check", "a.lsc"]).stdin(Stdio::null());
    environment(&mut command, &home);
    command.current_dir(&dir);
    let checked = cpu_limit::run(&mut command, LIMIT).unwrap();
    assert!(checked.status.success(), "{}", shown(&checked));
    assert!(text(&checked.stderr).contains("never uses it"), "{}", shown(&checked));
    let wrote = std::fs::read_to_string(dir.join("w")).unwrap_or_default();
    assert_eq!(wrote, text(&checked.stderr), "the build's warnings are not the check's: {}", shown(&built));
}

/// A program whose root file names node in its `// targets:` line, with a
/// construct the node target does not take yet: the passing build's
/// warnings would lack the node gap a native check warns of (build.lsc,
/// `checkWarningsShort`), so it writes none and the run checks the program
/// in a child after it (run.lsc, `lscPair`), whose warning the run
/// prints as `lsc check` prints it (tests/node_gap_warnings.rs has the
/// program).
#[test]
fn a_node_target_with_a_gap_runs_the_check_after_the_build() {
    let dir = scratch("node-gap-check");
    let source = dir.join("gapped.lsc");
    let program = "// targets: native, node\nfn pick(a: bool, b: bool, c: int) -> bool:\n  s = a and b and [c, 0.5] == [4, 0.5]\n  return s\n\nfn main[log]():\n  log(pick(true, true, 4))\n";
    std::fs::write(&source, program).unwrap();
    let home = dir.join("cache");
    let path = source.to_str().unwrap();
    let checked = check_of(&[path], &dir.join("check-cache"), &[], &["LSC_NODE_GAPS"]);
    assert!(checked.status.success(), "{}", shown(&checked));
    let gap = "warning: `==` on `float64 | int` values: not yet on the node target";
    assert!(text(&checked.stderr).contains(gap), "{}", shown(&checked));
    let stdin = input(&dir);
    let mut command = Command::new(lsc());
    command.arg("run").arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
    environment(&mut command, &home);
    command.env_remove("LSC_NODE_GAPS");
    let mut run = Owned::spawn(&mut command, &dir, "run");
    let start = Instant::now();
    let build = run.child(start + owned_wall()).expect("lsc never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.resume(build);
    let check =
        run.child(start + owned_wall()).expect("no check ran after a build whose warnings fall short");
    assert_eq!(run.first_word(check), "check", "the second compiler child is not the check");
    assert!(run.gone(build), "the check started before the build ended");
    run.resume(check);
    let ran = run.finish(start + owned_wall(), "node gap");
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "true\n", "{}", shown(&ran));
    assert_eq!(
        text(&ran.stderr),
        format!("lsc run: cache miss\n{}", text(&checked.stderr)),
        "the run's warnings are not the check's: {}",
        shown(&ran)
    );
}

/// The warnings of the build that stands in for the check name a linked
/// program's types as `lsc check` names them, `mod::Type`, not the
/// build's `mod.Type` (build.lsc, `Budgets.check_warnings`): here `?:` on
/// a `shapes::Room`, which is never null, in a main that imports the
/// module `shapes` of its own folder, as a mail tool's `?:` on a
/// `core::RoomJoin`.
#[test]
fn a_linked_programs_warning_names_its_types_as_the_check_does() {
    let dir = scratch("linked-names");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("shapes")).unwrap();
    std::fs::write(
        tree.join("shapes/room.lsc"),
        "pub struct Room:\n  n: int\n\npub fn make() -> Room:\n  Room(n: 1)\n",
    )
    .unwrap();
    let main = tree.join("main.lsc");
    std::fs::write(
        &main,
        "import shapes\n\nfn main[log]():\n  r = shapes.make() ?: shapes.Room(n: 2)\n  log(r.n)\n",
    )
    .unwrap();
    let path = main.to_str().unwrap();
    let checked = check_of(&[path], &dir.join("check-cache"), &[], &[]);
    assert!(checked.status.success(), "{}", shown(&checked));
    assert!(text(&checked.stderr).contains("`shapes::Room`"), "{}", shown(&checked));
    let ran = run(lsc(), &[path], &dir.join("cache"), &input(&dir), &[]);
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "1\n", "{}", shown(&ran));
    assert!(!text(&ran.stderr).contains("`shapes.Room`"), "the build's naming: {}", shown(&ran));
    assert_eq!(
        text(&ran.stderr),
        format!("lsc run: cache miss\n{}", text(&checked.stderr)),
        "the run's warnings are not the check's: {}",
        shown(&ran)
    );
}

/// A folder program whose type-check fails: the build, which stands in
/// for the check (`--warnings-to`), prints the error as `lsc check` does
/// and marks it the check's failure (build.lsc, `checkFailedPath`), so
/// `lsc run` starts no check child after it (run.lsc, `lscPair`). The run's one compiler child is the build; it
/// exits 1 with the check's own error.
#[test]
fn a_folder_programs_type_error_starts_no_check_after_the_build() {
    let dir = scratch("folder-type-error");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("shapes")).unwrap();
    std::fs::write(
        tree.join("shapes/room.lsc"),
        "pub struct Room:\n  n: int\n\npub fn make() -> Room:\n  Room(n: 1)\n",
    )
    .unwrap();
    let main = tree.join("main.lsc");
    std::fs::write(&main, "import shapes\n\nfn main[log]():\n  log(shapes.make().n + \"a\")\n").unwrap();
    let path = main.to_str().unwrap();
    let checked = check_of(&[path], &dir.join("check-cache"), &[], &[]);
    assert_eq!(checked.status.code(), Some(1), "{}", shown(&checked));
    assert!(text(&checked.stderr).contains("error"), "{}", shown(&checked));
    let mut run = owned_run(&main, &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + owned_wall()).expect("lsc never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.resume(build);
    run.assert_no_child(owned_wall(), "the build failed its type-check");
    let ran = run.finish(start + owned_wall(), "folder type error");
    assert_eq!(ran.status.code(), Some(1), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "", "{}", shown(&ran));
    assert_eq!(
        text(&ran.stderr),
        format!("lsc run: cache miss\n{}", text(&checked.stderr)),
        "the run's error is not the check's: {}",
        shown(&ran)
    );
}

/// A stand-in for lsc that dies by SIGSEGV at once, for the tests of the
/// crash checks of `Owned`, `Asleep` and `refresh_run`: `sh` sends the
/// signal to itself. It starts with
/// an RLIMIT_CORE (4) of 0, or not at all, so its SIGSEGV leaves no core
/// file in the repository, as `asleep_running`'s lsc. It exits 3 instead of sending SIGSEGV when `ulimit -c`
/// does not print 0; removing the RLIMIT_CORE setup is detected only when
/// the inherited limit prints something other than 0 (`ulimit -c` counts
/// blocks, and a limit under one block is under the page Linux needs to
/// write a core file; a piped `core_pattern` can still receive the core at
/// the zero limit used here, as in `asleep_running`). It reads the limit with
/// builtins only, through a file in `dir`, so it starts no child that
/// `Owned::child` could take for a compiler child.
fn crashing(dir: &Path) -> Command {
    crashing_after(dir, "")
}

/// `crashing`'s stand-in, which runs the shell code `first` (with `dir` as
/// `$2`) before its SIGSEGV. A `first` that starts a child is for
/// `Asleep`'s tests only, never `Owned::child`'s.
fn crashing_after(dir: &Path, first: &str) -> Command {
    let mut command = Command::new("sh");
    command
        .args([
            "-c",
            &format!(
                "ulimit -c >\"$1\" && read -r limit <\"$1\" && [ \"$limit\" = 0 ] || exit 3; {first} kill -SEGV $$"
            ),
            "sh",
        ])
        .arg(dir.join("core-limit"))
        .arg(dir);
    // SAFETY: only setrlimit(2) runs between fork and exec (beside
    // `Owned::spawn_guarded`'s signal(2)). POSIX's async-signal-safe list
    // does not name setrlimit(2), but on Linux it is one system call whose
    // libc wrapper takes no lock and allocates nothing, so it is safe there.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut command, || {
            if setrlimit(4, &Rlimit { current: 0, max: 0 }) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// The message of a caught panic.
fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default()
}

/// `Owned::finish` fails the test where a fault signal killed lsc, with
/// `cpu_limit::FAULT_MARKER`.
#[test]
fn an_owned_run_that_crashes_fails_at_finish() {
    let dir = scratch("owned-crash-finish");
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut run = Owned::spawn(&mut crashing(&dir), &dir, "run");
        run.finish(Instant::now() + owned_wall(), "crash")
    }));
    let Err(payload) = caught else { panic!("finish passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
}

/// An `Owned` dropped with no panic under way fails the test where a fault
/// signal killed lsc.
#[test]
fn an_owned_run_that_crashes_fails_at_its_drop() {
    let dir = scratch("owned-crash-drop");
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let run = Owned::spawn(&mut crashing(&dir), &dir, "run");
        let start = Instant::now();
        while !run.exited() {
            assert!(start.elapsed() < owned_wall(), "the stand-in never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(run);
    }));
    let Err(payload) = caught else { panic!("the drop passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
}

/// `Asleep::ended` fails the test where a fault signal killed lsc, with
/// `cpu_limit::FAULT_MARKER`, as `Owned` does.
#[test]
fn an_asleep_run_that_crashes_fails_at_its_end() {
    let dir = scratch("asleep-crash-ended");
    let lsc =
        crashing(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let mut asleep = Asleep { lsc, child: 0, program: None, reader: None, reported: false };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asleep.ended("crash")));
    let Err(payload) = caught else { panic!("ended passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
}

/// `Asleep::ended` reports a crashed lsc at once even while the program,
/// which holds lsc's standard error, still sleeps: it kills the program
/// before it reads that pipe.
/// The stand-in starts `sleep 30` with its standard error, writes its pid,
/// and dies by SIGSEGV only once the test has a handle on it, as `asleep`
/// has on the program, so the handle is that of lsc's own child.
#[test]
fn an_asleep_run_that_crashes_kills_the_program_first() {
    // `ended` names lsc's path in the fault line; build lsc now, so its
    // build is not counted in the wait measured below.
    lsc();
    let dir = scratch("asleep-crash-sleeper");
    let first = "sleep 30 & echo $! >\"$2/sleeper\"; until [ -e \"$2/go\" ]; do :; done;";
    let lsc = crashing_after(&dir, first)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut asleep = Asleep { lsc, child: 0, program: None, reader: None, reported: false };
    let start = Instant::now();
    let pid = loop {
        let said = std::fs::read_to_string(dir.join("sleeper")).unwrap_or_default();
        if let Some(line) = said.strip_suffix('\n') {
            break line.parse::<i32>().unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "the stand-in never started its sleeper");
        std::thread::sleep(Duration::from_millis(5));
    };
    asleep.child = pid;
    asleep.program = Some(child_handle(asleep.lsc.id(), pid).expect("the sleeper is the stand-in's child"));
    std::fs::write(dir.join("go"), "").unwrap();
    let start = Instant::now();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asleep.ended("crash")));
    let Err(payload) = caught else { panic!("ended passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "ended waited {:?} on the sleeper's pipe",
        start.elapsed()
    );
}

/// `Asleep::ended` keeps `FAULT_MARKER` where the crashed lsc's standard
/// error is not UTF-8: the stand-in writes byte 0xff to it first.
#[test]
fn an_asleep_run_that_crashes_with_bytes_on_stderr_keeps_its_marker() {
    let dir = scratch("asleep-crash-bytes");
    let lsc = crashing_after(&dir, "printf '\\377' >&2;")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut asleep = Asleep { lsc, child: 0, program: None, reader: None, reported: false };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asleep.ended("crash")));
    let Err(payload) = caught else { panic!("ended passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
    assert!(said.contains('\u{fffd}'), "{said}");
}

/// An `Asleep` dropped with no panic under way fails the test where a
/// fault signal killed lsc before `ended` was ever called, as one that
/// crashes before its program says `sleeping`.
#[test]
fn an_asleep_run_that_crashes_fails_at_its_drop() {
    let dir = scratch("asleep-crash-drop");
    let lsc =
        crashing(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let mut asleep = Asleep { lsc, child: 0, program: None, reader: None, reported: false };
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let start = Instant::now();
        while asleep.lsc.try_wait().unwrap().is_none() {
            assert!(start.elapsed() < Duration::from_secs(10), "the stand-in never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(asleep);
    }));
    let Err(payload) = caught else { panic!("the drop passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
}

/// `refresh_with`'s run fails at once where lsc crashes before any child
/// is seen, rather than at its 120 s limit.
#[test]
fn a_refresh_run_that_crashes_before_a_child_fails_at_once() {
    // `refresh_run` names lsc's path in the fault line; build lsc now, so
    // its build is not counted in the time measured below.
    lsc();
    let dir = scratch("refresh-crash");
    let mut command = crashing(&dir);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let start = Instant::now();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        refresh_run(&mut command, |_| panic!("a crashed stand-in has no check child"))
    }));
    let Err(payload) = caught else { panic!("refresh_run passed a run that died by SIGSEGV") };
    let said = panic_text(payload);
    assert!(said.contains(cpu_limit::FAULT_MARKER) && said.contains("SIGSEGV"), "{said}");
    assert!(start.elapsed() < Duration::from_secs(60), "refresh_run took {:?}", start.elapsed());
}

/// The environment variable that makes
/// `owned_crash_during_child_scenario` run: set only in the copy of this
/// test binary that `an_owned_run_that_crashes_during_child_keeps_the_first_panic`
/// starts.
const CHILD_CRASH_SCENARIO: &str = "LSC_TEST_OWNED_CHILD_CRASH_SCENARIO";

/// Where `child` finds no compiler child because lsc crashed, and the test's own
/// panic unwinds through the drop: the test's own panic is the one caught.
/// Run only by the test below, in a copy of this binary, where it ends 0
/// once that holds; the drop's printed crash line is on its stderr.
#[test]
#[ignore = "run by an_owned_run_that_crashes_during_child_keeps_the_first_panic in a child"]
fn owned_crash_during_child_scenario() {
    if std::env::var_os(CHILD_CRASH_SCENARIO).is_none() {
        return;
    }
    let dir = scratch("owned-crash-child");
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut run = Owned::spawn(&mut crashing(&dir), &dir, "run");
        run.child(Instant::now() + owned_wall()).expect("no compiler child")
    }));
    let Err(payload) = caught else { panic!("child found a compiler child under a stand-in") };
    assert_eq!(panic_text(payload), "no compiler child");
}

/// Where `child` finds no compiler child because lsc crashed, and the test's own
/// panic unwinds through the drop, the drop prints the crash on stderr, a
/// line that starts with `cpu_limit::FAULT_MARKER` and names SIGSEGV, and
/// does not panic again (which would abort the test binary): the test's
/// own panic is the one caught. The scenario runs in a copy of this test
/// binary so its stderr can be read.
#[test]
fn an_owned_run_that_crashes_during_child_keeps_the_first_panic() {
    let me = std::env::current_exe().unwrap();
    let mut command = Command::new(&me);
    command
        .args([
            "--exact",
            "owned_crash_during_child_scenario",
            "--ignored",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(CHILD_CRASH_SCENARIO, "1");
    let ran = cpu_limit::run(&mut command, LIMIT).unwrap();
    let said = text(&ran.stderr);
    assert!(ran.status.success(), "the scenario failed or aborted: {}", shown(&ran));
    assert!(text(&ran.stdout).contains("1 passed"), "the scenario did not run: {}", shown(&ran));
    assert!(
        said.lines().any(|line| line.starts_with(cpu_limit::FAULT_MARKER) && line.contains("SIGSEGV")),
        "no crash line on the scenario's stderr: {}",
        shown(&ran)
    );
    assert!(said.contains("no compiler child"), "the test's own panic is not shown: {}", shown(&ran));
}

/// `LIMIT` leaves the costliest runs room on a loaded CI host with two
/// threads per core (`cpu_limit::LOADED_SMT_FACTOR`), where a fixed limit
/// failed other suites' builds and checks (in compiler_lsc_gaps and
/// compiler_lsc_check_jobs, Nov 11 2026).
#[test]
fn the_limit_leaves_room_on_a_loaded_smt_host() {
    let factor = cpu_limit::LOADED_SMT_FACTOR;
    assert!(
        LIMIT >= QUIET_LARGEST * factor,
        "LIMIT is {LIMIT:?}: a loaded CI host with two threads per core takes {factor} times the {QUIET_LARGEST:?} the costliest run takes alone"
    );
}

/// A program's bytes and its run cache key are the same however its path
/// is written and whichever folder holds its sources, where its files are
/// under its folder, it names no `callerLocation`, it is no test build and
/// it has no package.lsc (whose manifests' paths the key holds as written)
/// (see `a_program_that_names_caller_location_keeps_an_entry_per_spelling`
/// and `a_plain_failing_test_names_its_file_as_each_run_wrote_it`): its error traces
/// name each file from the program's folder (compiler/lsc/modules.lsc,
/// `programPlace`). Before, `lsc run
/// tools/x.lsc` and `lsc run /home/.../tools/x.lsc` were two entries of
/// different bytes, and every checkout run by its absolute path was one
/// more (a build host, Nov 14 2026).
const TRACED_MAIN: &str = "import m\n\nfn main[log]():\n  r = m.fails()\n  if r is m.Bad:\n    for place in r.trace(): log(place)\n";
const TRACED_MODULE: &str = "pub error struct Bad:\n  n: int\n\npub fn fails() -> int | Bad:\n  Bad(n: 1)\n";

fn traced_program(at: &Path) {
    std::fs::create_dir_all(at.join("m")).unwrap();
    std::fs::write(at.join("main.lsc"), TRACED_MAIN).unwrap();
    std::fs::write(at.join("m").join("m.lsc"), TRACED_MODULE).unwrap();
}

#[test]
fn one_program_by_any_path_or_folder_shares_one_entry() {
    let dir = scratch("path-free");
    let stdin = input(&dir);
    let home = dir.join("cache");
    traced_program(&dir.join("a").join("prog"));
    traced_program(&dir.join("b").join("prog"));
    let a_abs = dir.join("a/prog/main.lsc");
    let b_abs = dir.join("b/prog/main.lsc");
    let runs: [(PathBuf, String, &str); 5] = [
        (dir.clone(), "a/prog/main.lsc".to_string(), "cache miss"),
        (dir.clone(), a_abs.to_str().unwrap().to_string(), "cache hit"),
        (dir.join("a/prog"), "main.lsc".to_string(), "cache hit"),
        (dir.join("a"), "./prog/main.lsc".to_string(), "cache hit"),
        (root(), b_abs.to_str().unwrap().to_string(), "cache hit"),
    ];
    for (cwd, path, logged) in &runs {
        let ran = run_in(cwd, &[path.as_str()], &home, &stdin);
        assert!(ran.status.success(), "{path} from {cwd:?}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "m::fails (m/m.lsc:5)\n", "{path} from {cwd:?}: {}", shown(&ran));
        assert_eq!(text(&ran.stderr), format!("lsc run: {logged}\n"), "{path} from {cwd:?}: {}", shown(&ran));
    }
    assert_eq!(entries(&home).len(), 1, "{:?}", entries(&home));
}

/// A kept entry's warnings name the files as the run that built it wrote
/// them: a run with other words takes the same program and prints its own
/// paths, from a check it runs once for those words and keeps (run.lsc,
/// `runHitFor`), so runs that alternate spellings all hit.
#[test]
fn a_kept_entrys_warnings_print_with_the_runs_own_paths() {
    let dir = scratch("path-free-warnings");
    let stdin = input(&dir);
    let home = dir.join("cache");
    std::fs::create_dir_all(dir.join("w")).unwrap();
    let source = "fn read_value() -> int: 7\n\nfn main[log](): log(read_value())\n";
    std::fs::write(dir.join("w/warn.lsc"), source).unwrap();
    let abs = dir.join("w/warn.lsc");
    let abs = abs.to_str().unwrap();
    let warned = |path: &str, logged: &str| {
        let ran = run_in(&dir, &[path], &home, &stdin);
        assert!(ran.status.success(), "{path}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "7\n", "{path}: {}", shown(&ran));
        let stderr = text(&ran.stderr);
        assert!(stderr.starts_with(&format!("lsc run: {logged}\n")), "{path}: {stderr}");
        let warning = "warning: function names are camelCase";
        let line =
            stderr.lines().find(|line| line.contains(warning)).unwrap_or_else(|| panic!("{path}: {stderr}"));
        assert!(line.starts_with(&format!("{path}:")), "{path}: {stderr}");
    };
    warned("w/warn.lsc", "cache miss");
    warned("w/warn.lsc", "cache hit");
    // Another spelling, and the same folder written other ways: each is a
    // hit of the one program, whose first run with those words checks the
    // sources again for its own warnings, which it keeps beside the others.
    for path in [abs, "w/./warn.lsc", "w//warn.lsc"] {
        warned(path, "cache hit");
        warned(path, "cache hit");
    }
    // Alternating settles: every run is a hit with its own paths.
    for path in ["w/warn.lsc", abs, "w//warn.lsc", "w/warn.lsc", abs] {
        warned(path, "cache hit");
    }
    assert_eq!(entries(&home).len(), 1, "{:?}", entries(&home));
    // `lsc build` takes the run's kept program for words with a set, and
    // prints that set; for words with none it builds, and prints its own.
    let build = |path: &str, output: &str| {
        let mut command = Command::new(lsc());
        command.arg("build").arg(path).arg("-o").arg(dir.join(output));
        environment(&mut command, &home);
        command.current_dir(&dir).stdin(std::fs::File::open(&stdin).unwrap());
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "{path}: {}", shown(&built));
        let warned: Vec<String> = text(&built.stderr)
            .lines()
            .filter(|line| line.contains("warning: function names"))
            .map(str::to_string)
            .collect();
        assert!(!warned.is_empty(), "{path}: no warning: {}", shown(&built));
        for line in &warned {
            assert!(line.starts_with(&format!("{path}:")), "{path}: {}", shown(&built));
        }
        text(&built.stderr)
    };
    let taken = build(abs, "built");
    assert!(taken.contains("lsc build: cache hit"), "{taken}");
    let fresh = build("w/../w/warn.lsc", "built-fresh");
    assert!(!fresh.contains("lsc build: cache hit"), "{fresh}");
}

/// Several sources are one program whose folder is the loader's root: by
/// relative and absolute paths, from other working folders, one entry
/// (run.lsc, `runBase`).
#[test]
fn several_sources_by_either_path_share_one_entry() {
    let dir = scratch("path-free-several");
    let stdin = input(&dir);
    let home = dir.join("cache");
    std::fs::create_dir_all(dir.join("c")).unwrap();
    std::fs::write(dir.join("c/main.lsc"), "fn main[log]():\n  log(helper())\n").unwrap();
    std::fs::write(dir.join("c/helper.lsc"), "fn helper() -> str:\n  \"helped\"\n").unwrap();
    let (main_abs, helper_abs) = (dir.join("c/main.lsc"), dir.join("c/helper.lsc"));
    let runs: [(PathBuf, [String; 2], &str); 3] = [
        (dir.clone(), ["c/main.lsc".to_string(), "c/helper.lsc".to_string()], "cache miss"),
        (dir.clone(), ["c/main.lsc".to_string(), "c/helper.lsc".to_string()], "cache hit"),
        (
            root(),
            [main_abs.to_str().unwrap().to_string(), helper_abs.to_str().unwrap().to_string()],
            "cache hit",
        ),
    ];
    for (cwd, paths, logged) in &runs {
        let ran = run_in(cwd, &[paths[0].as_str(), paths[1].as_str()], &home, &stdin);
        assert!(ran.status.success(), "{paths:?}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "helped\n", "{paths:?}: {}", shown(&ran));
        assert!(text(&ran.stderr).contains(&format!("lsc run: {logged}\n")), "{paths:?}: {}", shown(&ran));
    }
}

/// A trace never names a file by a `..` from a folder reached through a
/// link, which would lead elsewhere: a dependency beside the program is
/// named from the repository's root, which reaches it.
#[test]
fn a_trace_through_a_linked_folder_names_files_that_exist() {
    let dir = scratch("path-free-link");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let deep = dir.join("actual").join("deep");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::create_dir_all(dir.join("w").join("lib")).unwrap();
    std::os::unix::fs::symlink(&deep, dir.join("w").join("link")).unwrap();
    std::fs::write(
        deep.join("main.lsc"),
        "import util\n\nfn main[log]():\n  r = util.fails()\n  if r is util.Bad:\n    for place in r.trace(): log(place)\n",
    )
    .unwrap();
    std::fs::write(dir.join("w/lib/util.lsc"), TRACED_MODULE).unwrap();
    // The repository's root, which a file outside the program's folder is
    // named from (the amendment of Nov 25 2026, modules.lsc `rootedName`).
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let link = dir.join("w").join("link");
    let dep = format!("util={}", dir.join("w/lib").display());
    let main = link.join("main.lsc");
    let ran = run_in(&dir, &["--dep", &dep, main.to_str().unwrap()], &home, &stdin);
    assert!(ran.status.success(), "{}", shown(&ran));
    let said = text(&ran.stdout);
    let place = said
        .trim()
        .rsplit_once(" (")
        .map(|(_, p)| p.trim_end_matches(')'))
        .unwrap_or_else(|| panic!("{said}"));
    let file = place.rsplit_once(':').unwrap().0;
    assert_eq!(file, "w/lib/util.lsc", "{said}");
    let named = dir.join(file);
    assert_eq!(
        std::fs::canonicalize(&named).ok(),
        std::fs::canonicalize(dir.join("w/lib/util.lsc")).ok(),
        "{said}"
    );
}

/// `lsc build` of a program with a dependency beside its folder (as
/// a CI tool has a scanning tool) writes the same bytes by a relative path,
/// an absolute one, a relative one from another folder, and from a second
/// copy of the tree: the dependency's files are named from the
/// repository's root (one outside it by its real path), or, with no
/// `.git`, from the deepest folder that holds the program's folder and them.
#[test]
fn a_build_with_a_sibling_dependency_by_any_path_writes_the_same_bytes() {
    let home = scratch("path-free-sibling-cache");
    let tree = |top: &Path, git: bool| {
        let at = top.join("a").join("prog");
        std::fs::create_dir_all(&at).unwrap();
        std::fs::create_dir_all(top.join("a").join("lib")).unwrap();
        if git {
            std::fs::create_dir_all(top.join(".git")).unwrap();
        }
        std::fs::write(at.join("main.lsc"), TRACED_MAIN).unwrap();
        std::fs::write(at.join("deps.lsc"), "[Dep(name: \"m\", path: \"../lib\")]\n").unwrap();
        std::fs::write(top.join("a/lib/m.lsc"), TRACED_MODULE).unwrap();
    };
    let build = |cwd: &Path, source: &str, output: &Path| {
        let mut command = Command::new(lsc());
        command.arg("build").arg(source).arg("-o").arg(output);
        environment(&mut command, &home);
        command.current_dir(cwd).env("LSC_RUN_CACHE", "off");
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "build {source}: {}", shown(&built));
    };
    let said = |binary: &Path| text(&Command::new(binary).checked_output().stdout);
    // In a repository: named from its root, alike in a second checkout.
    let one = scratch("path-free-sibling");
    let two = scratch("path-free-sibling-copy");
    tree(&one, true);
    tree(&two, true);
    let out = scratch("path-free-sibling-out");
    build(&one, "a/prog/main.lsc", &out.join("rel"));
    build(&one, one.join("a/prog/main.lsc").to_str().unwrap(), &out.join("abs"));
    build(&one.join("a"), "prog/main.lsc", &out.join("other"));
    build(&two, two.join("a/prog/main.lsc").to_str().unwrap(), &out.join("copy"));
    let rel = std::fs::read(out.join("rel")).unwrap();
    for name in ["abs", "other", "copy"] {
        let got = std::fs::read(out.join(name)).unwrap();
        assert!(rel == got, "rel ({} bytes) and {name} ({} bytes) differ", rel.len(), got.len());
    }
    assert_eq!(said(&out.join("rel")), "m::fails (a/lib/m.lsc:5)\n");
    // With no `.git` above (a tree under the system's temporary folder):
    // named from the anchor, the deepest folder holding the program's folder
    // and lib, alike in two copies.
    let bare = std::env::temp_dir().join(format!("lsc-path-free-bare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bare);
    tree(&bare.join("x"), false);
    tree(&bare.join("y"), false);
    build(&bare, "x/a/prog/main.lsc", &out.join("bare-x"));
    build(&bare, bare.join("y/a/prog/main.lsc").to_str().unwrap(), &out.join("bare-y"));
    let x = std::fs::read(out.join("bare-x")).unwrap();
    assert!(x == std::fs::read(out.join("bare-y")).unwrap(), "two copies with no .git differ");
    // A folder dependency no repository names is named by its own name:
    // `m/m.lsc`, not the anchor's `lib/m.lsc`.
    assert_eq!(said(&out.join("bare-x")), "m::fails (m/m.lsc:5)\n");
    let _ = std::fs::remove_dir_all(&bare);
    // With the build cache on: a tree built with a `.git` above it, then
    // with the `.git` gone, builds afresh, as a cache-off build there does,
    // since the key holds the trace names (build_cache.lsc, `keyBytes`).
    // Under the system's temporary folder, as the bare part is, so no
    // `.git` of the checkout holding target/ is above it once its own is
    // removed.
    let cached = std::env::temp_dir().join(format!("lsc-path-free-cached-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cached);
    tree(&cached, true);
    let cache_home = scratch("path-free-sibling-cached-home");
    let cached_build = |output: &Path, cache: bool| {
        let mut command = Command::new(lsc());
        command.arg("build").arg("a/prog/main.lsc").arg("-o").arg(output);
        environment(&mut command, &cache_home);
        command.current_dir(&cached);
        if !cache {
            command.env("LSC_RUN_CACHE", "off");
        }
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "build: {}", shown(&built));
    };
    cached_build(&out.join("with-git"), true);
    assert_eq!(said(&out.join("with-git")), "m::fails (a/lib/m.lsc:5)\n");
    std::fs::remove_dir_all(cached.join(".git")).unwrap();
    cached_build(&out.join("no-git-cached"), true);
    cached_build(&out.join("no-git-fresh"), false);
    assert!(
        std::fs::read(out.join("no-git-cached")).unwrap() == std::fs::read(out.join("no-git-fresh")).unwrap(),
        "a build-cache hit gave other bytes than a fresh build with no .git"
    );
    assert_eq!(said(&out.join("no-git-cached")), "m::fails (m/m.lsc:5)\n");
    let _ = std::fs::remove_dir_all(&cached);
}

/// `lsc build` of a program whose `--dep` folder is outside its tree (as
/// a mail tool's build script built a copy of the tool with a host-picking tool's
/// folders) writes the same bytes from two folders: the
/// dependency's files are named `<dep-name>/<path-in-dep>`, never by the
/// host's path, with or without a repository around the program. With
/// `--absolute-source-paths` they keep their host paths, so the two
/// differ.
#[test]
fn a_build_with_an_outside_dep_writes_the_same_bytes_in_two_folders() {
    let home = scratch("outside-dep-cache");
    let top = std::env::temp_dir().join(format!("lsc-outside-dep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let tree = |copy: &Path, git: bool| {
        let at = copy.join("prog");
        std::fs::create_dir_all(&at).unwrap();
        std::fs::create_dir_all(copy.join("elsewhere").join("lib")).unwrap();
        if git {
            std::fs::create_dir_all(at.join(".git")).unwrap();
        }
        std::fs::write(at.join("main.lsc"), TRACED_MAIN).unwrap();
        std::fs::write(copy.join("elsewhere/lib/m.lsc"), TRACED_MODULE).unwrap();
    };
    let build = |copy: &Path, output: &Path, absolute: bool| {
        let mut command = Command::new(lsc());
        command.arg("build").arg("main.lsc").arg("--dep");
        command.arg(format!("m={}", copy.join("elsewhere/lib").display()));
        if absolute {
            command.arg("--absolute-source-paths");
        }
        command.arg("-o").arg(output);
        environment(&mut command, &home);
        command.current_dir(copy.join("prog")).env("LSC_RUN_CACHE", "off");
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "build in {}: {}", copy.display(), shown(&built));
    };
    let said = |binary: &Path| text(&Command::new(binary).checked_output().stdout);
    let out = scratch("outside-dep-out");
    for git in [false, true] {
        let (x, y) = (top.join(format!("x-{git}")), top.join(format!("y-{git}")));
        tree(&x, git);
        tree(&y, git);
        let (bx, by) = (out.join(format!("x-{git}")), out.join(format!("y-{git}")));
        build(&x, &bx, false);
        build(&y, &by, false);
        let one = std::fs::read(&bx).unwrap();
        assert!(one == std::fs::read(&by).unwrap(), "two folders differ (git: {git})");
        let host = top.to_str().unwrap().as_bytes();
        assert!(!one.windows(host.len()).any(|w| w == host), "the host path is in the binary (git: {git})");
        assert_eq!(said(&bx), "m::fails (m/m.lsc:5)\n");
        // `--absolute-source-paths`: the host path is back, so they differ.
        let (ax, ay) = (out.join(format!("abs-x-{git}")), out.join(format!("abs-y-{git}")));
        build(&x, &ax, true);
        build(&y, &ay, true);
        assert!(
            std::fs::read(&ax).unwrap() != std::fs::read(&ay).unwrap(),
            "--absolute-source-paths kept no host path (git: {git})"
        );
        assert!(said(&ax).contains(x.join("elsewhere/lib/m.lsc").to_str().unwrap()), "{}", said(&ax));
    }
    let _ = std::fs::remove_dir_all(&top);
}

/// `lsc build` of one program by a relative and an absolute path writes
/// the same bytes, a module of its own and a package lsc carries included:
/// before, its error-trace table held
/// each file's path as written.
#[test]
fn a_build_by_either_path_writes_the_same_bytes() {
    let dir = scratch("path-free-build");
    let home = dir.join("cache");
    let at = dir.join("a").join("prog");
    traced_program(&at);
    std::fs::write(
        at.join("main.lsc"),
        format!("import lsc/json\n{TRACED_MAIN}  log(json.encode<List<int>>([1]))\n"),
    )
    .unwrap();
    let build = |source: &str, output: &Path| {
        let mut command = Command::new(lsc());
        command.arg("build").arg(source).arg("-o").arg(output);
        environment(&mut command, &home);
        command.current_dir(&dir).env("LSC_RUN_CACHE", "off");
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "build {source}: {}", shown(&built));
    };
    build("a/prog/main.lsc", &dir.join("rel"));
    build(at.join("main.lsc").to_str().unwrap(), &dir.join("abs"));
    let (rel, abs) = (std::fs::read(dir.join("rel")).unwrap(), std::fs::read(dir.join("abs")).unwrap());
    assert!(rel == abs, "{} and {} bytes differ", rel.len(), abs.len());
}

/// `callerLocation()` gives a call's place as its file was written, which
/// a program prints as it likes: a program whose code names it is keyed by
/// its files as written too (compiler/lsc/run.lsc, `namesCallerLocation`),
/// so each spelling keeps its own entry and prints its own places, called
/// directly or through an imported helper. `lsc build` names an absolute
/// spelling's files from the program's root (`main.lsc`), so it takes no
/// run's entry of that spelling, and a relative one's as before.
#[test]
fn a_program_that_names_caller_location_keeps_an_entry_per_spelling() {
    let dir = scratch("path-free-caller");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let at = dir.join("loc");
    std::fs::create_dir_all(at.join("m")).unwrap();
    std::fs::write(
        at.join("main.lsc"),
        "import m\n\nfn here() -> str:\n  callerLocation()\n\nfn main[log]():\n  log(here())\n  log(m.there())\n",
    )
    .unwrap();
    std::fs::write(at.join("m/m.lsc"), "pub fn there() -> str:\n  callerLocation()\n").unwrap();
    // The program's folder is its repository, so `lsc build` of the
    // absolute spelling names it from there on any host.
    std::fs::create_dir_all(at.join(".git")).unwrap();
    let abs = at.join("main.lsc");
    let abs = abs.to_str().unwrap();
    let said = |path: &str| format!("{path}:7\n{path}:8\n");
    for (path, logged) in [
        ("loc/main.lsc", "cache miss"),
        (abs, "cache miss"),
        ("loc/main.lsc", "cache hit"),
        (abs, "cache hit"),
    ] {
        let ran = run_in(&dir, &[path], &home, &stdin);
        assert!(ran.status.success(), "{path}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), said(path), "{path}: {}", shown(&ran));
        assert!(text(&ran.stderr).contains(&format!("lsc run: {logged}\n")), "{path}: {}", shown(&ran));
    }
    for (path, output, named) in
        [("loc/main.lsc", "built-rel", "loc/main.lsc"), (abs, "built-abs", "main.lsc")]
    {
        let mut command = Command::new(lsc());
        command.arg("build").arg(path).arg("-o").arg(dir.join(output));
        environment(&mut command, &home);
        command.current_dir(&dir);
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "{path}: {}", shown(&built));
        let ran = Command::new(dir.join(output)).checked_output();
        assert_eq!(text(&ran.stdout), said(named), "{path}: the built program");
    }
}

/// A comment naming `callerLocation` (`#`, `//` or a `###` block) doesn't
/// key a program by its files as written (compiler/lsc/run.lsc,
/// `namesCallerLocation`, which reads each module as the lexer does): it
/// can't make the program print its own places, so the program keeps one
/// path-free entry and another spelling hits it. Harm: one doc comment in
/// the CI service's core put every core program on a cold build per spelling of
/// its path. A comment after code on its line is a comment too.
/// A mention in code or a string still counts, a `//`-leading line of a
/// multiline f-string included: that is string text the program prints.
#[test]
fn a_comment_naming_caller_location_keeps_the_key_path_free() {
    let dir = scratch("path-free-comment");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let at = dir.join("loc");
    std::fs::create_dir_all(at.join("m")).unwrap();
    std::fs::write(
        at.join("main.lsc"),
        "import m\n\n// Not callerLocation: it prints no place of its own.\nfn main[log]():\n  log(m.there())\n",
    )
    .unwrap();
    let comments = "# callerLocation in a hash comment\n###\ncallerLocation in a block\n###\n  // callerLocation, the old spelling\npub fn there() -> str:\n  \"there\" // callerLocation after code\n";
    std::fs::write(at.join("m/m.lsc"), comments).unwrap();
    let abs = at.join("main.lsc");
    let abs = abs.to_str().unwrap();
    for (path, logged) in
        [("loc/main.lsc", "cache miss"), (abs, "cache hit"), ("./loc/main.lsc", "cache hit")]
    {
        let ran = run_in(&dir, &[path], &home, &stdin);
        assert!(ran.status.success(), "{path}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "there\n", "{path}: {}", shown(&ran));
        assert!(text(&ran.stderr).contains(&format!("lsc run: {logged}\n")), "{path}: {}", shown(&ran));
    }
    // A mention in a string keys by the files as written, and so does a
    // call on a `//`-leading line of a multiline f-string, whose output
    // names each spelling's own file (its caller's place, in main.lsc).
    for (tag, code) in [
        ("string", "pub fn there() -> str:\n  \"there, not callerLocation\"\n"),
        ("f-string", "pub fn there() -> str:\n  f'\n    // at ${callerLocation()}\n  '\n"),
    ] {
        let home = dir.join(format!("cache-{tag}"));
        std::fs::write(at.join("m/m.lsc"), code).unwrap();
        for (path, logged) in
            [("loc/main.lsc", "cache miss"), (abs, "cache miss"), ("loc/main.lsc", "cache hit")]
        {
            let ran = run_in(&dir, &[path], &home, &stdin);
            assert!(ran.status.success(), "{tag} {path}: {}", shown(&ran));
            assert!(
                text(&ran.stderr).contains(&format!("lsc run: {logged}\n")),
                "{tag} {path}: {}",
                shown(&ran)
            );
            if tag == "f-string" {
                // The place is the caller's, in main.lsc, as this run wrote it.
                assert!(
                    text(&ran.stdout).starts_with(&format!("// at {path}:")),
                    "{tag} {path}: {}",
                    shown(&ran)
                );
            }
        }
    }
}

/// `lsc test`'s checks (lsc/testing) place a failure by `callerLocation()`:
/// a test run by a relative and then an absolute path names its own file
/// each time.
#[test]
fn a_failing_check_names_the_test_file_as_each_run_wrote_it() {
    let dir = scratch("path-free-test");
    let home = dir.join("cache");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(
        dir.join("t/x.test.lsc"),
        "import lsc/testing\n\ndescribe \"x\":\n  it \"fails\":\n    testing.expectEqual(1, 2)!\n",
    )
    .unwrap();
    let abs = dir.join("t/x.test.lsc");
    let abs = abs.to_str().unwrap();
    for path in ["t/x.test.lsc", abs, "t/x.test.lsc"] {
        let mut command = Command::new(lsc());
        command.arg("test").arg(path);
        environment(&mut command, &home);
        command.current_dir(&dir);
        let tested = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(!tested.status.success(), "{path}: {}", shown(&tested));
        let all = format!("{}{}", text(&tested.stdout), text(&tested.stderr));
        assert!(all.contains(&format!("{path}:5")), "{path}: {}", shown(&tested));
        if path != abs {
            assert!(!all.contains(&format!("{abs}:5")), "{path}: {}", shown(&tested));
        }
    }
}

/// A test build's harness gives each test its place by a `callerLocation()`
/// call of its own (compiler/lsc/test_blocks.lsc, `testMain`), which no
/// module's text holds: a plain failing `it`, with no lsc/testing, run by a
/// relative and then an absolute path, under `lsc test`, `lsc run` and
/// `lsc build`, names its own file each time (run.lsc: a test build is
/// keyed by its files as written, `runIsTestBuild`).
#[test]
fn a_plain_failing_test_names_its_file_as_each_run_wrote_it() {
    let dir = scratch("path-free-plain-test");
    let home = dir.join("cache");
    std::fs::create_dir_all(dir.join("t")).unwrap();
    std::fs::write(
        dir.join("t/y.test.lsc"),
        "error struct Bad:\n  n: int\n\nfn fails() -> int | Bad:\n  Bad(n: 1)\n\ndescribe \"y\":\n  it \"fails\":\n    _ = fails()!\n",
    )
    .unwrap();
    let abs = dir.join("t/y.test.lsc");
    let abs = abs.to_str().unwrap();
    // `lsc test`, then `lsc run` and `lsc build` of the same file: each
    // is a test build, whose `main` the parser writes, keyed as written.
    // The harness's FAIL line names the test's place, and its rerun line
    // the test's folder, each as this run wrote the path:
    // `FAIL t/y.test.lsc:8 y fails` and `rerun: lsc test t --name 'y fails'`.
    let said = |what: &str, path: &str, out: &Output| {
        assert!(!out.status.success(), "{what} {path}: {}", shown(out));
        let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
        let folder = path.strip_suffix("/y.test.lsc").unwrap();
        assert!(
            all.lines().any(|line| line == format!("FAIL {path}:8 y fails")),
            "{what} {path}: no FAIL line of its own: {}",
            shown(out)
        );
        assert!(
            all.lines().any(|line| line.trim() == format!("rerun: lsc test {folder} --name 'y fails'")),
            "{what} {path}: no rerun line of its own: {}",
            shown(out)
        );
        if path != abs {
            assert!(!all.contains(abs), "{what} {path}: another spelling's place: {}", shown(out));
        }
    };
    for path in ["t/y.test.lsc", abs, "t/y.test.lsc"] {
        let mut command = Command::new(lsc());
        command.arg("test").arg(path);
        environment(&mut command, &home);
        command.current_dir(&dir);
        said("lsc test", path, &cpu_limit::run(&mut command, LIMIT).unwrap());
    }
    let stdin = input(&dir);
    for path in ["t/y.test.lsc", abs, "t/y.test.lsc"] {
        said("lsc run", path, &run_in(&dir, &["--dev", path], &home, &stdin));
    }
    // Several named sources, the test file first, by either spelling.
    std::fs::write(dir.join("t/h.lsc"), "pub fn helper() -> int:\n  1\n").unwrap();
    let h_abs = dir.join("t/h.lsc");
    let h_abs = h_abs.to_str().unwrap();
    for (path, other) in [("t/y.test.lsc", "t/h.lsc"), (abs, h_abs), ("t/y.test.lsc", "t/h.lsc")] {
        said("lsc run (several)", path, &run_in(&dir, &["--dev", path, other], &home, &stdin));
    }
    for (path, output) in [("t/y.test.lsc", "y-rel"), (abs, "y-abs")] {
        let mut command = Command::new(lsc());
        command.arg("build").arg("--dev").arg(path).arg("-o").arg(dir.join(output));
        environment(&mut command, &home);
        command.current_dir(&dir);
        let built = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(built.status.success(), "lsc build {path}: {}", shown(&built));
        said("the built", path, &Command::new(dir.join(output)).checked_output());
    }
}

/// The run's check of a kept program for its own warnings (run.lsc,
/// `runHitFor`) as a check child of a miss: started for a new spelling of
/// a warned program, it is waited for; `step` runs once it is seen.
fn refresh_with(dir: &Path, step: impl FnOnce(u32)) -> (Output, bool) {
    let stdin = input(dir);
    let home = dir.join("cache");
    let mut command = Command::new(lsc());
    // A spelling with `//`, whose warnings name the file as written: the
    // run checks the sources again for them (run.lsc, `runHitFor`), where
    // a plain spelling would take the kept set moved (`runWarningsMoved`).
    let source = format!("{}/w//warned.lsc", dir.display());
    command.arg("run").arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    environment(&mut command, &home);
    refresh_run(&mut command, step)
}

/// `refresh_with`'s run of `command`: lsc, or a stand-in for one. Where
/// lsc ends before any child is seen, as a crash at its start would, it
/// is reaped at once, and a fault signal fails the test then
/// (`cpu_limit::check_fault`), not at the 120 s limit.
fn refresh_run(command: &mut Command, step: impl FnOnce(u32)) -> (Output, bool) {
    let mut running = command.spawn().unwrap();
    let start = Instant::now();
    let in_check = loop {
        if running.try_wait().unwrap().is_some() {
            break false;
        }
        let words: Vec<String> = children_now(running.id()).iter().map(|pid| command_line(*pid)).collect();
        if words.iter().any(|w| w.split(' ').nth(1) == Some("check")) {
            break true;
        }
        if words.iter().any(|w| {
            !w.is_empty() && w.split(' ').nth(1) != Some("run") && w.split(' ').nth(1) != Some("check")
        }) {
            break false;
        }
        assert!(start.elapsed().as_secs() < 120, "lsc started no child");
        std::thread::sleep(Duration::from_millis(1));
    };
    if in_check {
        step(running.id());
    }
    let output = running.wait_with_output().unwrap();
    // A crash of lsc fails here, as `cpu_limit::run` fails one: its callers check only for a failure.
    cpu_limit::check_fault(lsc().as_os_str(), &output);
    (output, in_check)
}

/// A warned program kept from a run by its relative path (`edited_program`,
/// whose `main` holds a capability it never uses).
fn warned_and_kept(dir: &Path, out: &Path) {
    std::fs::create_dir_all(dir.join("w")).unwrap();
    std::fs::write(dir.join("w/warned.lsc"), edited_program("fs", "ran", out)).unwrap();
    let ran = run_in(dir, &["w/warned.lsc"], &dir.join("cache"), &input(dir));
    assert!(ran.status.success() && text(&ran.stderr).contains("lsc run: cache miss\n"), "{}", shown(&ran));
    let _ = std::fs::remove_file(out);
}

/// A SIGTERM to lsc while it checks a kept program for a new spelling's
/// warnings stops the run there: no build and no program start after it.
#[test]
fn a_stop_during_the_warning_check_starts_nothing() {
    for attempt in 0..3 {
        let dir = scratch(&format!("path-free-stop-{attempt}"));
        let out = work_dir(&dir).join("out.txt");
        warned_and_kept(&dir, &out);
        let (ran, in_check) = refresh_with(&dir, |pid| {
            assert_eq!(kill(pid as i32, 15), 0);
        });
        if !in_check {
            continue;
        }
        assert!(!ran.status.success(), "{}", shown(&ran));
        assert!(!text(&ran.stdout).contains("ran"), "the program started: {}", shown(&ran));
        assert!(!out.exists(), "{}", shown(&ran));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!out.exists(), "something started after the stop: {}", shown(&ran));
        return;
    }
    panic!("never saw the warning check's child");
}

/// A source edited while lsc checks a kept program for a new spelling's
/// warnings: the set is not kept under the old key, and the run builds and
/// runs the edited text.
#[test]
fn an_edit_during_the_warning_check_keeps_no_set() {
    for attempt in 0..3 {
        let dir = scratch(&format!("path-free-edit-{attempt}"));
        let out = work_dir(&dir).join("out.txt");
        warned_and_kept(&dir, &out);
        let metas = kept_metas(&dir.join("cache"));
        let source = dir.join("w/warned.lsc");
        let (ran, in_check) = refresh_with(&dir, |_| {
            let next = dir.join("w/warned.next");
            std::fs::write(&next, edited_program("fs", "edited", &out)).unwrap();
            std::fs::rename(&next, &source).unwrap();
        });
        if !in_check {
            continue;
        }
        assert!(ran.status.success(), "{}", shown(&ran));
        assert!(text(&ran.stdout).starts_with("edited\n"), "the old program ran: {}", shown(&ran));
        let abs = source.to_str().unwrap().to_string();
        for meta in &metas {
            let kept = std::fs::read(meta).unwrap();
            assert!(!text(&kept).contains(&abs), "{meta:?} took the edit's check: {}", text(&kept));
        }
        return;
    }
    panic!("never saw the warning check's child");
}

/// A line moved from the end of a module's first file to the start of its
/// second leaves the module's text as it was, and, since each file starts
/// at a line slot of its own, its files' first lines too: the run cache's key holds
/// each file's lines (compiler/lsc/run.lsc, `runKey`, `Loaded.sizes`), so
/// the run misses and prints the moved call's new place, not the kept
/// program's old one.
#[test]
fn a_line_moved_to_the_next_file_misses_the_run_cache() {
    let dir = scratch("file-boundary");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let work = dir.join("program");
    std::fs::create_dir_all(work.join("spot")).unwrap();
    std::fs::write(work.join("main.lsc"), "import spot\n\nfn main[log]():\n  log(spot.there())\n").unwrap();
    let place = "pub fn place() -> str:\n  callerLocation()\n\n";
    let moved = "pub fn there() -> str: place()\n";
    let other = "pub fn other() -> str:\n  \"b\"\n";
    std::fs::write(work.join("spot/a.lsc"), format!("{place}{moved}")).unwrap();
    std::fs::write(work.join("spot/b.lsc"), other).unwrap();
    let said = |logged: &str, at: &str| {
        let ran = run_in(&work, &["main.lsc"], &home, &stdin);
        assert!(ran.status.success(), "{logged}: {}", shown(&ran));
        assert!(text(&ran.stdout).trim_end().ends_with(at), "{logged}, want {at}: {}", shown(&ran));
        let line = format!("lsc run: {logged}\n");
        assert!(text(&ran.stderr).contains(&line), "want {line:?}: {}", shown(&ran));
    };
    said("cache miss", "spot/a.lsc:4");
    said("cache hit", "spot/a.lsc:4");
    std::fs::write(work.join("spot/a.lsc"), place).unwrap();
    std::fs::write(work.join("spot/b.lsc"), format!("{moved}{other}")).unwrap();
    said("cache miss", "spot/b.lsc:1");
}

/// `lsc run --dev` lowers only what its build reaches: a lowering gap in a function `main` never calls,
/// an `int128` made a float, doesn't stop the run. A prod `lsc run` and a
/// plain `lsc build` cut too, by default,
/// so both build where the gap would refuse a whole build. Each way to build
/// every function refuses it, as a build of its own and not a hit of a cut
/// build's entry (the run and build caches' keys hold the cut): a dev run
/// under `LSC_REACHED_ONLY=off`, a prod run and a plain build under
/// `LSC_BUILD_REACHED=off`, and `lsc build --all-functions`. The default's
/// kill switch leaves the dev run's cut and an explicit `--reached-only`
/// alone.
#[test]
fn a_run_lowers_only_what_it_reaches_unless_reached_only_is_off() {
    let dir = scratch("reached");
    let stdin = input(&dir);
    let home = dir.join("home");
    let source = dir.join("gap.lsc");
    std::fs::write(
        &source,
        "fn unreached() -> float64:\n  0.to(int128, wrap).to(float64)\n\nfn main[log]():\n  log(\"ok\")\n",
    )
    .unwrap();
    let path = source.to_str().unwrap();
    let gap = "lsc has no `int128` to a float yet";
    let off = [("LSC_BUILD_REACHED", "off")];
    let cut = run(lsc(), &["--dev", path], &home, &stdin, &[]);
    assert!(cut.status.success(), "the cut run: {}", shown(&cut));
    assert_eq!(text(&cut.stdout), "ok\n", "the cut run: {}", shown(&cut));
    let whole = run(lsc(), &["--dev", path], &home, &stdin, &[("LSC_REACHED_ONLY", "off")]);
    assert!(!whole.status.success(), "LSC_REACHED_ONLY=off ran: {}", shown(&whole));
    assert!(text(&whole.stderr).contains(gap), "LSC_REACHED_ONLY=off: {}", shown(&whole));
    let dev_off = run(lsc(), &["--dev", path], &home, &stdin, &off);
    assert_eq!(text(&dev_off.stdout), "ok\n", "a dev run under LSC_BUILD_REACHED=off: {}", shown(&dev_off));
    let prod = run(lsc(), &[path], &home, &stdin, &[]);
    assert!(prod.status.success(), "a prod lsc run, which cuts by default: {}", shown(&prod));
    assert_eq!(text(&prod.stdout), "ok\n", "a prod lsc run: {}", shown(&prod));
    let prod_off = run(lsc(), &[path], &home, &stdin, &off);
    assert!(
        !prod_off.status.success(),
        "a prod lsc run under LSC_BUILD_REACHED=off ran: {}",
        shown(&prod_off)
    );
    assert!(
        text(&prod_off.stderr).contains(gap),
        "a prod lsc run under LSC_BUILD_REACHED=off: {}",
        shown(&prod_off)
    );
    let again = run(lsc(), &["--dev", path], &home, &stdin, &[]);
    assert_eq!(text(&again.stdout), "ok\n", "the cut run again: {}", shown(&again));
    let build = |extra: &[&str], env: &[(&str, &str)], out: &str| -> Output {
        let mut command = Command::new(lsc());
        command.arg("build").args(extra).arg(path).arg("-o").arg(dir.join(out));
        environment(&mut command, &home);
        for (name, value) in env {
            command.env(name, value);
        }
        command.checked_output()
    };
    let plain = build(&[], &[], "plain");
    assert!(plain.status.success(), "a plain lsc build, which cuts by default: {}", shown(&plain));
    let cut_build = build(&["--reached-only"], &[], "cut");
    assert!(cut_build.status.success(), "lsc build --reached-only: {}", shown(&cut_build));
    let flagged_off = build(&["--reached-only"], &off, "flagged-off");
    assert!(
        flagged_off.status.success(),
        "lsc build --reached-only under LSC_BUILD_REACHED=off: {}",
        shown(&flagged_off)
    );
    for (extra, env, out, what) in [
        (&["--all-functions"][..], &[][..], "all", "lsc build --all-functions"),
        (&[][..], &off[..], "off", "a plain lsc build under LSC_BUILD_REACHED=off"),
    ] {
        let whole_build = build(extra, env, out);
        assert!(!whole_build.status.success(), "{what} built: {}", shown(&whole_build));
        assert!(text(&whole_build.stderr).contains(gap), "{what}: {}", shown(&whole_build));
    }
}

/// `LSC_REACHED_ONLY=verify` on `lsc run --dev` builds again, as `lsc
/// test` does: a run cache hit would start no build child, so nothing
/// would be compared. The passing build's verify line reaches the run's
/// standard error.
#[test]
fn a_verified_dev_run_builds_and_says_it_verified() {
    let dir = scratch("reached-verify-run");
    let stdin = input(&dir);
    let home = dir.join("home");
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("lib/lib.lsc"),
        "pub fn used() -> int:\n  3\n\npub fn unreached(xs: List<int>) -> int:\n  pick = (a, b) => if a > b: a else: b\n  let best = 0\n  for x in xs:\n    now best = pick(best, x)\n  best\n",
    )
    .unwrap();
    let source = dir.join("main.lsc");
    std::fs::write(&source, "import lib\n\nfn main[log]():\n  log(lib.used())\n").unwrap();
    let path = source.to_str().unwrap();
    let warm = run(lsc(), &["--dev", path], &home, &stdin, &[]);
    assert!(warm.status.success(), "the warm run: {}", shown(&warm));
    let verified = run(
        lsc(),
        &["--dev", path],
        &home,
        &stdin,
        &[("LSC_REACHED_ONLY", "verify"), ("LSC_RUN_CACHE_LOG", "1")],
    );
    assert!(verified.status.success(), "the verified run: {}", shown(&verified));
    assert_eq!(text(&verified.stdout), "3\n", "the verified run: {}", shown(&verified));
    let said = text(&verified.stderr);
    assert!(
        said.contains("lsc run: cache off: LSC_REACHED_ONLY=verify\n"),
        "the run cache stayed on: {said}"
    );
    assert!(
        said.contains("lsc reached-only verify: ") && said.contains(" 0 differences"),
        "no verify line from the run's build: {said}"
    );
}

/// A prod `lsc run`, the plain form, under `LSC_REACHED_ONLY=verify` takes
/// the full check, which has no reached check to compare: no verify line
/// on its standard error, and the run cache stays on, so a second run is a
/// hit (main red at 24715d24: tools tests that start `lsc run` under the
/// hourly verify run saw the line and timed out rebuilding). Under
/// `LSC_REACHED_CHECK=auto` it compares, as the test form does.
#[test]
fn a_verified_prod_run_keeps_its_cache_and_prints_no_verify_line() {
    let dir = scratch("reached-verify-prod");
    let stdin = input(&dir);
    let home = dir.join("home");
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(
        dir.join("lib/lib.lsc"),
        "pub fn used() -> int:\n  3\n\npub fn unreached() -> int:\n  4\n",
    )
    .unwrap();
    let source = dir.join("main.lsc");
    std::fs::write(&source, "import lib\n\nfn main[log]():\n  log(lib.used())\n").unwrap();
    let path = source.to_str().unwrap();
    let verify = [("LSC_REACHED_ONLY", "verify"), ("LSC_RUN_CACHE_LOG", "1")];
    let first = run(lsc(), &[path], &home, &stdin, &verify);
    assert!(first.status.success(), "the first prod run: {}", shown(&first));
    assert_eq!(text(&first.stdout), "3\n", "the first prod run: {}", shown(&first));
    let said = text(&first.stderr);
    assert!(!said.contains("lsc reached-only verify"), "a prod run compared its checks: {said}");
    assert!(!said.contains("cache off: LSC_REACHED_ONLY=verify"), "a prod run left the run cache: {said}");
    let second = run(lsc(), &[path], &home, &stdin, &verify);
    assert!(second.status.success(), "the second prod run: {}", shown(&second));
    let again = text(&second.stderr);
    assert!(!again.contains("lsc reached-only verify"), "the second prod run compared: {again}");
    assert!(again.contains("lsc run: cache hit"), "the second prod run was no cache hit: {again}");
    let auto = run(
        lsc(),
        &[path],
        &home,
        &stdin,
        &[("LSC_REACHED_ONLY", "verify"), ("LSC_REACHED_CHECK", "auto"), ("LSC_RUN_CACHE_LOG", "1")],
    );
    assert!(auto.status.success(), "the prod run under LSC_REACHED_CHECK=auto: {}", shown(&auto));
    let auto_said = text(&auto.stderr);
    assert!(
        auto_said.contains("lsc reached-only verify: ") && auto_said.contains(" 0 differences"),
        "a prod run under LSC_REACHED_CHECK=auto did not compare: {auto_said}"
    );
}

/// A program that narrows a capability only in a function `main` never
/// calls runs under the cut, its calls passing what their callees take
/// (a design that keeps the dropped functions'
/// nodes). This program also ran under the first version, which blanked
/// them; the case that version broke, a release tool's end-to-end test,
/// is checked by the tools_programs release cases, which build it with
/// `lsc test` and so with the cut.
#[test]
fn a_cut_run_that_narrows_only_in_unreached_code_runs() {
    let dir = scratch("reached-narrow");
    let stdin = input(&dir);
    let home = dir.join("home");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let source = dir.join("narrow.lsc");
    std::fs::write(
        &source,
        concat!(
            "fn save[fs.write](path: str, text: str) -> null | IoError:\n",
            "  await fs.writeText(path, text)!\n",
            "  null\n",
            "\n",
            "fn unreached[fs](dir: str) -> null | IoError:\n",
            "  r <= save[fs.under(dir)](dir + \"/b.txt\", \"b\")\n",
            "  r!\n",
            "  null\n",
            "\n",
            "fn main[log, fs, args]() -> null | IoError:\n",
            "  dir = args.list().get(0) ?: \"\"\n",
            "  r <= save(dir + \"/a.txt\", \"a\")\n",
            "  r!\n",
            "  log(\"ok\")\n",
            "  null\n",
        ),
    )
    .unwrap();
    let ran =
        run(lsc(), &["--dev", source.to_str().unwrap(), "--", out.to_str().unwrap()], &home, &stdin, &[]);
    assert!(ran.status.success(), "the cut run: {}", shown(&ran));
    assert_eq!(text(&ran.stdout), "ok\n", "the cut run: {}", shown(&ran));
    assert_eq!(std::fs::read_to_string(out.join("a.txt")).unwrap(), "a");
}

/// `/var/tmp/lsc-<uid>` for this process's real uid (compiler/lsc/run.lsc,
/// `confinedScratchRoot`).
fn confined_scratch_root() -> PathBuf {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("Uid:")).unwrap();
    PathBuf::from(format!("/var/tmp/lsc-{}", line.split_whitespace().nth(1).unwrap()))
}

/// `lsc run --os-sandbox` with a cache home it cannot write (a CI that
/// runs with a read-only home): it says it builds without the cache,
/// builds once in a fresh folder in `/var/tmp/lsc-<uid>`, a fixed folder
/// every confined start makes and leaves out, runs the program from it and removes it
/// (compiler/lsc/run.lsc, `buildScratchDir` and `confinedScratchIn`). It builds in `TMPDIR` only where `/var/tmp/lsc-<uid>` cannot be made
/// (`a_fixed_folder_that_cannot_be_made_builds_once_in_tmpdir`). Before that change the run
/// refused: "`--os-sandbox` builds in lsc's own folder, ...". Under cargo
/// the confined run's cache home is the one `XDG_CACHE_HOME` names
/// (compiler/lsc/cache.lsc), so this test makes that one read-only.
/// Other runs on the host share `/var/tmp/lsc-<uid>`, so the check is
/// that the run leaves nothing there: no entry that was not there before
/// the run is there after it.
#[test]
fn a_confined_run_with_a_read_only_cache_home_builds_once_in_var_tmp_lsc_uid() {
    if !landlock_here() {
        eprintln!(
            "a_confined_run_with_a_read_only_cache_home_builds_once_in_var_tmp_lsc_uid: skipped: no Landlock"
        );
        return;
    }
    let compiler = lsc();
    let dir = scratch("sandbox-read-only-home");
    let stdin = input(&dir);
    let home = dir.join("cache");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o555)).unwrap();
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let root = confined_scratch_root();
    let names = || -> std::collections::BTreeSet<std::ffi::OsString> {
        match std::fs::read_dir(&root) {
            Ok(read) => read.map(|e| e.unwrap().file_name()).collect(),
            Err(_) => Default::default(),
        }
    };
    let before = names();
    let source = dir.join("ro.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"ran\")\n").unwrap();
    let ran = run(
        compiler,
        &["--os-sandbox", source.to_str().unwrap()],
        &home,
        &stdin,
        &[("TMPDIR", tmp.to_str().unwrap())],
    );
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "ran\n", "{}", shown(&ran));
    assert!(text(&ran.stderr).contains("building without the cache"), "{}", shown(&ran));
    assert!(!text(&ran.stderr).contains("`--os-sandbox` builds in"), "{}", shown(&ran));
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "the run left {left:?} in TMPDIR: {}", shown(&ran));
    assert!(std::fs::read_dir(&home).unwrap().next().is_none(), "the run wrote in the read-only cache home");
    let info = std::fs::symlink_metadata(&root).unwrap();
    assert!(info.is_dir(), "{} is a folder", root.display());
    assert_eq!(info.permissions().mode() & 0o7777, 0o700);
    let after = names();
    let kept: Vec<_> = after.difference(&before).collect();
    assert!(kept.is_empty(), "the run left {kept:?} in {}: {}", root.display(), shown(&ran));
}

/// A run takes its program and grants only as its build child wrote them:
/// the child signs the grants file and
/// the program's SHA-256 with a key that reaches it on a pipe
/// (`--main-grants-keyed`), and the run refuses, running nothing, where a
/// write in the build's folder changed either, as a confined program of
/// an lsc from before that change could in `/var/tmp/lsc-<uid>`. The writes
/// come from run.lsc's test hook (`LSC_TEST_RUN_TAMPER`, `runTamper`):
/// "grants" (an added grant), "unkeyed" (a fresh grants file with no MAC)
/// and "program" after the build, "late" just before a confined
/// start. Without the suite's `LSC_TEST_COMPILER`, the hook does nothing.
#[test]
fn a_program_or_grants_changed_after_the_build_never_run() {
    let landlock = landlock_here();
    for (point, sandboxed, under_test) in [
        ("grants", false, true),
        ("unkeyed", false, true),
        ("program", false, true),
        ("late", true, true),
        ("program", false, false),
    ] {
        if sandboxed && !landlock {
            eprintln!("a_program_or_grants_changed_after_the_build_never_run: {point}: skipped: no Landlock");
            continue;
        }
        let dir = scratch(&format!("tamper-{point}-{under_test}"));
        let source = dir.join("tamper.lsc");
        std::fs::write(&source, "fn main[log]():\n  log(\"ran\")\n").unwrap();
        let home = dir.join("cache");
        let stdin = input(&dir);
        let mut command = Command::new(lsc());
        command.arg("run");
        if sandboxed {
            command.arg("--os-sandbox");
        }
        command.arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
        environment(&mut command, &home);
        command.env("LSC_RUN_CACHE", "off");
        command.env("LSC_TEST_RUN_TAMPER", point);
        if under_test {
            command.env("LSC_TEST_COMPILER", lsc());
        } else {
            command.env_remove("LSC_TEST_COMPILER");
        }
        let ran = cpu_limit::run(&mut command, LIMIT).unwrap();
        if !under_test {
            assert!(ran.status.success(), "{point} stray: {}", shown(&ran));
            assert_eq!(text(&ran.stdout), "ran\n", "{point} stray: {}", shown(&ran));
            continue;
        }
        assert!(!ran.status.success(), "{point}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "", "{point}: the changed program ran: {}", shown(&ran));
        assert!(
            text(&ran.stderr).contains("changed between its build and its start, so nothing runs"),
            "{point}: {}",
            shown(&ran)
        );
    }
}

/// A run cache that opens but takes no new folder, as a read-only home
/// whose cache folders an earlier run made (a CI's steps, under
/// `ProtectHome=read-only`, where lsc-f5d7f374 failed every miss with
/// "cannot create a build directory: ... (EROFS)"), builds once in a
/// scratch folder and keeps nothing (run.lsc, `runMiss` and `runUnkept`):
/// with and without `--os-sandbox`, and for `lsc test` (tester.lsc). The
/// cache sets its own folder's mode, so a test can't make it read-only:
/// run.lsc's hook (`LSC_TEST_RUN_BUILD_DIR=fail`, `buildDirBase`) makes the
/// miss's build folder fail as it does there.
#[test]
fn a_run_cache_that_takes_no_new_folder_builds_once_and_keeps_nothing() {
    for confined in [false, true] {
        if confined && !landlock_here() {
            eprintln!(
                "a_run_cache_that_takes_no_new_folder_builds_once_and_keeps_nothing: confined: skipped: no Landlock"
            );
            continue;
        }
        let compiler = lsc();
        let dir = scratch(&format!("cache-no-new-folder-{confined}"));
        let stdin = input(&dir);
        let home = dir.join("cache");
        let flag: &[&str] = if confined { &["--os-sandbox"] } else { &[] };
        let source = dir.join("missed.lsc");
        std::fs::write(&source, "fn main[log]():\n  log(\"missed\")\n").unwrap();
        let test_file = dir.join("x.test.lsc");
        std::fs::write(
            &test_file,
            "import lsc/testing\n\ndescribe \"x\":\n  it \"holds\":\n    testing.expectEqual(1, 1)!\n",
        )
        .unwrap();
        // An `lsc/tmp/` that exists and takes no new entry, as on a read-only
        // home (the cache leaves a 0500 folder's mode as it is): the
        // unconfined build then goes on to `TMPDIR` (`buildScratchDir`).
        if !confined {
            std::fs::create_dir_all(home.join("lsc").join("tmp")).unwrap();
            std::fs::set_permissions(home.join("lsc"), std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::set_permissions(home.join("lsc").join("tmp"), std::fs::Permissions::from_mode(0o500))
                .unwrap();
        }
        let hook = [("LSC_TEST_COMPILER", compiler.to_str().unwrap()), ("LSC_TEST_RUN_BUILD_DIR", "fail")];
        let words: Vec<&str> = flag.iter().copied().chain([source.to_str().unwrap()]).collect();
        let ran = run(compiler, &words, &home, &stdin, &hook);
        assert!(ran.status.success(), "{confined}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "missed\n", "{confined}: {}", shown(&ran));
        assert!(
            !text(&ran.stderr).contains("error: cannot create a build directory"),
            "{confined}: {}",
            shown(&ran)
        );
        assert!(text(&ran.stderr).contains("cannot keep the build"), "{confined}: {}", shown(&ran));
        if !confined {
            let mut tested = Command::new(compiler);
            tested.arg("test").arg(&test_file).stdin(std::fs::File::open(&stdin).unwrap());
            environment(&mut tested, &home);
            for (name, value) in hook {
                tested.env(name, value);
            }
            let tested = cpu_limit::run(&mut tested, LIMIT).unwrap();
            std::fs::set_permissions(home.join("lsc").join("tmp"), std::fs::Permissions::from_mode(0o700))
                .unwrap();
            assert!(tested.status.success(), "lsc test: {}", shown(&tested));
            assert!(
                text(&tested.stderr).contains("lsc test: cannot keep the build: "),
                "lsc test: {}",
                shown(&tested)
            );
            assert!(!tested_said(&tested).contains("(does not build)"), "lsc test: {}", shown(&tested));
        }
    }
}

/// Where `/var/tmp/lsc-<uid>` is missing and cannot be made, as in a fresh
/// `PrivateTmp` whose first confined program was started by an lsc from
/// before that change (a CI step), a confined run on a read-only
/// home builds once in a fresh private folder in `TMPDIR` and keeps
/// nothing (run.lsc, `buildScratchDir`). The fixed folder is a test's own here
/// (`LSC_TEST_CONFINED_SCRATCH_ROOT`), under a folder that takes no entry.
#[test]
fn a_fixed_folder_that_cannot_be_made_builds_once_in_tmpdir() {
    if !landlock_here() {
        eprintln!("a_fixed_folder_that_cannot_be_made_builds_once_in_tmpdir: skipped: no Landlock");
        return;
    }
    let compiler = lsc();
    let dir = scratch("fixed-folder-unmade");
    let stdin = input(&dir);
    let home = dir.join("cache");
    std::fs::create_dir_all(&home).unwrap();
    let closed = dir.join("closed");
    std::fs::create_dir_all(&closed).unwrap();
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let source = dir.join("unmade.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"ran\")\n").unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o555)).unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o555)).unwrap();
    let root = closed.join("lsc-root");
    let ran = run(
        compiler,
        &["--os-sandbox", source.to_str().unwrap()],
        &home,
        &stdin,
        &[
            ("TMPDIR", tmp.to_str().unwrap()),
            ("LSC_TEST_COMPILER", compiler.to_str().unwrap()),
            ("LSC_TEST_CONFINED_SCRATCH_ROOT", root.to_str().unwrap()),
        ],
    );
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ran.status.success(), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "ran\n", "{}", shown(&ran));
    assert!(!root.exists(), "{}", shown(&ran));
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.is_empty(), "the run left {left:?} in TMPDIR: {}", shown(&ran));
}

/// What `lsc test` said: its standard output and error.
fn tested_said(tested: &Output) -> String {
    format!("{}{}", text(&tested.stdout), text(&tested.stderr))
}

/// Several confined runs at once on a read-only home, with the fixed folder
/// missing, each make or find it and run: a make that finds it made is no
/// failure, and the folder is 0700 whichever run made it (run.lsc,
/// `confinedScratchIn`).
#[test]
fn confined_runs_at_once_share_the_fixed_folder_they_make() {
    if !landlock_here() {
        eprintln!("confined_runs_at_once_share_the_fixed_folder_they_make: skipped: no Landlock");
        return;
    }
    let compiler = lsc();
    let dir = scratch("fixed-folder-race");
    let home = dir.join("cache");
    std::fs::create_dir_all(&home).unwrap();
    let root = dir.join("open").join("lsc-root");
    std::fs::create_dir_all(dir.join("open")).unwrap();
    let mut sources = Vec::new();
    for n in 0..4 {
        let source = dir.join(format!("race{n}.lsc"));
        std::fs::write(&source, format!("fn main[log]():\n  log(\"ran {n}\")\n")).unwrap();
        sources.push(source);
    }
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o555)).unwrap();
    let outputs: Vec<Output> = std::thread::scope(|threads| {
        let started: Vec<_> = sources
            .iter()
            .map(|source| {
                let (home, root, dir) = (&home, &root, &dir);
                threads.spawn(move || {
                    let own = dir.join(source.file_stem().unwrap());
                    std::fs::create_dir_all(&own).unwrap();
                    let stdin = input(&own);
                    run(
                        compiler,
                        &["--os-sandbox", source.to_str().unwrap()],
                        home,
                        &stdin,
                        &[
                            ("LSC_TEST_COMPILER", compiler.to_str().unwrap()),
                            ("LSC_TEST_CONFINED_SCRATCH_ROOT", root.to_str().unwrap()),
                        ],
                    )
                })
            })
            .collect();
        started.into_iter().map(|t| t.join().unwrap()).collect()
    });
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (n, ran) in outputs.iter().enumerate() {
        assert!(ran.status.success(), "run {n}: {}", shown(ran));
        assert_eq!(text(&ran.stdout), format!("ran {n}\n"), "run {n}: {}", shown(ran));
    }
    assert_eq!(mode(&root), 0o700);
}

/// On Linux a confined run starts its build from the bytes it checked last,
/// sealed in a memfd, so a program
/// written over the build's file after that check never runs: run.lsc's
/// test hook (`LSC_TEST_RUN_TAMPER=checked`, `runTamper`) copies another
/// program over it there, and the run still prints the original's line.
/// The kill switch, `LSC_RUN_START_IMAGE=off`, starts by path as before,
/// where the copy runs: what the memfd start closes.
#[test]
fn a_program_written_after_the_last_check_never_runs_under_the_memfd_start() {
    if !landlock_here() {
        eprintln!(
            "a_program_written_after_the_last_check_never_runs_under_the_memfd_start: skipped: no Landlock"
        );
        return;
    }
    let dir = scratch("checked-swap");
    let home = dir.join("cache");
    let stdin = input(&dir);
    let other_source = dir.join("other.lsc");
    std::fs::write(&other_source, "fn main[log]():\n  log(\"swapped\")\n").unwrap();
    let other = dir.join("other");
    let mut build = Command::new(lsc());
    build.arg(&other_source).arg("-o").arg(&other);
    environment(&mut build, &home);
    let built = cpu_limit::run(&mut build, LIMIT).unwrap();
    assert!(built.status.success(), "{}", shown(&built));
    let source = dir.join("original.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"original\")\n").unwrap();
    for (switch, want) in [("on", "original\n"), ("off", "swapped\n")] {
        let mut command = Command::new(lsc());
        command.arg("run").arg("--os-sandbox").arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
        environment(&mut command, &home);
        command.env("LSC_RUN_CACHE", "off");
        command.env("LSC_TEST_COMPILER", lsc());
        command.env("LSC_TEST_RUN_TAMPER", "checked");
        command.env("LSC_TEST_RUN_TAMPER_WITH", &other);
        if switch == "off" {
            command.env("LSC_RUN_START_IMAGE", "off");
        } else {
            command.env_remove("LSC_RUN_START_IMAGE");
        }
        let ran = cpu_limit::run(&mut command, LIMIT).unwrap();
        assert!(ran.status.success(), "{switch}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), want, "{switch}: {}", shown(&ran));
    }
}

/// A kept program of the run cache is checked again just before it starts
/// by its path (run.lsc, `keptAsChecked`): its sealed identity, one name.
/// run.lsc's test hook (`LSC_TEST_RUN_TAMPER=kept`, `keptTamper`) writes
/// another program over the kept one, in place, after the hit's check, before
/// that one, at each start: the hit is then a miss, the run builds and keeps the
/// program again, the copy goes over that one too, and the run fails,
/// saying so; the copy never runs. With and without `--os-sandbox`. The run
/// after it, without the hook, finds the copy changed since its install,
/// builds again and runs the original.
#[test]
fn a_kept_program_written_after_its_check_never_runs() {
    let ways: &[bool] = if landlock_here() { &[false, true] } else { &[false] };
    for &sandboxed in ways {
        let dir = scratch(&format!("kept-swap-{sandboxed}"));
        let home = dir.join("cache");
        let stdin = input(&dir);
        let other_source = dir.join("other.lsc");
        std::fs::write(&other_source, "fn main[log]():\n  log(\"swapped\")\n").unwrap();
        let other = dir.join("other");
        let mut build = Command::new(lsc());
        build.arg(&other_source).arg("-o").arg(&other);
        environment(&mut build, &home);
        let built = cpu_limit::run(&mut build, LIMIT).unwrap();
        assert!(built.status.success(), "{}", shown(&built));
        let source = dir.join("original.lsc");
        std::fs::write(&source, "fn main[log]():\n  log(\"original\")\n").unwrap();
        let run = |tamper: bool| {
            let mut command = Command::new(lsc());
            command.arg("run");
            if sandboxed {
                command.arg("--os-sandbox");
            }
            command.arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
            environment(&mut command, &home);
            command.env("LSC_RUN_CACHE_LOG", "1");
            command.env("LSC_TEST_COMPILER", lsc());
            if tamper {
                command.env("LSC_TEST_RUN_TAMPER", "kept");
                command.env("LSC_TEST_RUN_TAMPER_WITH", &other);
            } else {
                command.env_remove("LSC_TEST_RUN_TAMPER");
            }
            cpu_limit::run(&mut command, LIMIT).unwrap()
        };
        let first = run(false);
        assert!(first.status.success(), "{sandboxed}: the first run: {}", shown(&first));
        assert_eq!(text(&first.stdout), "original\n", "{sandboxed}: {}", shown(&first));
        let swapped = run(true);
        assert_eq!(text(&swapped.stdout), "", "{sandboxed}: the copy ran: {}", shown(&swapped));
        assert!(!swapped.status.success(), "{sandboxed}: {}", shown(&swapped));
        let said = text(&swapped.stderr);
        assert!(said.contains("cache miss: the kept program"), "{sandboxed}: {said}");
        assert!(said.contains("changed after its check, before it started"), "{sandboxed}: {said}");
        let after = run(false);
        assert!(after.status.success(), "{sandboxed}: the run after: {}", shown(&after));
        assert_eq!(text(&after.stdout), "original\n", "{sandboxed}: {}", shown(&after));
    }
}

/// A memfd start that fails for any reason but the confined process's
/// is a refusal that names its cause
/// and the kill switch, and the program never starts by path: run.lsc's
/// test hook (`LSC_TEST_RUN_TAMPER=image-script`, `runImageTamper`) puts
/// `#!` before the image's bytes, which the runtime refuses.
#[test]
fn an_image_start_that_fails_otherwise_refuses_and_never_starts_by_path() {
    if !landlock_here() {
        eprintln!(
            "an_image_start_that_fails_otherwise_refuses_and_never_starts_by_path: skipped: no Landlock"
        );
        return;
    }
    let dir = scratch("image-refused");
    let home = dir.join("cache");
    let stdin = input(&dir);
    let source = dir.join("refused.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"ran\")\n").unwrap();
    let mut command = Command::new(lsc());
    command.arg("run").arg("--os-sandbox").arg(&source).stdin(std::fs::File::open(&stdin).unwrap());
    environment(&mut command, &home);
    command.env("LSC_RUN_CACHE", "off");
    command.env("LSC_TEST_COMPILER", lsc());
    command.env("LSC_TEST_RUN_TAMPER", "image-script");
    command.env_remove("LSC_RUN_START_IMAGE");
    let ran = cpu_limit::run(&mut command, LIMIT).unwrap();
    assert_eq!(ran.status.code(), Some(1), "{}", shown(&ran));
    assert_eq!(text(&ran.stdout), "", "the program started by path: {}", shown(&ran));
    let said = text(&ran.stderr);
    assert!(said.contains("the bytes begin with `#!`"), "{}", shown(&ran));
    assert!(said.contains("`LSC_RUN_START_IMAGE=off` starts it by path"), "{}", shown(&ran));
    assert!(!said.contains("starting the program by path"), "{}", shown(&ran));
}

/// The fallback to `TMPDIR` is only for a fixed folder that is missing and
/// cannot be made: one that is a link, or of another mode, is still
/// refused, and nothing is built in `TMPDIR` (run.lsc, `buildScratchDir`,
/// `confinedScratchUnmade`).
#[test]
fn a_fixed_folder_that_is_a_link_or_of_another_mode_is_still_refused() {
    if !landlock_here() {
        eprintln!("a_fixed_folder_that_is_a_link_or_of_another_mode_is_still_refused: skipped: no Landlock");
        return;
    }
    let compiler = lsc();
    for case in ["link", "mode"] {
        let dir = scratch(&format!("fixed-folder-refused-{case}"));
        let stdin = input(&dir);
        let home = dir.join("cache");
        std::fs::create_dir_all(&home).unwrap();
        let tmp = dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let root = dir.join("lsc-root");
        if case == "link" {
            let target = dir.join("target");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::os::unix::fs::symlink(&target, &root).unwrap();
        } else {
            std::fs::create_dir_all(&root).unwrap();
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let source = dir.join("refused.lsc");
        std::fs::write(&source, "fn main[log]():\n  log(\"ran\")\n").unwrap();
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o555)).unwrap();
        let ran = run(
            compiler,
            &["--os-sandbox", source.to_str().unwrap()],
            &home,
            &stdin,
            &[
                ("TMPDIR", tmp.to_str().unwrap()),
                ("LSC_TEST_COMPILER", compiler.to_str().unwrap()),
                ("LSC_TEST_CONFINED_SCRATCH_ROOT", root.to_str().unwrap()),
            ],
        );
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(ran.status.code(), Some(1), "{case}: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "", "{case}: {}", shown(&ran));
        assert!(text(&ran.stderr).contains("`--os-sandbox` builds in"), "{case}: {}", shown(&ran));
        let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(left.is_empty(), "{case}: the run built in TMPDIR: {left:?}: {}", shown(&ran));
    }
}

/// Where `/var/tmp/lsc-<uid>` is this uid's, mode 0700, but on a read-only
/// mount, as Bazel's linux-sandbox gives a confined run on a host that has
/// it already (a consumer's tests under it, Dec 12 2026, which refused
/// with EROFS at `/var/tmp/lsc-1002/lsc-run-<hex>`), a confined run on a
/// read-only home builds once in a fresh private folder in `TMPDIR` and
/// keeps nothing: its new folder's EROFS is `confinedScratchFailed`'s
/// read-only refusal, which `buildScratchDir` meets with `tempBase`
/// (`confinedScratchFallsBack`). The same mount of a mode-0755 folder is
/// still refused. The fixed folder is a test's own
/// (`LSC_TEST_CONFINED_SCRATCH_ROOT`), bind-mounted read-only on itself in
/// a user and mount namespace of lsc's own (`with_read_only_bind`). PR
/// hosts refuse unprivileged user namespaces, so where making one fails
/// (steps 1 to 4) it skips with a line, unless `LSC_REQUIRE_USERNS=1`,
/// which makes that a failure; a mount step that fails once the namespace
/// is made fails the test.
#[test]
fn a_fixed_folder_on_a_read_only_mount_builds_once_in_tmpdir() {
    use std::os::fd::AsRawFd;
    const NAME: &str = "a_fixed_folder_on_a_read_only_mount_builds_once_in_tmpdir";
    if !landlock_here() {
        eprintln!("{NAME}: skipped: no Landlock");
        return;
    }
    let compiler = lsc();
    for case in ["0700", "0755"] {
        let dir = scratch(&format!("fixed-folder-read-only-{case}"));
        let stdin = input(&dir);
        let home = dir.join("cache");
        std::fs::create_dir_all(&home).unwrap();
        let tmp = dir.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let root = dir.join("lsc-root");
        std::fs::create_dir_all(&root).unwrap();
        let wide = case == "0755";
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(if wide { 0o755 } else { 0o700 }))
            .unwrap();
        // The mount itself: a folder made in it fails with EROFS, or the
        // namespace can't be made here and the test skips.
        let report_path = dir.join("step");
        let report = std::fs::File::create(&report_path).unwrap();
        let mut probe = Command::new("/bin/mkdir");
        probe.arg(root.join("probe")).stdout(Stdio::null());
        let probed = with_read_only_bind(probe, &root, report.as_raw_fd()).output();
        drop(report);
        let step = std::fs::read(&report_path).unwrap().first().copied().unwrap_or(0);
        if let Err(error) = probed {
            // Steps 1 to 4 make the user namespace, which a host may refuse;
            // a later step, or a start with no step report, is this test's own
            // setup failing on a host that allows it, never a skip.
            assert!(
                (1..=4).contains(&step),
                "{case}: the user namespace was made, but {}: {error}",
                match step {
                    5 | 6 =>
                        format!("step {step} of 6, {}, failed", READ_ONLY_BIND_STEPS[usize::from(step) - 1]),
                    _ => "starting mkdir failed without a setup-step report".to_string(),
                }
            );
            let why = format!("step {step} of 6, {}: {error}", READ_ONLY_BIND_STEPS[usize::from(step) - 1]);
            let required = std::env::var_os("LSC_REQUIRE_USERNS").is_some_and(|v| v == "1");
            assert!(
                !required,
                "no read-only bind mount in a user namespace here: {why}; LSC_REQUIRE_USERNS=1 is set"
            );
            eprintln!(
                "{NAME}: skipped: needs user namespaces; PR hosts refuse them (no read-only bind mount in a user namespace here: {why})"
            );
            return;
        }
        let probed = probed.unwrap();
        assert!(
            !probed.status.success() && text(&probed.stderr).contains("Read-only file system"),
            "{case}: the mount is not read-only: mkdir {}: {}",
            probed.status,
            text(&probed.stderr)
        );
        let source = dir.join("read-only.lsc");
        std::fs::write(&source, "fn main[log]():\n  log(\"ran\")\n").unwrap();
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o555)).unwrap();
        let mut command = Command::new(compiler);
        command
            .arg("run")
            .args(["--os-sandbox", source.to_str().unwrap()])
            .stdin(std::fs::File::open(&stdin).unwrap());
        environment(&mut command, &home);
        command
            .env("TMPDIR", &tmp)
            .env("LSC_TEST_COMPILER", compiler)
            .env("LSC_TEST_CONFINED_SCRATCH_ROOT", &root);
        let mut command = with_read_only_bind(command, &root, -1);
        let ran = cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("{case}: run: {error}"));
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
        let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(left.is_empty(), "{case}: the run left {left:?} in TMPDIR: {}", shown(&ran));
        let inside: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(inside.is_empty(), "{case}: {inside:?} in the fixed folder: {}", shown(&ran));
        if wide {
            assert_eq!(ran.status.code(), Some(1), "{case}: {}", shown(&ran));
            assert_eq!(text(&ran.stdout), "", "{case}: {}", shown(&ran));
            assert!(text(&ran.stderr).contains("`--os-sandbox` builds in"), "{case}: {}", shown(&ran));
        } else {
            assert!(ran.status.success(), "{case}: {}", shown(&ran));
            assert_eq!(text(&ran.stdout), "ran\n", "{case}: {}", shown(&ran));
            assert!(!text(&ran.stderr).contains("read-only file system"), "{case}: {}", shown(&ran));
        }
    }
}

/// The steps `with_read_only_bind` takes in the child, in order, by name.
const READ_ONLY_BIND_STEPS: [&str; 6] = [
    "unshare(CLONE_NEWUSER | CLONE_NEWNS)",
    "write deny to /proc/self/setgroups",
    "write /proc/self/uid_map",
    "write /proc/self/gid_map",
    "mount(MS_BIND)",
    "mount(MS_BIND | MS_REMOUNT | MS_RDONLY)",
];

/// `command` in a user and mount namespace of its own, made before it
/// starts, with `target` bind-mounted read-only on itself there: the
/// child maps its own uid and gid to themselves (so the program runs as
/// this uid, and `target` stays this uid's), mounts while it still holds
/// the new namespace's capabilities, and execs without them. The mount
/// goes with the namespace; nothing outside it sees it. The remount keeps
/// the flags the kernel locks on a mount from a more privileged namespace
/// (nosuid, nodev, noexec and the atime ones), read with statvfs(3) first
/// (a statvfs that fails is a panic), or it is refused. When a step of `READ_ONLY_BIND_STEPS` fails, the
/// child writes its number (one byte, 1 to 6) to `report`, a descriptor
/// the caller opened (-1 reports nothing), and fails the start with that
/// step's error, as tests/open_beneath.rs's `with_bind_mount` does.
fn with_read_only_bind(mut command: Command, target: &Path, report: i32) -> Command {
    use std::ffi::{CString, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    unsafe extern "C" {
        fn unshare(flags: i32) -> i32;
        fn mount(
            source: *const c_char,
            target: *const c_char,
            kind: *const c_char,
            flags: u64,
            data: *const c_void,
        ) -> i32;
        fn statvfs(path: *const c_char, out: *mut u64) -> i32;
        fn open(path: *const c_char, flags: i32, ...) -> i32;
        fn write(fd: i32, bytes: *const c_void, count: usize) -> isize;
        fn close(fd: i32) -> i32;
        fn getuid() -> u32;
        fn getgid() -> u32;
    }
    // Everything the child uses is made here, before the fork.
    let (uid, gid) = unsafe { (getuid(), getgid()) };
    let files = [
        (CString::new("/proc/self/setgroups").unwrap(), b"deny".to_vec()),
        (CString::new("/proc/self/uid_map").unwrap(), format!("{uid} {uid} 1").into_bytes()),
        (CString::new("/proc/self/gid_map").unwrap(), format!("{gid} {gid} 1").into_bytes()),
    ];
    let target = CString::new(target.as_os_str().as_bytes()).unwrap();
    // struct statvfs on 64-bit Linux: eleven 8-byte fields and spare room;
    // `f_flag` is the tenth. Its ST_ bits for nosuid (2), nodev (4),
    // noexec (8), noatime (1024) and nodiratime (2048) are the MS_ bits;
    // ST_RELATIME (4096) is MS_RELATIME (1 << 21).
    let mut info = [0u64; 32];
    // A mount with neither noatime nor relatime is strictatime, which the
    // remount names (MS_STRICTATIME, 1 << 24), or the kernel's default,
    // relatime, changes a locked flag.
    if unsafe { statvfs(target.as_ptr(), info.as_mut_ptr()) } != 0 {
        panic!("statvfs {}: {}", target.to_string_lossy(), std::io::Error::last_os_error());
    }
    let flag = info[9];
    let atime = if flag & 1024 != 0 {
        0
    } else if flag & 4096 != 0 {
        1 << 21
    } else {
        1 << 24
    };
    let locked = (flag & (2 | 4 | 8 | 1024 | 2048)) | atime;
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // only system calls, on memory made here, before the fork.
    unsafe {
        command.pre_exec(move || {
            let failed = |step: u8, error: std::io::Error| {
                if report >= 0 {
                    write(report, [step].as_ptr().cast::<c_void>(), 1);
                }
                Err(error)
            };
            // CLONE_NEWUSER (0x10000000) | CLONE_NEWNS (0x00020000).
            if unshare(0x1000_0000 | 0x0002_0000) != 0 {
                return failed(1, std::io::Error::last_os_error());
            }
            for (i, (path, bytes)) in files.iter().enumerate() {
                let step = 2 + i as u8;
                // O_WRONLY (1).
                let fd = open(path.as_ptr(), 1);
                if fd < 0 {
                    return failed(step, std::io::Error::last_os_error());
                }
                let wrote = write(fd, bytes.as_ptr().cast::<c_void>(), bytes.len());
                let error = std::io::Error::last_os_error();
                close(fd);
                if wrote != bytes.len() as isize {
                    return failed(step, error);
                }
            }
            // MS_BIND (4096).
            if mount(target.as_ptr(), target.as_ptr(), std::ptr::null(), 4096, std::ptr::null()) != 0 {
                return failed(5, std::io::Error::last_os_error());
            }
            // MS_BIND | MS_REMOUNT (32) | MS_RDONLY (1), and the locked flags.
            if mount(
                std::ptr::null(),
                target.as_ptr(),
                std::ptr::null(),
                4096 | 32 | 1 | locked,
                std::ptr::null(),
            ) != 0
            {
                return failed(6, std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// Snapshot a directory tree recursively (relative paths, sizes and mtimes)
/// so a read-layer test can verify nothing was written, touched or created.
fn run_layer_tree_state(root: &Path) -> Vec<(String, u64, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    fn walk(base: &Path, at: &Path, out: &mut Vec<(String, u64, i64, i64)>) {
        let mut entries: Vec<_> = std::fs::read_dir(at).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().into_owned();
            out.push((rel, meta.len(), meta.mtime(), meta.mtime_nsec()));
            if meta.is_dir() {
                walk(base, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// Recursively set directory permissions to `dir_mode` (leaving file modes
/// alone) for read-only layer tests and cleanup.
fn chmod_dirs(root: &Path, dir_mode: u32) {
    fn walk(at: &Path, dir_mode: u32, bottom_up: bool) {
        if !bottom_up {
            std::fs::set_permissions(at, std::fs::Permissions::from_mode(dir_mode)).unwrap();
        }
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if std::fs::symlink_metadata(&path).unwrap().is_dir() {
                walk(&path, dir_mode, bottom_up);
            }
        }
        if bottom_up {
            std::fs::set_permissions(at, std::fs::Permissions::from_mode(dir_mode)).unwrap();
        }
    }
    let bottom_up = (dir_mode & 0o200) == 0;
    walk(root, dir_mode, bottom_up);
}

/// `LSC_RUN_CACHE_READ` refuses an own-user, relative or missing folder with
/// one warning line, writes nothing to a read-only (`0555`) layer, is ignored
/// under `LSC_RUN_CACHE=off` and `--os-sandbox`, and opens another user's
/// read-only directory (`/usr`, unless running as root) without warning.
#[test]
fn run_cache_read_layer_admission_and_flags() {
    use std::os::unix::fs::MetadataExt;
    let compiler = lsc();
    let dir = scratch("run-layer-admission");
    let stdin = input(&dir);
    let source = dir.join("hello.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"hello-layer\")\n").unwrap();
    let filled_home = dir.join("filled-cache");
    let warm = run(compiler, &[source.to_str().unwrap()], &filled_home, &stdin, &[]);
    assert!(warm.status.success(), "{}", shown(&warm));
    assert_eq!(text(&warm.stdout), "hello-layer\n");
    let layer = filled_home.join("lsc/run");
    assert!(layer.is_dir(), "expected populated run cache at {}", layer.display());
    chmod_dirs(&layer, 0o555);
    let before = run_layer_tree_state(&layer);

    let layer_str = layer.to_str().unwrap().to_string();
    for given in [layer_str.as_str(), "relative/run", "/nonexistent-lsc-run-layer/run"] {
        let fresh_home = dir.join("fresh-cache");
        let _ = std::fs::remove_dir_all(&fresh_home);
        let out =
            run(compiler, &[source.to_str().unwrap()], &fresh_home, &stdin, &[("LSC_RUN_CACHE_READ", given)]);
        assert!(out.status.success(), "{given}: {}", shown(&out));
        assert_eq!(text(&out.stdout), "hello-layer\n", "{given}: {}", shown(&out));
        let err = text(&out.stderr);
        let warnings: Vec<&str> = err.lines().filter(|line| line.contains("LSC_RUN_CACHE_READ=")).collect();
        assert_eq!(warnings.len(), 1, "{given}: one warning line: {err}");
        assert!(warnings[0].contains("is not used"), "{given}: {}", warnings[0]);
        if given == layer_str {
            assert!(warnings[0].contains("this user owns"), "{}", warnings[0]);
        }
        assert!(err.contains("lsc run: cache miss"), "{given}: {err}");
        assert_eq!(run_layer_tree_state(&layer), before, "{given}: layer was modified");
    }

    // `LSC_RUN_CACHE=off` ignores `LSC_RUN_CACHE_READ` without warning.
    let off_home = dir.join("off-cache");
    let off = run(
        compiler,
        &[source.to_str().unwrap()],
        &off_home,
        &stdin,
        &[("LSC_RUN_CACHE", "off"), ("LSC_RUN_CACHE_READ", layer_str.as_str())],
    );
    assert!(off.status.success(), "{}", shown(&off));
    assert_eq!(text(&off.stdout), "hello-layer\n");
    assert!(!text(&off.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&off));
    assert!(text(&off.stderr).contains("lsc run: cache off"), "{}", shown(&off));
    assert_eq!(run_layer_tree_state(&layer), before, "LSC_RUN_CACHE=off modified layer");

    // Another user's non-writable directory (`/usr`, unless owned by this uid)
    // opens cleanly with zero warning and falls back to a private cache miss.
    let my_uid = std::fs::metadata(&dir).unwrap().uid();
    if let Ok(usr) = std::fs::symlink_metadata("/usr")
        && usr.is_dir()
        && usr.uid() != my_uid
        && (usr.mode() & 0o022) == 0
    {
        let usr_home = dir.join("usr-cache");
        let usr_out =
            run(compiler, &[source.to_str().unwrap()], &usr_home, &stdin, &[("LSC_RUN_CACHE_READ", "/usr")]);
        assert!(usr_out.status.success(), "{}", shown(&usr_out));
        assert_eq!(text(&usr_out.stdout), "hello-layer\n");
        assert!(!text(&usr_out.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&usr_out));
        assert!(!text(&usr_out.stderr).contains("read layer entry refused"), "{}", shown(&usr_out));
        assert!(text(&usr_out.stderr).contains("lsc run: cache miss"), "{}", shown(&usr_out));

        // Unusable private cache (`XDG_CACHE_HOME` is a regular file) with an
        // open read layer logs `private cache not used`, falls back cleanly to
        // an unkept build, and succeeds.
        let blocked_home = dir.join("blocked-cache-file");
        std::fs::write(&blocked_home, "not a dir\n").unwrap();
        let no_priv = run(
            compiler,
            &[source.to_str().unwrap()],
            &blocked_home,
            &stdin,
            &[("LSC_RUN_CACHE_READ", "/usr")],
        );
        assert!(no_priv.status.success(), "{}", shown(&no_priv));
        assert_eq!(text(&no_priv.stdout), "hello-layer\n");
        assert!(!text(&no_priv.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&no_priv));
        assert!(text(&no_priv.stderr).contains("lsc run: private cache not used"), "{}", shown(&no_priv));
    }

    // `--os-sandbox` ignores `LSC_RUN_CACHE_READ` without warning.
    if landlock_here() {
        let sb_home = dir.join("sb-cache");
        let sb = run(
            compiler,
            &["--os-sandbox", source.to_str().unwrap()],
            &sb_home,
            &stdin,
            &[("LSC_RUN_CACHE_READ", layer_str.as_str())],
        );
        assert!(sb.status.success(), "{}", shown(&sb));
        assert_eq!(text(&sb.stdout), "hello-layer\n");
        assert!(!text(&sb.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&sb));
    }

    // Unset emits no mention of `LSC_RUN_CACHE_READ`.
    let plain_home = dir.join("plain-cache");
    let plain = run(compiler, &[source.to_str().unwrap()], &plain_home, &stdin, &[]);
    assert!(plain.status.success(), "{}", shown(&plain));
    assert!(!text(&plain.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&plain));

    chmod_dirs(&layer, 0o700);
}

/// When `runCacheInstallEntry` fails after `cacheInstallEntry` has already renamed
/// `built.program` into `<key>/<name>` (for example, writing or sealing
/// `<key>.<name>.meta` fails on a full cache or blocked `.meta` / `.meta.id` path),
/// `lsc run` (with and without `--os-sandbox`) and `lsc test` still succeed
/// via their fallback without leaving an unsealed program, orphan `.meta`
/// file, or `.build-*` temp dir behind.
#[test]
fn a_failed_run_cache_install_runs_its_fallback_and_cleans_up() {
    let left_builds = |home: &Path| -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(run_dir(home))
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".build-"))
            .collect();
        found.sort();
        found
    };

    for confined in [false, true] {
        if confined && !landlock_here() {
            eprintln!(
                "a_failed_run_cache_install_runs_its_fallback_and_cleans_up: confined: skipped: no Landlock"
            );
            continue;
        }
        let compiler = lsc();
        let dir = scratch(&format!("install-fail-fallback-{confined}"));
        let stdin = input(&dir);
        let home = dir.join("cache");
        let flag: &[&str] = if confined { &["--os-sandbox"] } else { &[] };
        let source = dir.join("fallback.lsc");
        std::fs::write(&source, "fn main[log]():\n  log(\"fallback-ok\")\n").unwrap();
        let words: Vec<&str> = flag.iter().copied().chain([source.to_str().unwrap()]).collect();

        // Seed once to discover the exact 64-hex key for this run.
        let seeded = run(compiler, &words, &home, &stdin, &[]);
        assert!(seeded.status.success(), "{confined}: seed: {}", shown(&seeded));
        assert_eq!(text(&seeded.stdout), "fallback-ok\n", "{confined}: seed: {}", shown(&seeded));
        let kept = entries(&home);
        assert_eq!(kept.len(), 1, "{confined}: expected one seeded run entry: {kept:?}");
        let meta_blocker = meta_of(&kept[0]);

        // Clear the run cache and block only `<key>.<name>.meta` with a non-empty
        // directory so `fs.rename(built, program)` succeeds and
        // `cacheSealedWrite` fails.
        std::fs::remove_dir_all(run_dir(&home)).unwrap();
        std::fs::create_dir_all(run_dir(&home)).unwrap();
        std::fs::set_permissions(run_dir(&home), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::create_dir_all(&meta_blocker).unwrap();
        std::fs::write(meta_blocker.join("keep"), "x").unwrap();

        let ran = run(compiler, &words, &home, &stdin, &[]);
        assert!(ran.status.success(), "{confined}: fallback failed: {}", shown(&ran));
        assert_eq!(text(&ran.stdout), "fallback-ok\n", "{confined}: {}", shown(&ran));
        assert!(
            text(&ran.stderr).contains("lsc run: cannot keep the build: "),
            "{confined}: expected install-failure log: {}",
            shown(&ran)
        );
        assert!(
            entries(&home).is_empty(),
            "{confined}: unsealed program left in run cache: {:?}",
            entries(&home)
        );
        assert_eq!(left_builds(&home), Vec::<String>::new(), "{confined}: leaked .build-* dirs");

        if !confined {
            let test_home = dir.join("test-cache");
            let test_file = dir.join("fallback.test.lsc");
            std::fs::write(
                &test_file,
                "import lsc/testing\n\ndescribe \"fallback\":\n  it \"runs\":\n    testing.expectEqual(1, 1)!\n",
            )
            .unwrap();
            let run_test = |cache_home: &Path| {
                let mut cmd = Command::new(compiler);
                cmd.arg("test").arg(&test_file).stdin(std::fs::File::open(&stdin).unwrap());
                environment(&mut cmd, cache_home);
                cpu_limit::run(&mut cmd, LIMIT).unwrap()
            };

            let seeded_test = run_test(&test_home);
            assert!(seeded_test.status.success(), "lsc test seed: {}", shown(&seeded_test));
            let kept_test = entries(&test_home);
            assert_eq!(kept_test.len(), 1, "expected one seeded test entry: {kept_test:?}");
            let test_meta_blocker = meta_of(&kept_test[0]);

            std::fs::remove_dir_all(run_dir(&test_home)).unwrap();
            std::fs::create_dir_all(run_dir(&test_home)).unwrap();
            std::fs::set_permissions(run_dir(&test_home), std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::create_dir_all(&test_meta_blocker).unwrap();
            std::fs::write(test_meta_blocker.join("keep"), "x").unwrap();

            let tested = run_test(&test_home);
            assert!(tested.status.success(), "lsc test fallback failed: {}", shown(&tested));
            assert!(
                text(&tested.stderr).contains("lsc test: cannot keep the build: "),
                "lsc test: expected install-failure log: {}",
                shown(&tested)
            );
            assert!(!tested_said(&tested).contains("(does not build)"), "lsc test: {}", shown(&tested));
            assert!(
                entries(&test_home).is_empty(),
                "lsc test: unsealed program left in run cache: {:?}",
                entries(&test_home)
            );
            assert_eq!(left_builds(&test_home), Vec::<String>::new(), "lsc test: leaked .build-* dirs");
        }
    }

    // Also cover failure during `.meta.id` seal write (after `.meta` rename
    // succeeds): `lsc run` still restores `built.program`, succeeds via its
    // fallback, and leaves no unsealed program, orphan `.meta` file, or
    // `.build-*` temp dir.
    let compiler = lsc();
    let dir = scratch("install-fail-seal-fallback");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let source = dir.join("seal_fallback.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"seal-fallback-ok\")\n").unwrap();
    let seeded = run(compiler, &[source.to_str().unwrap()], &home, &stdin, &[]);
    assert!(seeded.status.success(), "seal seed: {}", shown(&seeded));
    let kept = entries(&home);
    assert_eq!(kept.len(), 1, "expected one seeded entry for seal test: {kept:?}");
    let meta_path = meta_of(&kept[0]);
    let seal_blocker = cache_seal::record_seal_path(&meta_path);

    std::fs::remove_dir_all(run_dir(&home)).unwrap();
    std::fs::create_dir_all(run_dir(&home)).unwrap();
    std::fs::set_permissions(run_dir(&home), std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::create_dir_all(&seal_blocker).unwrap();
    std::fs::write(seal_blocker.join("keep"), "x").unwrap();

    let ran = run(compiler, &[source.to_str().unwrap()], &home, &stdin, &[]);
    assert!(ran.status.success(), "seal fallback failed: {}", shown(&ran));
    assert_eq!(text(&ran.stdout), "seal-fallback-ok\n", "{}", shown(&ran));
    assert!(
        text(&ran.stderr).contains("lsc run: cannot keep the build: "),
        "seal fallback: expected install-failure log: {}",
        shown(&ran)
    );
    assert!(entries(&home).is_empty(), "seal fallback: unsealed program left: {:?}", entries(&home));
    assert!(!meta_path.exists(), "seal fallback: orphan .meta file left: {}", meta_path.display());
    assert_eq!(left_builds(&home), Vec::<String>::new(), "seal fallback: leaked .build-* dirs");
}

#[test]
fn warm_run_cache_invalidates_when_transitive_deps_lsc_changes() {
    let compiler = lsc();
    let dir = scratch("transitive-deps-run-cache");
    let stdin = input(&dir);
    let home = dir.join("cache");
    std::fs::create_dir_all(dir.join("leaf1")).unwrap();
    std::fs::create_dir_all(dir.join("leaf2")).unwrap();
    std::fs::create_dir_all(dir.join("mid")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("leaf1/leaf.lsc"), "pub fn tag() -> str:\n  \"run-v1\"\n").unwrap();
    std::fs::write(dir.join("leaf2/leaf.lsc"), "pub fn tag() -> str:\n  \"run-v2\"\n").unwrap();
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../leaf1\")\n]\n").unwrap();
    std::fs::write(dir.join("mid/mid.lsc"), "import leaf\n\npub fn msg() -> str:\n  leaf.tag()\n").unwrap();
    std::fs::write(dir.join("app/deps.lsc"), "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n").unwrap();
    let main = dir.join("app/main.lsc");
    std::fs::write(&main, "import mid\n\nfn main[log]():\n  log(mid.msg())\n").unwrap();

    // Cold run + warm manifest hit.
    let r1 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(r1.status.success(), "run 1: {}", shown(&r1));
    assert_eq!(text(&r1.stdout), "run-v1\n");
    let r1_warm = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(r1_warm.status.success(), "run 1 warm: {}", shown(&r1_warm));
    assert_eq!(text(&r1_warm.stdout), "run-v1\n");

    // Edit ONLY mid/deps.lsc to redirect leaf to ../leaf2.
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../leaf2\")\n]\n").unwrap();
    let r2 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(r2.status.success(), "run 2: {}", shown(&r2));
    assert_eq!(text(&r2.stdout), "run-v2\n");

    // Edit ONLY mid/deps.lsc to a broken path: warm manifest must not serve stale output.
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../missing\")\n]\n").unwrap();
    let r3 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(!r3.status.success(), "broken transitive deps.lsc must fail warm run: {}", shown(&r3));
    assert!(text(&r3.stderr).contains("mid/deps.lsc:"), "{}", shown(&r3));
}

#[test]
fn warm_run_cache_import_free_file_with_transitive_deps_lsc() {
    let compiler = lsc();
    let dir = scratch("transitive-deps-import-free-run-cache");
    let stdin = input(&dir);
    let home = dir.join("cache");
    std::fs::create_dir_all(dir.join("leaf1")).unwrap();
    std::fs::create_dir_all(dir.join("leaf2")).unwrap();
    std::fs::create_dir_all(dir.join("mid")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("leaf1/leaf.lsc"), "pub fn tag() -> str:\n  \"v1\"\n").unwrap();
    std::fs::write(dir.join("leaf2/leaf.lsc"), "pub fn tag() -> str:\n  \"v2\"\n").unwrap();
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../leaf1\")\n]\n").unwrap();
    std::fs::write(dir.join("mid/mid.lsc"), "pub fn m() -> int:\n  1\n").unwrap();
    std::fs::write(dir.join("app/deps.lsc"), "[\n  Dep(name: \"mid\", path: \"../mid\")\n]\n").unwrap();
    let main = dir.join("app/main.lsc");
    std::fs::write(&main, "fn main[log]():\n  log(\"alone\")\n").unwrap();

    // Cold run + warm manifest hit + verified key-cache hit (runs runSourcesWith + runKey).
    let r1 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(r1.status.success(), "cold run: {}", shown(&r1));
    assert_eq!(text(&r1.stdout), "alone\n");
    let r1_warm = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(r1_warm.status.success(), "warm manifest run: {}", shown(&r1_warm));
    assert_eq!(text(&r1_warm.stdout), "alone\n");
    let r1_verify = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[("LSC_RUN_CACHE", "verify")]);
    assert!(r1_verify.status.success(), "verify key-cache run: {}", shown(&r1_verify));
    assert_eq!(text(&r1_verify.stdout), "alone\n");

    // Redirect mid/deps.lsc to ../leaf2: warm run still succeeds and re-keys cleanly.
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../leaf2\")\n]\n").unwrap();
    let r2 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(r2.status.success(), "redirected run: {}", shown(&r2));
    assert_eq!(text(&r2.stdout), "alone\n");

    // Break mid/deps.lsc: runSourcesWith returns null and the uncached build reports the error.
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../missing\")\n]\n").unwrap();
    let r3 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(!r3.status.success(), "broken transitive deps.lsc must fail: {}", shown(&r3));
    assert!(text(&r3.stderr).contains("mid/deps.lsc:"), "{}", shown(&r3));

    // Restore mid/deps.lsc, then introduce a flat clash inside app/: reported directly on load.
    std::fs::write(dir.join("mid/deps.lsc"), "[\n  Dep(name: \"leaf\", path: \"../leaf2\")\n]\n").unwrap();
    std::fs::create_dir_all(dir.join("app/mid")).unwrap();
    std::fs::write(dir.join("app/mid/x.lsc"), "pub fn x() -> int:\n  1\n").unwrap();
    let r4 = run(compiler, &[main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(!r4.status.success(), "flat clash must fail: {}", shown(&r4));
    assert!(text(&r4.stderr).contains("`mid/`"), "{}", shown(&r4));
}

fn is_hex64(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// On a warm 1-line edit to an `lsc run` script importing an unchanged local
/// library, `lsc run` misses `lsc/run/` and its native build child reuses
/// `lsc/build/`'s incremental caches (tree, check, units, link, lower, encode)
/// without storing a duplicate whole executable in `lsc/build/`. Fresh script
/// directories sharing `XDG_CACHE_HOME` also reuse the cached library entries.
#[test]
fn warm_edit_lsc_run_hits_build_cache_without_storing_executable() {
    let compiler = lsc();
    let dir = scratch("warm-edit-run-build-cache");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let lib_dir = dir.join("lib");
    let app_dir = dir.join("app");
    let fresh_dir = dir.join("clip-do-run-fresh");
    std::fs::create_dir_all(&lib_dir).unwrap();
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::create_dir_all(&fresh_dir).unwrap();

    let helper = lib_dir.join("helper.lsc");
    std::fs::write(
        &helper,
        "fn bump(n: int) -> int:\n  n.add(10, saturate)\n\npub fn compute(n: int) -> int:\n  helperWarn = bump(n)\n  helperWarn.mul(2, saturate)\n",
    )
    .unwrap();
    let main = app_dir.join("main.lsc");
    std::fs::write(
        &main,
        "import helper\n\nfn main[log]():\n  rootWarn = helper.compute(1)\n  log(\"v1:\" + rootWarn.text())\n",
    )
    .unwrap();

    let dep_arg = format!("helper={}", lib_dir.display());
    let words = ["--dep", dep_arg.as_str(), main.to_str().unwrap()];

    // Cold run: populates lsc/build/ incremental caches, skips whole-executable store.
    let cold = run(compiler, &words, &home, &stdin, &[("LSC_BUILD_CACHE_LOG", "1")]);
    assert!(cold.status.success(), "cold run: {}", shown(&cold));
    assert_eq!(text(&cold.stdout), "v1:22\n");
    let cold_err = text(&cold.stderr);
    assert!(cold_err.contains("lsc run: cache miss\n"), "{cold_err}");
    assert!(cold_err.contains("lsc build: executables not used: run build child\n"), "{cold_err}");
    assert!(cold_err.contains("helper_warn"), "cold must report lib warning: {cold_err}");
    assert!(cold_err.contains("root_warn"), "cold must report root warning: {cold_err}");

    let build_dir = home.join("lsc").join("build");
    assert!(build_dir.is_dir(), "expected lsc/build/ dir at {}", build_dir.display());
    let build_names: Vec<String> = std::fs::read_dir(&build_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        build_names.iter().any(|name| is_hex64(name)),
        "expected incremental lsc/build/ entries: {build_names:?}"
    );
    let exe_metas: Vec<String> = build_names
        .iter()
        .filter(|name| name.ends_with(".meta"))
        .filter(|name| {
            std::fs::read_to_string(build_dir.join(name))
                .ok()
                .and_then(|s| s.lines().next().map(|l| l == "lsc2-build-cache 1"))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    assert!(
        exe_metas.is_empty(),
        "lsc run build child must not store whole executables (`lsc2-build-cache 1`) in lsc/build/: {exe_metas:?}"
    );

    // Warm 1-line edit to main.lsc (helper.lsc untouched): lsc/run/ misses,
    // child hits lsc/build/ caches (tree, check, units, lower) and preserves
    // warnings from both the unchanged imported library and edited root.
    std::fs::write(
        &main,
        "import helper\n\nfn main[log]():\n  rootWarn = helper.compute(2)\n  log(\"v2:\" + rootWarn.text())\n",
    )
    .unwrap();
    let warm = run(compiler, &words, &home, &stdin, &[("LSC_BUILD_CACHE_LOG", "1")]);
    assert!(warm.status.success(), "warm edit run: {}", shown(&warm));
    assert_eq!(text(&warm.stdout), "v2:24\n");
    let warm_err = text(&warm.stderr);
    assert!(warm_err.contains("lsc run: cache miss\n"), "{warm_err}");
    assert!(warm_err.contains("lsc build: executables not used: run build child\n"), "{warm_err}");
    assert!(warm_err.contains("lsc build: tree cache: 1 read"), "expected tree cache hit: {warm_err}");
    assert!(
        warm_err.contains("lsc build: check hit helper"),
        "expected check cache hit for helper: {warm_err}"
    );
    assert!(
        warm_err.contains("lsc build: check cache: 1 hits"),
        "expected check cache hit count: {warm_err}"
    );
    assert!(warm_err.contains("lsc build: units cache hit"), "expected units cache hit: {warm_err}");
    assert!(warm_err.contains("lsc build: lowering cache: "), "expected lowering cache hit log: {warm_err}");
    assert!(warm_err.contains("helper_warn"), "warm edit must keep lib warning: {warm_err}");
    assert!(warm_err.contains("root_warn"), "warm edit must keep root warning: {warm_err}");

    // Fresh temp script directory sharing XDG_CACHE_HOME reuses lsc/build/ entries.
    let fresh_main = fresh_dir.join("main.lsc");
    std::fs::write(
        &fresh_main,
        "import helper\n\nfn main[log]():\n  log(\"fresh:\" + helper.compute(3).text())\n",
    )
    .unwrap();
    let fresh_words = ["--dep", dep_arg.as_str(), fresh_main.to_str().unwrap()];
    let fresh = run(compiler, &fresh_words, &home, &stdin, &[("LSC_BUILD_CACHE_LOG", "1")]);
    assert!(fresh.status.success(), "fresh dir run: {}", shown(&fresh));
    assert_eq!(text(&fresh.stdout), "fresh:26\n");
    let fresh_err = text(&fresh.stderr);
    assert!(
        fresh_err.contains("lsc build: units cache hit"),
        "fresh dir should hit units cache: {fresh_err}"
    );
    assert!(
        fresh_err.contains("lsc build: check hit helper"),
        "fresh dir should hit check cache: {fresh_err}"
    );
    assert!(fresh_err.contains("helper_warn"), "fresh dir must report lib warning: {fresh_err}");
}

/// Across warm-edit `lsc/build/` cache hits under `--os-sandbox`,
/// `--main-grants-keyed` (HMAC key on stdin), `--grant` narrowing, tamper
/// detection, `--warnings-to`, `checkFailedPath` error reporting, and clearing
/// `LSC_BUILD_CACHE_READ` (proved by positive/negative control on a failing
/// build whose `build.out` is surfaced via `checkFailedPath`) all hold.
#[test]
fn warm_edit_lsc_run_preserves_main_grants_keyed_and_warnings_under_os_sandbox() {
    let compiler = lsc();
    let dir = scratch("warm-edit-run-grants-sandbox");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let secret = dir.join("secret.txt");
    std::fs::write(&secret, "secret-value").unwrap();
    let lib_dir = dir.join("lib");
    let app_dir = dir.join("app");
    std::fs::create_dir_all(&lib_dir).unwrap();
    std::fs::create_dir_all(&app_dir).unwrap();

    std::fs::write(
        lib_dir.join("helper.lsc"),
        "fn prefix() -> str:\n  \"item-\"\n\npub fn label(n: int) -> str:\n  libBad = n\n  prefix() + libBad.text()\n",
    )
    .unwrap();
    let main = app_dir.join("main.lsc");
    let make_main = |n: u32| {
        format!(
            "import helper\n\nfn main[log, fs.read?]():\n  mainBad = {n}\n  if fs.read != null:\n    got <= fs?.readTextStrict(\"{}\")\n    if got is str: log(helper.label(mainBad) + \":\" + got) else: log(\"read-err\")\n  else:\n    log(helper.label(mainBad) + \":denied\")\n",
            secret.display()
        )
    };
    let dep_arg = format!("helper={}", lib_dir.display());

    // 1. Cold + warm edit with `--grant log` only: optional `fs.read?` stays denied.
    std::fs::write(&main, make_main(1)).unwrap();
    let denied_cold = run(
        compiler,
        &["--os-sandbox", "--grant", "log", "--dep", dep_arg.as_str(), main.to_str().unwrap()],
        &home,
        &stdin,
        &[("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(denied_cold.status.success(), "denied cold: {}", shown(&denied_cold));
    assert_eq!(text(&denied_cold.stdout), "item-1:denied\n");

    std::fs::write(&main, make_main(2)).unwrap();
    let denied_warm = run(
        compiler,
        &["--os-sandbox", "--grant", "log", "--dep", dep_arg.as_str(), main.to_str().unwrap()],
        &home,
        &stdin,
        &[("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(denied_warm.status.success(), "denied warm: {}", shown(&denied_warm));
    assert_eq!(text(&denied_warm.stdout), "item-2:denied\n");
    let denied_err = text(&denied_warm.stderr);
    assert!(denied_err.contains("lsc build: units cache hit"), "{denied_err}");
    assert!(denied_err.contains("lsc build: check hit helper"), "{denied_err}");
    assert!(denied_err.contains("lib_bad"), "must keep lib warning: {denied_err}");
    assert!(denied_err.contains("main_bad"), "must keep root warning: {denied_err}");

    // 2. Warm edit WITH `--grant log --grant fs.read`: optional capability is granted & sandbox allows read.
    std::fs::write(&main, make_main(3)).unwrap();
    let granted_warm = run(
        compiler,
        &[
            "--os-sandbox",
            "--grant",
            "log",
            "--grant",
            "fs.read",
            "--dep",
            dep_arg.as_str(),
            main.to_str().unwrap(),
        ],
        &home,
        &stdin,
        &[("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(granted_warm.status.success(), "granted warm: {}", shown(&granted_warm));
    assert_eq!(text(&granted_warm.stdout), "item-3:secret-value\n");
    assert!(text(&granted_warm.stderr).contains("lsc build: units cache hit"), "{}", shown(&granted_warm));

    // 3. Tamper detection (--main-grants-keyed HMAC) still fails closed on warm-edit builds.
    for (idx, point) in ["grants", "unkeyed", "program"].iter().enumerate() {
        std::fs::write(&main, make_main(10 + idx as u32)).unwrap();
        let tampered = run(
            compiler,
            &["--os-sandbox", "--dep", dep_arg.as_str(), main.to_str().unwrap()],
            &home,
            &stdin,
            &[("LSC_TEST_RUN_TAMPER", point), ("LSC_TEST_COMPILER", compiler.to_str().unwrap())],
        );
        assert!(
            !tampered.status.success(),
            "tamper {point} must fail closed on warm edit: {}",
            shown(&tampered)
        );
    }

    // 4. Warm edit introducing a typecheck error reports exact check error with
    //    NO `lsc build:` leak when only `LSC_RUN_CACHE_LOG=1` is set, AND proves
    //    `--os-sandbox` clears `LSC_BUILD_CACHE_READ` (since a failing build
    //    surfaces `build.out` via `checkFailedPath`):
    //    - Positive control (without `--os-sandbox`): `cacheReadLayerFrom` prints
    //      `lsc: LSC_BUILD_CACHE_READ=/nonexistent-build-layer is not used`.
    //    - Negative control (with `--os-sandbox`): `runBuildEnv`/`runCheckEnv`
    //      clear `LSC_BUILD_CACHE_READ=`, so no read-layer line appears.
    std::fs::write(&main, "import helper\n\nfn main[log]():\n  x: int = helper.label(1)\n  log(x.text())\n")
        .unwrap();
    let failed_plain = run(
        compiler,
        &["--dep", dep_arg.as_str(), main.to_str().unwrap()],
        &home,
        &stdin,
        &[("LSC_BUILD_CACHE_READ", "/nonexistent-build-layer")],
    );
    assert!(!failed_plain.status.success(), "plain typecheck error must fail: {}", shown(&failed_plain));
    let failed_plain_err = text(&failed_plain.stderr);
    assert!(
        failed_plain_err.contains("LSC_BUILD_CACHE_READ=/nonexistent-build-layer is not used"),
        "positive control without --os-sandbox must open LSC_BUILD_CACHE_READ: {failed_plain_err}"
    );

    let failed = run(
        compiler,
        &["--os-sandbox", "--dep", dep_arg.as_str(), main.to_str().unwrap()],
        &home,
        &stdin,
        &[("LSC_BUILD_CACHE_READ", "/nonexistent-build-layer")],
    );
    assert!(!failed.status.success(), "typecheck error must fail: {}", shown(&failed));
    let failed_err = text(&failed.stderr);
    assert!(failed_err.contains("error:"), "{failed_err}");
    assert!(
        !failed_err.contains("lsc build:"),
        "LSC_RUN_CACHE_LOG=1 must not leak `lsc build:` into check error output: {failed_err}"
    );
    assert!(
        !failed_err.contains("LSC_BUILD_CACHE_READ"),
        "--os-sandbox must clear LSC_BUILD_CACHE_READ in build and check children: {failed_err}"
    );
}

/// Legacy bare positional `lsc <sources> -o <out>` (without `--build-cache`)
/// stays completely uncached for compare suites and N12: it neither creates
/// `lsc/build/` nor consults an already-populated `lsc/build/`.
#[test]
fn legacy_positional_raw_build_stays_uncached() {
    let compiler = lsc();
    let dir = scratch("legacy-positional-uncached");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let source = dir.join("main.lsc");
    let out1 = dir.join("prog1");
    let out2 = dir.join("prog2");
    std::fs::write(&source, "fn main[log]():\n  log(\"raw-ok\")\n").unwrap();

    // 1. Fresh cache home: bare positional build creates no lsc/build/ and lowers storeless.
    let mut cmd1 = Command::new(compiler);
    cmd1.args([source.to_str().unwrap(), "-o", out1.to_str().unwrap()]);
    environment(&mut cmd1, &home);
    cmd1.env("LSC_BUILD_CACHE_LOG", "1");
    let r1 = cpu_limit::run(&mut cmd1, LIMIT).unwrap();
    assert!(r1.status.success(), "raw build 1: {}", shown(&r1));
    assert!(!home.join("lsc").join("build").exists(), "legacy rawBuild must not create lsc/build/");
    let r1_err = text(&r1.stderr);
    assert!(r1_err.contains("lowering without a store"), "expected storeless lowering: {r1_err}");
    assert!(!r1_err.contains("units cache"), "legacy rawBuild must not use units cache: {r1_err}");
    assert!(!r1_err.contains("check cache:"), "legacy rawBuild must not use check cache: {r1_err}");

    // 2. Populate lsc/build/ via `lsc run`, then run bare positional build again:
    //    still lowers storeless and never hits lsc/build/.
    let warm_run = run(compiler, &[source.to_str().unwrap()], &home, &stdin, &[]);
    assert!(warm_run.status.success(), "warm run: {}", shown(&warm_run));
    assert!(home.join("lsc").join("build").is_dir(), "lsc run populates lsc/build/");

    let mut cmd2 = Command::new(compiler);
    cmd2.args([source.to_str().unwrap(), "-o", out2.to_str().unwrap()]);
    environment(&mut cmd2, &home);
    cmd2.env("LSC_BUILD_CACHE_LOG", "1");
    let r2 = cpu_limit::run(&mut cmd2, LIMIT).unwrap();
    assert!(r2.status.success(), "raw build 2: {}", shown(&r2));
    let r2_err = text(&r2.stderr);
    assert!(r2_err.contains("lowering without a store"), "expected storeless lowering: {r2_err}");
    assert!(
        !r2_err.contains("units cache") && !r2_err.contains("cache hit"),
        "legacy rawBuild must not consult populated lsc/build/: {r2_err}"
    );
}

/// Cache kill switches: `LSC_RUN_CACHE=off` creates neither `lsc/run/` nor
/// `lsc/build/`; `LSC_BUILD_CACHE=off` keeps `lsc/run/` exact hits working
/// while never creating or using `lsc/build/`.
#[test]
fn run_build_cache_respects_kill_switches() {
    let compiler = lsc();
    let dir = scratch("run-build-cache-kill-switches");
    let stdin = input(&dir);
    let source = dir.join("main.lsc");
    std::fs::write(&source, "fn main[log]():\n  log(\"ks-1\")\n").unwrap();

    // 1. LSC_RUN_CACHE=off: neither lsc/run/ nor lsc/build/ is created.
    let home_run_off = dir.join("cache-run-off");
    let r_off = run(
        compiler,
        &[source.to_str().unwrap()],
        &home_run_off,
        &stdin,
        &[("LSC_RUN_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(r_off.status.success(), "LSC_RUN_CACHE=off: {}", shown(&r_off));
    assert_eq!(text(&r_off.stdout), "ks-1\n");
    assert!(!home_run_off.join("lsc").join("run").exists(), "LSC_RUN_CACHE=off must not create lsc/run/");
    assert!(!home_run_off.join("lsc").join("build").exists(), "LSC_RUN_CACHE=off must not create lsc/build/");
    assert!(text(&r_off.stderr).contains("lsc build: cache off\n"), "{}", shown(&r_off));

    // 2. LSC_BUILD_CACHE=off: lsc/run/ still hits on unchanged script, lsc/build/ never created.
    let home_build_off = dir.join("cache-build-off");
    let b1 = run(
        compiler,
        &[source.to_str().unwrap()],
        &home_build_off,
        &stdin,
        &[("LSC_BUILD_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(b1.status.success(), "LSC_BUILD_CACHE=off cold: {}", shown(&b1));
    assert_eq!(text(&b1.stdout), "ks-1\n");
    assert!(text(&b1.stderr).contains("lsc build: cache off\n"), "{}", shown(&b1));
    assert!(home_build_off.join("lsc").join("run").is_dir(), "LSC_BUILD_CACHE=off keeps lsc/run/");
    assert!(
        !home_build_off.join("lsc").join("build").exists(),
        "LSC_BUILD_CACHE=off must not create lsc/build/"
    );

    let b2 = run(
        compiler,
        &[source.to_str().unwrap()],
        &home_build_off,
        &stdin,
        &[("LSC_BUILD_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(b2.status.success(), "LSC_BUILD_CACHE=off exact hit: {}", shown(&b2));
    assert_eq!(text(&b2.stdout), "ks-1\n");
    assert!(
        text(&b2.stderr).contains("lsc run: cache hit\n") || text(&b2.stderr).contains("manifest hit"),
        "{}",
        shown(&b2)
    );
    assert!(
        !home_build_off.join("lsc").join("build").exists(),
        "LSC_BUILD_CACHE=off exact hit must not create lsc/build/"
    );

    // Edit source with LSC_BUILD_CACHE=off: misses lsc/run/, builds storeless, still no lsc/build/.
    std::fs::write(&source, "fn main[log]():\n  log(\"ks-2\")\n").unwrap();
    let b3 = run(
        compiler,
        &[source.to_str().unwrap()],
        &home_build_off,
        &stdin,
        &[("LSC_BUILD_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(b3.status.success(), "LSC_BUILD_CACHE=off edit: {}", shown(&b3));
    assert_eq!(text(&b3.stdout), "ks-2\n");
    assert!(text(&b3.stderr).contains("lsc build: cache off\n"), "{}", shown(&b3));
    assert!(
        !home_build_off.join("lsc").join("build").exists(),
        "LSC_BUILD_CACHE=off edit must not create lsc/build/"
    );
}

/// When `lsc/build/` cannot be written on an `lsc run` warm edit, the build
/// still succeeds and runs the program, AND prints the single build-cache store
/// warning line on stderr even without `LSC_BUILD_CACHE_LOG=1`.
#[cfg(unix)]
#[test]
fn warm_edit_lsc_run_warns_when_build_cache_is_unwritable() {
    use std::os::unix::fs::PermissionsExt;

    let compiler = lsc();
    let dir = scratch("warm-edit-run-unwritable-build-cache");
    let stdin = input(&dir);
    let home = dir.join("cache");
    let lib_dir = dir.join("lib");
    let app_dir = dir.join("app");
    std::fs::create_dir_all(&lib_dir).unwrap();
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(lib_dir.join("helper.lsc"), "pub fn val(n: int) -> int:\n  n.add(1, saturate)\n").unwrap();
    let main = app_dir.join("main.lsc");
    let dep_arg = format!("helper={}", lib_dir.display());

    // 1. Cold run populates lsc/build/.
    std::fs::write(&main, "import helper\n\nfn main[log]():\n  log(helper.val(1).text())\n").unwrap();
    let cold = run(compiler, &["--dep", dep_arg.as_str(), main.to_str().unwrap()], &home, &stdin, &[]);
    assert!(cold.status.success(), "cold run: {}", shown(&cold));
    assert_eq!(text(&cold.stdout), "2\n");

    let build_dir = home.join("lsc").join("build");
    assert!(build_dir.is_dir(), "cold run must populate lsc/build/");

    // 2. Make lsc/build/ and every subdirectory read-only so warm-edit stores fail.
    let mut locked = vec![build_dir.clone()];
    for entry in std::fs::read_dir(&build_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            locked.push(path);
        }
    }
    for path in &locked {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o500)).unwrap();
    }

    // 3. Warm 1-line edit WITHOUT LSC_BUILD_CACHE_LOG=1 and WITHOUT LSC_RUN_CACHE_LOG=1.
    std::fs::write(&main, "import helper\n\nfn main[log]():\n  log(helper.val(41).text())\n").unwrap();
    let mut cmd = Command::new(compiler);
    cmd.args(["run", "--dep", dep_arg.as_str(), main.to_str().unwrap()]);
    environment(&mut cmd, &home);
    cmd.env_remove("LSC_RUN_CACHE_LOG");
    cmd.env_remove("LSC_BUILD_CACHE_LOG");
    cmd.stdin(Stdio::from(std::fs::File::open(&stdin).unwrap()));
    let warm = cpu_limit::run(&mut cmd, LIMIT).unwrap();

    // Restore permissions before asserting so cleanup never leaves unwritable dirs.
    for path in &locked {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }

    assert!(warm.status.success(), "warm edit must still succeed: {}", shown(&warm));
    assert_eq!(text(&warm.stdout), "42\n");
    let err = text(&warm.stderr);
    let warn_lines: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("lsc build: warning: build cache entry not stored at "))
        .collect();
    assert_eq!(
        warn_lines.len(),
        1,
        "expected exactly one build cache store warning line without LSC_BUILD_CACHE_LOG: {err}"
    );
    assert!(
        warn_lines[0].contains(&build_dir.to_string_lossy().to_string()),
        "warning must name build cache dir {}: {err}",
        build_dir.display()
    );
}
