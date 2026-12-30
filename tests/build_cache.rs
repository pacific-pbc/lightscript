//! The build-speed batch (Toolchain 8, 9, 10 and 11, Runtime 2 of a
//! friction list of Nov 2 2026): `lsc build` shares the `lsc run`
//! cache and copies a kept program out on a hit; a build's bytes do not
//! depend on the `-o` name; the cache's size limit follows the free disk and
//! an eviction says so; and `lsc sources` prints the files a build reads.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/sha256.rs"]
mod sha256;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("build-cache").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `lsc` in `dir`, with a cache home of its own and the cache log on.
fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(lsc_test_compiler::path());
    command
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_RUN_CACHE_LOG", "1")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        // The tests below of `-o` from the entry by a hard link set it on,
        // and one unsets it to take its default (off); the rest hold an
        // `-o` of its own (mode 0755), as the default does.
        .env("LSC_OUTPUT_LINK", "off")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES");
    command
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn sha256(bytes: &[u8]) -> String {
    let mut hasher = sha256::Sha256::new();
    hasher.update(bytes);
    sha256::hex(&hasher.finish())
}

/// Runs a built program and returns its standard output.
fn run(program: &Path) -> String {
    let output = Command::new(program).output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
}

const HELLO: &str = "fn main[log]():\n  log(\"hello\")\n";

/// Toolchain 9 and Runtime 2: the second `lsc build` of an unchanged program
/// compiles nothing. It copies the program that the first one kept, the same
/// bytes, to its own output, even with no C compiler on PATH; and `lsc run`
/// of the same program, a prod build too, runs the same entry where it
/// warns of no node gaps.
#[test]
fn a_second_build_is_a_cache_hit_and_copies_the_kept_program_out() {
    let dir = workspace("hit");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let first = lsc(&dir, &["build", "main.lsc", "-o", "one"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    assert_eq!(text(&first.stderr), "lsc build: cache miss\n");
    assert_eq!(run(&dir.join("one")), "hello\n");

    // The hit goes to another folder under the same file name: a macOS
    // program is signed under its file's name, as Apple's linker signs it.
    std::fs::create_dir_all(dir.join("again")).unwrap();
    let second = command(&dir, &["build", "main.lsc", "-o", "again/one"])
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(second.status.success(), "{}", text(&second.stderr));
    assert_eq!(text(&second.stderr), "lsc build: cache hit\n");
    let (one, two) = (std::fs::read(dir.join("one")).unwrap(), std::fs::read(dir.join("again/one")).unwrap());
    assert!(one == two, "a hit writes the kept program");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.join("again/one")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);
    // No temporary file is left beside either output.
    for folder in [dir.clone(), dir.join("again")] {
        let names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(!names.iter().any(|name| name.starts_with('.')), "{names:?}");
    }

    // `lsc run` keeps the node target's warnings with its entry, so it
    // shares a build's entry only where it gives none: a program that does
    // not name node as a target gives none.
    let ran = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n");
    assert_eq!(text(&ran.stderr), "lsc run: cache hit\n");
    std::fs::write(dir.join("node.lsc"), format!("// targets: native, node\n{HELLO}")).unwrap();
    let built = lsc(&dir, &["build", "node.lsc", "-o", "node"]);
    assert_eq!(text(&built.stderr), "lsc build: cache miss\n");
    let ran = lsc(&dir, &["run", "node.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n");
    assert!(text(&ran.stderr).starts_with("lsc run: cache miss\n"), "{}", text(&ran.stderr));

    // A dev build is its own entry, and an edit misses.
    let dev = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "dev"]);
    assert_eq!(text(&dev.stderr), "lsc build: cache miss\n");
    std::fs::write(dir.join("main.lsc"), HELLO.replace("hello", "again")).unwrap();
    let edited = lsc(&dir, &["build", "main.lsc", "-o", "one"]);
    assert_eq!(text(&edited.stderr), "lsc build: cache miss\n");
    assert_eq!(run(&dir.join("one")), "again\n");
}

/// The program the run cache in `dir` keeps: the one file in a key's
/// folder (`<key>/<name>`, compiler/lsc/run.lsc, `runEntryPath`).
fn kept_run_program(dir: &Path) -> Vec<u8> {
    let run = dir.join("cache/lsc/run");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&run).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            for file in std::fs::read_dir(&path).unwrap() {
                found.push(file.unwrap().path());
            }
        }
    }
    assert_eq!(found.len(), 1, "{found:?}");
    std::fs::read(&found[0]).unwrap()
}

