//! lsc's files carried inside lsc2's executable (compiler/lsc/home.lsc and
//! home_file.lsc). Stage 1 is the lsc2 tests/support/lsc.rs
//! gives, which reads this checkout.
//!
//! 1. `lsc --write-home` writes the home file, and stage 1's `build
//!    --home` of compiler/lsc is a stage 2 that carries it as an ELF
//!    section `.lsc_home` in no loaded segment.
//! 2. That stage 2, copied outside any checkout and run from another
//!    folder outside one, builds programs that import `lsc/sha1` and that
//!    use the hidden `ed25519` module, and they print what stage 1's
//!    builds in the checkout print. `--version` prints the commit the
//!    home names.
//! 3. A region whose text does not match its sha256 is an error that
//!    names the file; lsc2 reads nothing from the disk in its place. The
//!    stage is bound to its region (home.lsc, `boundRegion`): another
//!    region in its file, as an update that puts another lsc at its path
//!    gives it, is an error too.
//! 4. Stage 2 builds compiler/lsc with the same `--home` to the same
//!    bytes (stage 3), and writes the same home file from its region.
//! 5. `build --home` refuses a file that is not a home or not this lsc's
//!    files, `--target node`, and a program that holds no place for the
//!    region's sha256 (home.lsc, `boundRegion`); one that holds it is
//!    bound to the region and otherwise as it is without.
//! 6. An arm64 macOS program built with `--home` carries it in a signed,
//!    read-only segment `__LSC_HOME` and is bound to it; on an Apple
//!    Silicon Mac `codesign --verify --strict` takes it and it runs. It
//!    is lsc, and signed `lsc` whatever its file's name, where a program
//!    built without `--home` is signed under its file's name.
//! 7. The run cache's and the build cache's keys of a carried stage name
//!    no runtime folder, since it never reads one: a program run or built from two
//!    working folders, each with a runtime/ of its own, is one compile. An
//!    lsc with no region still keys each folder's runtime/ apart.
//! 8. A carried stage keys its caches on the digest of its code and carried
//!    files that `build --home` wrote: a
//!    reinstall at another path and a release of the same code naming
//!    another commit hit; another digest misses; zeros key by the file; a
//!    damaged digest uses no cache. A child given a parent identity that
//!    is not its own refuses, and one given its own writes it to the
//!    acknowledgement file its parent names.
//!
//! The carried stage 2 runs on x86_64 Linux only here: the tests build for
//! this host. An arm64 macOS lsc with `--home` builds on Linux too, and
//! was run on a Mac by hand (the PR that brought these tests). A build
//! without `--home` is byte for byte what it was;
//! tests/compiler_lsc_n12.rs holds the stages to it.

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::Duration;

use shared_lsc::cpu_limit::CheckedOutput;
use shared_lsc::{cpu_limit, lsc_unbound as lsc};

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// The commit the test's home file names.
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The CPU time a stage's build of compiler/lsc may take: a stage built
/// itself in 135 s of user time at load 150 on a 48-core host (Nov 5), and in about
/// 60 s on a quiet box.
const STAGE_LIMIT: Duration = Duration::from_secs(600);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Whether this host runs what the tests build: lsc builds for x86_64
/// Linux here, and reads the region of an ELF file.
fn runs_here() -> bool {
    cfg!(all(target_os = "linux", target_arch = "x86_64"))
}

/// A fresh directory for one test's files, under the target directory.
fn scratch(name: &str) -> PathBuf {
    let directory = target_tmpdir().join("compiler-lsc-home").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A fresh directory in the system's temporary folder, outside any
/// checkout: no folder above it holds runtime/strings.lsc, so an lsc there
/// has no home to read but the region it carries.
fn outside(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("lsc-home-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let directory = std::fs::canonicalize(&directory).unwrap();
    assert!(
        !directory.ancestors().any(|dir| dir.join("runtime/strings.lsc").is_file()),
        "{} is inside a checkout",
        directory.display()
    );
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn shown(what: &str, output: &Output) -> String {
    format!("{what}: {}\nstdout:\n{}\nstderr:\n{}", output.status, text(&output.stdout), text(&output.stderr))
}

/// `compiler`'s run of `args` in `directory`, within `STAGE_LIMIT`. A
/// compiler a test has just written can be busy for a moment (ETXTBSY):
/// a child another test forked meanwhile holds it open for writing until
/// that child execs, so the run is tried again.
fn run_in(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    run_with(compiler, directory, args, &[])
}

/// `run_in`, with `variables` set as well.
fn run_with(compiler: &Path, directory: &Path, args: &[&str], variables: &[(&str, &Path)]) -> Output {
    run_without(compiler, directory, args, variables, &[])
}

/// `run_with`, with each of `removed` unset, except a name `variables` sets.
fn run_without(
    compiler: &Path,
    directory: &Path,
    args: &[&str],
    variables: &[(&str, &Path)],
    removed: &[&str],
) -> Output {
    for _ in 0..100 {
        let mut command = Command::new(compiler);
        command.current_dir(directory).env("LSC_DIAGNOSTICS_LOG", "off").args(args);
        for (name, value) in variables {
            command.env(name, value);
        }
        // A name the call sets wins over the same name in `removed`.
        for name in removed.iter().filter(|n| !variables.iter().any(|(v, _)| v == *n)) {
            command.env_remove(name);
        }
        match cpu_limit::run(&mut command, STAGE_LIMIT) {
            Err(error) if error.contains("os error 26") => std::thread::sleep(Duration::from_millis(50)),
            run => return run.unwrap_or_else(|error| panic!("{} {args:?}: {error}", compiler.display())),
        }
    }
    panic!("{} {args:?}: the file stayed busy", compiler.display())
}

/// The home file and the stage 2 that carries it, made once for the tests
/// of this binary: the home, stage 2 where stage 1 built it, and a copy of
/// stage 2 outside any checkout, as `lsc`.
struct Carried {
    home: PathBuf,
    stage2: PathBuf,
    copy: PathBuf,
}

fn carried() -> &'static Carried {
    static CARRIED: OnceLock<Carried> = OnceLock::new();
    CARRIED.get_or_init(|| {
        let directory = scratch("carried");
        let home = directory.join("home");
        let stage2 = directory.join("stage2");
        let wrote =
            run_in(lsc(), &root(), &["--write-home", "--commit", COMMIT, "-o", home.to_str().unwrap()]);
        assert!(
            wrote.status.success() && wrote.stdout.is_empty() && wrote.stderr.is_empty(),
            "{}",
            shown("--write-home", &wrote)
        );
        let built = run_in(
            lsc(),
            &root(),
            &["build", "--home", home.to_str().unwrap(), "compiler/lsc", "-o", stage2.to_str().unwrap()],
        );
        assert!(built.status.success(), "{}", shown("stage 1's build of compiler/lsc with --home", &built));
        let copy = outside("bin").join("lsc");
        std::fs::copy(&stage2, &copy).unwrap();
        Carried { home, stage2, copy }
    })
}

/// The ELF section `name` of `file`: its offset and size, read as
/// home.lsc reads them.
fn section(file: &[u8], name: &str) -> Option<(usize, usize)> {
    let word = |at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap()) as usize;
    let half = |at: usize| u16::from_le_bytes(file[at..at + 2].try_into().unwrap()) as usize;
    let quarter = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let (shoff, shnum, strndx) = (word(0x28), half(0x3c), half(0x3e));
    let table = shoff + strndx * 64;
    let names = &file[word(table + 0x18)..word(table + 0x18) + word(table + 0x20)];
    (0..shnum).map(|i| shoff + i * 64).find_map(|at| {
        let named = &names[quarter(at)..];
        let end = named.iter().position(|&b| b == 0)?;
        (&named[..end] == name.as_bytes()).then(|| (word(at + 0x18), word(at + 0x20)))
    })
}

/// The file ranges of `file`'s loaded segments (PT_LOAD).
fn loaded(file: &[u8]) -> Vec<(usize, usize)> {
    let word = |at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap()) as usize;
    let phoff = word(0x20);
    let phnum = u16::from_le_bytes(file[0x38..0x3a].try_into().unwrap()) as usize;
    (0..phnum)
        .map(|i| phoff + i * 56)
        .filter(|&at| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) == 1)
        .map(|at| (word(at + 8), word(at + 8) + word(at + 32)))
        .collect()
}

/// Where the bytes of `path` are in `file`, a stage that carries a home:
/// their offset in the file and how many there are (a deflated text's
/// stored bytes, home_file.lsc).
fn carried_text(file: &[u8], path: &str) -> (usize, usize) {
    let (at, size) = section(file, ".lsc_home").expect("no .lsc_home section");
    let region = &file[at..at + size];
    let lines: Vec<&[u8]> = region.splitn(4, |&b| b == b'\n').collect();
    let counts = text(lines[2]);
    let list_size: usize = counts.split(' ').nth(1).unwrap().parse().unwrap();
    let head = lines[0].len() + lines[1].len() + lines[2].len() + 3;
    let list = text(&region[head..head + list_size]);
    let line = list.lines().find(|line| line.starts_with(&format!("{path} "))).expect("no entry");
    let fields: Vec<&str> = line.split(' ').collect();
    (at + head + list_size + fields[1].parse::<usize>().unwrap(), fields[2].parse().unwrap())
}

/// The programs a carried lsc builds from outside any checkout: one
/// imports the `lsc` library, one uses the hidden `ed25519` module.
const PROGRAMS: [(&str, &str); 2] = [
    ("sha1.lsc", "import lsc/sha1\n\nfn main[log]():\n  log(sha1.sha1Text(\"abc\"))\n"),
    (
        "keys.lsc",
        "fn main[log]() -> null | Ed25519Error:\n  k = ed25519.key(Bytes(size: 32))!\n  log(k.publicKey().hex())\n  null\n",
    ),
];

