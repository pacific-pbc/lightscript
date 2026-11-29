//! tests/support/shared_build.rs runs a build that ran out of time once
//! more, and only once more; a build that failed another way runs once.
//! On Nov 8 2026 one shared lsc2 build passed its clock limit on a loaded
//! build host, and its report failed 557 tests of the suite. And the
//! compiler's bytes key the build, or a release lsc2's code digest, which
//! leaves its commit out (a seed's semantic digest first), and each input
//! changes the key. The key is the
//! sha256 of a text that our CI's ahead build writes too, held to one
//! vector here and in our CI's own test. And the sha256 that
//! keys it, tests/support/sha256.rs, gives FIPS 180-4's vectors. And an
//! empty build is never run: one found kept is built again, one a build
//! writes fails it, and `place` never writes into a file that is there
//! (a PR build host, Nov 25 2026: an empty lsc2-unbound failed 435 tests).

#[path = "support/shared_build.rs"]
mod shared_build;

#[path = "support/no_cores.rs"]
mod no_cores;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The CPU limit of each build here: its clock limit is 10 times this
/// (`cpu_limit::wall_limit`), 2 s on a quiet box, which a hang passes.
const LIMIT: Duration = Duration::from_millis(200);

/// The script of each build: it counts its runs in the file `$2`, then
/// does what the word of `$3` at that run says. `hang` sleeps an hour,
/// which no load stretches the 2 s clock limit past, as `exec` so that
/// the limit's kill reaches the sleep; `fail` exits 1, as a compile error
/// does; `ok` writes the program, as the file `$NAME` that `build` renames
/// into place; `empty` writes it with no bytes and exits 0; `spinfault` takes 500 ms of CPU, past the 200 ms limit and
/// short of the kernel's 1 s RLIMIT_CPU, then dies by SIGSEGV, once the
/// core guard (`no_cores`, the function `guard`, which the build
/// prepends) lets it.
const SCRIPT: &str = r#"
n=$(( $(cat "$2" 2>/dev/null || echo 0) + 1 ))
echo "$n" > "$2"
set -- "$1" "$2" $3
shift $(( n + 1 ))
case "$1" in
hang) exec sleep 3600 ;;
fail) exit 1 ;;
ok) printf 'built\n' > "$BUILDING/$NAME" ;;
empty) : > "$BUILDING/$NAME" ;;
spinfault)
  guard
  while :; do
    read -r stat < /proc/$$/stat
    set -- $stat
    [ $(( ${14} + ${15} )) -ge 50 ] && break
  done
  kill -SEGV $$ ;;
esac
"#;

/// What our CI counts as a crash in a test's output: a line that starts,
/// after its indent, with tests/cpu_limit/mod.rs's `FAULT_MARKER`.
#[cfg(target_os = "linux")]
fn ci_sees_a_crash(text: &str) -> bool {
    text.lines().any(|line| line.trim_start().starts_with("crashed by a fault signal:"))
}

/// A folder of its own for one test, which holds the count of runs.
fn fresh(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let directory =
        std::env::temp_dir().join(format!("shared-build-tries-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Builds with runs that do what `plan` says, one word each, and returns
/// how many ran and the build's file, or, when the build failed, the
/// report it left.
fn build_with(name: &str, plan: &str) -> (u32, Result<PathBuf, String>) {
    let (runs, result, _) = build_twice(name, plan, false);
    (runs, result)
}

/// `build_with`, which with `twice` builds the program a second time in
/// this run, as another test would: a failure then fails it at once with
/// the report the first build left (`build`'s cached report), with no run
/// of its own. Also returns the text of each build's panic.
fn build_twice(name: &str, plan: &str, twice: bool) -> (u32, Result<PathBuf, String>, Vec<String>) {
    let directory = fresh(name);
    let count = directory.join("count");
    let program_name = format!("tries-{}", directory.file_name().unwrap().to_string_lossy());
    let script = format!("guard() {{\n{}}}\n{SCRIPT}", no_cores::no_cores(no_cores::CORE_PATTERN));
    let command = |building: &Path| {
        let mut command = Command::new("/bin/sh");
        // Clear the inherited environment, then provide PATH and the
        // test-generated BUILDING and NAME values; spinfault executes the
        // core guard before signalling itself (`no_cores::guard`).
        no_cores::guard(&mut command);
        command.env("BUILDING", building).env("NAME", &program_name);
        command.arg("-c").arg(&script).arg("sh").arg(building).arg(&count).arg(plan);
        command
    };
    let key_input = directory.to_string_lossy().to_string();
    let inputs = [key_input.as_str(), plan];
    let program = shared_build::Program {
        name: &program_name,
        compiler: "/bin/sh",
        sources: &[],
        inputs: &inputs,
        limit: LIMIT,
        command: &command,
    };
    let built =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared_build::build_unkept(&program).0));
    let mut panics: Vec<String> = panic_text(built.as_ref().err()).into_iter().collect();
    if twice {
        let again =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared_build::build_unkept(&program).0));
        panics.extend(panic_text(again.as_ref().err()));
    }
    let runs = std::fs::read_to_string(&count).unwrap_or_default().trim().parse().unwrap_or(0);
    let builds = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&program_name);
    let result = match built {
        Ok(path) => Ok(path),
        Err(_) => {
            let report = std::fs::read_dir(&builds)
                .unwrap()
                .flatten()
                .find(|entry| entry.file_name().to_string_lossy().starts_with("failed-"))
                .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
                .unwrap_or_default();
            Err(report)
        }
    };
    if let Ok(path) = &result {
        assert_eq!(std::fs::read_to_string(path).unwrap(), "built\n", "the build's file");
    }
    std::fs::remove_dir_all(&builds).ok();
    std::fs::remove_dir_all(&directory).ok();
    (runs, result, panics)
}