/// A macOS program's signature: `lsc run` of a program that
/// `lsc build` kept keeps the bytes a run's own build gives, so a run's
/// program never depends on whether a build ran first. On macOS the build
/// cache keeps a program unnamed and a run's build signs it as `program`
/// (compiler/lsc/run.lsc, `builtEntry` and `runBuildName`). The two
/// workspaces' folders share a name, so their runs share a name too.
#[test]
fn a_run_that_takes_a_builds_program_keeps_a_cold_runs_bytes() {
    let primed = workspace("primed/same");
    let cold = workspace("cold/same");
    for dir in [&primed, &cold] {
        std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    }
    let built = lsc(&primed, &["build", "main.lsc", "-o", "one"]);
    assert_eq!(text(&built.stderr), "lsc build: cache miss\n");
    let ran = lsc(&primed, &["run", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n");
    assert_eq!(text(&ran.stderr), "lsc run: cache hit\n");
    let ran = lsc(&cold, &["run", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n");
    assert!(text(&ran.stderr).starts_with("lsc run: cache miss\n"), "{}", text(&ran.stderr));
    assert!(
        kept_run_program(&primed) == kept_run_program(&cold),
        "a primed run kept other bytes than a cold one"
    );
}

/// A confined run never takes the program `lsc build` kept (the cache's
/// sharing, compiler/lsc/run.lsc, `builtEntry`): the build cache is the
/// one the environment names, which a confined program with another
/// environment may write, and the run would start what it holds with this
/// run's grants.
/// Under cargo both caches sit in `XDG_CACHE_HOME`, so before the fix the
/// run below was `lsc run: cache hit`, from the build's program; now it
/// misses and builds. Where the kernel has no Landlock the run then
/// refuses to start the program, after the miss.
#[cfg(target_os = "linux")]
#[test]
fn a_confined_run_takes_no_program_a_build_kept() {
    let dir = workspace("build-then-confined-run");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let built = lsc(&dir, &["build", "main.lsc", "-o", "one"]);
    assert_eq!(text(&built.stderr), "lsc build: cache miss\n");
    let ran = lsc(&dir, &["run", "--os-sandbox", "main.lsc"]);
    let said = text(&ran.stderr);
    assert!(said.starts_with("lsc run: cache miss\n"), "{said}");
    assert!(!said.contains("cache hit"), "{said}");
    // Unconfined, the same sources still share the build's program.
    let other = workspace("build-then-run");
    std::fs::write(other.join("main.lsc"), HELLO).unwrap();
    assert_eq!(text(&lsc(&other, &["build", "main.lsc", "-o", "one"]).stderr), "lsc build: cache miss\n");
    assert_eq!(text(&lsc(&other, &["run", "main.lsc"]).stderr), "lsc run: cache hit\n");
}

/// `lsc build` right after `lsc run` of the same sources copies the
/// program the run kept, the other way round from the test above: the Rust
/// lsc kept both in one cache under one key (src/main.rs, `run_key`), and
/// lsc2, the `lsc` now, takes the run cache's entry where its build cache misses (run.lsc,
/// `ranEntry`). A dev build, and a program whose run warns of node gaps,
/// are not the run's.
#[test]
fn a_build_after_a_run_of_the_same_sources_is_a_cache_hit() {
    let dir = workspace("run-then-build");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let ran = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n");
    assert_eq!(text(&ran.stderr), "lsc run: cache miss\n");
    let built =
        command(&dir, &["build", "main.lsc", "-o", "one"]).env("PATH", "/nonexistent").output().unwrap();
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(text(&built.stderr), "lsc build: cache hit\n");
    assert_eq!(run(&dir.join("one")), "hello\n");
    // The build cache keeps it now: a second build is a hit of its own,
    // under the same file name in another folder (a macOS program's
    // signature names its file).
    std::fs::create_dir_all(dir.join("again")).unwrap();
    let again = lsc(&dir, &["build", "main.lsc", "-o", "again/one"]);
    assert_eq!(text(&again.stderr), "lsc build: cache hit\n");
    assert!(std::fs::read(dir.join("one")).unwrap() == std::fs::read(dir.join("again/one")).unwrap());

    // Such a build prints the warnings a build of its own prints.
    const WARNS: &str = "fn main[log]():\n  myCount = 3\n  log(myCount)\n";
    let cold_dir = workspace("run-then-build-cold");
    std::fs::write(cold_dir.join("warns.lsc"), WARNS).unwrap();
    let cold = lsc(&cold_dir, &["build", "warns.lsc", "-o", "warns"]);
    assert!(text(&cold.stderr).contains("write `my_count`"), "{}", text(&cold.stderr));
    std::fs::write(dir.join("warns.lsc"), WARNS).unwrap();
    let ran = lsc(&dir, &["run", "warns.lsc"]);
    assert_eq!(text(&ran.stdout), "3\n");
    let warm = lsc(&dir, &["build", "warns.lsc", "-o", "warns"]);
    assert_eq!(
        text(&warm.stderr),
        text(&cold.stderr).replace("lsc build: cache miss", "lsc build: cache hit")
    );

    let dev = lsc(&dir, &["build", "--dev", "main.lsc", "-o", "dev"]);
    assert_eq!(text(&dev.stderr), "lsc build: cache miss\n");
    std::fs::write(dir.join("node.lsc"), format!("// targets: native, node\n{HELLO}")).unwrap();
    let ran = lsc(&dir, &["run", "node.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n");
    assert!(text(&ran.stderr).starts_with("lsc run: cache miss\n"), "{}", text(&ran.stderr));
    let built = lsc(&dir, &["build", "node.lsc", "-o", "node"]);
    assert_eq!(text(&built.stderr), "lsc build: cache miss\n");
}

/// `lsc build` reads the program `lsc run` kept (run.lsc, `ranEntry`)
/// through `cacheHitBytes` (build_cache.lsc), checked against the identity
/// its hit took from the sealed meta file. run.lsc's test hook
/// (`LSC_TEST_RUN_TAMPER=kept`, `keptTamper`) writes another program over
/// the kept one between that hit and the read, as a writer holding a
/// descriptor on it would: in place, at the same size, mode and modified
/// time, past the clock's tick. The build never copies those bytes: it
/// misses, builds the program itself, and `-o` runs the original. Without
/// the hook, the suite's `LSC_TEST_COMPILER` unset, the same build is the
/// hit of `a_build_after_a_run_of_the_same_sources_is_a_cache_hit`.
#[test]
fn a_build_never_copies_a_run_kept_program_written_after_its_hit() {
    let dir = workspace("run-then-build-written");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::write(dir.join("other.lsc"), "fn main[log]():\n  log(\"swapped\")\n").unwrap();
    let other = lsc(&dir, &["build", "other.lsc", "-o", "other"]);
    assert!(other.status.success(), "{}", text(&other.stderr));
    let ran = lsc(&dir, &["run", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "hello\n", "{}", text(&ran.stderr));
    let built = command(&dir, &["build", "main.lsc", "-o", "one"])
        .env("LSC_TEST_COMPILER", lsc_test_compiler::path())
        .env("LSC_TEST_RUN_TAMPER", "kept")
        .env("LSC_TEST_RUN_TAMPER_WITH", dir.join("other"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(text(&built.stderr), "lsc build: cache miss\n", "the written-over program was copied");
    assert_eq!(run(&dir.join("one")), "hello\n");
}

/// A build that fails to link writes no output, and a cache hit replaces
/// an output that is running without changing the running file. A hit
/// whose output is still the one the build wrote leaves it alone, as Go
/// does: the running file is
/// changed neither way. One that must write, here because the output's
/// time changed since, writes a new file and renames it over the output.
#[test]
fn a_hit_replaces_the_output_by_a_rename() {
    let dir = workspace("rename");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    assert!(lsc(&dir, &["build", "main.lsc", "-o", "out"]).status.success());
    use std::os::unix::fs::MetadataExt;
    let written = std::fs::metadata(dir.join("out")).unwrap().ino();
    let same = lsc(&dir, &["build", "main.lsc", "-o", "out"]);
    assert_eq!(text(&same.stderr), "lsc build: cache hit\n");
    assert_eq!(
        std::fs::metadata(dir.join("out")).unwrap().ino(),
        written,
        "an unchanged output was written again"
    );
    let file = std::fs::File::options().write(true).open(dir.join("out")).unwrap();
    file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400)).unwrap();
    drop(file);
    let again = lsc(&dir, &["build", "main.lsc", "-o", "out"]);
    assert_eq!(text(&again.stderr), "lsc build: cache hit\n");
    assert_ne!(std::fs::metadata(dir.join("out")).unwrap().ino(), written, "the output was written in place");
    assert_eq!(run(&dir.join("out")), "hello\n");
    // An output in a missing directory is an error that names it, and
    // names the folder that is missing, not the step that met it.
    let missing = lsc(&dir, &["build", "main.lsc", "-o", "no/such/out"]);
    assert!(!missing.status.success());
    assert!(
        text(&missing.stderr).contains("cannot write no/such/out: its folder no/such is missing"),
        "{}",
        text(&missing.stderr)
    );
}

/// A write of the output that fails says which step failed, never a
/// missing source: the build holds the program's bytes. A folder that is
/// a file is named; an output that is a folder is refused before anything
/// is written (`writeProgram` refuses an `<out>` that is no
/// regular file), and no temporary file is left beside it.
#[test]
fn a_failed_write_names_its_step() {
    let dir = workspace("write-steps");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::write(dir.join("file"), "not a folder").unwrap();
    let file = lsc(&dir, &["build", "main.lsc", "-o", "file/out"]);
    assert!(!file.status.success());
    assert!(
        text(&file.stderr).contains("cannot write file/out: file is not a folder"),
        "{}",
        text(&file.stderr)
    );

    std::fs::create_dir(dir.join("taken")).unwrap();
    std::fs::write(dir.join("taken").join("kept"), "keep").unwrap();
    let folder = lsc(&dir, &["build", "main.lsc", "-o", "taken"]);
    assert!(!folder.status.success());
    let said = text(&folder.stderr);
    assert!(said.contains("cannot write taken: is a directory"), "{said}");
    let left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".taken.lsc-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(std::fs::read_to_string(dir.join("taken").join("kept")).unwrap(), "keep");
}

const BYE: &str = "fn main[log]():\n  log(\"bye\")\n";

/// `lsc build -o out` in `dir` of its `main.lsc`, with the build cache's
/// log on (its `output swapped` line says the program was swapped in),
/// `LSC_CHILD_WAIT=on` and `env`, each `(name, value)`, set;
/// `LSC_OUTPUT_EXCHANGE` and `LSC_TEST_OUTPUT_SWAP_FAIL` are unset unless
/// `env` sets them.
fn build_out(dir: &Path, env: &[(&str, &str)]) -> Output {
    build_out_command(dir, env).output().unwrap()
}

/// `build_out` with `LSC_OUTPUT_LINK` unset, so the build takes the
/// switch's default.
fn build_out_link_default(dir: &Path) -> Output {
    let mut command = build_out_command(dir, &[]);
    command.env_remove("LSC_OUTPUT_LINK");
    command.output().unwrap()
}

fn build_out_command(dir: &Path, env: &[(&str, &str)]) -> Command {
    let mut command = command(dir, &["build", "main.lsc", "-o", "out"]);
    command
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env_remove("LSC_OUTPUT_EXCHANGE")
        .env_remove("LSC_TEST_OUTPUT_SWAP_FAIL")
        // lsc returns once its child has written its status, which the child
        // writes before it removes the old program (`LSC_ASIDE_AFTER_STATUS`):
        // waiting for the child's exit shows what the build leaves beside
        // `out` when it is done.
        .env("LSC_CHILD_WAIT", "on");
    for (name, value) in env {
        command.env(name, value);
    }
    command
}

/// The names in `dir`, sorted, but the build cache's folder.
fn names_beside(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "cache")
        .collect();
    names.sort();
    names
}

/// Two builds of two programs to the same `-o` with `env` set: the first
/// makes `out`, where nothing was, by the plain rename; the second replaces
/// it. Gives whether the second said it swapped the program in. Each ends
/// with `out` the program it built, and nothing of lsc's left beside it.
fn two_builds(name: &str, env: &[(&str, &str)], left: &[&str]) -> bool {
    let dir = workspace(name);
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let first = build_out(&dir, env);
    let said = text(&first.stderr);
    assert!(first.status.success(), "{said}");
    assert!(!said.contains("lsc build: output swapped"), "nothing was at out: {said}");
    assert_eq!(run(&dir.join("out")), "hello\n");
    // What a user keeps beside the output, and what an earlier build left.
    for file in left {
        std::fs::write(dir.join(file), "kept or left").unwrap();
    }
    std::fs::write(dir.join("main.lsc"), BYE).unwrap();
    let second = build_out(&dir, env);
    let said = text(&second.stderr);
    assert!(second.status.success(), "{said}");
    assert_eq!(run(&dir.join("out")), "bye\n");
    let mut kept: Vec<String> = vec!["main.lsc".into(), "out".into()];
    kept.extend(left.iter().filter(|f| !f.contains(".lsc-old-")).map(|f| f.to_string()));
    kept.sort();
    assert_eq!(names_beside(&dir), kept, "{said}");
    said.contains("lsc build: output swapped")
}

/// With `LSC_OUTPUT_EXCHANGE` unset (on), a build that replaces its output
/// swaps the new program in, removes the old one after its lines, and
/// sweeps an old program a build that ended early left in lsc's hidden
/// name, `.out.lsc-old-<n>`; a user's own `out.old-2` stays.
#[test]
fn a_build_swaps_its_program_into_the_output_and_removes_the_old_one() {
    assert!(
        two_builds("swap-on", &[], &["out.old-2", ".out.lsc-old-99999999"]),
        "the second build did not swap"
    );
}

/// `LSC_OUTPUT_EXCHANGE=off`, the kill switch, renames over the output as
/// before: no swap, and the same result.
#[test]
fn the_output_exchange_switch_off_renames_as_before() {
    assert!(
        !two_builds("swap-off", &[("LSC_OUTPUT_EXCHANGE", "off")], &["out.old-2"]),
        "the switch off still swapped"
    );
}

/// A swap that fails (`LSC_TEST_OUTPUT_SWAP_FAIL=1`, as a file system
/// that cannot swap answers) falls back to the rename, with the switch on,
/// and the build succeeds.
#[test]
fn a_failed_swap_falls_back_to_the_rename() {
    assert!(
        !two_builds("swap-fail", &[("LSC_TEST_OUTPUT_SWAP_FAIL", "1")], &[]),
        "a failed swap said it swapped"
    );
}

/// The files under `root`, recursively, that hold exactly `bytes`.
fn files_holding(root: &Path, bytes: &[u8]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap()) {
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file()
                && entry.metadata().unwrap().len() == bytes.len() as u64
                && std::fs::read(entry.path()).unwrap() == bytes
            {
                found.push(entry.path());
            }
        }
    }
    found
}

/// `LSC_OUTPUT_FROM_ENTRY`, on by default, with `LSC_OUTPUT_LINK=off` (as
/// `command` sets): a build makes `-o` a clone or a copy of the build
/// cache's entry (a miss's, and a hit's) instead of writing the program
/// again, and the bytes are the ones `LSC_OUTPUT_FROM_ENTRY=off` writes.
/// `-o` is a file of its own: changing, stripping or truncating it leaves the
/// entry's bytes whole, so the next hit copies the program that was built.
#[test]
fn a_builds_output_is_a_copy_of_the_cache_entry_and_changing_it_leaves_the_entry() {
    use std::os::unix::fs::PermissionsExt;
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        // An arm64 macOS program is signed under `-o`'s name after the
        // cache, so `-o` is never made from the entry (driver.lsc).
        return;
    }
    let dir = workspace("output-copy");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let miss = build_out(&dir, &[]);
    let said = text(&miss.stderr);
    assert!(miss.status.success(), "{said}");
    // A clone where the file system can (btrfs, xfs), else a copy: either
    // is a file of its own.
    let from_entry = |said: &str| {
        said.contains("lsc build: output copied from the entry")
            || said.contains("lsc build: output cloned from the entry")
    };
    assert!(from_entry(&said), "a miss did not copy: {said}");
    let program = std::fs::read(dir.join("out")).unwrap();
    assert_eq!(run(&dir.join("out")), "hello\n");
    assert_eq!(std::fs::metadata(dir.join("out")).unwrap().permissions().mode() & 0o777, 0o755);
    let entries = files_holding(&dir.join("cache"), &program);
    assert_eq!(entries.len(), 1, "the build cache's entry: {entries:?}");
    let entry = entries[0].clone();
    let entry_mode = std::fs::metadata(&entry).unwrap().permissions().mode() & 0o777;
    // A hit to another output copies it too.
    let hit = command(&dir, &["build", "main.lsc", "-o", "out2"])
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_CHILD_WAIT", "on")
        .output()
        .unwrap();
    assert!(hit.status.success(), "{}", text(&hit.stderr));
    assert!(from_entry(&text(&hit.stderr)), "{}", text(&hit.stderr));
    assert_eq!(std::fs::read(dir.join("out2")).unwrap(), program);
    // Changing, stripping and truncating the outputs leaves the entry.
    let mut changed = program.clone();
    changed.extend_from_slice(b"appended by a user");
    std::fs::write(dir.join("out"), &changed).unwrap();
    std::fs::set_permissions(dir.join("out"), std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::write(dir.join("out2"), b"").unwrap();
    assert_eq!(std::fs::read(&entry).unwrap(), program, "the entry's bytes changed with the output's");
    assert_eq!(std::fs::metadata(&entry).unwrap().permissions().mode() & 0o777, entry_mode);
    // The kill switch writes the same bytes, and says nothing of a copy.
    let off = build_out(&dir, &[("LSC_OUTPUT_FROM_ENTRY", "off")]);
    let said = text(&off.stderr);
    assert!(off.status.success(), "{said}");
    assert!(!said.contains("from the entry"), "the switch off still copied: {said}");
    assert_eq!(std::fs::read(dir.join("out")).unwrap(), program, "the switch off wrote other bytes");
    assert_eq!(run(&dir.join("out")), "hello\n");
}

/// The entry's mode bits, inode and link count.
fn entry_facts(path: &Path) -> (u32, u64, u64) {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(path).unwrap();
    (m.mode() & 0o777, m.ino(), m.nlink())
}

/// `-o` from the cache entry by a hard link (`LSC_OUTPUT_LINK=on`; the
/// maintainers' ruling, Nov 29 2026; off by default since Dec 9 2026, as the OS
/// sandbox's walk for second names removes linked entries and a confined
/// child could rewrite one): where no clone can be made, as
/// on ext4, `-o` is a second name of the entry, read-only (0555), so the
/// program is written once. A clone (btrfs, xfs, APFS) is a file of its
/// own, which the test reads as such. Then (the ruling's 4d) a build
/// of an edit replaces `-o` by a temporary and a rename although the old
/// `-o` has two names, and leaves the old entry's bytes as they were.
#[test]
fn a_builds_output_is_a_read_only_link_of_the_entry_where_no_clone_can_be_made() {
    use std::os::unix::fs::MetadataExt;
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        // An arm64 macOS program is signed under `-o`'s name after the
        // cache, so `-o` is never made from the entry (driver.lsc).
        return;
    }
    let dir = workspace("output-link");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let miss = build_out(&dir, &[("LSC_OUTPUT_LINK", "on")]);
    let said = text(&miss.stderr);
    assert!(miss.status.success(), "{said}");
    let program = std::fs::read(dir.join("out")).unwrap();
    assert_eq!(run(&dir.join("out")), "hello\n");
    let entries = files_holding(&dir.join("cache"), &program);
    assert_eq!(entries.len(), 1, "the build cache's entry: {entries:?}");
    let entry = entries[0].clone();
    let out_meta = std::fs::metadata(dir.join("out")).unwrap();
    if said.contains("lsc build: output cloned from the entry") {
        assert_ne!(out_meta.ino(), std::fs::metadata(&entry).unwrap().ino(), "a clone is a file of its own");
        return;
    }
    assert!(said.contains("lsc build: output linked from the entry"), "neither a clone nor a link: {said}");
    let (mode, inode, links) = entry_facts(&entry);
    assert_eq!((mode, links), (0o555, 2), "the entry is read-only, with `out` its second name");
    assert_eq!(out_meta.ino(), inode, "`out` is the entry's own file");
    // A second build of the same sources is a hit that serves it.
    let hit = build_out(&dir, &[("LSC_OUTPUT_LINK", "on")]);
    assert!(text(&hit.stderr).contains("lsc build: cache hit"), "{}", text(&hit.stderr));
    assert_eq!(run(&dir.join("out")), "hello\n");
    // An edit's build replaces `out`, which has two names, by a temporary
    // and a rename: the old entry keeps its bytes, and `out` is the new
    // program.
    std::fs::write(dir.join("main.lsc"), HELLO.replace("hello", "again")).unwrap();
    let edited = build_out(&dir, &[("LSC_OUTPUT_LINK", "on")]);
    assert!(edited.status.success(), "{}", text(&edited.stderr));
    assert_eq!(run(&dir.join("out")), "again\n");
    assert_eq!(std::fs::read(&entry).unwrap(), program, "the old entry's bytes changed");
    assert_ne!(std::fs::metadata(dir.join("out")).unwrap().ino(), inode, "`out` is still the old entry");
    assert!(!names_beside(&dir).iter().any(|n| n.starts_with('.')), "{:?}", names_beside(&dir));
}

/// The ruling's 4a and 4c: `out`, a link of the entry, made writable
/// and changed in place as patchelf changes a file (an open for writing, no
/// truncation, bytes written over): the next build of the same sources is
/// a miss, never a hit that serves the changed bytes, and `out` is then the
/// program a fresh build gives. 4b: `strip` of a linked `out` either fails
/// (0555) or leaves the next build serving the fresh program.
#[test]
fn an_output_changed_in_place_through_the_link_is_never_served_from_the_cache() {
    use std::io::{Seek, SeekFrom, Write};
    use std::os::unix::fs::PermissionsExt;
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        // An arm64 macOS program is signed under `-o`'s name after the
        // cache, so `-o` is never made from the entry (driver.lsc).
        return;
    }
    let dir = workspace("output-link-changed");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    let first = build_out(&dir, &[("LSC_OUTPUT_LINK", "on")]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    if !text(&first.stderr).contains("output linked from the entry") {
        // A clone (btrfs, xfs) or a copy: `out` is a file of its own, whose
        // changes a_builds_output_is_a_copy_of_the_cache_entry_... covers
        // (it accepts a clone or a copy).
        return;
    }
    let program = std::fs::read(dir.join("out")).unwrap();
    // 4a: patchelf-style, through the link.
    std::fs::set_permissions(dir.join("out"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut file = std::fs::OpenOptions::new().write(true).open(dir.join("out")).unwrap();
    file.seek(SeekFrom::Start(program.len() as u64 - 4)).unwrap();
    file.write_all(b"XXXX").unwrap();
    drop(file);
    let next = build_out(&dir, &[("LSC_OUTPUT_LINK", "on")]);
    let said = text(&next.stderr);
    assert!(next.status.success(), "{said}");
    assert!(said.contains("lsc build: cache miss"), "the changed entry was served: {said}");
    assert_eq!(std::fs::read(dir.join("out")).unwrap(), program, "`out` is not the fresh program");
    assert_eq!(run(&dir.join("out")), "hello\n");
    // 4b: strip, where the host has it.
    let stripped = Command::new("strip").arg(dir.join("out")).output();
    if let Ok(stripped) = stripped {
        let after = build_out(&dir, &[("LSC_OUTPUT_LINK", "on")]);
        assert!(after.status.success(), "{}", text(&after.stderr));
        if stripped.status.success() {
            assert!(text(&after.stderr).contains("lsc build: cache miss"), "a stripped entry was served");
        }
        assert_eq!(
            std::fs::read(dir.join("out")).unwrap(),
            program,
            "after strip, `out` is not the fresh program"
        );
    }
}

/// `LSC_OUTPUT_LINK` unset (its default, off) and `off`: `out` is a file
/// of its own, mode 0755, and the entry keeps 0700 and one name, so a
/// confined start's walk for second names (runtime/sandbox.lsc,
/// `removeSecondNames`) finds nothing of it to remove.
#[test]
fn the_output_link_switch_off_or_unset_keeps_out_a_file_of_its_own() {
    use std::os::unix::fs::MetadataExt;
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        // An arm64 macOS program is signed under `-o`'s name after the
        // cache, so `-o` is never made from the entry (driver.lsc).
        return;
    }
    for switch in ["unset", "off"] {
        let dir = workspace(&format!("output-link-{switch}"));
        std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
        let built = if switch == "unset" {
            build_out_link_default(&dir)
        } else {
            build_out(&dir, &[("LSC_OUTPUT_LINK", "off")])
        };
        let said = text(&built.stderr);
        assert!(built.status.success(), "{switch}: {said}");
        assert!(!said.contains("output linked"), "{switch}: {said}");
        let program = std::fs::read(dir.join("out")).unwrap();
        let entry = files_holding(&dir.join("cache"), &program)[0].clone();
        let (mode, inode, links) = entry_facts(&entry);
        assert_eq!((mode, links), (0o700, 1), "{switch}");
        let out = std::fs::metadata(dir.join("out")).unwrap();
        assert_ne!(out.ino(), inode, "{switch}");
        assert_eq!(out.mode() & 0o777, 0o755, "{switch}");
    }
}

/// `-o` naming a symlink writes the program to the file the link leads to,
/// and the link stays, as when the linker wrote the output itself (review
/// of the build-speed batch: a hit's rename must not replace the link).
#[test]
fn an_output_that_is_a_symlink_is_written_through() {
    let dir = workspace("symlink");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::create_dir(dir.join("bin")).unwrap();
    std::os::unix::fs::symlink("bin/real", dir.join("link-out")).unwrap();
    for round in ["miss", "hit"] {
        let built = lsc(&dir, &["build", "main.lsc", "-o", "link-out"]);
        assert!(built.status.success(), "{round}: {}", text(&built.stderr));
        let link = std::fs::symlink_metadata(dir.join("link-out")).unwrap();
        assert!(link.file_type().is_symlink(), "{round}: the link was replaced");
        assert_eq!(run(&dir.join("bin/real")), "hello\n", "{round}");
    }
}

/// `-o` through a chain of more than 40 symlinks, or a loop of them, is
/// refused as the kernel refuses it (ELOOP), and every link stays (merge
/// review of the build-speed batch: the 41st link was replaced).
#[test]
fn an_output_past_forty_links_is_refused_and_no_link_changes() {
    let dir = workspace("symlink-chain");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    for i in 0..41 {
        std::os::unix::fs::symlink(format!("link{}", i + 1), dir.join(format!("link{i}"))).unwrap();
    }
    std::os::unix::fs::symlink("loop-b", dir.join("loop-a")).unwrap();
    std::os::unix::fs::symlink("loop-a", dir.join("loop-b")).unwrap();
    for (out, rounds) in [("link0", ["miss", "hit"]), ("loop-a", ["miss", "hit"])] {
        for round in rounds {
            let built = lsc(&dir, &["build", "main.lsc", "-o", out]);
            assert!(!built.status.success(), "{out} {round}: built");
            let stderr = text(&built.stderr);
            assert!(stderr.contains("too many levels of symbolic links"), "{out} {round}: {stderr}");
        }
    }
    for i in 0..41 {
        let link = std::fs::symlink_metadata(dir.join(format!("link{i}"))).unwrap();
        assert!(link.file_type().is_symlink(), "link{i} was replaced");
    }
    assert!(!dir.join("link41").exists(), "the chain's end was written");
    for name in ["loop-a", "loop-b"] {
        assert!(
            std::fs::symlink_metadata(dir.join(name)).unwrap().file_type().is_symlink(),
            "{name} was replaced"
        );
    }
}

/// The kernel counts a symlinked folder on the way among the links it
/// follows: `alias/link0`, through `alias -> real` and 40 links to an
/// existing file, is refused as it would refuse to open it, on a miss, a
/// hit and with the cache off, and the file keeps its bytes (re-review).
#[test]
fn a_symlinked_folder_counts_toward_the_link_limit() {
    let dir = workspace("symlink-folder");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::create_dir(dir.join("real")).unwrap();
    std::os::unix::fs::symlink("real", dir.join("alias")).unwrap();
    std::fs::write(dir.join("real/dest"), "keep").unwrap();
    for i in 0..40 {
        let next = if i == 39 { "dest".to_string() } else { format!("link{}", i + 1) };
        std::os::unix::fs::symlink(next, dir.join(format!("real/link{i}"))).unwrap();
    }
    if std::fs::metadata(dir.join("alias/link0")).is_ok() {
        // This kernel follows more than 41 links; nothing to refuse.
        return;
    }
    for (round, cache) in [("miss", None), ("hit", None), ("off", Some("off"))] {
        let mut build = command(&dir, &["build", "main.lsc", "-o", "alias/link0"]);
        if let Some(cache) = cache {
            build.env("LSC_RUN_CACHE", cache);
        }
        let built = build.output().unwrap();
        assert!(!built.status.success(), "{round}: built");
        let stderr = text(&built.stderr);
        assert!(stderr.contains("too many levels of symbolic links"), "{round}: {stderr}");
        assert_eq!(std::fs::read_to_string(dir.join("real/dest")).unwrap(), "keep", "{round}");
    }
}

/// Toolchain 8: the same source and compiler give the same bytes whatever
/// the `-o` name, with the cache off, so each build links. On macOS the
/// program's ad-hoc signature names its file, as Apple's linker names it
/// (docs/upgrading/next/a-macos-program-is-signed-under-its-file-name.md),
/// so there the same file name in another folder gives the same bytes.
#[test]
fn the_output_name_does_not_change_the_program() {
    let dir = workspace("name");
    std::fs::write(dir.join("main.lsc"), HELLO).unwrap();
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::create_dir_all(dir.join("b")).unwrap();
    let names: [(&str, bool); 4] = if cfg!(target_os = "macos") {
        [("a/nmi", false), ("b/nmi", false), ("a/d", true), ("b/d", true)]
    } else {
        [("a/nmi", false), ("b/note-messages-install", false), ("a/d", true), ("b/dev-x", true)]
    };
    for (out, dev) in names {
        let mut args = vec!["build"];
        if dev {
            args.push("--dev");
        }
        args.extend(["main.lsc", "-o", out]);
        let output = command(&dir, &args).env("LSC_RUN_CACHE", "off").output().unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "lsc build: cache off\n");
    }
    let read = |out: &str| std::fs::read(dir.join(out)).unwrap();
    assert!(read(names[0].0) == read(names[1].0), "prod bytes depend on the name");
    assert!(read(names[2].0) == read(names[3].0), "dev bytes depend on the name");
    assert_eq!(run(&dir.join(names[1].0)), "hello\n");
}

/// Toolchain 10: an eviction prints one line with `LSC_RUN_CACHE_LOG=1`,
/// and `LSC_RUN_CACHE_MAX_BYTES` still sets the limit.
#[test]
fn an_eviction_says_what_it_removed_and_why() {
    let dir = workspace("evict");
    std::fs::write(dir.join("one.lsc"), HELLO).unwrap();
    std::fs::write(dir.join("two.lsc"), HELLO.replace("hello", "two")).unwrap();
    let first = lsc(&dir, &["run", "one.lsc"]);
    assert_eq!(text(&first.stderr), "lsc run: cache miss\n");
    let second = command(&dir, &["run", "two.lsc"]).env("LSC_RUN_CACHE_MAX_BYTES", "1").output().unwrap();
    assert_eq!(text(&second.stdout), "two\n");
    let log = text(&second.stderr);
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert_eq!(lines[0], "lsc run: cache miss");
    assert!(lines[1].starts_with("lsc run: evicted 1 program and 0 objects ("), "{log}");
    assert!(lines[1].ends_with("limit (LSC_RUN_CACHE_MAX_BYTES)"), "{log}");
    // With the default limit, at least 1 GiB, nothing is evicted.
    let third = lsc(&dir, &["run", "one.lsc"]);
    assert_eq!(text(&third.stderr), "lsc run: cache miss\n");
}

/// A prune that evicts only the Rust lsc's
/// part-cache objects still prints the line, with the object count in the
/// singular. The run's own program is kept, so no program goes.
#[test]
fn an_eviction_of_objects_alone_says_so() {
    let dir = workspace("evict-objects");
    std::fs::write(dir.join("one.lsc"), HELLO).unwrap();
    let objects = dir.join("cache/lsc/run/objects");
    std::fs::create_dir_all(&objects).unwrap();
    std::fs::write(objects.join(format!("{}.o", "0".repeat(64))), vec![b'x'; 100]).unwrap();
    let run = command(&dir, &["run", "one.lsc"]).env("LSC_RUN_CACHE_MAX_BYTES", "1").output().unwrap();
    assert_eq!(text(&run.stdout), "hello\n");
    let log = text(&run.stderr);
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert_eq!(lines[0], "lsc run: cache miss");
    assert!(lines[1].starts_with("lsc run: evicted 0 programs and 1 object ("), "{log}");
    assert!(std::fs::read_dir(&objects).unwrap().next().is_none(), "{log}");
}

/// One name in `objects/` that is not UTF-8 is
/// passed over alone. The prune still counts and evicts the valid objects
/// beside it and removes a stale `.write-`, and leaves that name in place.
#[test]
fn a_name_in_objects_that_is_not_utf8_is_passed_over_alone() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = workspace("evict-objects-not-utf8");
    std::fs::write(dir.join("one.lsc"), HELLO).unwrap();
    let objects = dir.join("cache/lsc/run/objects");
    std::fs::create_dir_all(&objects).unwrap();
    let odd = objects.join(OsStr::from_bytes(b"odd-\xff"));
    if std::fs::write(&odd, "").is_err() {
        // This file system takes no name that is not UTF-8.
        return;
    }
    std::fs::write(objects.join(format!("{}.o", "0".repeat(64))), vec![b'x'; 100]).unwrap();
    std::fs::write(objects.join(format!("{}1.o", "0".repeat(63))), vec![b'x'; 100]).unwrap();
    std::fs::write(objects.join(".write-old"), vec![b'x'; 5]).unwrap();
    let stale = std::fs::File::options().write(true).open(objects.join(".write-old")).unwrap();
    stale.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400)).unwrap();
    drop(stale);
    let run = command(&dir, &["run", "one.lsc"]).env("LSC_RUN_CACHE_MAX_BYTES", "1").output().unwrap();
    assert_eq!(text(&run.stdout), "hello\n");
    let log = text(&run.stderr);
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(lines[1].starts_with("lsc run: evicted 0 programs and 2 objects ("), "{log}");
    let left: Vec<_> = std::fs::read_dir(&objects).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, vec![OsStr::from_bytes(b"odd-\xff").to_os_string()], "{log}");
}