#[test]
fn a_carried_lsc_builds_from_outside_any_checkout() {
    if !runs_here() {
        eprintln!("lsc reads a carried home only from an x86_64 Linux build here; not checked");
        return;
    }
    let carried = carried();
    let work = outside("work");
    let expected = scratch("expected");
    for (name, source) in PROGRAMS {
        std::fs::write(work.join(name), source).unwrap();
        std::fs::write(expected.join(name), source).unwrap();
        let stem = name.trim_end_matches(".lsc");
        let stage1 = Command::new(lsc())
            .current_dir(&expected)
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .args(["build", name, "-o", stem])
            .checked_output();
        assert!(stage1.status.success(), "{}", shown(&format!("stage 1's build of {name}"), &stage1));
        let want = Command::new(expected.join(stem)).checked_output();
        assert!(want.status.success(), "{}", shown(&format!("stage 1's {stem}"), &want));
        let built = run_in(&carried.copy, &work, &["build", name, "-o", stem]);
        assert!(built.status.success(), "{}", shown(&format!("the carried lsc's build of {name}"), &built));
        assert!(built.stdout.is_empty() && built.stderr.is_empty(), "{}", shown(name, &built));
        let got = Command::new(work.join(stem)).checked_output();
        assert_eq!(text(&got.stdout), text(&want.stdout), "{name}");
        assert_eq!(got.status.code(), want.status.code(), "{name}");
    }
    // The folder holds only the programs: nothing was read from it.
    assert!(!work.join("runtime").exists() && !work.join("lib").exists());
    let version = run_in(&carried.copy, &work, &["--version"]);
    assert_eq!(text(&version.stdout), format!("lsc {COMMIT}\n"), "{}", shown("--version", &version));
    let plain = run_in(lsc(), &work, &["--version"]);
    assert_eq!(text(&plain.stdout), "lsc 0.1.0\n", "{}", shown("stage 1's --version", &plain));
    // `update --status` names the running lsc's version as `--version` does.
    // Its root is not made yet, so no umask can give it modes `lsc update`
    // refuses.
    let updates = scratch("update-root").join("lsc");
    for (compiler, version) in [(carried.copy.as_path(), COMMIT), (lsc(), "0.1.0")] {
        let status = run_with(compiler, &work, &["update", "--status"], &[("LSC_UPDATE_ROOT", &updates)]);
        let what = format!("{}'s update --status", compiler.display());
        assert!(status.status.success(), "{}", shown(&what, &status));
        let running =
            text(&status.stdout).lines().find(|line| line.starts_with("running: ")).map(str::to_owned);
        assert!(
            running.is_some_and(|line| line.contains(&format!(" (lsc {version}): "))),
            "{}",
            shown(&what, &status)
        );
    }
    std::fs::remove_dir_all(&work).ok();
}

#[test]
fn the_region_is_a_section_no_segment_loads() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let file = std::fs::read(&carried.stage2).unwrap();
    let (at, size) = section(&file, ".lsc_home").expect("stage 2 has no .lsc_home section");
    // The home file, then the runtime units checked beside it
    // (`<home>.units`, compiler/lsc/embedded_units.lsc), which a stage
    // carries after the home's last text.
    let home = std::fs::read(&carried.home).unwrap();
    assert!(size >= home.len(), "the section is shorter than the home file");
    assert_eq!(home, file[at..at + home.len()], "the section does not start with the home file");
    if size > home.len() {
        assert!(
            file[at + home.len()..at + size].starts_with(b"lsc-units 1\n"),
            "what follows the home in the section is not a block of checked units"
        );
    }
    for (start, end) in loaded(&file) {
        assert!(
            end <= at || start >= at + size,
            "a PT_LOAD at {start}..{end} maps the region at {at}..{}",
            at + size
        );
    }
    if let Ok(readelf) = Command::new("readelf").args(["-S", "-W"]).arg(&carried.stage2).output() {
        let sections = text(&readelf.stdout);
        assert!(readelf.status.success() && sections.contains(".lsc_home"), "readelf -S:\n{sections}");
    }
    // Stage 1 holds `boundRegion`'s zeros once; stage 2 holds, once, the
    // sha256 of its region's head and entry list in their place.
    unbound_place(&std::fs::read(lsc()).unwrap());
    if let Some(bound) = bound_text(&std::fs::read(&carried.home).unwrap()) {
        let count = |text: &[u8]| file.windows(text.len()).filter(|window| *window == text).count();
        assert_eq!(count(bound.as_bytes()), 1, "stage 2 is not bound to its region once");
        assert_eq!(count(unbound().as_bytes()), 0, "stage 2 holds `boundRegion`'s zeros");
    }
}

/// Another region in the carried stage's file, as an update that puts
/// another lsc at its path while it runs gives it: the stage reads none of
/// it, and says so.
/// The commit `another_region`'s home names.
const OTHER_COMMIT: &str = "fedcba9876543210fedcba9876543210fedcba98";

/// The carried stage's file with another region in its section, one that
/// names `OTHER_COMMIT`: the file another release would be, to the stage.
fn another_region(name: &str) -> Vec<u8> {
    let carried = carried();
    let other = scratch(name).join("home");
    let wrote =
        run_in(lsc(), &root(), &["--write-home", "--commit", OTHER_COMMIT, "-o", other.to_str().unwrap()]);
    assert!(wrote.status.success(), "{}", shown("--write-home", &wrote));
    let other = std::fs::read(&other).unwrap();
    let mut file = std::fs::read(&carried.copy).unwrap();
    let (at, size) = section(&file, ".lsc_home").expect("no .lsc_home section");
    // The home comes first in the section, the checked units after it
    // (compiler/lsc/embedded_units.lsc), which stay: the length of the
    // home the code is bound to (`homeLength`) holds for the other home
    // only where it is as long.
    let home = std::fs::read(&carried.home).unwrap();
    assert_eq!(other.len(), home.len(), "a home naming another commit is as long");
    assert!(size > home.len(), "the section holds no checked units after the home");
    file[at..at + other.len()].copy_from_slice(&other);
    file
}