fn panic_text(payload: Option<&Box<dyn std::any::Any + Send>>) -> Option<String> {
    let payload = payload?;
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
}

/// A build that a fault killed past its CPU limit is no time-out: it runs
/// once, and its report, the first build's panic and a later build's
/// cached panic all carry `FAULT_MARKER` at the start of a line, where
/// our CI counts the crash. This test requires Linux
/// /proc; the guard permits the signal only after verifying 1/1 core
/// limits, or 0/0 limits and a successfully read nonempty file pattern.
#[cfg(target_os = "linux")]
#[test]
fn a_build_that_faults_past_its_cpu_limit_is_reported_as_a_crash() {
    let (runs, result, panics) = build_twice("fault", "spinfault ok", true);
    assert_eq!(runs, 1, "a crash is not run again");
    let report = result.expect_err("a crashed build fails");
    assert!(report.contains("of CPU time, over"), "the build did not pass its CPU limit: {report}");
    assert!(report.contains("SIGSEGV"), "{report}");
    assert!(ci_sees_a_crash(&report), "the report: {report}");
    assert_eq!(panics.len(), 2, "both builds failed: {panics:?}");
    assert!(ci_sees_a_crash(&panics[0]), "the first build's panic: {}", panics[0]);
    assert!(panics[1].contains("the build failed in another test process"), "{}", panics[1]);
    assert!(ci_sees_a_crash(&panics[1]), "the cached panic: {}", panics[1]);
}

/// `build` leaves `KEEP_MARKER` in the program's directory, so our CI's
/// prepare keeps it between runs, again on a reuse where it went missing, and
/// `build_unkept`, which every other test here uses for its scratch
/// builds, leaves none.
#[test]
fn build_marks_its_directory_kept_and_build_unkept_does_not() {
    for keep in [true, false] {
        let directory = fresh("marker");
        let program_name = format!("tries-{}", directory.file_name().unwrap().to_string_lossy());
        let command = |building: &Path| {
            let mut command = Command::new("/bin/sh");
            command.arg("-c").arg("printf 'built\\n' > \"$1/$2\"").arg("sh").arg(building).arg(&program_name);
            command
        };
        let key_input = directory.to_string_lossy().to_string();
        let inputs = [key_input.as_str()];
        let program = shared_build::Program {
            name: &program_name,
            compiler: "/bin/sh",
            sources: &[],
            inputs: &inputs,
            limit: LIMIT,
            command: &command,
        };
        let run = || if keep { shared_build::build(&program) } else { shared_build::build_unkept(&program) };
        let (built, built_now) = run();
        let builds = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&program_name);
        let marker = builds.join(shared_build::KEEP_MARKER);
        let marked = marker.is_file();
        let text = std::fs::read_to_string(&built).unwrap_or_default();
        // On reuse, build recreates a missing marker; build_unkept still leaves none.
        std::fs::remove_file(&marker).ok();
        let (_, built_again) = run();
        let marked_again = marker.is_file();
        std::fs::remove_dir_all(&builds).ok();
        std::fs::remove_dir_all(&directory).ok();
        assert_eq!(text, "built\n", "the build's file");
        assert!(built_now && !built_again, "built once, then reused");
        let which = if keep { "build" } else { "build_unkept" };
        assert_eq!(marked, keep, "KEEP_MARKER after {which}");
        assert_eq!(marked_again, keep, "KEEP_MARKER after {which}'s reuse with no marker present");
    }
}

/// A build that exits 0 but writes an empty file fails, with a report
/// that says so, and is not kept under its key for the next test to run.
#[test]
fn a_build_that_writes_an_empty_file_fails() {
    let (runs, result) = build_with("empty", "empty ok");
    assert_eq!(runs, 1, "an empty build is a failure that is not for time");
    let report = result.expect_err("an empty build fails");
    assert!(report.contains("or an empty one"), "{report}");
}