/// Beside a name that is not UTF-8, a name that
/// holds a literal U+FFFD, which is valid UTF-8, is still counted and
/// cleaned up. A 2 GiB sparse `big-\u{FFFD}` puts the cache past a 1 GiB
/// limit, so the object goes; a stale `.write-\u{FFFD}` is removed.
#[test]
fn a_name_in_objects_with_a_literal_replacement_character_still_counts() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = workspace("evict-objects-fffd");
    std::fs::write(dir.join("one.lsc"), HELLO).unwrap();
    let objects = dir.join("cache/lsc/run/objects");
    std::fs::create_dir_all(&objects).unwrap();
    if std::fs::write(objects.join(OsStr::from_bytes(b"odd-\xff")), "").is_err() {
        // This file system takes no name that is not UTF-8.
        return;
    }
    std::fs::write(objects.join(format!("{}.o", "0".repeat(64))), vec![b'x'; 100]).unwrap();
    std::fs::write(objects.join(".write-\u{FFFD}"), vec![b'x'; 5]).unwrap();
    let stale = std::fs::File::options().write(true).open(objects.join(".write-\u{FFFD}")).unwrap();
    stale.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400)).unwrap();
    drop(stale);
    let big = std::fs::File::create(objects.join("big-\u{FFFD}")).unwrap();
    big.set_len(2 << 30).unwrap();
    drop(big);
    let run = command(&dir, &["run", "one.lsc"])
        .env("LSC_RUN_CACHE_MAX_BYTES", (1u64 << 30).to_string())
        .output()
        .unwrap();
    assert_eq!(text(&run.stdout), "hello\n");
    let log = text(&run.stderr);
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(lines[1].starts_with("lsc run: evicted 0 programs and 1 object ("), "{log}");
    let mut left: Vec<_> = std::fs::read_dir(&objects).unwrap().map(|e| e.unwrap().file_name()).collect();
    left.sort();
    assert_eq!(
        left,
        vec![OsStr::new("big-\u{FFFD}").to_os_string(), OsStr::from_bytes(b"odd-\xff").to_os_string()],
        "{log}"
    );
}