#[test]
fn a_region_the_stage_is_not_bound_to_is_an_error() {
    if !runs_here() {
        return;
    }
    let commit = OTHER_COMMIT;
    let file = another_region("another");
    let bin = outside("another");
    let replaced = bin.join("lsc");
    std::fs::write(&replaced, &file).unwrap();
    std::fs::set_permissions(&replaced, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let work = outside("another-work");
    std::fs::write(work.join("sha1.lsc"), PROGRAMS[0].1).unwrap();
    for args in [&["--version"][..], &["build", "sha1.lsc", "-o", "program"][..]] {
        let ran = run_in(&replaced, &work, args);
        let what = format!("{args:?} by a stage whose file holds another region");
        assert_eq!(ran.status.code(), Some(1), "{}", shown(&what, &ran));
        let error = text(&ran.stderr);
        assert!(
            error.contains("does not hold the lsc files this executable carries (it holds another)")
                && !error.contains(commit),
            "{}",
            shown(&what, &ran)
        );
        assert!(ran.stdout.is_empty(), "{}", shown(&what, &ran));
    }
    assert!(!work.join("program").exists());
}

/// A carried stage whose file is renamed over while it runs, as a follower host installs each release:
/// `lsc test`, one test at a time, runs `test_a_rename.lsc`, which renames the next release
/// (`another_region`) over the running stage's path, then checks, builds and runs
/// `test_b_after.lsc`, which imports the `lsc` library the stage carries.
/// Its children start as the very program that runs (/proc/self/exe) and
/// read its region from the running file, so they build; a child started
/// from the path would run the next release and a region read from it would
/// hold another, and before this both failed, the first with nothing said.
#[test]
fn a_carried_stage_keeps_working_when_its_file_is_renamed_over() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let bin = outside("renamed");
    let running = bin.join("lsc");
    std::fs::copy(&carried.copy, &running).unwrap();
    let next = bin.join("lsc.next");
    let release = another_region("renamed");
    std::fs::write(&next, &release).unwrap();
    std::fs::set_permissions(&next, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let work = outside("renamed-work");
    std::fs::write(
        work.join("test_a_rename.lsc"),
        "fn main[env, fs]() -> null | IoError:\n  await fs.rename(env.get(\"RENAME_FROM\") catch null ?: \"\", env.get(\"RENAME_TO\") catch null ?: \"\")!\n  null\n",
    )
    .unwrap();
    std::fs::write(
        work.join("test_b_after.lsc"),
        "import lsc/sha1\n\nfn main() -> int in 0..255:\n  if sha1.sha1Text(\"abc\") == \"a9993e364706816aba3e25717850c26c9cd0d89d\": return 0\n  1\n",
    )
    .unwrap();
    // A cache of its own, so each build is a miss, built in children.
    let cache = outside("renamed-cache");
    let ran = run_with(
        &running,
        &work,
        &["test", "--jobs", "1", "test_a_rename.lsc", "test_b_after.lsc"],
        &[("RENAME_FROM", &next), ("RENAME_TO", &running), ("XDG_CACHE_HOME", &cache)],
    );
    let what = "lsc test by a stage whose file is renamed over while it runs";
    assert!(ran.status.success(), "{}", shown(what, &ran));
    assert!(text(&ran.stdout).contains("2 passed, 0 failed"), "{}", shown(what, &ran));
    assert_eq!(std::fs::read(&running).unwrap(), release, "the next release is not at the stage's path");
    assert!(!next.exists());
    for directory in [bin, work, cache] {
        std::fs::remove_dir_all(directory).ok();
    }
}

/// One byte of a carried file flipped: a runtime unit, and a file of the
/// `lsc` library, each checked as it is read.
#[test]
fn a_damaged_region_is_an_error_that_names_the_file() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    // Each program's build uses what it damages: `upper` is the strings
    // unit's, and the third damages the name of the io unit's export that
    // `args.executable()` calls, which lsc looks for before it plans any
    // unit.
    let programs = [
        ("upper.lsc", "fn main[log]():\n  log(\"hi\".upper())\n", "runtime/strings.lsc", None),
        ("sha1.lsc", PROGRAMS[0].1, "lib/sha1/sha1.lsc", None),
        (
            "own.lsc",
            "fn main[args, log]():\n  log(args.executable() ?: \"none\")\n",
            "runtime/io.lsc",
            Some("@export(\"lsc_args_executable\")"),
        ),
    ];
    for (name, source, path, needle) in programs {
        let mut file = std::fs::read(&carried.copy).unwrap();
        let (at, length) = carried_text(&file, path);
        assert!(length > 100);
        let flip = match needle {
            Some(needle) => {
                let text = &file[at..at + length];
                let found = text
                    .windows(needle.len())
                    .position(|window| window == needle.as_bytes())
                    .expect("no export");
                at + found + needle.len() - 3
            }
            None => at + 100,
        };
        file[flip] ^= 0x20;
        let bin = outside("damaged");
        let damaged = bin.join("lsc");
        std::fs::write(&damaged, &file).unwrap();
        std::fs::set_permissions(&damaged, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let work = outside("damaged-work");
        std::fs::write(work.join(name), source).unwrap();
        let built = run_in(&damaged, &work, &["build", name, "-o", "program"]);
        let error = text(&built.stderr);
        let what = format!("the build of {name} by an lsc whose {path} is damaged");
        assert_eq!(built.status.code(), Some(1), "{}", shown(&what, &built));
        assert!(
            error.contains(&format!("its {path} does not match its sha256"))
                && error.contains("reinstall lsc"),
            "{}",
            shown(&what, &built)
        );
        assert!(!work.join("program").exists(), "{what}: it wrote a program");
    }
}

/// The program each working folder runs and builds (`working_folder`).
const HELLO: &str = "fn main[log]():\n  log(\"hello\")\n";

/// The caches' settings a developer's shell may hold, unset for
/// `cache_said`, which says what the cache did with its defaults; and the
/// Rust lsc's clang settings, which `lsc run` warns of, so its standard
/// error holds only the cache's line.
const CACHE_SETTINGS: [&str; 15] = [
    "LSC_RUN_CACHE",
    "LSC_RUN_CACHE_READ",
    "LSC_BUILD_CACHE",
    "LSC_BUILD_CACHE_READ",
    "LSC_RUN_CACHE_MAX_BYTES",
    "LSC_BUILD_CACHE_MAX_BYTES",
    "LSC_CHECK_CACHE",
    "LSC_LOWER_CACHE",
    "LSC_LINK_CACHE",
    "LSC_BUILD_CACHE_LOG",
    "LSC_CLANG_JOBS",
    "LSC_CLANG_WAIT_SECS",
    "LSC_UNIT_CACHE",
    "LSC_RUN_SCRIPT",
    "LSC_CACHE_IDENTITY",
];

/// A working folder outside any checkout, as a worktree is to an lsc
/// installed outside it: `hello.lsc`, and a runtime/ of its own, each file
/// a copy of this checkout's, so its runtime units have another folder's
/// text and identities of their own.
fn working_folder(name: &str) -> PathBuf {
    let folder = outside(name);
    std::fs::create_dir_all(folder.join("runtime")).unwrap();
    for entry in std::fs::read_dir(root().join("runtime")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            std::fs::copy(&path, folder.join("runtime").join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::write(folder.join("hello.lsc"), HELLO).unwrap();
    folder
}

/// What the cache did with `compiler`'s `lsc run` or `lsc build` (`args`)
/// in `directory`, with `cache` as its cache home: `hit` or `miss`, from
/// its `lsc run: cache ...` or `lsc build: cache ...` line
/// (`LSC_RUN_CACHE_LOG=1`), or `off` where it used no cache (`lsc build:
/// cache off`, or a run with no cache line). A run prints `hello`.
fn cache_said(compiler: &Path, directory: &Path, args: &[&str], cache: &Path) -> &'static str {
    cache_said_with(compiler, directory, args, cache, &[])
}

/// `cache_said` with `more` environment variables set.
fn cache_said_with(
    compiler: &Path,
    directory: &Path,
    args: &[&str],
    cache: &Path,
    more: &[(&str, &Path)],
) -> &'static str {
    let mut env = vec![("XDG_CACHE_HOME", cache), ("LSC_RUN_CACHE_LOG", Path::new("1"))];
    env.extend_from_slice(more);
    let output = run_without(compiler, directory, args, &env, &CACHE_SETTINGS);
    let what = format!("{} {args:?} in {}", compiler.display(), directory.display());
    assert!(output.status.success(), "{}", shown(&what, &output));
    if args[0] == "run" {
        assert_eq!(text(&output.stdout), "hello\n", "{}", shown(&what, &output));
    }
    let said = text(&output.stderr);
    for word in ["hit", "miss"] {
        if said.lines().any(|line| line == format!("lsc {}: cache {word}", args[0])) {
            return word;
        }
    }
    // No entry read or kept: `lsc build` says `cache off`; `lsc run` with no
    // key says nothing (run.lsc, `runTool`).
    let off = format!("lsc {}: cache off", args[0]);
    if said.lines().any(|line| line == off) || (args[0] == "run" && !said.contains("lsc run: cache")) {
        return "off";
    }
    panic!("no cache line: {}", shown(&what, &output))
}

/// A carried stage reads its
/// runtime units from its region, never from the runtime/ a working folder
/// holds (units_read.lsc, `readUnits`), so neither its run cache's key nor
/// its build cache's names that folder. One program run, or built, from two
/// working folders that each hold a runtime/ of their own is one compile,
/// and the second build gives the first's bytes. An lsc with no region,
/// outside any checkout, reads each folder's runtime/, so its keys still
/// tell the two apart. Each command has a cache home of its own, so `lsc
/// run` never takes `lsc build`'s entry, or the reverse.
#[test]
fn working_folders_share_a_carried_stages_cache_entries() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    // An lsc with no region and no home: it reads runtime/ from the
    // working folder (units_read.lsc, `runtimeDir`).
    let bin = outside("plain");
    let plain = bin.join("lsc");
    std::fs::copy(lsc(), &plain).unwrap();
    let a = working_folder("folder-a");
    let b = working_folder("folder-b");
    let run = ["run", "hello.lsc"];
    let build = ["build", "hello.lsc", "-o", "hello"];
    for (compiler, second) in [(&carried.copy, "hit"), (&plain, "miss")] {
        let what = |command: &str| format!("{}'s {command} from the second folder", compiler.display());
        let runs = outside("runs");
        assert_eq!(cache_said(compiler, &a, &run, &runs), "miss");
        assert_eq!(cache_said(compiler, &b, &run, &runs), second, "{}", what("run"));
        assert_eq!(cache_said(compiler, &a, &run, &runs), "hit");
        let builds = outside("builds");
        assert_eq!(cache_said(compiler, &a, &build, &builds), "miss");
        assert_eq!(cache_said(compiler, &b, &build, &builds), second, "{}", what("build"));
        assert_eq!(cache_said(compiler, &a, &build, &builds), "hit");
        if second == "hit" {
            assert!(
                std::fs::read(a.join("hello")).unwrap() == std::fs::read(b.join("hello")).unwrap(),
                "{}: other bytes",
                what("build")
            );
        }
        for directory in [runs, builds] {
            std::fs::remove_dir_all(directory).ok();
        }
    }
    for directory in [a, b, bin] {
        std::fs::remove_dir_all(directory).ok();
    }
}

/// Where `file` holds `marker` (16 bytes) followed by a sha256 in hex,
/// which it holds once: the offset of the hex digits.
fn digest_place(file: &[u8], marker: &str) -> usize {
    let places: Vec<usize> = file
        .windows(marker.len())
        .enumerate()
        .filter(|(_, window)| *window == marker.as_bytes())
        .map(|(at, _)| at + marker.len())
        .collect();
    assert_eq!(places.len(), 1, "`{marker}` is there {} times", places.len());
    places[0]
}

/// `bytes` as an executable at `<outside(name)>/lsc`.
fn installed(name: &str, bytes: &[u8]) -> PathBuf {
    let path = outside(name).join("lsc");
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    path
}

/// Lsc's own build writes the
/// reach digests of its lowering and encoding code into its image
/// (compiler/lsc/reach_digest.lsc, `withReachDigests`). Stage 2, built by
/// this tree's lsc, carries both, 64 lowercase hex digits each and not
/// zeros; and it builds lsc again, through the build cache, to the same
/// digests: the first build a cache miss and the second a hit (`cache_said`),
/// each carrying them.
#[test]
fn lscs_own_build_carries_its_reach_digests() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let digests = |file: &[u8]| {
        let at = digest_place(file, "lsc-reach-digest ");
        assert_eq!(file[at + 64], b' ', "no space between the two digests");
        let lower = text(&file[at..at + 64]);
        let encode = text(&file[at + 65..at + 129]);
        assert_eq!(file[at + 129], b' ', "no space before the checker's digest");
        // The checker's, which the check cache's cutoff keys by
        // (compiler/lsc/check_cache.lsc, `checkCutoffOf`).
        let check = text(&file[at + 130..at + 194]);
        for (what, digest) in [("lowering", &lower), ("encoding", &encode), ("checking", &check)] {
            assert!(
                digest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    && *digest != "0".repeat(64),
                "no {what} reach digest: {digest}"
            );
        }
        (lower, encode, check)
    };
    let stage2 = digests(&std::fs::read(&carried.stage2).unwrap());
    let directory = scratch("reach-digests");
    let cache = directory.join("cache");
    for (n, want) in ["miss", "hit"].iter().enumerate() {
        let out = directory.join(format!("stage3-{n}"));
        let said = cache_said(
            &carried.stage2,
            &root(),
            &["build", "compiler/lsc", "-o", out.to_str().unwrap()],
            &cache,
        );
        assert_eq!(said, *want, "stage 2's build {n} of compiler/lsc: cache {said}, not {want}");
        assert_eq!(
            digests(&std::fs::read(&out).unwrap()),
            stage2,
            "stage 3, a cache {want}, carries other digests"
        );
    }
}