/// A kept build found empty, as a PR build host's lsc2-unbound was once a copy
/// onto one of its links truncated it (shared_build.rs, `place`), is built
/// again, not handed to the test to run.
#[test]
fn a_kept_build_found_empty_is_built_again_not_used() {
    let directory = fresh("emptied");
    let count = directory.join("count");
    let program_name = format!("tries-{}", directory.file_name().unwrap().to_string_lossy());
    let command = |building: &Path| {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("echo run >> \"$3\"; printf 'built\\n' > \"$1/$2\"")
            .arg("sh")
            .arg(building)
            .arg(&program_name)
            .arg(&count);
        command
    };
    let key_input = directory.to_string_lossy().to_string();
    let inputs = [key_input.as_str()];
    let program = shared_build::Program {
        name: &program_name,
        compiler: "/bin/sh",
        sources: &[],
        inputs: &inputs,
        limit: LIMIT,
        command: &command,
    };
    let (built, built_now) = shared_build::build_unkept(&program);
    let (reused, built_then) = shared_build::build_unkept(&program);
    // Emptied through another of its names, as the copy did.
    let other = directory.join("other-name");
    std::fs::hard_link(&built, &other).unwrap();
    std::fs::OpenOptions::new().write(true).open(&other).unwrap().set_len(0).unwrap();
    let emptied = std::fs::metadata(&built).unwrap().len();
    let (again, built_again) = shared_build::build_unkept(&program);
    let text = std::fs::read_to_string(&again).unwrap_or_default();
    let runs = std::fs::read_to_string(&count).unwrap_or_default().lines().count();
    std::fs::remove_dir_all(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&program_name)).ok();
    std::fs::remove_dir_all(&directory).ok();
    assert!(built_now && !built_then && reused == built, "built once, then reused");
    assert_eq!(emptied, 0, "the test emptied the kept build");
    assert!(built_again, "the empty build was used, not built again");
    assert_eq!(again, built, "the build keeps its name");
    assert_eq!(text, "built\n", "the build's file");
    assert_eq!(runs, 2, "two builds in all");
}

/// `place`, and its copy for a build on another file system, never write
/// into the file at `to`: onto a link of the build itself it leaves the
/// build whole (the copy that emptied lsc2-unbound on a PR build host opened
/// such a link with O_TRUNC), and over another file it puts the build at
/// that name with its mode and leaves the file that was there, under its
/// other name, as it was. An empty build is no build to place.
#[test]
fn place_never_writes_into_the_file_at_its_name() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    for (how, place) in
        [("link", shared_build::place as fn(&Path, &Path)), ("copy", shared_build::place_by_copy)]
    {
        let directory = fresh(&format!("place-{how}"));
        let build = directory.join("build");
        std::fs::write(&build, "built\n").unwrap();
        std::fs::set_permissions(&build, std::fs::Permissions::from_mode(0o755)).unwrap();

        let linked = directory.join("linked");
        std::fs::hard_link(&build, &linked).unwrap();
        place(&build, &linked);
        assert_eq!(std::fs::read_to_string(&build).unwrap(), "built\n", "{how}: the build onto its own link");
        assert_eq!(
            std::fs::metadata(&linked).unwrap().ino(),
            std::fs::metadata(&build).unwrap().ino(),
            "{how}"
        );

        let there = directory.join("there");
        let kept = directory.join("kept");
        std::fs::write(&there, "old\n").unwrap();
        std::fs::hard_link(&there, &kept).unwrap();
        place(&build, &there);
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "built\n", "{how}: the build at the name");
        assert_eq!(std::fs::metadata(&there).unwrap().mode() & 0o777, 0o755, "{how}: the build's mode");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "old\n", "{how}: the file that was there");
        assert_eq!(std::fs::read_to_string(&build).unwrap(), "built\n", "{how}: the build");

        let fresh_name = directory.join("fresh");
        place(&build, &fresh_name);
        assert_eq!(std::fs::read_to_string(&fresh_name).unwrap(), "built\n", "{how}: a new name");

        let empty = directory.join("empty");
        std::fs::write(&empty, "").unwrap();
        let refused = std::panic::catch_unwind(|| place(&empty, &directory.join("from-empty")));
        let leftovers: Vec<String> = std::fs::read_dir(&directory)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".placing-"))
            .collect();
        std::fs::remove_dir_all(&directory).ok();
        assert!(refused.is_err(), "{how}: an empty build was placed");
        assert!(leftovers.is_empty(), "{how}: placing names left: {leftovers:?}");
    }
}