/// Toolchain 11: `lsc sources` prints each file on disk that a build reads,
/// with its sha256, in path order, in `sha256sum`'s format: the root's files
/// and each imported module's, here one reached through `--dep`; not the
/// files of a module that nothing imports, nor those of the packages lsc
/// carries.
#[test]
fn sources_prints_each_file_a_build_reads_with_its_sha256() {
    let dir = workspace("sources");
    for (path, text) in [
        (
            "app/main.lsc",
            "import util\nimport extra/more\n\nfn main[log]():\n  log(util.one() + more.two())\n",
        ),
        ("app/util/a.lsc", "pub fn one() -> str: \"1\"\n"),
        ("app/util/b.lsc", "fn unused() -> str: \"0\"\n"),
        ("app/unused/c.lsc", "pub fn three() -> str: \"3\"\n"),
        ("lib/more/m.lsc", "pub fn two() -> str: \"2\"\n"),
        ("query.lsc", JSONPATH),
    ] {
        std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.join(path), text).unwrap();
    }
    let listed = |paths: &[&str]| -> String {
        paths
            .iter()
            .map(|path| format!("{}  {path}\n", sha256(&std::fs::read(dir.join(path)).unwrap())))
            .collect()
    };
    let output = lsc(&dir, &["sources", "app/main.lsc", "--dep", "extra=lib"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "");
    assert_eq!(
        text(&output.stdout),
        listed(&["app/main.lsc", "app/util/a.lsc", "app/util/b.lsc", "lib/more/m.lsc"])
    );
    // The same program builds: the list is what the build read.
    let built = lsc(&dir, &["build", "app/main.lsc", "--dep", "extra=lib", "-o", "app/out"]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    assert_eq!(run(&dir.join("app/out")), "12\n");
    // `import lsc/jsonpath` reads lsc's own copy, which is not on disk.
    let output = lsc(&dir, &["sources", "query.lsc"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), listed(&["query.lsc"]));

    // A manifest build reads its package.lsc too.
    let pkg = workspace("sources-manifest");
    std::fs::write(
        pkg.join("package.lsc"),
        "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: []\n)\n",
    )
    .unwrap();
    std::fs::write(pkg.join("main.lsc"), HELLO).unwrap();
    let output = lsc(&pkg, &["sources", "."]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let names: Vec<String> =
        text(&output.stdout).lines().map(|line| line.split_once("  ").unwrap().1.to_string()).collect();
    assert_eq!(names, ["main.lsc", "package.lsc"], "{}", text(&output.stdout));
}

/// `lsc sources --target dom` and `--target js` list the files a page's
/// build and a `js` build read, as `--target node` lists a node build's:
/// the named file and the module files that build for that target, an
/// unmarked file and a `.js.lsc` one, not a `.node.lsc` or `.native.lsc`
/// one. Without the flag, a `.dom.lsc` file is still refused, since a
/// native build does not read it. A consumer-update script lists a
/// consumer's marked mains this way.
#[test]
fn sources_lists_a_dom_and_a_js_build() {
    let dir = workspace("sources-targets");
    let main = "import util\n\nfn main[log]():\n  log(util.one() + util.three())\n";
    for (path, text) in [
        ("page.dom.lsc", main),
        ("tool.js.lsc", main),
        ("util/a.lsc", "pub fn one() -> str: \"1\"\n"),
        ("util/b.node.lsc", "pub fn two() -> str: \"2\"\n"),
        ("util/c.js.lsc", "pub fn three() -> str: \"3\"\n"),
        ("util/d.native.lsc", "pub fn four() -> str: \"4\"\n"),
    ] {
        std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.join(path), text).unwrap();
    }
    let listed = |paths: &[&str]| -> String {
        paths
            .iter()
            .map(|path| format!("{}  {path}\n", sha256(&std::fs::read(dir.join(path)).unwrap())))
            .collect()
    };
    for (target, file) in [("dom", "page.dom.lsc"), ("js", "tool.js.lsc")] {
        let output = lsc(&dir, &["sources", "--target", target, file]);
        assert!(output.status.success(), "--target {target}: {}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "", "--target {target}");
        assert_eq!(text(&output.stdout), listed(&[file, "util/a.lsc", "util/c.js.lsc"]), "--target {target}");
    }
    let output = lsc(&dir, &["sources", "page.dom.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stdout));
    assert!(
        text(&output.stderr)
            .contains("`page.dom.lsc` builds for target `dom` only, and this build is for target `native`"),
        "{}",
        text(&output.stderr)
    );
    // Other commands still refuse them, naming `sources` among those that
    // take them.
    let output = lsc(&dir, &["schema", "--target", "dom", "page.dom.lsc"]);
    assert!(!output.status.success(), "{}", text(&output.stdout));
    assert!(
        text(&output.stderr)
            .contains("`--target dom` works only with `build`, `check` and `sources`, not `schema`"),
        "{}",
        text(&output.stderr)
    );
}

/// `lsc sources --tests` lists what `lsc
/// check --tests` reads, a folder's test files and the modules only they
/// import, and `--lib` what `lsc check --lib` reads, the plain list, so
/// that the check_jobs corpus can key each check by the files it reads. A
/// folder of test files alone lists with `--tests`, as the corpus checks
/// tests/compiler_lsc_test_tool. Each flag is taken once, and not both.
#[test]
fn sources_lists_what_a_tests_and_a_lib_check_read() {
    let dir = workspace("sources-tests-lib");
    for (path, text) in [
        ("app/main.lsc", "import util\n\nfn main[log]():\n  log(util.one())\n"),
        (
            "app/app.test.lsc",
            "import helper\nimport lsc/testing.{expectEqual}\n\ndescribe \"app\":\n  it \"adds\":\n    expectEqual(helper.two(), \"2\")!\n",
        ),
        ("app/util/a.lsc", "pub fn one() -> str: \"1\"\n"),
        ("app/helper/h.lsc", "pub fn two() -> str: \"2\"\n"),
        (
            "suite/only.test.lsc",
            "import lsc/testing.{expectEqual}\n\ndescribe \"only\":\n  it \"holds\":\n    expectEqual(1, 1)!\n",
        ),
        ("lib/util/a.lsc", "pub fn one() -> str: \"1\"\n"),
    ] {
        std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.join(path), text).unwrap();
    }
    let listed = |paths: &[&str]| -> String {
        paths
            .iter()
            .map(|path| format!("{}  {path}\n", sha256(&std::fs::read(dir.join(path)).unwrap())))
            .collect()
    };
    let sources = |args: &[&str]| -> String {
        let output = lsc(&dir, &[&["sources"], args].concat());
        assert!(output.status.success(), "{args:?}: {}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "", "{args:?}");
        text(&output.stdout)
    };
    // The fixture checks both ways, so the lists are of programs lsc takes.
    for args in [
        &["check", "app"][..],
        &["check", "--tests", "app"],
        &["check", "--tests", "suite"],
        &["check", "--lib", "lib/util"],
    ] {
        let output = lsc(&dir, args);
        assert!(output.status.success(), "{args:?}: {}", text(&output.stderr));
    }
    assert_eq!(sources(&["app"]), listed(&["app/main.lsc", "app/util/a.lsc"]));
    assert_eq!(
        sources(&["--tests", "app"]),
        listed(&["app/app.test.lsc", "app/helper/h.lsc", "app/main.lsc", "app/util/a.lsc"])
    );
    assert_eq!(sources(&["app", "--tests"]), sources(&["--tests", "app"]), "after the source too");
    assert_eq!(sources(&["--tests", "suite"]), listed(&["suite/only.test.lsc"]));
    assert_eq!(sources(&["--lib", "lib/util"]), listed(&["lib/util/a.lsc"]));
    assert_eq!(sources(&["--lib", "lib/util"]), sources(&["lib/util"]));

    // A file only `--tests` lists is one only `check --tests` reads: break
    // it, and the plain check still passes while the tests' check fails.
    std::fs::write(dir.join("app/helper/h.lsc"), "pub fn two() -> str: 2\n").unwrap();
    assert!(lsc(&dir, &["check", "app"]).status.success());
    assert!(!lsc(&dir, &["check", "--tests", "app"]).status.success());

    // A folder of test files alone has no program without `--tests`.
    let output = lsc(&dir, &["sources", "suite"]);
    assert!(!output.status.success(), "{}", text(&output.stdout));
    for (args, wanted) in [
        (&["sources", "--tests", "--tests", "app"][..], "`--tests` is given twice"),
        (&["sources", "--lib", "--lib", "lib/util"], "`--lib` is given twice"),
        (&["sources", "--tests", "--lib", "app"], "give one of them"),
        (&["sources", "--tests", "--target", "dom", "app"], "and `--target dom` builds a page's entry"),
    ] {
        let output = lsc(&dir, args);
        assert!(!output.status.success(), "{args:?}: {}", text(&output.stdout));
        assert!(text(&output.stderr).contains(wanted), "{args:?}: {}", text(&output.stderr));
    }
}

/// A program that imports a package lsc carries.
const JSONPATH: &str = r#"import lsc/jsonpath
fn main[log]() -> int in 0..255:
  r = jsonpath.jqRun("{\"a\": 7}", ".a / 2", jsonpath.jqOptions())
  if r is jsonpath.QueryError: return 3
  log(r.text)
  0
"#;