/// lsc's own build for arm64 macOS writes its reach digests before the
/// image is laid out and signed, so the signature holds: lsc-release's
/// `check-macos` (crossBinaryProblem), the check that stands in for
/// a Mac's, finds every page hash right. Before, the digests were written
/// over `reachRegion`'s zeros after the signature, and the page that holds
/// them had a stale hash. The image holds no
/// commit without `--home`, so the check is given the first 40 digits of
/// its encode digest, which it holds.
#[test]
fn lscs_own_macos_build_is_signed_over_its_reach_digests() {
    if !runs_here() {
        return;
    }
    // The release tool stays out of the public copy, which the export marks
    // with .public-copy; here a missing tool still fails the test.
    if root().join(".public-copy").exists() {
        eprintln!("skipped: tools/lsc-release.lsc is not in the public copy");
        return;
    }
    let carried = carried();
    let directory = scratch("reach-macos");
    let out = directory.join("lsc-macos");
    let built = run_in(
        &carried.stage2,
        &root(),
        &["build", "--target", "arm64-macos", "compiler/lsc", "-o", out.to_str().unwrap()],
    );
    assert!(built.status.success(), "{}", shown("stage 2's arm64-macos build of compiler/lsc", &built));
    let file = std::fs::read(&out).unwrap();
    let at = digest_place(&file, "lsc-reach-digest ");
    let encode = text(&file[at + 65..at + 129]);
    assert_ne!(encode, "0".repeat(64), "the macOS build carries no encode digest");
    let checked = run_in(
        &carried.stage2,
        &root(),
        &["run", "tools/lsc-release.lsc", "--", "check-macos", out.to_str().unwrap(), &encode[..40]],
    );
    assert!(checked.status.success(), "{}", shown("lsc-release check-macos", &checked));
    assert!(text(&checked.stdout).contains("every page hash right"), "{}", shown("check-macos", &checked));
}

/// A release lsc keys its caches on the
/// digest of its code and carried files that `build --home` wrote
/// (home.lsc, `codeRegion`; build_cache.lsc, `ownIdentity`), not on its
/// file. So a reinstall of the same bytes at another path (a new inode and
/// time, as a follower renames each release in), and another release whose
/// code and carried files are the same and whose region names another
/// commit, bound to it, run and build from the first one's entries. A
/// stage whose code digest differs, as another compiler's would, does not.
#[test]
fn a_reinstall_or_a_release_of_the_same_code_keeps_the_caches() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let original = std::fs::read(&carried.copy).unwrap();
    let code_at = digest_place(&original, "lsc-code-digest ");
    let code = text(&original[code_at..code_at + 64]);
    assert!(code.bytes().all(|b| b.is_ascii_hexdigit()) && code != "0".repeat(64), "no code digest: {code}");
    // Another release of the same code: its region names another commit,
    // and the bound sha256 is that region's.
    let home = std::fs::read(&carried.home).unwrap();
    let other_path = scratch("same-code").join("home");
    let wrote = run_in(
        lsc(),
        &root(),
        &["--write-home", "--commit", OTHER_COMMIT, "-o", other_path.to_str().unwrap()],
    );
    assert!(wrote.status.success(), "{}", shown("--write-home", &wrote));
    let other = std::fs::read(&other_path).unwrap();
    let bound = bound_text(&home).expect("no sha256 tool (sha256sum or shasum) for the bound text");
    let bound_other = bound_text(&other).expect("no sha256 tool (sha256sum or shasum) for the bound text");
    let mut release = original.clone();
    let (at, size) = section(&release, ".lsc_home").expect("no .lsc_home section");
    // The home comes first in the section, the checked units after it,
    // which stay; the bound home length holds only for a home as long.
    assert_eq!(other.len(), home.len(), "a home naming another commit is as long");
    assert!(size > home.len(), "the section holds no checked units after the home");
    release[at..at + other.len()].copy_from_slice(&other);
    let bound_at = digest_place(&release, &bound) - bound.len();
    release[bound_at..bound_at + bound.len()].copy_from_slice(bound_other.as_bytes());
    // Another compiler: one digit of the code digest changed, and one of
    // the semantic digest the program caches key it by (build_cache.lsc,
    // `ownBuildIdentity`), where it holds one.
    let sem_at = digest_place(&original, "lsc-sem-digest  ");
    let sem = text(&original[sem_at..sem_at + 64]);
    assert!(sem.bytes().all(|b| b.is_ascii_hexdigit()) && sem != "0".repeat(64), "no semantic digest: {sem}");
    let flip = |bytes: &mut Vec<u8>, at: usize| bytes[at] = if bytes[at] == b'0' { b'1' } else { b'0' };
    let mut another = original.clone();
    flip(&mut another, code_at);
    let mut other_code = another.clone();
    flip(&mut other_code, sem_at);
    // Another release whose code digest differs only as an edit to a
    // comment gives it, and whose semantic digest is the same: it keeps the
    // program caches' entries.
    let comment_edit = another.clone();
    // Another semantic digest, the same code digest: another compiler for
    // the program caches. A digit other than `other_code`'s, whose entry
    // it would read.
    let mut other_sem = original.clone();
    flip(&mut other_sem, sem_at + 1);
    // A zero semantic digest keys by the code digest, as before it was
    // written; a damaged one uses no cache.
    let mut zero_sem = original.clone();
    zero_sem[sem_at..sem_at + 64].copy_from_slice("0".repeat(64).as_bytes());
    let mut damaged_sem = original.clone();
    damaged_sem[sem_at] = b'g';
    // A stage built before the digest: zeros in its place. It keys by its
    // file, as on main, so a copy at another path is another compiler.
    let mut zeros = original.clone();
    zeros[code_at..code_at + 64].copy_from_slice("0".repeat(64).as_bytes());
    // A damaged digest, not 64 lowercase hex: no cache at all, as for a
    // damaged bound digest.
    let mut damaged = original.clone();
    damaged[code_at] = b'g';
    let first = installed("code-first", &original);
    let reinstall = installed("code-reinstall", &original);
    let next = installed("code-release", &release);
    let other_code = installed("code-other", &other_code);
    let edited = installed("code-comment-edit", &comment_edit);
    let sem_other = installed("code-sem-other", &other_sem);
    let sem_zero = installed("code-sem-zero", &zero_sem);
    let sem_broken = installed("code-sem-damaged", &damaged_sem);
    let zero_a = installed("code-zero-a", &zeros);
    let zero_b = installed("code-zero-b", &zeros);
    let broken = installed("code-damaged", &damaged);
    let ran = run_in(&next, &outside("code-version"), &["--version"]);
    assert!(
        ran.status.success() && text(&ran.stdout).contains(OTHER_COMMIT),
        "{}",
        shown("the next release's --version", &ran)
    );
    let folder = working_folder("code-work");
    for args in [&["run", "hello.lsc"][..], &["build", "hello.lsc", "-o", "hello"][..]] {
        let cache = outside("code-cache");
        assert_eq!(cache_said(&first, &folder, args, &cache), "miss");
        for (compiler, what) in [(&reinstall, "a reinstall"), (&next, "a release of the same code")] {
            assert_eq!(cache_said(compiler, &folder, args, &cache), "hit", "{what}'s {args:?}");
        }
        assert_eq!(cache_said(&other_code, &folder, args, &cache), "miss", "another code digest's {args:?}");
        assert_eq!(
            cache_said(&edited, &folder, args, &cache),
            "hit",
            "another code digest with the same semantic digest's {args:?}"
        );
        assert_eq!(
            cache_said(&sem_other, &folder, args, &cache),
            "miss",
            "another semantic digest's {args:?}",
        );
        assert_eq!(cache_said(&sem_zero, &folder, args, &cache), "miss", "a zero semantic digest's {args:?}");
        assert_eq!(
            cache_said(&sem_zero, &folder, args, &cache),
            "hit",
            "a zero semantic digest's second {args:?}",
        );
        // The kill switch keys by the code digest again, as a stage with a
        // zero semantic digest does (above): it reads that entry, and an
        // edit that moves the code digest is another compiler under it.
        let code_only = [("LSC_CACHE_IDENTITY", Path::new("code"))];
        assert_eq!(
            cache_said_with(&first, &folder, args, &cache, &code_only),
            "hit",
            "LSC_CACHE_IDENTITY=code's {args:?}"
        );
        assert_eq!(
            cache_said_with(&edited, &folder, args, &cache, &code_only),
            "miss",
            "another code digest under LSC_CACHE_IDENTITY=code's {args:?}"
        );
        for _ in 0..2 {
            assert_eq!(
                cache_said(&sem_broken, &folder, args, &cache),
                "off",
                "a damaged semantic digest's {args:?}",
            );
        }
        assert_eq!(cache_said(&zero_a, &folder, args, &cache), "miss", "a zero code digest's {args:?}");
        assert_eq!(cache_said(&zero_a, &folder, args, &cache), "hit", "a zero code digest's second {args:?}");
        assert_eq!(
            cache_said(&zero_b, &folder, args, &cache),
            "miss",
            "a zero code digest at another path's {args:?}"
        );
        for _ in 0..2 {
            assert_eq!(cache_said(&broken, &folder, args, &cache), "off", "a damaged code digest's {args:?}");
        }
        std::fs::remove_dir_all(cache).ok();
    }
    // A child whose parent is another compiler (on macOS, another lsc
    // renamed over the path the parent started it by) does no work, and a
    // child of this one writes its identity where its parent asks: the
    // parent keeps nothing without it (run.lsc, `parentIdentityCheck`,
    // `childAckRefusal`, whose unit test in code_digest.test.lsc holds that
    // an older child, which writes none, is refused). On Linux a parent
    // starts /proc/self/exe, so the race itself can't be staged here; the
    // child's side of the check can.
    let mine = format!("code {code}");
    let theirs = format!("code {}", text(&another[code_at..code_at + 64]));
    for (parent, works) in [(&mine, true), (&theirs, false)] {
        let cache = outside("code-parent-cache");
        let ack = cache.join("ack");
        let ran = run_with(
            &first,
            &folder,
            &["build", "hello.lsc", "-o", "parented"],
            &[
                ("LSC_PARENT_IDENTITY", Path::new(parent)),
                ("LSC_PARENT_IDENTITY_ACK", &ack),
                ("XDG_CACHE_HOME", &cache),
            ],
        );
        let what = format!("a child of {parent}");
        assert_eq!(ran.status.success(), works, "{}", shown(&what, &ran));
        assert_eq!(folder.join("parented").exists(), works, "{what}");
        if works {
            assert_eq!(
                std::fs::read_to_string(&ack).ok().as_deref(),
                Some(mine.as_str()),
                "{what}'s acknowledgement"
            );
        } else {
            assert!(text(&ran.stderr).contains("lsc was replaced while it ran"), "{}", shown(&what, &ran));
            assert!(!ack.exists(), "{what} acknowledged");
        }
        std::fs::remove_file(folder.join("parented")).ok();
        std::fs::remove_dir_all(cache).ok();
    }
    for path in [
        &first,
        &reinstall,
        &next,
        &other_code,
        &edited,
        &sem_other,
        &sem_zero,
        &sem_broken,
        &zero_a,
        &zero_b,
        &broken,
    ] {
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
    std::fs::remove_dir_all(folder).ok();
}