#[test]
fn a_build_that_ran_out_of_time_runs_once_more() {
    let (runs, result) = build_with("once", "hang ok");
    assert!(result.is_ok(), "the second run built it: {result:?}");
    assert_eq!(runs, 2);
}

#[test]
fn a_build_that_runs_out_of_time_twice_fails_with_its_report() {
    let (runs, result) = build_with("twice", "hang hang ok");
    assert_eq!(runs, 2, "no third run");
    let report = result.expect_err("two runs out of time fail the build");
    assert!(report.contains("took longer than"), "the clock limit's report: {report}");
    assert!(report.contains("it ran out of time on each of 2 tries"), "{report}");
}

#[test]
fn a_build_that_failed_another_way_runs_once() {
    let (runs, result) = build_with("fail", "fail ok");
    assert_eq!(runs, 1, "a failure that is not for time runs once");
    let report = result.expect_err("the build fails");
    assert!(!report.contains("ran out of time on each"), "{report}");
}

/// The compiler's bytes key the build, not its path: the same compiler
/// finds it; other bytes at the same path, as when a compiler is replaced
/// in place, build again; and the same bytes at another path find that
/// build. The compilers are files outside the hashed sources, and the
/// build never runs them. A source may be a file.
#[test]
fn the_compilers_bytes_key_the_build() {
    let directory = fresh("key");
    let program_name = format!("key-{}", directory.file_name().unwrap().to_string_lossy());
    let command = |building: &Path| {
        let mut command = Command::new("/bin/sh");
        command.env("BUILDING", building).env("NAME", &program_name);
        command.arg("-c").arg(r#"printf 'built\n' > "$BUILDING/$NAME""#);
        command
    };
    let key_input = directory.to_string_lossy().to_string();
    let inputs = [key_input.as_str()];
    let build = |compiler: &Path| {
        let program = shared_build::Program {
            name: &program_name,
            compiler: compiler.to_str().unwrap(),
            sources: &["Cargo.toml"],
            inputs: &inputs,
            limit: LIMIT,
            command: &command,
        };
        shared_build::build_unkept(&program)
    };
    let compiler = directory.join("compiler");
    std::fs::write(&compiler, "one").unwrap();
    let (first, built_first) = build(&compiler);
    let (second, built_second) = build(&compiler);
    assert!(built_first, "the first asks builds it");
    assert!(!built_second, "the same compiler finds the build");
    assert_eq!(first, second);
    std::fs::write(&compiler, "two").unwrap();
    let (replaced, built_replaced) = build(&compiler);
    assert!(built_replaced && replaced != first, "other bytes at the same path build again");
    let copy = directory.join("copy");
    std::fs::write(&copy, "two").unwrap();
    let (copied, built_copied) = build(&copy);
    assert!(!built_copied, "the same bytes at another path find the build");
    assert_eq!(copied, replaced);
    std::fs::remove_dir_all(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&program_name)).ok();
    std::fs::remove_dir_all(&directory).ok();
}

/// The key changes with each thing it hashes: the compiler's bytes (at
/// the same path), the build's arguments, a source that is a file, a file
/// in a source folder, and a file added to or renamed in one; with all of
/// them the same, it is the same, and the compiler's path is not one of
/// them.
#[test]
fn each_input_changes_the_key() {
    let root = fresh("inputs");
    std::fs::create_dir_all(root.join("compiler/lsc2")).unwrap();
    std::fs::write(root.join("compiler/lsc2/main.lsc"), "a").unwrap();
    std::fs::write(root.join("Cargo.toml"), "a").unwrap();
    let command = |_: &Path| -> Command { unreachable!("a key runs no build") };
    let key = |compiler: &str, inputs: &[&str]| {
        let program = shared_build::Program {
            name: "inputs",
            compiler,
            sources: &["compiler", "Cargo.toml"],
            inputs,
            limit: LIMIT,
            command: &command,
        };
        shared_build::key_under(&root, &program)
    };
    // The compilers are files outside the sources, so only their bytes
    // and paths differ.
    let compilers = fresh("inputs-compilers");
    let compiler_path = compilers.join("compiler");
    let compiler = compiler_path.to_str().unwrap();
    std::fs::write(compilers.join("same"), "one").unwrap();
    std::fs::write(&compiler_path, "one").unwrap();
    let first = key(compiler, &["build"]);
    assert_eq!(key(compiler, &["build"]), first, "the same inputs give the same key");
    let same = compilers.join("same");
    assert_eq!(key(same.to_str().unwrap(), &["build"]), first, "the same bytes at another path keep the key");
    let mut seen = vec![first];
    let mut differs = |what: &str, now: u64| {
        assert!(!seen.contains(&now), "{what} changes the key");
        seen.push(now);
    };
    std::fs::write(&compiler_path, "two").unwrap();
    differs("other compiler bytes at the same path", key(compiler, &["build"]));
    differs("other arguments", key(compiler, &["build", "--release"]));
    std::fs::write(root.join("Cargo.toml"), "b").unwrap();
    differs("a source that is a file", key(compiler, &["build"]));
    std::fs::write(root.join("compiler/lsc2/main.lsc"), "b").unwrap();
    differs("a file in a source folder", key(compiler, &["build"]));
    std::fs::write(root.join("compiler/lsc2/new.lsc"), "").unwrap();
    differs("a file added to a source folder", key(compiler, &["build"]));
    std::fs::rename(root.join("compiler/lsc2/new.lsc"), root.join("compiler/lsc2/renamed.lsc")).unwrap();
    differs("a file renamed in a source folder", key(compiler, &["build"]));
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&compilers).ok();
}

/// A stand-in for a release lsc2's bytes: the sha256 of its home bound
/// into its code (`lsc-home-digest`), each of `codes` after
/// `lsc-code-digest `, where `lsc2 build --home` writes its code's own
/// digest, and the head of the home it carries, naming `commit`
/// (compiler/lsc2/home_file.lsc, `bindHome`).
fn release_bytes(commit: &str, bound: &str, codes: &[&str]) -> Vec<u8> {
    let mut text = format!("\x7fELF code lsc-home-digest {bound}\0");
    for code in codes {
        text.push_str(&format!("lsc-code-digest {code}\0"));
    }
    text.push_str(&format!("region lsc-home 1\n{commit}\n2 80\n"));
    text.into_bytes()
}

/// `release_bytes` with each of `sems` after `lsc-sem-digest  `, where `lsc2
/// build --home` writes the semantic digest (two spaces after the word).
fn release_bytes_sem(commit: &str, bound: &str, codes: &[&str], sems: &[&str]) -> Vec<u8> {
    let mut bytes = release_bytes(commit, bound, codes);
    for sem in sems {
        bytes.extend(format!("lsc-sem-digest  {sem}\0").into_bytes());
    }
    bytes
}

/// The key of a build of one fixed source by the compiler `bytes`, which a
/// file of its own in `compilers` holds.
fn key_of_compiler(compilers: &Path, root: &Path, bytes: &[u8]) -> u64 {
    key_of(compilers, root, bytes, false)
}

/// `key_of_compiler` for a seed, which `key_text` names by its semantic
/// digest (`shared_build::key_by_semantic_digest`).
fn key_of_seed(compilers: &Path, root: &Path, bytes: &[u8]) -> u64 {
    key_of(compilers, root, bytes, true)
}

fn key_of(compilers: &Path, root: &Path, bytes: &[u8], seed: bool) -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let compiler = compilers.join(format!("compiler-{nanos}"));
    std::fs::write(&compiler, bytes).unwrap();
    if seed {
        shared_build::key_by_semantic_digest(compiler.to_str().unwrap());
    }
    let command = |_: &Path| -> Command { unreachable!("a key runs no build") };
    let program = shared_build::Program {
        name: "digest",
        compiler: compiler.to_str().unwrap(),
        sources: &["compiler"],
        inputs: &["build"],
        limit: LIMIT,
        command: &command,
    };
    let key = shared_build::key_under(root, &program);
    std::fs::remove_file(&compiler).ok();
    key
}