const SUB_MAIN: &str = "import shapes
import util

fn main[log]():
  log(util.greeting())
  p = shapes.Point(x: 1)
  log(shapes.describe(p))
  log(util.twice(3))
";

const SUB_UTIL: &str = "pub fn greeting() -> str:
  \"hello\"

pub fn twice(n: int in 0..1000) -> int:
  n * 2
";

const SUB_SHAPES: &str = "pub struct Point:
  x: int
  y: int = 2

pub fn describe(p: Point) -> str:
  f'${p.x},${p.y}'
";

/// A build opens its caches under the semantic identity, not only the
/// whole-build entry (build_cache.lsc, `cachedBuildWith`): a compiler whose
/// code digest differs and whose semantic digest is the same, as one built
/// from sources that differ by a comment is, reads the lowering, link and
/// units entries the other kept for a program's unedited modules. The
/// program is a root and two modules; the second compiler builds it after
/// an edit to one module, and the bytes are those of a build with no cache
/// under `LSC_CACHE_IDENTITY=code`.
#[test]
fn another_code_digest_with_the_same_semantic_digest_keeps_an_unedited_modules_caches() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let original = std::fs::read(&carried.copy).unwrap();
    let code_at = digest_place(&original, "lsc-code-digest ");
    let mut other = original.clone();
    other[code_at] = if other[code_at] == b'0' { b'1' } else { b'0' };
    let first = installed("sub-first", &original);
    let next = installed("sub-next", &other);
    let folder = outside("sub-program");
    std::fs::write(folder.join("main.lsc"), SUB_MAIN).unwrap();
    for (name, body) in [("util", SUB_UTIL), ("shapes", SUB_SHAPES)] {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        std::fs::write(folder.join(name).join(format!("{name}.lsc")), body).unwrap();
    }
    // The settings a test's environment may hold, but not the log this one reads.
    let removed: Vec<&str> = CACHE_SETTINGS.iter().copied().filter(|n| *n != "LSC_BUILD_CACHE_LOG").collect();
    let build = |compiler: &Path, cache: &Path, more: &[(&str, &Path)]| -> (Vec<u8>, String) {
        let mut env = vec![("XDG_CACHE_HOME", cache), ("LSC_BUILD_CACHE_LOG", Path::new("1"))];
        env.extend_from_slice(more);
        let output = run_without(compiler, &folder, &["build", "main.lsc", "-o", "out"], &env, &removed);
        assert!(output.status.success(), "{}", shown("the build", &output));
        (std::fs::read(folder.join("out")).unwrap(), text(&output.stderr))
    };
    let cache = outside("sub-cache");
    let (cold, said) = build(&first, &cache, &[]);
    assert!(said.contains("lowering cache miss shapes"), "{said}");
    // One module's text changes.
    let util = folder.join("util/util.lsc");
    let was = std::fs::read_to_string(&util).unwrap();
    std::fs::write(&util, was.replace("\"hello\"", "\"hello, world\"")).unwrap();
    let (kept, said) = build(&next, &cache, &[]);
    for line in [
        "lsc build: lowering cache hit (root)",
        "lsc build: lowering cache hit shapes",
        "lsc build: lowering cache miss util",
        "lsc build: units cache hit",
        "lsc build: link cache hit shapes",
    ] {
        assert!(
            said.lines().any(|l| l.starts_with(line)),
            "no `{line}` in what the other release said:\n{said}"
        );
    }
    // A build with no entry read, under the code identity, gives the same bytes.
    let fresh_cache = outside("sub-fresh");
    let code_only = [("LSC_CACHE_IDENTITY", Path::new("code"))];
    let (fresh, said) = build(&next, &fresh_cache, &code_only);
    assert!(said.contains("lowering cache miss shapes"), "{said}");
    assert!(kept == fresh, "a build that kept an unedited module's caches gave other bytes");
    assert!(kept != cold, "the edit changed no byte");
    for path in [&first, &next] {
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
    std::fs::remove_dir_all(folder).ok();
    std::fs::remove_dir_all(cache).ok();
    std::fs::remove_dir_all(fresh_cache).ok();
}

#[test]
fn stages_that_carry_the_home_reach_a_fixed_point() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let directory = scratch("fixed-point");
    let stage3 = directory.join("stage3");
    let built = run_in(
        &carried.stage2,
        &root(),
        &["build", "--home", carried.home.to_str().unwrap(), "compiler/lsc", "-o", stage3.to_str().unwrap()],
    );
    assert!(built.status.success(), "{}", shown("stage 2's build of compiler/lsc with --home", &built));
    let two = std::fs::read(&carried.stage2).unwrap();
    let three = std::fs::read(&stage3).unwrap();
    let first = two.iter().zip(&three).position(|(a, b)| a != b).unwrap_or(two.len().min(three.len()));
    assert!(
        two == three,
        "stage 3 ({} bytes) is not stage 2 ({} bytes): the first byte that differs is at {first}",
        three.len(),
        two.len()
    );
    // Stage 2 writes the home it carries, byte for byte.
    let again = directory.join("home");
    let wrote = run_in(
        &carried.copy,
        &directory,
        &["--write-home", "--commit", COMMIT, "-o", again.to_str().unwrap()],
    );
    assert!(wrote.status.success(), "{}", shown("stage 2's --write-home", &wrote));
    assert!(
        std::fs::read(&again).unwrap() == std::fs::read(&carried.home).unwrap(),
        "stage 2 wrote another home"
    );
    std::fs::remove_dir_all(&directory).ok();
}