/// A release lsc2 keys the build by its code digest, which leaves its
/// commit out, as lsc2's own build cache keys it (compiler/lsc2/
/// build_cache.lsc, `ownIdentity`). So the release bot's move of
/// the bootstrap pin to the next release of the same code,
/// which changes only the seed's commit, no longer builds lsc2 again on
/// each of our CI hosts: on Nov 21 2026 that cost 17 of 20 main runs about
/// 55 s each. Another code digest builds again. The digest is read as
/// our CI fleet reads it: the 64 lowercase hex digits after the mark, once or
/// repeated, past the zeros of a build with no home. A compiler with none,
/// only the zeros, too few digits, capitals or two that differ keys by
/// its bytes, as before.
#[test]
fn a_release_compilers_code_digest_keys_the_build_not_its_commit() {
    let root = fresh("digest");
    std::fs::create_dir_all(root.join("compiler")).unwrap();
    std::fs::write(root.join("compiler/main.lsc"), "a").unwrap();
    let compilers = fresh("digest-compilers");
    let key = |bytes: &[u8]| key_of_compiler(&compilers, &root, bytes);
    let digits = |digit: &str, width: usize| digit.repeat(width);
    let (a, b) = (digits("a", 40), digits("b", 40));
    let (a, b) = (a.as_str(), b.as_str());
    let (bound_a, bound_b) = (digits("1", 64), digits("2", 64));
    let (bound_a, bound_b) = (bound_a.as_str(), bound_b.as_str());
    let (code, other, zeros) = (digits("c", 64), digits("d", 64), digits("0", 64));
    let (code, other, zeros) = (code.as_str(), other.as_str(), zeros.as_str());
    let (short, capitals) = (digits("c", 63), digits("C", 64));
    let (short, capitals) = (short.as_str(), capitals.as_str());
    let release = key(&release_bytes(a, bound_a, &[code]));
    assert_eq!(
        key(&release_bytes(b, bound_b, &[code])),
        release,
        "the same code, stamped with another commit, keeps the key"
    );
    assert_ne!(key(&release_bytes(a, bound_a, &[other])), release, "other code builds again");
    assert_eq!(
        key(&release_bytes(b, bound_b, &[zeros, code, code])),
        key(&release_bytes(a, bound_a, &[code, zeros])),
        "the digest, once or repeated, past the zeros, keys it"
    );
    let by_bytes: [(&str, &[&str]); 5] = [
        ("no digest", &[]),
        ("only the zeros", &[zeros]),
        ("too few digits", &[short]),
        ("capitals", &[capitals]),
        ("two that differ", &[code, other]),
    ];
    for (what, codes) in by_bytes {
        let first = key(&release_bytes(a, bound_a, codes));
        assert_eq!(key(&release_bytes(a, bound_a, codes)), first, "{what}: the same bytes keep the key");
        assert_ne!(key(&release_bytes(b, bound_b, codes)), first, "{what}: its bytes key it");
    }
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&compilers).ok();
}

/// The `width` lowercase hex digits after the one place `bytes` holds
/// `mark` followed by such digits (and, when `newline`, a line break),
/// skipping the zeros of a build with no home: where they start. Panics
/// where there is no such place or more than one, naming `mark`.
fn stamp_place(bytes: &[u8], mark: &[u8], width: usize, newline: bool) -> usize {
    let hex = |digits: &[u8]| digits.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b));
    let places: Vec<usize> = bytes
        .windows(mark.len())
        .enumerate()
        .filter(|(_, window)| *window == mark)
        .map(|(at, _)| at + mark.len())
        .filter(|&start| {
            let digits = bytes.get(start..start + width).unwrap_or_default();
            digits.len() == width
                && hex(digits)
                && digits.iter().any(|&b| b != b'0')
                && (!newline || bytes.get(start + width) == Some(&b'\n'))
        })
        .collect();
    assert_eq!(places.len(), 1, "{:?} with its digits, once: {places:?}", String::from_utf8_lossy(mark));
    places[0]
}

/// The seed our CI pins (`LSC_TEST_SEED`: the bootstrap pin's
/// release), stamped with another commit as the next release of the same
/// code is (its home's commit line and the sha256 of its home bound into
/// its code, the two places our CI's restamp
/// rewrites), keeps the key, so the real seed is read as the stand-ins
/// above are. Without `LSC_TEST_SEED`, as on a laptop, there is no release
/// to restamp: the test says so and passes.
#[test]
fn the_pinned_seed_stamped_with_another_commit_keeps_the_key() {
    let Some(seed) = std::env::var_os("LSC_TEST_SEED").filter(|seed| !seed.is_empty()) else {
        eprintln!("LSC_TEST_SEED is not set: there is no pinned release to restamp");
        return;
    };
    let root = fresh("seed");
    std::fs::create_dir_all(root.join("compiler")).unwrap();
    std::fs::write(root.join("compiler/main.lsc"), "a").unwrap();
    let compilers = fresh("seed-compilers");
    let mut bytes = std::fs::read(&seed).unwrap();
    let pinned = key_of_compiler(&compilers, &root, &bytes);
    // Each digit turned to another, so both places name something else.
    let other = |digit: u8| if digit == b'f' { b'e' } else { b'f' };
    let commit_at = stamp_place(&bytes, b"lsc-home 1\n", 40, true);
    let bound_at = stamp_place(&bytes, b"lsc-home-digest ", 64, false);
    for at in (commit_at..commit_at + 40).chain(bound_at..bound_at + 64) {
        bytes[at] = other(bytes[at]);
    }
    assert_eq!(
        key_of_compiler(&compilers, &root, &bytes),
        pinned,
        "the pinned seed, stamped with another commit, keeps the key"
    );
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&compilers).ok();
}