#[test]
fn build_home_refusals_and_a_program_that_carries_one() {
    let directory = scratch("refusals");
    std::fs::write(directory.join("hello.lsc"), "fn main[log]():\n  log(\"hi\")\n").unwrap();
    std::fs::write(directory.join("not-a-home"), "hello\n").unwrap();
    let cases: [(&[&str], &str); 6] = [
        (&["build", "--home", "missing", "hello.lsc"], "cannot read missing: "),
        (
            &["build", "--home", "not-a-home", "hello.lsc"],
            "not-a-home is not a home file, as `lsc --write-home` writes one: it does not start `lsc-home 1`\n",
        ),
        (&["build", "--home"], "--home needs a home file, as `lsc --write-home -o <file>` writes one\n"),
        (&["build", "--home=a", "--home=b", "hello.lsc"], "`--home` is given twice\n"),
        (
            &["build", "--home", "not-a-home", "--target", "node", "hello.lsc"],
            "`--home` carries lsc's files in a native executable: `--target node` writes none\n",
        ),
        (
            &["--write-home", "--commit", "abc", "-o", "x"],
            "--commit takes 40 lowercase hex digits, not `abc`\n",
        ),
    ];
    for (args, message) in cases {
        let output = run_in(lsc(), &directory, args);
        assert_eq!(output.status.code(), Some(1), "{}", shown(&format!("{args:?}"), &output));
        let error = text(&output.stderr);
        assert!(error.starts_with(&format!("error: {message}")), "{args:?}: {error}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    let usage = run_in(lsc(), &directory, &["--write-home"]);
    assert_eq!(text(&usage.stderr), "usage: lsc --write-home [--commit <40 hex>] -o <file>\n");
    let home = directory.join("home");
    let wrote = run_in(lsc(), &root(), &["--write-home", "-o", home.to_str().unwrap()]);
    assert!(wrote.status.success(), "{}", shown("--write-home", &wrote));
    // A home that is well formed but is not this lsc2's files is refused:
    // one with none, one with a file lsc does not have, and one whose
    // lib/sha1/sha1.lsc is not the text carried.lsc names.
    let files = home_files(&std::fs::read(&home).unwrap());
    let mut extra = files.clone();
    extra.push(("lib/zz-not-lsc.lsc".to_string(), b"x\n".to_vec()));
    let mut changed = files.clone();
    changed.iter_mut().find(|(path, _)| path == "lib/sha1/sha1.lsc").unwrap().1.extend(b"// changed\n");
    let wrong = [
        (Vec::new(), format!("it has no {}\n", files[0].0)),
        (extra, "it holds lib/zz-not-lsc.lsc, which is not one of lsc's files\n".to_string()),
        (
            changed,
            "its lib/sha1/sha1.lsc is not the text this lsc carries (compiler/lsc/carried.lsc)".to_string(),
        ),
    ];
    for (i, (files, message)) in wrong.into_iter().enumerate() {
        let Some(bytes) = home_bytes(files) else { return };
        let name = format!("wrong-{i}");
        std::fs::write(directory.join(&name), bytes).unwrap();
        let output =
            run_in(lsc(), &directory, &["build", "--home", &name, "--target", "x86_64-linux", "hello.lsc"]);
        assert_eq!(output.status.code(), Some(1), "{}", shown(&name, &output));
        let error = text(&output.stderr);
        let start = format!("error: {name} is not a home file, as `lsc --write-home` writes one: {message}");
        assert!(error.starts_with(&start), "{name}: {error}");
    }
    // `--home` binds the region to lsc's `boundRegion` text: a program
    // that holds none is refused.
    let refused = run_in(
        lsc(),
        &directory,
        &["build", "--target", "x86_64-linux", "hello.lsc", "--home", home.to_str().unwrap(), "-o", "hello"],
    );
    assert_eq!(refused.status.code(), Some(1), "{}", shown("hello with --home", &refused));
    assert!(
        text(&refused.stderr)
            .starts_with("error: cannot carry lsc's files in hello: `--home` binds them to lsc,"),
        "{}",
        shown("hello with --home", &refused)
    );
    assert!(!directory.join("hello").exists());
    // A program that holds the text, as lsc does, carries the region and
    // is bound to it: the text's zeros are the sha256 of the home's head
    // and entry list, and every other loaded byte is the plain build's.
    std::fs::write(directory.join("marker.lsc"), MARKER_PROGRAM).unwrap();
    for (out, extra) in [("plain", None), ("carrying", Some(home.to_str().unwrap()))] {
        let mut args = vec!["build", "--target", "x86_64-linux", "marker.lsc", "-o", out];
        if let Some(home) = extra {
            args.extend(["--home", home]);
        }
        let built = run_in(lsc(), &directory, &args);
        assert!(built.status.success(), "{}", shown(out, &built));
    }
    let home_bytes = std::fs::read(&home).unwrap();
    let mut plain = std::fs::read(directory.join("plain")).unwrap();
    let mut carrying = std::fs::read(directory.join("carrying")).unwrap();
    let (at, size) = section(&carrying, ".lsc_home").expect("no .lsc_home section");
    assert_eq!(&carrying[at..at + size], &home_bytes[..]);
    assert_eq!(loaded(&plain), loaded(&carrying), "the segments moved");
    let place = unbound_place(&plain);
    let bound = bound_text(&home_bytes);
    if let Some(bound) = &bound {
        assert_eq!(&carrying[place..place + 80], bound.as_bytes(), "the program is not bound to the home");
    }
    // The loaded bytes are the same but for the ELF header's e_shoff,
    // e_shnum and e_shstrndx, which only the section headers' readers
    // read, and the bound text.
    for file in [&mut plain, &mut carrying] {
        file[0x28..0x30].fill(0);
        file[0x3c..0x40].fill(0);
        file[place..place + 80].fill(0);
    }
    for (start, end) in loaded(&plain) {
        assert!(plain[start..end] == carrying[start..end], "the loaded bytes at {start}..{end} changed");
    }
    if runs_here() {
        let ran = Command::new(directory.join("plain")).checked_output();
        assert!(
            ran.status.success() && text(&ran.stdout) == format!("{}\n", unbound()),
            "{}",
            shown("plain", &ran)
        );
        let ran = Command::new(directory.join("carrying")).checked_output();
        assert!(ran.status.success(), "{}", shown("carrying", &ran));
        if let Some(bound) = &bound {
            assert_eq!(text(&ran.stdout), format!("{bound}\n"), "{}", shown("carrying", &ran));
        }
    }
}

/// A program that holds lsc's `boundRegion` text (home.lsc) and prints
/// it: zeros where it is not bound, else the sha256 `--home` bound it to.
const MARKER_PROGRAM: &str = concat!(
    "fn main[log]():\n  log(\"lsc-home-digest ",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "\")\n"
);

/// `boundRegion`'s text where no region is bound.
fn unbound() -> String {
    format!("lsc-home-digest {}", "0".repeat(64))
}

/// Where `file` holds `boundRegion`'s unbound text, which it holds once.
fn unbound_place(file: &[u8]) -> usize {
    let unbound = unbound();
    let places: Vec<usize> = file
        .windows(unbound.len())
        .enumerate()
        .filter(|(_, window)| *window == unbound.as_bytes())
        .map(|(at, _)| at)
        .collect();
    assert_eq!(places.len(), 1, "the unbound text is there {} times", places.len());
    places[0]
}

/// `boundRegion`'s text bound to the home file `home`: the sha256 of its
/// head and entry list; None where no sha256 tool runs.
fn bound_text(home: &[u8]) -> Option<String> {
    let lines: Vec<&[u8]> = home.splitn(4, |&b| b == b'\n').collect();
    let list_size: usize = text(lines[2]).split(' ').nth(1).unwrap().parse().unwrap();
    let bound = lines[0].len() + lines[1].len() + lines[2].len() + 3 + list_size;
    Some(format!("lsc-home-digest {}", sha256_hex(&home[..bound])?))
}

/// The files of the home file `home`, in its order: each one's path and
/// bytes.
fn home_files(home: &[u8]) -> Vec<(String, Vec<u8>)> {
    let lines: Vec<&[u8]> = home.splitn(4, |&b| b == b'\n').collect();
    let list_size: usize = text(lines[2]).split(' ').nth(1).unwrap().parse().unwrap();
    let head = lines[0].len() + lines[1].len() + lines[2].len() + 3;
    let texts = head + list_size;
    text(&home[head..texts])
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split(' ').collect();
            // A five-field line keeps its text deflated (home_file.lsc,
            // `deflatesHome`): the text is the checkout's own file, which
            // `--write-home` wrote it from.
            if fields.len() == 5 {
                return (fields[0].to_string(), std::fs::read(root().join(fields[0])).unwrap());
            }
            let (offset, length): (usize, usize) = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
            (fields[0].to_string(), home[texts + offset..texts + offset + length].to_vec())
        })
        .collect()
}

/// The home file of `files`, sorted by path, naming no commit, as
/// `lsc --write-home` writes one; None where no sha256 tool runs.
fn home_bytes(mut files: Vec<(String, Vec<u8>)>) -> Option<Vec<u8>> {
    files.sort();
    let mut list = String::new();
    let mut offset = 0;
    for (path, bytes) in &files {
        list.push_str(&format!("{path} {offset} {} {}\n", bytes.len(), sha256_hex(bytes)?));
        offset += bytes.len();
    }
    let mut out =
        format!("lsc-home 1\n{}\n{} {}\n{list}", "0".repeat(40), files.len(), list.len()).into_bytes();
    for (_, bytes) in files {
        out.extend(bytes);
    }
    Some(out)
}

/// The SHA-256 of `data` in hex, by `sha256sum` or `shasum`, as
/// tests/compiler_macho.rs takes it; None where neither runs.
fn sha256_hex(data: &[u8]) -> Option<String> {
    use std::io::Write;
    use std::process::Stdio;
    for tool in [&["sha256sum"][..], &["shasum", "-a", "256"][..]] {
        let Ok(mut child) = Command::new(tool[0])
            .args(&tool[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        child.stdin.take().unwrap().write_all(data).unwrap();
        let output = child.wait_with_output().unwrap();
        if output.status.success() {
            return Some(String::from_utf8(output.stdout).unwrap()[..64].to_string());
        }
    }
    None
}

/// A Mach-O file's LC_SEGMENT_64 commands: each one's name, file offset
/// and size, protection, and its first section's offset and size.
struct MachSegment {
    name: String,
    offset: usize,
    size: usize,
    prot: u32,
    section: Option<(usize, usize)>,
}

fn mach_segments(file: &[u8]) -> (Vec<MachSegment>, Vec<(u32, usize)>) {
    let u32_at = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap()) as usize;
    let name_at = |at: usize| {
        let field = &file[at..at + 16];
        text(&field[..field.iter().position(|&b| b == 0).unwrap_or(16)])
    };
    let mut segments = Vec::new();
    let mut commands = Vec::new();
    let mut at = 32;
    for _ in 0..u32_at(16) {
        commands.push((u32_at(at), at));
        if u32_at(at) == 0x19 {
            let section =
                (u32_at(at + 64) > 0).then(|| (u32_at(at + 72 + 48) as usize, u64_at(at + 72 + 40)));
            segments.push(MachSegment {
                name: name_at(at + 8),
                offset: u64_at(at + 40),
                size: u64_at(at + 48),
                prot: u32_at(at + 60),
                section,
            });
        }
        at += u32_at(at + 4) as usize;
    }
    assert_eq!(at, 32 + u32_at(20) as usize, "the commands fill sizeofcmds exactly");
    (segments, commands)
}

/// An arm64 macOS program built with `--home` carries it in a read-only
/// segment `__LSC_HOME` before `__LINKEDIT`, with the text and data of the
/// same build without it, 16 KiB later, and an ad-hoc signature over every
/// page, the region's too. On an Apple Silicon Mac, `codesign --verify
/// --strict` takes it and it runs.
#[test]
fn a_macos_program_carries_the_home_in_a_signed_segment() {
    let directory = scratch("macos");
    std::fs::write(directory.join("marker.lsc"), MARKER_PROGRAM).unwrap();
    let home = directory.join("home");
    let wrote = run_in(lsc(), &root(), &["--write-home", "--commit", COMMIT, "-o", home.to_str().unwrap()]);
    assert!(wrote.status.success(), "{}", shown("--write-home", &wrote));
    let home_bytes = std::fs::read(&home).unwrap();
    for (out, with_home) in [("plain", false), ("carrying", true)] {
        let mut args = vec!["build", "--target", "arm64-macos", "marker.lsc", "-o", out];
        if with_home {
            args.extend(["--home", home.to_str().unwrap()]);
        }
        let built = run_in(lsc(), &directory, &args);
        assert!(built.status.success(), "{}", shown(out, &built));
    }
    let plain = std::fs::read(directory.join("plain")).unwrap();
    let carrying = std::fs::read(directory.join("carrying")).unwrap();
    let (plain_segments, plain_commands) = mach_segments(&plain);
    let (segments, commands) = mach_segments(&carrying);
    let names: Vec<&str> = segments.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["__PAGEZERO", "__TEXT", "__DATA", "__LSC_HOME", "__LINKEDIT"]);
    assert_eq!(commands.len(), plain_commands.len() + 1);
    let region = &segments[3];
    assert_eq!(region.prot, 1, "__LSC_HOME is read only");
    assert_eq!(region.offset % 16384, 0);
    assert_eq!(region.offset, segments[2].offset + segments[2].size, "__LSC_HOME follows __DATA");
    assert_eq!(segments[4].offset, region.offset + region.size, "__LINKEDIT follows __LSC_HOME");
    let (at, size) = region.section.expect("__LSC_HOME has no section");
    assert_eq!(&carrying[at..at + size], &home_bytes[..], "the section is not the home file");
    // The text and the data are the plain build's, 16 KiB later, but for
    // `boundRegion`'s text, which is bound to the home.
    let place = unbound_place(&plain);
    let bound = bound_text(&home_bytes);
    if let Some(bound) = &bound {
        assert_eq!(&carrying[place + 16384..place + 16384 + 80], bound.as_bytes(), "not bound to the home");
    }
    let mut masked = carrying.clone();
    masked[place + 16384..place + 16384 + 80].copy_from_slice(&plain[place..place + 80]);
    for (index, what) in [(1, "__text"), (2, "__data")] {
        let (from, length) = plain_segments[index].section.unwrap();
        let (to, carried_length) = segments[index].section.unwrap();
        assert_eq!(length, carried_length, "{what}");
        assert_eq!(to, from + 16384, "{what}");
        assert_eq!(plain[from..from + length], masked[to..to + length], "{what}");
    }
    let main = |file: &[u8], commands: &[(u32, usize)]| {
        let at = commands.iter().find(|(kind, _)| *kind == 0x80000028).unwrap().1;
        u64::from_le_bytes(file[at + 8..at + 16].try_into().unwrap()) as usize
    };
    assert_eq!(main(&carrying, &commands), main(&plain, &plain_commands) + 16384, "LC_MAIN");
    // The signature: the code limit is where it starts, past the region,
    // and each page's hash is the page's.
    let signature = commands.iter().find(|(kind, _)| *kind == 0x1d).unwrap().1;
    let limit = u32::from_le_bytes(carrying[signature + 8..signature + 12].try_into().unwrap()) as usize;
    assert!(limit > at + size, "the signature does not cover the region");
    let directory_at = limit + 24;
    let be = |at: usize| u32::from_be_bytes(carrying[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(be(directory_at), 0xfade0c02);
    // The identifier: a build that carries lsc's files is lsc, signed `lsc`
    // whatever its file's name, so a release has one sha256 under any name
    // (tools/lsc-release.lsc builds its stages under several); the plain
    // build is signed under its file's name, as ld64 names a program.
    assert_eq!(&carrying[directory_at + 88..directory_at + 92], b"lsc\0", "carrying's identifier");
    let plain_signature = plain_commands.iter().find(|(kind, _)| *kind == 0x1d).unwrap().1;
    let plain_limit =
        u32::from_le_bytes(plain[plain_signature + 8..plain_signature + 12].try_into().unwrap());
    let plain_name = plain_limit as usize + 24 + 88;
    assert_eq!(&plain[plain_name..plain_name + 6], b"plain\0", "plain's identifier");
    assert_eq!(be(directory_at + 32), limit, "codeLimit");
    let pages = limit.div_ceil(4096);
    assert_eq!(be(directory_at + 28), pages, "nCodeSlots");
    if sha256_hex(b"").is_some() {
        for page in 0..pages {
            let start = page * 4096;
            let end = (start + 4096).min(limit);
            let hash = directory_at + 104 + 32 * page;
            let found: String = carrying[hash..hash + 32].iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(Some(found), sha256_hex(&carrying[start..end]), "the hash of page {page}");
        }
    }
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        let verified = Command::new("codesign")
            .args(["--verify", "--strict"])
            .arg(directory.join("carrying"))
            .output()
            .unwrap();
        assert!(verified.status.success(), "{}", shown("codesign --verify --strict", &verified));
        let ran = Command::new(directory.join("carrying")).checked_output();
        assert!(ran.status.success(), "{}", shown("carrying", &ran));
        if let Some(bound) = &bound {
            assert_eq!(text(&ran.stdout), format!("{bound}\n"), "{}", shown("carrying", &ran));
        }
    }
}

/// A program that imports one file of the `lsc` library the stage carries,
/// and one with six imports, about a dozen carried files with what they
/// import (`a_carried_stage_reads_its_own_file_once`).
const ONE_CARRIED: &str = "import lsc/sha1\n\nfn main[log]():\n  log(sha1.sha1Text(\"abc\"))\n";
const MANY_CARRIED: &str = "import lsc/sha1\nimport lsc/sha256\nimport lsc/utf8\nimport lsc/path\nimport lsc/csv\nimport lsc/bigint\n\nfn main[log]():\n  log(sha1.sha1Text(\"abc\"))\n";

#[repr(C)]
#[derive(Default)]
struct Timeval {
    seconds: std::ffi::c_long,
    microseconds: std::ffi::c_long,
}

#[repr(C)]
#[derive(Default)]
struct ResourceUsage {
    user: Timeval,
    system: Timeval,
    other_fields: [std::ffi::c_long; 14],
}

/// wait4's option to return at once while the child still runs.
const WNOHANG: i32 = 1;

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut ResourceUsage) -> i32;
}