/// The key of one fixed tree, as our CI's ahead build computes it for the
/// tests' lsc2 before any test has run: the text, and its sha256's first 16 hex
/// digits, the same vector as our CI's own test.
/// A change to either side that the other lacks fails one of them, rather
/// than leaving our CI to fill a file no test names, which costs main's
/// first run of each key its builder's lsc2 build again (about 50 to 90 s).
/// The paths are in the order of their bytes, so `a-b/` comes before `a/`
/// (Rust's `Path` order puts it after).
#[test]
fn the_key_is_the_sha256_of_the_text_lsc_ci_writes() {
    let root = fresh("vector");
    std::fs::create_dir_all(root.join("compiler/a")).unwrap();
    std::fs::create_dir_all(root.join("compiler/a-b")).unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(root.join("compiler/a/x.lsc"), "x\n").unwrap();
    std::fs::write(root.join("compiler/a-b/y.lsc"), "y\n").unwrap();
    std::fs::write(root.join("lib/z"), "").unwrap();
    let compilers = fresh("vector-compilers");
    let compiler_path = compilers.join("lsc");
    let code = "c0".repeat(32);
    let bytes = release_bytes(&"5e".repeat(20), &"b0".repeat(32), &[code.as_str(), code.as_str()]);
    std::fs::write(&compiler_path, bytes).unwrap();
    let command = |_: &Path| -> Command { unreachable!("a key runs no build") };
    let program = shared_build::Program {
        name: "lsc2",
        compiler: compiler_path.to_str().unwrap(),
        sources: &["compiler", "lib"],
        inputs: &["build", "compiler/lsc2", "--stack", "1_gib"],
        limit: LIMIT,
        command: &command,
    };
    let want = "lsc shared build key 2\n\
        compiler code-digest c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0\n\
        file 3bb2abb69ebb27fbfe63c7639624c6ec5e331b841a5bc8c3ebc10b9285e90877 compiler/a-b/y.lsc\n\
        file 73cb3858a687a8494ca3323053016282f3dad39d42cf62ca4e79dda2aac7d9ac compiler/a/x.lsc\n\
        file e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 lib/z\n\
        input 5 build\n\
        input 13 compiler/lsc2\n\
        input 7 --stack\n\
        input 5 1_gib\n";
    assert_eq!(shared_build::key_text(&root, &program), want);
    assert_eq!(format!("{:016x}", shared_build::key_under(&root, &program)), "7073655f745c75ea");
    // A compiler with no code digest: the sha256 of its bytes.
    std::fs::write(&compiler_path, "abc").unwrap();
    let text = shared_build::key_text(&root, &program);
    assert_eq!(
        text.lines().nth(1),
        Some("compiler sha256 ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&compilers).ok();
}

/// A seed that carries a semantic digest keys the build by it
/// before its code digest (tests/support/shared_build.rs, `sem_digest`,
/// `key_by_semantic_digest`); a compiler this tree built, which is no
/// seed, keeps its code digest (`a_compiler_built_from_this_tree_keeps_its_code_digest`):
/// two seeds whose code digests differ and whose semantic digests are the
/// same, as releases that differ by a comment of lsc's own sources are,
/// key the same, so the stage build is not made again at a pin move; one
/// with another semantic digest keys apart; and a seed with none, zeros, or
/// two that differ keys by its code digest, as before.
#[test]
fn a_seeds_semantic_digest_keys_the_build_before_its_code_digest() {
    let root = fresh("sem-seed");
    std::fs::create_dir_all(root.join("compiler")).unwrap();
    std::fs::write(root.join("compiler/main.lsc"), "a").unwrap();
    let compilers = fresh("sem-seed-compilers");
    let key = |bytes: &[u8]| key_of_seed(&compilers, &root, bytes);
    let (a, b) = ("a".repeat(40), "b".repeat(40));
    let (bound_a, bound_b) = ("1".repeat(64), "2".repeat(64));
    let (code, other, zeros) = ("c".repeat(64), "d".repeat(64), "0".repeat(64));
    let (sem, sem_other) = ("e".repeat(64), "f".repeat(64));
    let (a, b) = (a.as_str(), b.as_str());
    let (bound_a, bound_b) = (bound_a.as_str(), bound_b.as_str());
    let (code, other, zeros) = (code.as_str(), other.as_str(), zeros.as_str());
    let (sem, sem_other) = (sem.as_str(), sem_other.as_str());
    let release = key(&release_bytes_sem(a, bound_a, &[code], &[sem]));
    // The key text our CI's ahead build writes for the same seed
    // (a CI test holds the same vector), with a semantic
    // digest of `a1` bytes and the tree of `the_key_is_the_sha256_of_the_text_lsc_ci_writes`.
    {
        let vector = fresh("sem-seed-vector");
        std::fs::create_dir_all(vector.join("compiler/a")).unwrap();
        std::fs::create_dir_all(vector.join("compiler/a-b")).unwrap();
        std::fs::create_dir_all(vector.join("lib")).unwrap();
        std::fs::write(vector.join("compiler/a/x.lsc"), "x\n").unwrap();
        std::fs::write(vector.join("compiler/a-b/y.lsc"), "y\n").unwrap();
        std::fs::write(vector.join("lib/z"), "").unwrap();
        let path = compilers.join("lsc-vector");
        let sem_a1 = "a1".repeat(32);
        std::fs::write(&path, release_bytes_sem(a, bound_a, &[code], &[sem_a1.as_str()])).unwrap();
        shared_build::key_by_semantic_digest(path.to_str().unwrap());
        let command = |_: &Path| -> Command { unreachable!("a key runs no build") };
        let program = shared_build::Program {
            name: "lsc2",
            compiler: path.to_str().unwrap(),
            sources: &["compiler", "lib"],
            inputs: &["build", "compiler/lsc2", "--stack", "1_gib"],
            limit: LIMIT,
            command: &command,
        };
        assert_eq!(
            shared_build::key_text(&vector, &program).lines().nth(1),
            Some(format!("compiler sem-digest {sem_a1}").as_str())
        );
        assert_eq!(format!("{:016x}", shared_build::key_under(&vector, &program)), "933b8ed4eda1b0c4");
        std::fs::remove_dir_all(&vector).ok();
    }
    assert_eq!(
        key(&release_bytes_sem(b, bound_b, &[other], &[sem])),
        release,
        "another code digest with the same semantic digest keeps the key"
    );
    assert_ne!(
        key(&release_bytes_sem(a, bound_a, &[code], &[sem_other])),
        release,
        "another semantic digest keys apart"
    );
    assert_eq!(
        key(&release_bytes_sem(a, bound_a, &[code], &[zeros, sem, sem])),
        release,
        "the digest, once or repeated, past the zeros, keys it"
    );
    // No usable semantic digest: the code digest keys it, as for a seed
    // from before it.
    let by_code = key(&release_bytes(a, bound_a, &[code]));
    for (what, sems) in [("zeros", vec![zeros]), ("two that differ", vec![sem, sem_other])] {
        assert_eq!(
            key(&release_bytes_sem(b, bound_b, &[code], &sems)),
            by_code,
            "{what}: the code digest keys it, whatever the commit"
        );
        assert_ne!(
            key(&release_bytes_sem(b, bound_b, &[other], &sems)),
            by_code,
            "{what}: another code digest keys apart"
        );
    }
    assert_ne!(release, by_code, "a semantic digest keys apart from the code digest alone");
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&compilers).ok();
}

/// A compiler this tree built, stage 2 and the `lsc` under test, is no seed:
/// it keys the builds it makes by its code digest, the digest of its image,
/// though it carries a semantic digest. A fault in the code generation of
/// the lsc2 this tree's sources make shows in its bytes and not in its
/// tokens, so two images of the same tokens must not share a build.
#[test]
fn a_compiler_built_from_this_tree_keeps_its_code_digest() {
    let root = fresh("sem-built");
    std::fs::create_dir_all(root.join("compiler")).unwrap();
    std::fs::write(root.join("compiler/main.lsc"), "a").unwrap();
    let compilers = fresh("sem-built-compilers");
    let key = |bytes: &[u8]| key_of_compiler(&compilers, &root, bytes);
    let (a, bound) = ("a".repeat(40), "1".repeat(64));
    let (code, other, sem) = ("c".repeat(64), "d".repeat(64), "e".repeat(64));
    let (a, bound) = (a.as_str(), bound.as_str());
    let (code, other, sem) = (code.as_str(), other.as_str(), sem.as_str());
    let built = key(&release_bytes_sem(a, bound, &[code], &[sem]));
    assert_ne!(
        key(&release_bytes_sem(a, bound, &[other], &[sem])),
        built,
        "another image of the same tokens keys apart"
    );
    assert_eq!(
        key(&release_bytes_sem(a, bound, &[code], &[])),
        built,
        "the code digest keys it, whether or not it carries a semantic digest"
    );
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&compilers).ok();
}

/// tests/support/sha256.rs, which keys every shared build: FIPS 180-4's
/// vectors. Here, in one binary, not in that file: every binary that loads
/// tests/support/shared_build.rs loads it.
mod sha256_vectors {
    use super::shared_build::sha256::{Sha256, digest, hex};

    #[test]
    fn known_vectors() {
        assert_eq!(hex(&digest(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&digest(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            hex(&digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn padding_boundaries() {
        // Lengths around the 56-byte padding limit take the two-block path.
        for n in [55usize, 56, 57, 63, 64, 65] {
            let data = vec![b'x'; n];
            let mut h = Sha256::new();
            for byte in &data {
                h.update(std::slice::from_ref(byte));
            }
            assert_eq!(h.finish(), digest(&data), "length {n}");
        }
        assert_eq!(
            hex(&digest(&[b'a'; 64])),
            "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"
        );
    }
}