/// The minor page faults of `compiler`'s `lsc build <name>` in `directory`
/// with `cache` as its cache home, once an earlier build has filled the
/// cache: a no-op build, whose work is the load the cache keys
/// (build_cache.lsc, `loadBuild`). From wait4's `ru_minflt`, Linux's.
#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn no_op_build_faults(compiler: &Path, directory: &Path, name: &str, cache: &Path) -> i64 {
    let stem = name.trim_end_matches(".lsc");
    let filled = run_without(
        compiler,
        directory,
        &["build", name, "-o", stem],
        &[("XDG_CACHE_HOME", cache)],
        &CACHE_SETTINGS,
    );
    assert!(filled.status.success(), "{}", shown(&format!("the first build of {name}"), &filled));
    let mut command = Command::new(compiler);
    command
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("XDG_CACHE_HOME", cache)
        .env("LSC_BUILD_CACHE_LOG", "1")
        // Started as `lsc` without `LSC_TEST_COMPILER`, lsc builds in a child
        // and returns once it writes its status, without reaping it, so
        // wait4 would miss the child's faults (compiler/lsc/front.lsc,
        // `childWaitOn`).
        .env("LSC_CHILD_WAIT", "on")
        .args(["build", name, "-o", stem])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    for setting in CACHE_SETTINGS {
        if setting != "LSC_BUILD_CACHE_LOG" {
            command.env_remove(setting);
        }
    }
    let mut child = command.spawn().unwrap();
    // Drain stderr while waiting, so a build that fills the pipe can't
    // block and look like a hang.
    let mut pipe = child.stderr.take().unwrap();
    let drain = std::thread::spawn(move || {
        let mut said = String::new();
        std::io::Read::read_to_string(&mut pipe, &mut said).ok();
        said
    });
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    // wait4 reaps the child and gives its own usage; the pointers are
    // aligned, initialized and valid for each call. A build still running
    // past `STAGE_LIMIT` is killed and reaped, and the test fails.
    let started = std::time::Instant::now();
    loop {
        let reaped = unsafe { wait4(pid, &mut status, WNOHANG, &mut usage) };
        if reaped == pid {
            break;
        }
        assert_eq!(reaped, 0, "wait4 for the no-op build of {name}");
        if started.elapsed() > STAGE_LIMIT {
            child.kill().ok();
            unsafe { wait4(pid, &mut status, 0, &mut usage) };
            panic!("the no-op build of {name} ran past {STAGE_LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let wall = started.elapsed();
    let said = drain.join().unwrap();
    assert_eq!(status, 0, "the no-op build of {name}: {said}");
    // Under a tenth of the wall time as CPU time means the build's work ran
    // in a process wait4 did not count, and its faults read near zero.
    let cpu = Duration::from_secs(usage.user.seconds as u64)
        + Duration::from_micros(usage.user.microseconds as u64)
        + Duration::from_secs(usage.system.seconds as u64)
        + Duration::from_micros(usage.system.microseconds as u64);
    // Only where lsc wraps the build (`LSC_TEST_COMPILER` unset): set, it runs in
    // the process itself, and a loaded host can read low CPU for real work.
    let wrapped = std::env::var_os("LSC_TEST_COMPILER").is_none_or(|named| named.is_empty());
    assert!(
        !wrapped || cpu >= wall / 10,
        "the no-op build of {name}: read {cpu:?} of CPU time for a build that took {wall:?} by the clock: \
         its work ran somewhere this test does not count (lsc's child, with LSC_CHILD_WAIT ignored?)"
    );
    assert!(said.lines().any(|line| line == "lsc build: cache hit"), "the no-op build of {name}: {said}");
    // ru_minflt, the fifth field after the times.
    usage.other_fields[4]
}

/// A carried stage reads its own file, the whole executable (home.lsc,
/// `carriedTexts`), once per load, not once for each carried file the
/// load reads (`carriedTextsOnce`; modules.lsc, `loadPackagesWith`). Read
/// once per file, the 75 MB release took 2.7 s rather than 0.4 s to load a large program in a no-op build,
/// nearly all of it the kernel's faulting in a fresh buffer 29 times. A no-op build of a program with six
/// carried imports may take no more faults than one with one, give or take half a read of
/// the file. On a host whose transparent huge pages are `always`, a read
/// faults in far fewer pages, so the test would pass with the bug back;
/// it never fails because of them.
#[test]
fn a_carried_stage_reads_its_own_file_once() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let work = outside("read-once");
    std::fs::write(work.join("one.lsc"), ONE_CARRIED).unwrap();
    std::fs::write(work.join("many.lsc"), MANY_CARRIED).unwrap();
    let cache = outside("read-once-cache");
    let one = no_op_build_faults(&carried.copy, &work, "one.lsc", &cache);
    let many = no_op_build_faults(&carried.copy, &work, "many.lsc", &cache);
    let read = std::fs::metadata(&carried.copy).unwrap().len() as i64 / 4096;
    assert!(
        many - one < read / 2,
        "a no-op build with six carried imports took {many} page faults, one that imports one {one}: \
         a read of the {read}-page executable for each carried file"
    );
    std::fs::remove_dir_all(&work).ok();
    std::fs::remove_dir_all(&cache).ok();
}

/// The minor page faults of `compiler --version`, from wait4's
/// `ru_minflt`: the version reads the region the stage carries (home.lsc,
/// `carriedCommit`) and little else.
#[expect(clippy::zombie_processes, reason = "wait4 reaps the child")]
fn version_faults(compiler: &Path) -> i64 {
    let mut child = Command::new(compiler)
        .arg("--version")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id() as i32;
    let mut status = 0;
    let mut usage = ResourceUsage::default();
    // As in `no_op_build_faults`: the pointers are aligned, initialized and
    // valid for each call.
    let started = std::time::Instant::now();
    loop {
        let reaped = unsafe { wait4(pid, &mut status, WNOHANG, &mut usage) };
        if reaped == pid {
            break;
        }
        assert_eq!(reaped, 0, "wait4 for --version");
        if started.elapsed() > STAGE_LIMIT {
            child.kill().ok();
            unsafe { wait4(pid, &mut status, 0, &mut usage) };
            panic!("--version ran past {STAGE_LIMIT:?}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(status, 0, "{} --version failed", compiler.display());
    usage.other_fields[4]
}

/// A carried stage reads only what it needs from its own file: the
/// header, section table and names, the region's head and entry list, and
/// the texts asked for (home.lsc, `locatedOf`, `slicesFrom`), not the whole
/// executable, and since Nov 24 not the whole region either (6.5 MB of a
/// 76.7 MB release, then about 8.3 MB with lib/sqlite: `--version` took
/// 6,455 page faults reading it, 145 without).
/// The whole file cost every command 35-40 ms, most of `lsc --version`'s
/// time and a quarter of a large program's no-op build once its parse was gone
/// (measured Nov 12: 20,489 page faults for `--version`,
/// against 18,728 pages of file). So `--version` may fault in no more than
/// an eighth of the file's pages, which a read of the whole region
/// (about a quarter of them) fails. Transparent huge pages set to `always` would
/// let the whole read pass too; they never make it fail.
#[test]
fn a_carried_stage_reads_only_its_region() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let pages = std::fs::metadata(&carried.copy).unwrap().len() as i64 / 4096;
    let faults = version_faults(&carried.copy);
    assert!(
        faults < pages / 8,
        "`lsc --version` took {faults} page faults, against the {pages} pages of its file: it read the whole region or file"
    );
}

/// A stage that carries its commit names its release in each diagnostics
/// record, `"build":"lsc-<the commit's first 8 hex>"`, as
/// release-hashes/releases/lsc-<8>.json names it, so a count can tell an
/// older build's errors from a newer one's (compiler/lsc/diag_log.lsc,
/// `diagBuild`; Nov 21).
#[test]
fn a_carried_stage_names_its_build_in_the_diagnostics_log() {
    if !runs_here() {
        eprintln!("lsc reads a carried home only from an x86_64 Linux build here; not checked");
        return;
    }
    let carried = carried();
    let work = outside("diag-build");
    std::fs::write(work.join("main.lsc"), "fn main():\n  x = nope\n").unwrap();
    // A folder lsc makes itself, private, as tests/a2_diagnostics_log.rs's logs are.
    let log = work.join("state/lightscript/diagnostics.jsonl");
    let checked = run_with(&carried.copy, &work, &["check", "main.lsc"], &[("LSC_DIAGNOSTICS_LOG", &log)]);
    assert!(!checked.status.success(), "{}", shown("check of a program with an error", &checked));
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    let want = format!("\"build\":\"lsc-{}\"", &COMMIT[..8]);
    assert!(text.lines().count() >= 1, "no record in {}", log.display());
    for line in text.lines() {
        assert!(line.contains(&want), "{want} not in {line}");
    }
}

/// `bytes` with its byte `at` changed.
fn flipped(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] = if out[at] == b'0' { b'1' } else { b'0' };
    out
}

/// `--embedded-units required` (compiler/lsc/embedded_units.lsc) refuses a build without `--home`, a
/// home with no `<home>.units` beside it, one whose units differ from this
/// lsc's own check, and a program that holds no place for their sha256;
/// without it, such a program carries the home alone.
#[test]
fn embedded_units_required_refuses_what_it_cannot_carry() {
    let directory = scratch("units-required");
    std::fs::write(directory.join("hello.lsc"), "fn main[log]():\n  log(\"hi\")\n").unwrap();
    std::fs::write(directory.join("marker.lsc"), MARKER_PROGRAM).unwrap();
    let no_home = run_in(lsc(), &directory, &["build", "--embedded-units", "required", "hello.lsc"]);
    assert_eq!(no_home.status.code(), Some(1), "{}", shown("required with no --home", &no_home));
    assert!(
        text(&no_home.stderr).starts_with(
            "error: `--embedded-units required` carries the checked runtime units with `--home`, which this build has not"
        ),
        "{}",
        shown("required with no --home", &no_home)
    );
    let bad_word = run_in(lsc(), &directory, &["build", "--embedded-units", "maybe", "hello.lsc"]);
    assert_eq!(bad_word.status.code(), Some(1), "{}", shown("--embedded-units maybe", &bad_word));
    assert!(
        text(&bad_word.stderr).starts_with("error: `--embedded-units` takes `required`, not `maybe`"),
        "{}",
        shown("--embedded-units maybe", &bad_word)
    );
    let home = directory.join("home");
    let wrote = run_in(lsc(), &root(), &["--write-home", "-o", home.to_str().unwrap()]);
    assert!(wrote.status.success(), "{}", shown("--write-home", &wrote));
    let home_bytes = std::fs::read(&home).unwrap();
    let units = std::fs::read(directory.join("home.units")).expect("--write-home wrote no home.units");
    // A home with no units beside it, and one whose units' first block
    // (x86_64-linux's, which holds about 7.8 MB of entries) has a changed
    // byte in an entry.
    std::fs::write(directory.join("alone"), &home_bytes).unwrap();
    std::fs::write(directory.join("changed"), &home_bytes).unwrap();
    std::fs::write(directory.join("changed.units"), flipped(&units, 100_000)).unwrap();
    let cases = [
        ("alone", "error: `--embedded-units required`: cannot read alone.units: "),
        ("changed", "error: `--embedded-units required`: changed.units does not hold what this lsc checks: "),
    ];
    for (name, start) in cases {
        let output = run_in(
            lsc(),
            &directory,
            &[
                "build",
                "--home",
                name,
                "--embedded-units",
                "required",
                "--target",
                "x86_64-linux",
                "marker.lsc",
                "-o",
                "m",
            ],
        );
        assert_eq!(output.status.code(), Some(1), "{}", shown(name, &output));
        assert!(text(&output.stderr).starts_with(start), "{}", shown(name, &output));
        assert!(!directory.join("m").exists(), "{name}: a refused build wrote its output");
    }
    // A program that holds no place for the units' sha256, as an lsc does.
    let placeless = run_in(
        lsc(),
        &directory,
        &[
            "build",
            "--home",
            "home",
            "--embedded-units",
            "required",
            "--target",
            "x86_64-linux",
            "marker.lsc",
            "-o",
            "m",
        ],
    );
    assert_eq!(
        placeless.status.code(),
        Some(1),
        "{}",
        shown("required for a program with no place", &placeless)
    );
    assert!(
        text(&placeless.stderr)
            .starts_with("error: `--embedded-units required`: this program holds no place for the checked runtime units' sha256"),
        "{}",
        shown("required for a program with no place", &placeless)
    );
    // Without the word, it carries the home alone.
    let alone = run_in(
        lsc(),
        &directory,
        &["build", "--home", "home", "--target", "x86_64-linux", "marker.lsc", "-o", "m"],
    );
    assert!(alone.status.success(), "{}", shown("marker with --home", &alone));
    let carrying = std::fs::read(directory.join("m")).unwrap();
    let (_, size) = section(&carrying, ".lsc_home").expect("no .lsc_home section");
    assert_eq!(size, home_bytes.len(), "a program with no units place carries more than the home");
}

/// `LSC_EMBEDDED_UNITS` (compiler/lsc/embedded_units.lsc) refuses a value
/// that is not `off` or `verify`; `off` and `verify` build what the
/// carried units build. A carried entry that does not match its sha256 is
/// checked live, so the build is the same, and `--embedded-units-verify`
/// names it.
#[test]
fn the_embedded_units_switch_and_a_damaged_entry() {
    if !runs_here() {
        return;
    }
    let carried = carried();
    let folder = outside("units-switch");
    let (name, program) = PROGRAMS[0];
    std::fs::write(folder.join(name), program).unwrap();
    let build = |compiler: &Path, out: &str, mode: Option<&str>| {
        let cache = outside(&format!("units-switch-cache-{out}"));
        let mut variables: Vec<(&str, &Path)> = vec![("XDG_CACHE_HOME", cache.as_path())];
        let value;
        if let Some(mode) = mode {
            value = PathBuf::from(mode);
            variables.push(("LSC_EMBEDDED_UNITS", value.as_path()));
        }
        let output = run_with(compiler, &folder, &["build", name, "-o", out], &variables);
        std::fs::remove_dir_all(&cache).ok();
        output
    };
    let refused = build(&carried.copy, "bogus", Some("bogus"));
    assert_eq!(refused.status.code(), Some(1), "{}", shown("LSC_EMBEDDED_UNITS=bogus", &refused));
    assert!(
        text(&refused.stderr).contains("error: LSC_EMBEDDED_UNITS=bogus is not a mode of lsc's embedded runtime units: write off or verify,"),
        "{}",
        shown("LSC_EMBEDDED_UNITS=bogus", &refused)
    );
    let plain = build(&carried.copy, "plain", None);
    assert!(plain.status.success(), "{}", shown("a build on the carried units", &plain));
    let expected = std::fs::read(folder.join("plain")).unwrap();
    for mode in ["off", "verify"] {
        let output = build(&carried.copy, mode, Some(mode));
        assert!(output.status.success(), "{}", shown(&format!("LSC_EMBEDDED_UNITS={mode}"), &output));
        assert_eq!(
            std::fs::read(folder.join(mode)).unwrap(),
            expected,
            "LSC_EMBEDDED_UNITS={mode} built other bytes"
        );
    }
    // A byte changed in the first entry of the units after the home.
    let file = std::fs::read(&carried.copy).unwrap();
    let home = std::fs::read(&carried.home).unwrap();
    let (at, size) = section(&file, ".lsc_home").expect("no .lsc_home section");
    assert!(size > home.len() + 100_000, "the section holds no checked units after the home");
    let damaged = installed("units-damaged", &flipped(&file, at + home.len() + 100_000));
    let output = build(&damaged, "damaged", None);
    assert!(output.status.success(), "{}", shown("a build on a damaged entry", &output));
    assert_eq!(std::fs::read(folder.join("damaged")).unwrap(), expected, "a damaged entry built other bytes");
    let verified = Command::new(&damaged)
        .current_dir(&folder)
        .env("LSC_FRONT_DOOR", "off")
        .args(["--embedded-units-verify", "x86_64-linux"])
        .checked_output();
    assert_eq!(
        verified.status.code(),
        Some(1),
        "{}",
        shown("--embedded-units-verify of a damaged entry", &verified)
    );
    assert!(
        text(&verified.stderr).contains("does not match its sha256"),
        "{}",
        shown("--embedded-units-verify of a damaged entry", &verified)
    );
}
