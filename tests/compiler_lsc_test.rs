//! `lsc test` (compiler/lsc/tester.lsc): the environment a test gets;
//! the builds share the run cache with `lsc run --dev`; the deadline
//! kills a test's process group; a SIGTERM to lsc stops every test and
//! ends lsc by the same signal; a process outside the test's group that
//! holds its output open is noted and left alone; `--jobs`'s default
//! follows a cgroup's CPU quota; the build caches' modes are read before
//! any test's hit; each test runs with lsc test's CPU workers, at most 32;
//! a passing test's build is its one compiler child, for a native and a
//! node test alike, a failed build runs the check, whose error fails the
//! test, a build child that cannot start fails its test with the start
//! error, and a stop signal during the build stops it and starts no
//! check. Its comparisons with the
//! Rust `lsc test`, the cases and fixtures under tests/compiler_lsc_test
//! among them, went with the Rust lsc's sources.
//!
//! On x86_64 Linux only: lsc builds no program that starts a process on
//! macOS yet, lsc among them.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "support/lsc.rs"]
mod shared_lsc;

#[path = "support/cgroup_probe.rs"]
mod cgroup_probe;
#[path = "support/ci.rs"]
mod ci;
#[path = "support/cpus.rs"]
mod cpus;
#[path = "support/owned.rs"]
mod owned;

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use owned::{Owned, padded, signal_pid};
use shared_lsc::cpu_limit::{self, CheckedStatus};

/// The CPU time one `lsc test` may take, its builds and tests included: a
/// miss of lsc builds each test in one child, about 2 s, and checks it in
/// a second only where the build fails, and a tree has up to five tests.
const LIMIT: Duration = Duration::from_secs(600);

/// A fresh directory for one test's files.
fn scratch(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc-test")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// This test process's own copy of the shared lsc: the run cache keys
/// lsc by its identity, modification time included, and each test
/// process that asks for the shared file touches it, as
/// tests/compiler_lsc_run.rs says. In the home made for this checkout, so
/// the copy reads this checkout's files wherever the target directory is.
fn own_lsc() -> &'static Path {
    static OWN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let copy = shared_lsc::homed_scratch("compiler-lsc-test-lsc").join("lsc-copy");
        std::fs::copy(shared_lsc::lsc(), &copy).unwrap();
        copy
    })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `text` with each time left out: `340 ms` and `4.2 s` become `T`.
fn timeless(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let starts = chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphanumeric());
        if starts {
            let mut end = i;
            while end < chars.len() && chars[end].is_ascii_digit() {
                end += 1;
            }
            let rest: String = chars[end..chars.len().min(end + 4)].iter().collect();
            if rest.starts_with(" ms") {
                out.push('T');
                i = end + 3;
                continue;
            }
            if rest.len() >= 4
                && rest.starts_with('.')
                && rest[1..2].chars().all(|c| c.is_ascii_digit())
                && rest[2..].starts_with(" s")
            {
                out.push('T');
                i = end + 4;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// What a run printed and how it ended, with the times left out.
fn shown(output: &Output) -> String {
    format!(
        "status {:?} signal {:?}\n--- stdout\n{}--- stderr\n{}",
        output.status.code(),
        output.status.signal(),
        timeless(&text(&output.stdout)),
        timeless(&text(&output.stderr))
    )
}

/// The environment lsc runs in: `home` as the cache home, the
/// diagnostics log and the node-gap warnings off (lsc prints no node-gap
/// warnings yet), and none of the cache's other settings. lsc warns of
/// `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS`, which a developer's shell
/// may set for the Rust lsc, and refuses `LSC_UNIT_CACHE`. Nor the
/// discovery facts' switches (`LSC_TEST_FACTS`, `LSC_TEST_FACTS_READ`:
/// compiler/lsc/discovery_facts.lsc), nor `LSC_TEST_CONTAIN`, the test
/// containment's kill switch (compiler/lsc/tester.lsc, `testContainOff`),
/// which a CI part's environment may set, nor `LSC_TEST_FILES`, the kill
/// switch of a folder's test files at once (`testFilesSwitchOn`); a test
/// that wants one passes it.
/// Nor lsc test's reserved-jobs variables, `LSC_JOBS`, `LSC_RESERVED_JOBS` and `PICK_JOBS`:
/// the host picker on a busy host and the PR runner export LSC_JOBS (docs/reference.md,
/// `lsc test`, item 4), which `testJobsReserved` takes before the default
/// half, so a test here would size its jobs from the host's reservation
/// and not from its own words; a test that wants a reservation passes it.
fn environment(command: &mut Command, home: &Path) {
    command
        .env("XDG_CACHE_HOME", home)
        .env("LSC_NODE_GAPS", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_CLANG_JOBS")
        .env_remove("LSC_CLANG_WAIT_SECS")
        .env_remove("LSC_UNIT_CACHE")
        .env_remove("LSC_RUN_CACHE")
        .env_remove("LSC_RUN_CACHE_LOG")
        .env_remove("LSC_RUN_CACHE_READ")
        .env_remove("LSC_RUN_CACHE_MAX_BYTES")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_CACHE_LOG")
        .env_remove("LSC_BUILD_CACHE_READ")
        .env_remove("LSC_BUILD_CACHE_MAX_BYTES")
        .env_remove("LSC_RUN_SCRIPT")
        .env_remove("LSC_REACHED_ONLY")
        .env_remove("LSC_TEST_FACTS")
        .env_remove("LSC_TEST_FACTS_READ")
        .env_remove("LSC_TEST_CONTAIN")
        .env_remove("LSC_TEST_FILES")
        .env_remove("LSC_TEST_TMPDIR")
        .env_remove("LSC_JOBS")
        .env_remove("LSC_RESERVED_JOBS")
        .env_remove("PICK_JOBS");
}

/// `compiler test <words>` in `dir`, with `home` as the cache home and
/// `extra` set.
fn test_in(compiler: &Path, dir: &Path, words: &[&str], home: &Path, extra: &[(&str, &str)]) -> Output {
    let mut command = Command::new(compiler);
    command.arg("test").args(words).current_dir(dir).stdin(Stdio::null());
    environment(&mut command, home);
    for (name, value) in extra {
        command.env(name, value);
    }
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("test {}: {error}", words.join(" ")))
}

const PASS: &str = "fn main():\n  print(\"hello from a passing test\")\n";

/// `lsc test` ignores `LSC_CLANG_JOBS` and `LSC_CLANG_WAIT_SECS`, set to
/// anything, as `lsc run` does (tests/compiler_lsc_run.rs,
/// `the_clang_variables_are_ignored_with_one_warning`): one warning line
/// on standard error, which names the variables set and comes before
/// anything else, and the tests run as without them, with the same status
/// and output. `LSC_UNIT_CACHE` is still refused, after the warning.
#[test]
fn the_clang_variables_are_ignored_with_one_warning() {
    let dir = scratch("clang-variables");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_pass.lsc"), PASS).unwrap();
    std::fs::write(tree.join("test_exit.lsc"), "fn main() -> int in 0..255:\n  print(\"exiting 3\")\n  3\n")
        .unwrap();
    let home = dir.join("cache");
    let words = ["--jobs", "1"];
    let jobs = "warning: LSC_CLANG_JOBS is ignored: lsc runs no clang; unset it\n";
    let wait = "warning: LSC_CLANG_WAIT_SECS is ignored: lsc runs no clang; unset it\n";
    let both = "warning: LSC_CLANG_JOBS and LSC_CLANG_WAIT_SECS are ignored: lsc runs no clang; unset them\n";
    // The first run builds both tests, so the second and each below build
    // none.
    test_in(own_lsc(), &tree, &words, &home, &[]);
    let plain = test_in(own_lsc(), &tree, &words, &home, &[]);
    assert_eq!(plain.status.code(), Some(1), "one test fails: {}", shown(&plain));
    for (set, warning) in [
        (&[("LSC_CLANG_JOBS", "8")][..], jobs),
        (&[("LSC_CLANG_WAIT_SECS", "60")][..], wait),
        (&[("LSC_CLANG_JOBS", "2"), ("LSC_CLANG_WAIT_SECS", "60")][..], both),
    ] {
        let output = test_in(own_lsc(), &tree, &words, &home, set);
        let expected = format!(
            "status {:?} signal {:?}\n--- stdout\n{}--- stderr\n{warning}{}",
            plain.status.code(),
            plain.status.signal(),
            timeless(&text(&plain.stdout)),
            timeless(&text(&plain.stderr))
        );
        assert_eq!(shown(&output), expected, "{set:?}");
    }
    let output =
        test_in(own_lsc(), &tree, &words, &home, &[("LSC_UNIT_CACHE", "off"), ("LSC_CLANG_JOBS", "8")]);
    assert_eq!(
        (output.status.code(), text(&output.stdout), text(&output.stderr)),
        (
            Some(1),
            String::new(),
            format!(
                "{jobs}error: LSC_UNIT_CACHE is gone: it set the Rust lsc's lsc/units/ cache of the runtime units' IR, which lsc no longer keeps (lsc keeps their ops with the build cache, in lsc/build/); unset it\n"
            )
        )
    );
}

/// A test gets lsc2's environment as lsc gave it: a `PWD` that names
/// another folder kept, `args.script()` naming the test, and what a shell
/// sets or reads as it starts (`IFS`, `PPID`, `SHELLOPTS`, `BASHOPTS`) as
/// lsc had it, so `SHELLOPTS=noexec` skips no test. What stays different:
/// `OPTIND` does not reach the
/// test, and no shell evaluates it, so a command in it does not run; a
/// name that is no shell name, `LSC.TEST`, does not reach it through dash
/// as `/bin/sh`; and the shell passes the rest in an order of its own, so
/// the test prints them sorted. Where `/bin/sh` is bash, which keeps
/// `LSC.TEST` and holds `PPID`, `SHELLOPTS` and `BASHOPTS` read-only, the
/// test sees none of those three.
#[test]
fn a_test_gets_the_environment_as_lsc_gives_it() {
    let dir = scratch("environment");
    // The program keeps `LSC_RUN_SCRIPT` out of its environment and gives
    // it as `args.script()`.
    let program = "fn main[args, env]():\n  script = args.script() ?: \"none\"\n  print(if script.endsWith(\"/test_env.lsc\"): \"script: the test\" else: script)\n  for entry in env.list().sorted():\n    for prefix in [\"LSC_\", \"PWD=\", \"IFS=\", \"OPTIND=\", \"PPID=\", \"SHELLOPTS=\", \"BASHOPTS=\", \"lsc_d=\"]:\n      if entry.startsWith(prefix): print(entry)\n  print(if (env.get(\"LSC.TEST\") catch null) is str: \"dotted: kept\" else: \"dotted: dropped\")\n";
    let ran = dir.join("optind-ran");
    let optind = format!("x[$(touch {})]", ran.display());
    let extra = [
        ("LSC.TEST", "dotted"),
        ("PWD", "/nowhere"),
        ("LSC_A", "first"),
        ("IFS", "custom"),
        ("OPTIND", optind.as_str()),
        ("PPID", "12345"),
        ("SHELLOPTS", "noexec"),
        ("BASHOPTS", "nullglob"),
        // A name the test shell's memory limit must not take over.
        ("lsc_d", "kept"),
    ];
    let dash = std::fs::canonicalize("/bin/sh").is_ok_and(|sh| sh.ends_with("dash"));
    let tree = dir.join("lsc");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_env.lsc"), program).unwrap();
    let output = test_in(own_lsc(), &tree, &["--verbose", "--jobs", "1"], &dir.join("lsc-cache"), &extra);
    let printed = shown(&output);
    assert!(!ran.exists(), "a shell ran the command in `OPTIND`");
    assert!(!printed.contains("\nOPTIND="), "`OPTIND` reached the test:\n{printed}");
    let dotted = if dash { "dotted: dropped" } else { "dotted: kept" };
    let mut lines =
        vec!["script: the test", "LSC_A=first", "PWD=/nowhere", "IFS=custom", "lsc_d=kept", dotted];
    if dash {
        lines.extend(["PPID=12345", "SHELLOPTS=noexec", "BASHOPTS=nullglob"]);
    }
    for line in lines {
        assert!(printed.contains(&format!("\n{line}\n")), "{line}:\n{printed}");
    }
}

/// Each test run gets a fresh TMPDIR of its own, under lsc's, that goes
/// when the run ends (tester.lsc, `testRunOnce`): a failing test that
/// leaves the folder `fs.makeTempDir` made leaves nothing in lsc's
/// TMPDIR. Under `LSC_TEST_TMPDIR=inherit`, the kill switch, the test
/// makes its folder in lsc's TMPDIR, where it stays.
#[test]
fn a_test_run_gets_its_own_tmpdir_that_goes_after() {
    let dir = scratch("own-tmpdir");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    let program = "fn main[env, fs]() -> int in 0..255:\n  made <= fs.makeTempDir(\"leak-\")\n  if made is IoError: return 2\n  print(\"made \" + made)\n  print(\"tmpdir \" + env.tempDir())\n  1\n";
    std::fs::write(tree.join("test_leak.lsc"), program).unwrap();
    let home = dir.join("cache");
    let leaks = |outer: &Path| -> Vec<String> {
        std::fs::read_dir(outer)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("leak-"))
            .collect()
    };
    let made_in = |output: &Output| -> PathBuf {
        let printed = text(&output.stdout);
        let line = printed
            .lines()
            .find_map(|line| line.strip_prefix("made "))
            .unwrap_or_else(|| panic!("no `made` line:\n{}", shown(output)));
        PathBuf::from(line)
    };
    for (mode, kept) in [("own", false), ("inherit", true)] {
        let outer = dir.join(format!("outer-{mode}"));
        std::fs::create_dir_all(&outer).unwrap();
        let outer_text = outer.to_string_lossy().into_owned();
        let mut extra = vec![("TMPDIR", outer_text.as_str())];
        if mode == "inherit" {
            extra.push(("LSC_TEST_TMPDIR", "inherit"));
        }
        let output = test_in(own_lsc(), &tree, &["--jobs", "1"], &home, &extra);
        assert_eq!(output.status.code(), Some(1), "{mode}: the test fails: {}", shown(&output));
        let made = made_in(&output);
        assert!(made.starts_with(&outer), "{mode}: made under lsc's TMPDIR: {}", made.display());
        assert_eq!(made.parent() == Some(outer.as_path()), kept, "{mode}: {}", made.display());
        assert_eq!(made.exists(), kept, "{mode}: {}", made.display());
        assert_eq!(leaks(&outer).len(), usize::from(kept), "{mode}: {:?}", leaks(&outer));
    }
}

/// Each program test is a dev build under `lsc run --dev`'s key: a second
/// `lsc test` builds nothing, `lsc run --dev` of one hits the entry
/// `lsc test` made, and `lsc test` of a program `lsc run --dev` built
/// first builds nothing. With the cache off, each test still builds and
/// runs.
#[test]
fn builds_share_the_run_cache_with_lsc_run_dev() {
    let dir = scratch("cache");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_pass.lsc"), PASS).unwrap();
    std::fs::write(tree.join("test_exit.lsc"), "fn main() -> int in 0..255:\n  print(\"exiting 3\")\n  3\n")
        .unwrap();
    let home = dir.join("cache");
    let built =
        |out: &str| out.lines().filter(|l| !l.starts_with("---") && l.contains(", built in ")).count();
    let first = text(&test_in(own_lsc(), &tree, &[], &home, &[]).stdout);
    assert_eq!(built(&first), 2, "{first}");
    let second = text(&test_in(own_lsc(), &tree, &["--jobs", "1", "--timeout", "1h"], &home, &[]).stdout);
    assert!(!second.contains("built in"), "{second}");
    assert!(second.contains("PASS test_pass.lsc ("), "{second}");
    let mut command = Command::new(own_lsc());
    command.args(["run", "--dev", "test_pass.lsc"]).current_dir(&tree).stdin(Stdio::null());
    environment(&mut command, &home);
    command.env("LSC_RUN_CACHE_LOG", "1");
    let run = cpu_limit::run(&mut command, LIMIT).unwrap();
    assert_eq!(text(&run.stderr), "lsc run: cache hit\n");
    assert_eq!(text(&run.stdout), "hello from a passing test\n");
    assert!(run.status.success());
    // Run, then test: `lsc run --dev` of a new program makes the entry,
    // and `lsc test` of it builds nothing.
    std::fs::write(tree.join("test_later.lsc"), "fn main():\n  print(\"run first\")\n").unwrap();
    let mut command = Command::new(own_lsc());
    command.args(["run", "--dev", "test_later.lsc"]).current_dir(&tree).stdin(Stdio::null());
    environment(&mut command, &home);
    command.env("LSC_RUN_CACHE_LOG", "1");
    let run = cpu_limit::run(&mut command, LIMIT).unwrap();
    assert!(text(&run.stderr).contains("lsc run: cache miss\n"), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "run first\n");
    let tested = text(&test_in(own_lsc(), &tree, &["test_later.lsc"], &home, &[]).stdout);
    assert!(tested.contains("PASS test_later.lsc (") && !tested.contains("built in"), "{tested}");
    let off = test_in(own_lsc(), &tree, &["test_pass.lsc"], &home, &[("LSC_RUN_CACHE", "off")]);
    let stdout = text(&off.stdout);
    assert!(off.status.success(), "{stdout}{}", text(&off.stderr));
    assert!(stdout.contains("PASS test_pass.lsc (") && stdout.contains("built in"), "{stdout}");
}

/// The build caches' modes, `LSC_LOWER_CACHE`, `LSC_LINK_CACHE` and
/// `LSC_CHECK_CACHE`, are read before any test's hit, as `lsc run` reads them: one that is not a mode is
/// refused before any test runs, and `off` or `verify` builds each test
/// without the run cache, which it leaves as it was.
#[test]
fn a_cache_mode_is_read_before_any_hit() {
    let dir = scratch("modes");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_pass.lsc"), PASS).unwrap();
    let home = dir.join("cache");
    let first = test_in(own_lsc(), &tree, &[], &home, &[]);
    assert!(text(&first.stdout).contains("built in"), "{}", text(&first.stdout));
    let hit = text(&test_in(own_lsc(), &tree, &[], &home, &[]).stdout);
    assert!(hit.contains("PASS test_pass.lsc (") && !hit.contains("built in"), "{hit}");
    for name in ["LSC_LOWER_CACHE", "LSC_LINK_CACHE", "LSC_CHECK_CACHE", "LSC_SOURCES_CACHE"] {
        let refused = test_in(own_lsc(), &tree, &[], &home, &[(name, "verfy")]);
        let said = text(&refused.stderr);
        assert_eq!(refused.status.code(), Some(1), "{name}: {said}");
        assert!(said.contains(&format!("error: {name}=verfy is not a mode of lsc's ")), "{name}: {said}");
        assert!(!text(&refused.stdout).contains("PASS"), "{name}: {}", text(&refused.stdout));
        for mode in ["off", "verify"] {
            let output = test_in(own_lsc(), &tree, &[], &home, &[(name, mode), ("LSC_RUN_CACHE_LOG", "1")]);
            let stdout = text(&output.stdout);
            let said = text(&output.stderr);
            assert!(output.status.success(), "{name}={mode}: {stdout}{said}");
            assert!(
                stdout.contains("PASS test_pass.lsc (") && stdout.contains("built in"),
                "{name}={mode}: {stdout}"
            );
            assert!(said.contains(&format!("lsc test: cache off: {name}={mode}\n")), "{name}={mode}: {said}");
        }
    }
    let again = text(&test_in(own_lsc(), &tree, &[], &home, &[]).stdout);
    assert!(again.contains("PASS test_pass.lsc (") && !again.contains("built in"), "{again}");
}

/// The process id a test's helper wrote to `file` in `dir`, waiting for
/// the file as long as a loaded machine may take to start the helper.
fn pid_in(dir: &Path, file: &str) -> String {
    let path = dir.join(file);
    let start = Instant::now();
    while !path.exists() && start.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).trim().to_string()
}

/// Whether process `pid` is gone, waiting up to 30 s for it to be reaped.
fn gone(pid: &str) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn alive(pid: &str) -> bool {
    Command::new("/bin/kill").args(["-0", pid]).output().is_ok_and(|o| o.status.success())
}

/// A shell that writes its pid to `<name>.pid`, all at once, then becomes
/// a 600 s sleep: long past any build, so that only the runner can have
/// ended it.
fn helper(name: &str) -> String {
    format!("echo $$ > {name}.tmp; mv {name}.tmp {name}.pid; exec /bin/sleep 600")
}

/// `helper`, which prints `line` once its pid file is in place. A test
/// that reads a line its child printed first, and then ends, can be killed
/// with the child before the child writes the file (tests/lsc_test.rs:
/// in main CI at e48c4a0c on Nov 6, `leave.pid` never came).
fn helper_saying(name: &str, line: &str) -> String {
    format!("echo $$ > {name}.tmp; mv {name}.tmp {name}.pid; echo {line}; exec /bin/sleep 600")
}

/// A test past its limit fails, and lsc kills its whole process group,
/// the processes it started included; a test that ends with a process
/// still running loses that process too, and lsc says why.
#[test]
fn the_deadline_kills_the_test_and_everything_it_started() {
    let dir = scratch("deadline");
    let hang = format!(
        "fn main[proc, clock]() -> null | IoError:\n  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])\n  child = p!\n  print(\"waiting\")\n  await clock.sleepMs(600000)\n  now child.close()\n",
        helper("hang")
    );
    let leave = format!(
        "fn main[proc]() -> null | IoError:\n  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])\n  child = p!\n  line <= child.stdout.read(max: 64)\n  if line is IoError: return line\n  now child.close()\n",
        helper_saying("leave", "ready")
    );
    let tree = dir.join("lsc");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_hang.lsc"), &hang).unwrap();
    std::fs::write(tree.join("test_leave.lsc"), &leave).unwrap();
    let out = test_in(own_lsc(), &tree, &["--timeout", "5000ms", "--jobs", "1"], &dir.join("lsc-cache"), &[]);
    assert!(gone(&pid_in(&tree, "hang.pid")), "lsc: the hung test's child still runs");
    assert!(gone(&pid_in(&tree, "leave.pid")), "lsc: the child a passing test left still runs");
    let printed = shown(&out);
    assert!(
        printed.contains(
            "\nwaiting\n[lsc test: the test ran past its 5000ms limit, so lsc killed its process group;"
        ),
        "{printed}"
    );
}

/// `lsc test` runs each native test under a memory limit, its data size
/// (`--memory`, else a quarter of the machine's memory, at most 8 GiB), so
/// a test whose memory grows without end fails at the limit with the
/// heap's out-of-memory line and lsc test's note, within seconds, rather
/// than taking the host: on Nov 13 2026 one grew to 50.9 GiB on a build host in
/// under two minutes, inside its 15-minute limit. The `--timeout` here is
/// far longer than the test should take, so only the limit can end it in
/// time. Linux only, where `ulimit -d` holds every private mapping.
#[cfg(target_os = "linux")]
#[test]
fn a_test_whose_memory_grows_without_end_fails_at_its_limit() {
    let dir = scratch("memory-budget");
    let tree = dir.join("grow");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(
        tree.join("test_grow.lsc"),
        "fn main():\n  mut held: List<str> = []\n  let n = 0\n  while true:\n    now held.push(f'block ${n} of memory that the test never lets go of')\n    now n = n.add(1, saturate)\n",
    )
    .unwrap();
    let started = std::time::Instant::now();
    let out =
        test_in(own_lsc(), &tree, &["--memory", "256_mib", "--timeout", "10m"], &dir.join("lsc-cache"), &[]);
    let took = started.elapsed();
    let printed = shown(&out);
    assert!(!out.status.success(), "{printed}");
    assert!(printed.contains("lsc: out of memory: the operating system refused"), "{printed}");
    assert!(printed.contains("`lsc test --memory <size>` raises it"), "{printed}");
    assert!(!printed.contains("ran past its"), "the timeout, not the budget, ended it:\n{printed}");
    assert!(took < std::time::Duration::from_secs(240), "it took {took:?}:\n{printed}");
}

/// The limit is the soft one, and only where the one in force is higher:
/// a test under a caller's lower soft limit keeps it, and a test under
/// none gets lsc test's (here `--memory 6_gib`, 6,291,456 KiB). The test
/// prints the soft limit its own shell sees. The caller's limit is 3 GiB:
/// the test build of lsc reserves a 1 GiB stack, which the data limit
/// counts, so it can't start under much less.
#[cfg(target_os = "linux")]
#[test]
fn a_lower_limit_the_caller_set_stays() {
    let dir = scratch("memory-lower");
    let tree = dir.join("limits");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(
        tree.join("test_limit.lsc"),
        "fn main[proc]() -> null | IoError:\n  out <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo limit=$(ulimit -S -d)\"], timeout_ms: 30000)\n  got = out!\n  print(got.stdout.textLossy().trim())\n",
    )
    .unwrap();
    let home = dir.join("lsc-cache");
    let run = |prefix: &str| {
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                &format!("{prefix} exec \"$0\" test --verbose --memory 6_gib"),
                own_lsc().to_str().unwrap(),
            ])
            .current_dir(&tree)
            .stdin(Stdio::null());
        environment(&mut command, &home);
        shown(&cpu_limit::run(&mut command, LIMIT).unwrap())
    };
    let lower = run("ulimit -S -d 3145728;");
    assert!(lower.contains("limit=3145728"), "{lower}");
    let none = run("ulimit -S -d unlimited 2>/dev/null;");
    assert!(none.contains("limit=6291456"), "{none}");
}

/// A test that reads `LSC_CPU_WORKERS` three ways: as it sees it, as a
/// shell child with its whole environment sees it, and as the CPU worker
/// count a run of this program with its whole environment takes, from
/// that run's `LSC_CPU_WORKERS_LOG=1` line. It fails unless all three are
/// the value `WANT_WORKERS` gives, else the CPUs it may use, as
/// `env.cpuCount()` counts them for it and for `lsc test`, from 2 to 32.
const WORKERS: &str = "fn main[args, env, proc]() -> int in 0..255 | IoError:\n  if args.list().contains(\"--child\"): return 0\n  own = (env.get(\"LSC_CPU_WORKERS\") catch null) ?: \"none\"\n  shell <= proc.output(\"/bin/sh\", args: [\"-c\", \"echo \\${LSC_CPU_WORKERS:-none}\"], inherit: true, timeout_ms: 30000)\n  shell_out = shell!\n  child = shell_out.stdout.textLossy().trim()\n  again <= proc.output(\"/proc/self/exe\", args: [\"--child\"], inherit: true, env: [\"LSC_CPU_WORKERS_LOG=1\"], timeout_ms: 30000)\n  again_out = again!\n  logged = again_out.stderr.textLossy()\n  (_, rest) = logged.cut(\"cpu workers=\") ?: (\"\", \"\")\n  (digits, _) = rest.cut(\" \") ?: (rest, \"\")\n  started = int.parse(digits.trim()) catch 0\n  let cpus = env.cpuCount()\n  if cpus < 2: now cpus = 2\n  if cpus > 32: now cpus = 32\n  want = (env.get(\"WANT_WORKERS\") catch null) ?: cpus.text()\n  ok = own == want and child == want and started.text() == want\n  print(f'workers=${own} shell=${child} started=${started} want=${want}')\n  if ok: return 0\n  1\n";

/// `lsc test` in `tree` with `words`, its cache under `home`, with no
/// `LSC_CPU_WORKERS` of its own (the cargo runner gives this process one)
/// and `extra` set.
fn test_without_workers(tree: &Path, words: &[&str], home: &Path, extra: &[(&str, &str)]) -> Output {
    let mut command = Command::new(own_lsc());
    command.arg("test").args(words).current_dir(tree).stdin(Stdio::null());
    environment(&mut command, home);
    command.env_remove("LSC_CPU_WORKERS").env_remove("WANT_WORKERS");
    for (name, value) in extra {
        command.env(name, value);
    }
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("test {}: {error}", words.join(" ")))
}

/// Where its caller sets no `LSC_CPU_WORKERS`, `lsc test` runs each test
/// with it set to the CPUs `env.cpuCount()` counts, from 2 to 32
/// (compiler/lsc/tester.lsc, `testCpuWorkers`), however many tests run
/// at once; a child the test starts with its environment gets the same,
/// and its runtime takes that many workers; a caller's own value reaches
/// the test as it is. Two test files run one at a time and two at once. Without it, a
/// test's child `lsc build` on the 256-CPU PR build hosts started 256
/// workers and ran out of the test's 8 GiB data limit; there this
/// test's child starts one worker per CPU, and the test fails.
#[test]
fn each_test_runs_with_the_cpu_workers_capped_unless_the_caller_set_them() {
    let dir = scratch("cpu-workers");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_workers.lsc"), WORKERS).unwrap();
    std::fs::write(tree.join("test_workers_too.lsc"), WORKERS).unwrap();
    let home = dir.join("lsc-cache");
    for (words, extra) in [
        (&["--jobs", "1"][..], &[][..]),
        (&["--jobs", "2"][..], &[][..]),
        (&["--jobs", "2"][..], &[("LSC_CPU_WORKERS", "3"), ("WANT_WORKERS", "3")][..]),
        (&["--jobs", "1"][..], &[("LSC_CPU_WORKERS", "48"), ("WANT_WORKERS", "48")][..]),
    ] {
        let out = test_without_workers(&tree, words, &home, extra);
        assert!(out.status.success(), "test {} with {extra:?}:\n{}", words.join(" "), shown(&out));
        assert!(
            text(&out.stdout).contains("2 passed"),
            "test {} with {extra:?}:\n{}",
            words.join(" "),
            shown(&out)
        );
    }
}

/// SIGKILL to lsc, which no handler sees, still ends its running tests
/// within seconds: each test's shell leaves a watchdog in the test's
/// process group that kills the group once lsc is gone. Without it the
/// test, in a group of its own, ran on with no parent (a PR build host,
/// Nov 13 2026: a sleeping test outlived `timeout -s KILL` of `lsc test`).
#[test]
fn a_killed_lsc_leaves_no_test_running() {
    let dir = scratch("killed");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(
        tree.join("test_wait.lsc"),
        format!(
            "fn main[proc, clock]() -> null | IoError:\n  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])\n  child = p!\n  await clock.sleepMs(600000)\n  now child.close()\n",
            helper("wait")
        ),
    )
    .unwrap();
    let mut command = Command::new(own_lsc());
    command.arg("test").current_dir(&tree).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    environment(&mut command, &dir.join("cache"));
    let mut own_lsc = command.spawn().unwrap();
    let pid_file = tree.join("wait.pid");
    let start = Instant::now();
    while !pid_file.exists() {
        assert!(own_lsc.try_wait().unwrap().is_none(), "lsc ended before the test started");
        assert!(start.elapsed() < Duration::from_secs(600), "the test never started");
        std::thread::sleep(Duration::from_millis(50));
    }
    let pid = pid_in(&tree, "wait.pid");
    own_lsc.kill().unwrap();
    own_lsc.wait().unwrap();
    let killed = Instant::now();
    let left = !gone(&pid);
    if left {
        let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
    }
    assert!(!left, "the test's child still runs 30 s after lsc was killed");
    assert!(killed.elapsed() < Duration::from_secs(10), "it took {:?}", killed.elapsed());
}

/// The watchdog's sleep is /bin/sleep by its path: an executable named
/// `sleep` first on the inherited `PATH`, here in the tested folder, never
/// runs.
#[test]
fn the_watchdog_runs_no_sleep_from_the_path() {
    let dir = scratch("watchdog-path");
    let tree = dir.join("tree");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    let ran = dir.join("planted-sleep-ran");
    let planted = bin.join("sleep");
    std::fs::write(&planted, format!("#!/bin/sh\ntouch {}\nexec /bin/sleep \"$@\"\n", ran.display()))
        .unwrap();
    std::fs::set_permissions(&planted, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(tree.join("test_wait.lsc"), "fn main[clock]():\n  await clock.sleepMs(3000)\n").unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let out = test_in(own_lsc(), &tree, &[], &dir.join("lsc-cache"), &[("PATH", path.as_str())]);
    assert!(out.status.success(), "{}", shown(&out));
    assert!(!ran.exists(), "the planted sleep ran:\n{}", shown(&out));
}

/// SIGTERM to lsc2 reaches every running test's process group, and then
/// lsc2 ends by the same signal, as lsc does.
#[test]
fn a_stop_signal_reaches_the_running_tests_and_ends_lsc() {
    let dir = scratch("signal");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(
        tree.join("test_wait.lsc"),
        format!(
            "fn main[proc, clock]() -> null | IoError:\n  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"{}\"])\n  child = p!\n  await clock.sleepMs(600000)\n  now child.close()\n",
            helper("wait")
        ),
    )
    .unwrap();
    let mut command = Command::new(own_lsc());
    command.arg("test").current_dir(&tree).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    environment(&mut command, &dir.join("cache"));
    let mut own_lsc = command.spawn().unwrap();
    let pid_file = tree.join("wait.pid");
    let start = Instant::now();
    while !pid_file.exists() {
        if own_lsc.try_wait().unwrap().is_some() {
            let out = own_lsc.wait_with_output().unwrap();
            panic!("lsc ended first: {}{}", text(&out.stdout), text(&out.stderr));
        }
        assert!(start.elapsed() < Duration::from_secs(600), "the test never started");
        std::thread::sleep(Duration::from_millis(50));
    }
    let pid = pid_in(&tree, "wait.pid");
    let sent = Command::new("/bin/kill").args(["-TERM", &own_lsc.id().to_string()]).checked_status();
    assert!(sent.success());
    let stopped = Instant::now();
    let status = loop {
        if let Some(status) = own_lsc.try_wait().unwrap() {
            break status;
        }
        if stopped.elapsed() > Duration::from_secs(30) {
            let _ = own_lsc.kill();
            let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
            panic!("lsc still runs 30 s after SIGTERM");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let left = !gone(&pid);
    if left {
        let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
    }
    assert_eq!(status.signal(), Some(15), "{status:?}");
    assert!(!left, "the test's child still runs");
}

/// A process the test started in a group of its own. Where lsc can
/// contain the test (`cgroup_probe`), it ends with the test, and the
/// output closes with it. Elsewhere it outlives the
/// test, and when it holds the test's output open, lsc stops waiting for
/// the output 2 s after the test ends, and says so.
#[test]
fn output_held_open_by_a_process_outside_the_group_is_noted() {
    let contained = cgroup_probe::can_contain("output_held_open_by_a_process_outside_the_group_is_noted");
    let dir = scratch("drain");
    let source = "fn main[proc]() -> null | IoError:
  p <= proc.start(\"/bin/sh\", args: [\"-c\", \"exec 3>/proc/$PPID/fd/1; echo $$ > held.tmp; mv held.tmp held.pid; echo ready; exec /bin/sleep 600 >&3 3>&-\"], group: true)
  child = p!
  line <= child.stdout.read(max: 64)
  if line is IoError: return line
  print(\"started\")
  now child.close()
";
    let tree = dir.join("lsc");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_held.lsc"), source).unwrap();
    let out = test_in(own_lsc(), &tree, &["--verbose"], &dir.join("lsc-cache"), &[]);
    let pid = pid_in(&tree, "held.pid");
    // A contained test's tree is killed without a wait: give it time to go.
    let living = if contained { !gone(&pid) } else { alive(&pid) };
    let _ = Command::new("/bin/kill").args(["-KILL", &pid]).status();
    let printed = shown(&out);
    if contained {
        assert!(!living, "the process outside the test's group outlived the contained test");
        assert!(!printed.contains("[lsc test: the output was still open"), "{printed}");
        return;
    }
    assert!(living, "lsc killed a process outside the test's group");
    assert!(
        printed.contains("\nstarted\n[lsc test: the output was still open after the test ended: a process it started outside its process group holds it]\n"),
        "{printed}"
    );
}

/// A test program that says how many of its tree's tests run beside it:
/// it leaves a mark in `running/`, waits 2 s, writes how many marks are
/// there to `seen/<name>`, and takes its own away. One test at a time
/// writes 1 every time.
fn beside(name: &str) -> String {
    format!(
        "fn main[clock, fs]() -> null | IoError:
  mark = \"running/{name}\"
  made <= fs.writeText(mark, \"\")
  if made is IoError: return made
  await clock.sleepMs(2000)
  names <= fs.list(\"running\")
  if names is IoError: return names
  kept <= fs.writeText(\"seen/{name}\", names.length().text())
  if kept is IoError: return kept
  gone <= fs.remove(mark)
  if gone is IoError: return gone
  null
"
    )
}

/// How many CPUs this process may run on: the count of its
/// `Cpus_allowed_list` (`0-3,8-11`, tests/support/cpus.rs), which a
/// process started in a scope of its own keeps.
fn affinity() -> usize {
    cpus::count().expect("/proc/self/status has a Cpus_allowed_list")
}

/// A command that runs what its arguments name in a transient systemd
/// scope of its own, a cgroup with `CPUQuota=<quota>` as its `cpu.max`
/// (tests/friction_small.rs, `cpu_count_follows_the_cgroup_quota`).
fn in_scope(quota: &str) -> Command {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect", "-p", &format!("CPUQuota={quota}"), "--"]);
    command
}

/// With no `PICK_JOBS`, `--jobs`'s default is half the CPUs
/// `env.cpuCount()` counts, and at least 1, so a cgroup's CPU quota lowers
/// it, as it lowers each test's share of the check's jobs. It used to be
/// half of what `nproc` counts, which leaves the quota out: 24 tests at
/// once under a 2-CPU grant on a 48-CPU host. In a scope with
/// `CPUQuota=200%`, six tests run one at a time, and `--verbose` says
/// `--jobs 1` and why; at `CPUQuota=400%`, at most two at a time (on a
/// host of 4 CPUs or more); `--jobs 3` still sets the count under the
/// quota. With `PICK_JOBS=6`, a host reservation, under `CPUQuota=200%`,
/// the default is capped at the scope's 2 CPUs, and `--verbose` says so.
/// Linux only, and only where `systemd-run --user --scope` can start a
/// scope with the quota as its `cpu.max`; elsewhere it says why it
/// skipped.
#[test]
fn the_default_jobs_follow_the_cgroup_cpu_quota() {
    // The scope's own `cpu.max`, read from inside it (each scope is a new
    // cgroup), which exists only where the user manager has the `cpu`
    // controller and cgroup v2 is mounted.
    let read_max = "group=$(sed -n 's/^0:://p' /proc/self/cgroup); cat \"/sys/fs/cgroup$group/cpu.max\"";
    let probe = in_scope("200%").args(["/bin/sh", "-c", read_max]).stdin(Stdio::null()).output();
    let held = match probe {
        Ok(out) if out.status.success() => text(&out.stdout),
        Ok(out) => {
            eprintln!(
                "`systemd-run --user --scope` cannot start a scope with a readable cpu.max here; skipped: {}",
                text(&out.stderr).trim()
            );
            return;
        }
        Err(error) => {
            eprintln!("`systemd-run` does not start here; skipped: {error}");
            return;
        }
    };
    if !held.starts_with("200000 ") {
        eprintln!("a scope's cpu.max is {held:?}, not the quota: no `cpu` controller here; skipped");
        return;
    }
    let dir = scratch("quota-jobs");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    let names = ["a", "b", "c", "d", "e", "f"];
    for name in names {
        std::fs::write(tree.join(format!("test_{name}.lsc")), beside(name)).unwrap();
    }
    let home = dir.join("lsc-cache");
    let allowed = affinity();
    let half = |cpus: usize| (cpus / 2).max(1);
    let (two, four) = (2.min(allowed), 4.min(allowed));
    // The quota, a host reservation's jobs (`LSC_RESERVED_JOBS`, `PICK_JOBS`,
    // both or none; the new name wins), `lsc
    // test`'s words, what `--verbose` says of `--jobs`, and the most tests
    // at once. With none, the default is half the quota's CPUs; a
    // reservation above the quota's CPUs is capped at them (tester.lsc,
    // `testJobsReserved`).
    let cases = [
        (
            "200%",
            vec![],
            vec!["--verbose"],
            format!("--jobs {}, half the {two} CPUs this process may use (the default)", half(two)),
            half(two),
        ),
        (
            "400%",
            vec![],
            vec!["--verbose"],
            format!("--jobs {}, half the {four} CPUs this process may use (the default)", half(four)),
            half(four),
        ),
        ("200%", vec![], vec!["--verbose", "--jobs", "3"], "--jobs 3, as given".to_string(), 3),
        (
            "200%",
            vec![("PICK_JOBS", "6")],
            vec!["--verbose"],
            format!(
                "--jobs {two}, PICK_JOBS, the 6 jobs this run reserved, capped at the {two} CPUs this process may use (the default)"
            ),
            two,
        ),
        (
            "200%",
            vec![("LSC_RESERVED_JOBS", "6")],
            vec!["--verbose"],
            format!(
                "--jobs {two}, LSC_RESERVED_JOBS, the 6 jobs this run reserved, capped at the {two} CPUs this process may use (the default)"
            ),
            two,
        ),
        // Both set: the new name wins, and is the one named.
        (
            "400%",
            vec![("LSC_RESERVED_JOBS", "1"), ("PICK_JOBS", "6")],
            vec!["--verbose"],
            "--jobs 1, LSC_RESERVED_JOBS, the 1 jobs this run reserved (the default)".to_string(),
            1,
        ),
        (
            "400%",
            vec![("LSC_RESERVED_JOBS", "6"), ("PICK_JOBS", "1")],
            vec!["--verbose"],
            format!(
                "--jobs {four}, LSC_RESERVED_JOBS, the 6 jobs this run reserved, capped at the {four} CPUs this process may use (the default)"
            ),
            four,
        ),
    ];
    for (quota, reserved, words, said, jobs) in cases {
        for folder in ["running", "seen"] {
            let _ = std::fs::remove_dir_all(tree.join(folder));
            std::fs::create_dir_all(tree.join(folder)).unwrap();
        }
        let mut command = in_scope(quota);
        command.arg(own_lsc()).arg("test").args(&words).current_dir(&tree).stdin(Stdio::null());
        // `environment` removes both of lsc test's reserved-jobs variables,
        // so they come from the case alone: under `CPUQuota=200%` a host's
        // LSC_JOBS, capped at the quota's CPUs, ran two tests at once where
        // the default is one.
        environment(&mut command, &home);
        command.envs(reserved.iter().copied());
        let ran = format!("{} with {reserved:?}", words.join(" "));
        let out = cpu_limit::run(&mut command, LIMIT)
            .unwrap_or_else(|error| panic!("test {ran} under CPUQuota={quota}: {error}"));
        let printed = shown(&out);
        assert!(out.status.success(), "test {ran} under CPUQuota={quota}:\n{printed}");
        let most = names
            .iter()
            .map(|name| {
                let seen = std::fs::read_to_string(tree.join("seen").join(name)).unwrap_or_default();
                seen.trim()
                    .parse::<usize>()
                    .unwrap_or_else(|_| panic!("seen/{name} holds {seen:?}:\n{printed}"))
            })
            .max()
            .unwrap();
        assert!(
            most <= jobs,
            "test {ran} under CPUQuota={quota} ran {most} tests at once, more than {jobs}:\n{printed}"
        );
        let line = format!("lsc test: {said}; 6 to run, {} at a time\n", jobs.min(names.len()));
        assert!(
            text(&out.stderr).contains(&line),
            "test {ran} under CPUQuota={quota} does not say {line:?}:\n{printed}"
        );
    }
}

/// `lsc test` of `file` in `tree`, its cache under `home`, owned by the
/// test (tests/support/owned.rs).
fn owned_test(tree: &Path, file: &str, home: &Path, dir: &Path) -> Owned {
    owned_test_with(tree, &[file], home, dir)
}

/// `owned_test` with `words` after `test`.
fn owned_test_with(tree: &Path, words: &[&str], home: &Path, dir: &Path) -> Owned {
    let mut command = Command::new(own_lsc());
    command.arg("test").args(words).current_dir(tree).stdin(Stdio::null());
    environment(&mut command, home);
    Owned::spawn(&mut command, dir, "test")
}

/// `lsc test` builds a passing test in one compiler child, the build,
/// which writes the check's warnings itself (run.lsc, `lscPair`,
/// `--warnings-to`), as `lsc run` does. The build is held stopped while
/// the test watches for a second compiler child, which never comes; the
/// test then passes.
#[test]
fn a_passing_test_build_starts_one_compiler_child() {
    let dir = scratch("one-child");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_one.lsc"), padded(PASS)).unwrap();
    let mut run = owned_test(&tree, "test_one.lsc", &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + Duration::from_secs(60)).expect("lsc test never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.assert_no_child(Duration::from_secs(2), "the build held");
    run.resume(build);
    run.assert_no_child(LIMIT, "the build passed");
    let ran = run.finish(start + LIMIT, "one child");
    assert!(ran.status.success(), "{}", shown(&ran));
    assert!(text(&ran.stdout).contains("PASS test_one.lsc ("), "{}", shown(&ran));
}

/// A test the check refuses fails with the check's error: the build runs
/// first and fails, then the check runs in a child of its own (run.lsc,
/// `lscPair`). Each child is held stopped when it starts, so the order is
/// seen: the build is gone by the time the check starts. Here an unknown
/// name, which the check reports.
#[test]
fn a_failed_build_runs_the_check_which_fails_the_test() {
    let dir = scratch("check-fails");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_bad.lsc"), padded("fn main():\n  print(missing_name)\n")).unwrap();
    let mut run = owned_test(&tree, "test_bad.lsc", &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + LIMIT).expect("lsc test never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.resume(build);
    let check = run.child(start + LIMIT).expect("lsc test never ran the check after the failed build");
    assert_eq!(run.first_word(check), "check", "the second compiler child is not the check");
    assert!(run.gone(build), "the check started before the build ended");
    run.resume(check);
    let ran = run.finish(start + LIMIT, "failed check");
    let said = format!("{}{}", text(&ran.stdout), text(&ran.stderr));
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains("FAIL test_bad.lsc"), "{said}");
    assert!(said.contains("missing_name"), "{said}");
    assert!(run.gone(check), "the check child outlived the run: {said}");
}

/// A test that imports a module of its folder and fails its type-check:
/// the build prints the error as `lsc check` does and marks it the
/// check's failure (build.lsc, `checkFailedPath`), so `lsc test` starts no
/// check child after it (run.lsc, `lscPair`), and the test fails with the check's own error.
#[test]
fn a_folder_tests_type_error_starts_no_check_after_the_build() {
    let dir = scratch("folder-type-error");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("shapes")).unwrap();
    std::fs::write(
        tree.join("shapes/room.lsc"),
        "pub struct Room:\n  n: int\n\npub fn make() -> Room:\n  Room(n: 1)\n",
    )
    .unwrap();
    std::fs::write(
        tree.join("test_room.lsc"),
        "import shapes\n\nfn main():\n  print(shapes.make().n + \"a\")\n",
    )
    .unwrap();
    let mut command = Command::new(own_lsc());
    command.args(["check", "--tests", "test_room.lsc"]).current_dir(&tree).stdin(Stdio::null());
    environment(&mut command, &dir.join("check-cache"));
    let checked = cpu_limit::run(&mut command, LIMIT).unwrap();
    assert_eq!(checked.status.code(), Some(1), "{}", shown(&checked));
    let error = text(&checked.stderr);
    assert!(error.contains("error"), "{}", shown(&checked));
    let mut run = owned_test(&tree, "test_room.lsc", &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + LIMIT).expect("lsc test never ran its build child");
    assert_eq!(run.first_word(build), "--warnings-to", "the first compiler child is not the build");
    run.resume(build);
    run.assert_no_child(LIMIT, "the build failed its type-check");
    let ran = run.finish(start + LIMIT, "folder type error");
    let said = format!("{}{}", text(&ran.stdout), text(&ran.stderr));
    assert_eq!(ran.status.code(), Some(1), "{said}");
    assert!(said.contains("FAIL test_room.lsc"), "{said}");
    assert!(said.contains(error.trim_end()), "the test's error is not the check's: {said}");
}

/// A test whose build child cannot start fails, with the start error as
/// its cause, and `lsc test` ends with status 1: it neither passes nor
/// waits. `LSC_TEST_PAIR_BUILD_START=fail`,
/// beside the suites' `LSC_TEST_COMPILER`, makes `lscPair` give the build
/// a start error before any spawn (run.lsc, `pairChildOrRefused`), and
/// `testBuildIn` (tester.lsc) must report it as the test's output. A run
/// that waited is `test_in`'s failure at its clock limit. The same test,
/// with the hook off, then builds and passes in the same cache, so the
/// failure was the injected one's and it kept no program.
#[test]
fn a_test_whose_build_cannot_start_fails_with_the_start_error() {
    let dir = scratch("build-start");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_start.lsc"), PASS).unwrap();
    let home = dir.join("cache");
    let compiler = own_lsc().to_str().unwrap();
    let hooked = [("LSC_TEST_PAIR_BUILD_START", "fail"), ("LSC_TEST_COMPILER", compiler)];
    let refused = test_in(own_lsc(), &tree, &["test_start.lsc"], &home, &hooked);
    let stdout = text(&refused.stdout);
    assert_eq!((refused.status.code(), refused.status.signal()), (Some(1), None), "{}", shown(&refused));
    assert!(stdout.contains("FAIL test_start.lsc (does not build)\n"), "{}", shown(&refused));
    let cause = "--- FAIL test_start.lsc (does not build)\n\
                 cannot start lsc: refused for a test (LSC_TEST_PAIR_BUILD_START)\n";
    assert!(stdout.contains(cause), "the start error is not the test's output: {}", shown(&refused));
    assert!(stdout.contains("\n0 passed, 1 failed ("), "{}", shown(&refused));
    assert!(!stdout.contains("PASS") && !stdout.contains("hello from"), "{}", shown(&refused));
    let unhooked = [("LSC_TEST_PAIR_BUILD_START", ""), ("LSC_TEST_COMPILER", compiler)];
    let ran = test_in(own_lsc(), &tree, &["test_start.lsc"], &home, &unhooked);
    assert!(ran.status.success(), "{}", shown(&ran));
    assert!(text(&ran.stdout).contains("PASS test_start.lsc ("), "{}", shown(&ran));
    // It built (a hit says no `built in`): the refused build kept nothing.
    assert!(text(&ran.stdout).contains(", built in "), "{}", shown(&ran));
}

/// A stop signal to `lsc test` while a test's build runs stops it
/// (run.lsc, `lscPair`'s `stop`): the build is held stopped, lsc gets
/// SIGTERM, and it ends by that signal with the build gone and no check
/// started.
#[test]
fn a_stop_signal_during_a_test_build_stops_it_and_starts_no_check() {
    let dir = scratch("stop-build");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_stop.lsc"), padded(PASS)).unwrap();
    let mut run = owned_test(&tree, "test_stop.lsc", &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + LIMIT).expect("lsc test never ran its build child");
    assert!(signal_pid(run.pid() as i32, 15));
    run.assert_no_child(LIMIT, "the stopped build");
    let ran = run.finish(start + LIMIT, "stop signal");
    assert_eq!((ran.status.code(), ran.status.signal()), (None, Some(15)), "{}", shown(&ran));
    assert!(run.gone(build), "the build outlived lsc test: {}", shown(&ran));
    assert!(!text(&ran.stdout).contains("PASS"), "{}", shown(&ran));
}

/// Whether `node` runs here, as compiler_lsc_run.rs's `node_available`:
/// on CI (`CI` or our CI's `LSC_CI_HOME` set and non-empty) a missing `node`
/// fails rather than skips.
fn node_available() -> bool {
    let found = ci::node_available();
    if !found {
        eprintln!("skipping: `node` does not run here");
    }
    found
}

/// `padded` without `pub`: a node `--main` build refuses exports, which a
/// native test build allows.
fn padded_program(head: &str) -> String {
    padded(head).replace("\npub fn ", "\nfn ")
}

/// `lsc test --target node` builds a passing test in one compiler child
/// too, the node build, whose words start `--target node` and take no
/// `--warnings-to` (tester.lsc, `buildNodeTest`): the build is held
/// stopped while no second compiler child comes; the test then passes.
#[test]
fn a_passing_node_test_build_starts_one_compiler_child() {
    if !node_available() {
        return;
    }
    let dir = scratch("node-one-child");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_node.lsc"), padded_program(PASS)).unwrap();
    let mut run = owned_test_with(&tree, &["--target", "node", "test_node.lsc"], &dir.join("cache"), &dir);
    let start = Instant::now();
    let found = run.child(start + Duration::from_secs(60));
    let build = found.expect("lsc test --target node never ran its build child");
    assert_eq!(run.first_word(build), "--target", "the first compiler child is not the node build");
    run.assert_no_child(Duration::from_secs(2), "the node build held");
    run.resume(build);
    run.assert_no_child(LIMIT, "the node build passed");
    let ran = run.finish(start + LIMIT, "node one child");
    assert!(ran.status.success(), "{}", shown(&ran));
    assert!(text(&ran.stdout).contains("PASS test_node.lsc ("), "{}", shown(&ran));
}

/// A node test the check refuses fails with the check's error, as for a
/// native test: the node build runs first and fails, then the check runs,
/// each held stopped when it starts.
#[test]
fn a_failed_node_build_runs_the_check_which_fails_the_test() {
    if !node_available() {
        return;
    }
    let dir = scratch("node-check-fails");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_bad.lsc"), padded_program("fn main():\n  print(missing_name)\n")).unwrap();
    let mut run = owned_test_with(&tree, &["--target", "node", "test_bad.lsc"], &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + LIMIT).expect("lsc test --target node never ran its build child");
    assert_eq!(run.first_word(build), "--target", "the first compiler child is not the node build");
    run.resume(build);
    let check = run.child(start + LIMIT).expect("lsc test --target node never ran the check");
    assert_eq!(run.first_word(check), "check", "the second compiler child is not the check");
    assert!(run.gone(build), "the check started before the node build ended");
    run.resume(check);
    let ran = run.finish(start + LIMIT, "node failed check");
    let said = format!("{}{}", text(&ran.stdout), text(&ran.stderr));
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains("FAIL test_bad.lsc"), "{said}");
    assert!(said.contains("missing_name"), "{said}");
    assert!(run.gone(check), "the check child outlived the run: {said}");
}

/// The harness's own check. After observing lsc's exit without reaping
/// it, this self-check waits and verifies that the retained build is
/// still stopped before harness cleanup: lsc is killed with SIGKILL while
/// its build is held stopped, and the guard keeps lsc's group from being
/// orphaned, so no orphan SIGHUP ends the build.
#[test]
fn owned_sees_a_child_lsc_left_behind() {
    let dir = scratch("left-behind");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_left.lsc"), padded(PASS)).unwrap();
    let mut run = owned_test(&tree, "test_left.lsc", &dir.join("cache"), &dir);
    let start = Instant::now();
    let build = run.child(start + LIMIT).expect("lsc test never ran its build child");
    assert!(signal_pid(run.pid() as i32, 9));
    while !run.exited() {
        assert!(start.elapsed() < LIMIT, "lsc test outlived SIGKILL");
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(500));
    // A killed child not yet reaped is a zombie, not stopped, and fails.
    assert!(run.stopped(build), "the build lsc left did not stay stopped");
    let _ = run.finish(start + LIMIT, "left behind");
    assert!(!run.gone(build), "the stopped build counted as gone though lsc left it");
}

/// The text of a caught panic's payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default()
}

/// Whether a child of this test runs with exactly `words` as its command
/// line, read from /proc.
fn child_running(words: &str) -> bool {
    let me = std::process::id();
    owned::children_now(me)
        .into_iter()
        .any(|pid| owned::state_of(&pid.to_string()) != 'Z' && owned::command_line(pid).trim_end() == words)
}

/// A guard that cannot start fails the harness at once with its own
/// message, and lsc's stand-in, already started and owned, is cleaned up:
/// no child of this test runs its command line afterwards.
#[test]
fn owned_refuses_a_guard_that_cannot_start() {
    let dir = scratch("guard-refused");
    let marker = format!("{}.{}", 600 + std::process::id() % 100, std::process::id());
    let mut command = Command::new("sleep");
    command.arg(&marker).stdin(Stdio::null());
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let run =
            Owned::spawn_guarded(&mut command, &dir, "test", &mut Command::new("/nonexistent/guard"), &[]);
        drop(run);
    }));
    let payload = caught.expect_err("a guard that cannot start was accepted");
    let said = panic_text(payload.as_ref());
    assert!(said.contains("the guard did not start"), "{said}");
    assert!(!child_running(&format!("sleep {marker}")), "the stand-in outlived the refused harness");
}

/// A guard that ends before lsc does fails the harness at its
/// pre-cleanup observation with its own message. The stand-in waits for a
/// flag file the test makes only once it has seen the guard end, so the
/// order is the test's; the stand-in is cleaned up.
#[test]
fn owned_refuses_a_guard_that_ended() {
    let dir = scratch("guard-ended");
    let flag = dir.join("go");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "while [ ! -e \"$1\" ]; do sleep 0.01; done", "stand-in"]).arg(&flag);
    command.stdin(Stdio::null());
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut run = Owned::spawn_guarded(&mut command, &dir, "test", &mut Command::new("true"), &[]);
        let start = Instant::now();
        while !run.guard_ended() {
            assert!(start.elapsed() < Duration::from_secs(60), "setup: the guard `true` never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::write(&flag, "").unwrap();
        let _ = run.finish(Instant::now() + Duration::from_secs(60), "guard ended");
    }));
    let payload = caught.expect_err("a guard that ended was accepted");
    let said = panic_text(payload.as_ref());
    assert!(said.contains("the guard ended"), "{said}");
}

/// `--shard k/n` keeps the tests `lsc test` finds whose place in its
/// discovered list, counted from 0, mod n is k. Each entry keeps that
/// place while `--filter` and `--name` narrow the list first, and `--list
/// --shard k/n` lists the program paths and parsed cases of that shard's
/// entries (the claude_team suite is split by it). Here a tree of five program tests and one
/// folder of `it` blocks, `zz_blocks`, which sorts last, six entries: the
/// three shards' lists are disjoint and together are the whole `--list`,
/// a block folder's cases staying together in one shard; a shard runs its
/// own tests and no others; `--filter` narrows within the shard; a
/// `--filter` or `--name` that matches only another shard's tests, and a
/// shard past the last entry, run nothing and pass, while a text or name
/// no test found has is still refused; and a malformed shard, n below 1
/// or k at n or above is refused before any test builds.
#[test]
fn a_shard_runs_and_lists_its_own_share_of_the_tests() {
    let dir = scratch("shard");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("zz_blocks")).unwrap();
    for name in ["a", "b", "c", "d", "e"] {
        std::fs::write(
            tree.join(format!("test_{name}.lsc")),
            format!("fn main():\n  print(\"ran {name}\")\n"),
        )
        .unwrap();
    }
    std::fs::write(
        tree.join("zz_blocks/x.test.lsc"),
        "describe \"x\":\n  it \"one\":\n    pass\n\n  it \"two\":\n    pass\n",
    )
    .unwrap();
    let home = dir.join("cache");
    let listed = |words: &[&str]| {
        let out = test_in(own_lsc(), &tree, words, &home, &[]);
        assert!(out.status.success(), "test {}:\n{}", words.join(" "), shown(&out));
        let mut lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
        lines.sort();
        lines
    };
    let all = listed(&["--list"]);
    assert_eq!(all.len(), 7, "five programs and two cases: {all:?}");
    let mut union: Vec<String> = Vec::new();
    for k in 0..3 {
        let shard = format!("{k}/3");
        let mine = listed(&["--list", "--shard", &shard]);
        assert!(!mine.is_empty(), "shard {shard} lists none of six entries");
        let cases = mine.iter().filter(|l| l.contains("x.test.lsc:")).count();
        assert!(cases == 0 || cases == 2, "shard {shard} splits a block folder's cases: {mine:?}");
        for line in &mine {
            assert!(!union.contains(line), "{line} is in two shards");
        }
        union.extend(mine);
    }
    union.sort();
    assert_eq!(union, all, "the three shards together are the whole list");

    let one = listed(&["--list", "--shard", "1/3"]);
    let ran = test_in(own_lsc(), &tree, &["--shard", "1/3"], &home, &[]);
    let stdout = text(&ran.stdout);
    assert!(ran.status.success(), "{}", shown(&ran));
    for name in ["a", "b", "c", "d", "e"] {
        let file = format!("test_{name}.lsc");
        let in_shard = one.contains(&file);
        assert_eq!(
            stdout.contains(&format!("PASS {file} (")),
            in_shard,
            "shard 1/3 runs {file} only if it lists it: {one:?}\n{stdout}"
        );
    }

    // Places: test_a.lsc to test_e.lsc 0 to 4, zz_blocks 5. Shard 1/2 holds
    // places 1, 3 and 5, test_b.lsc, test_d.lsc and the folder; `--filter
    // test_` keeps just its two programs.
    let filtered = listed(&["--list", "--shard", "1/2", "--filter", "test_"]);
    assert_eq!(filtered, ["test_b.lsc", "test_d.lsc"], "--shard 1/2 --filter test_");

    // An empty share: n above the six entries, and a filter or a name that
    // only another shard holds. Each runs nothing, says so, and passes.
    let quiet = |words: &[&str]| {
        let out = test_in(own_lsc(), &tree, words, &home, &[]);
        assert_eq!(out.status.code(), Some(0), "test {}: {}", words.join(" "), shown(&out));
        let ran = text(&out.stdout).contains("PASS");
        assert!(!ran, "test {} ran tests: {}", words.join(" "), shown(&out));
        assert!(text(&out.stderr).contains("holds none of the tests to run"), "{}", shown(&out));
    };
    quiet(&["--shard", "6/7"]);
    quiet(&["--list", "--shard", "6/7"]);
    let holds =
        |k: usize, line: &str| listed(&["--list", "--shard", &format!("{k}/3")]).iter().any(|l| l == line);
    let elsewhere = format!("{}/3", (0..3).find(|k| !holds(*k, "test_c.lsc")).unwrap());
    quiet(&["--shard", &elsewhere, "--filter", "test_c"]);
    let case = all.iter().find(|l| l.contains("x.test.lsc:")).unwrap();
    let name = case.split_once(' ').unwrap().1.to_string();
    let away = (0..3).find(|k| !holds(*k, case)).unwrap();
    quiet(&["--list", "--shard", &format!("{away}/3"), "--name", &name]);
    // In the folder's own shard, a name and a filter that matches a case
    // name keep the folder at its place, with just that case.
    let own = format!("{}/3", (0..3).find(|k| holds(*k, case)).unwrap());
    let named = listed(&["--list", "--shard", &own, "--name", &name]);
    assert_eq!(named, std::slice::from_ref(case), "--name in {own}");
    let one = all.iter().find(|l| l.contains("x.test.lsc:") && l.ends_with(" one")).unwrap();
    let filtered_one = listed(&["--list", "--shard", &own, "--filter", "one"]);
    assert_eq!(filtered_one, std::slice::from_ref(one), "--filter one in {own}");
    let one_name = one.split_once(' ').unwrap().1;
    let both = listed(&["--list", "--shard", &own, "--filter", "one", "--name", one_name]);
    assert_eq!(both, std::slice::from_ref(one), "--filter one --name in {own}");
    // `--name` looks in what `--filter` left: a name it dropped is refused.
    let two = all.iter().find(|l| l.contains("x.test.lsc:") && l.ends_with(" two")).unwrap();
    let two_name = two.split_once(' ').unwrap().1;
    let words = ["--shard", own.as_str(), "--filter", "one", "--name", two_name];
    let conflict = test_in(own_lsc(), &tree, &words, &home, &[]);
    assert_eq!(conflict.status.code(), Some(1), "--filter one --name {two_name}: {}", shown(&conflict));
    assert!(text(&conflict.stderr).contains("no test is named"), "{}", shown(&conflict));
    for (words, refusal) in [
        (&["--shard", "0/3", "--filter", "nothing-has-this"][..], "no test's path or name contains"),
        (&["--shard", "0/3", "--name", "no such name"][..], "no test is named"),
    ] {
        let out = test_in(own_lsc(), &tree, words, &home, &[]);
        assert_eq!(out.status.code(), Some(1), "test {}: {}", words.join(" "), shown(&out));
        assert!(text(&out.stderr).contains(refusal), "test {}: {}", words.join(" "), shown(&out));
    }

    for bad in ["3/3", "0/0", "1", "a/2", "1/2/3"] {
        let out = test_in(own_lsc(), &tree, &["--shard", bad], &home, &[]);
        assert_eq!(out.status.code(), Some(1), "--shard {bad}: {}", shown(&out));
        assert!(text(&out.stderr).contains("`--shard`"), "--shard {bad}: {}", shown(&out));
        assert!(!text(&out.stdout).contains("PASS"), "--shard {bad} ran tests: {}", shown(&out));
    }
}

/// Under `--file-times`, a file's run that did not pass counts at least one
/// failure, whatever its last line says: here a.test.lsc's test prints
/// `1 passed, 0 failed` and then dies by SIGKILL, and b.test.lsc's test
/// fails. The summary counts both failures, and the run exits 1. Before,
/// a's run counted none, so the summary was one failure short.
#[test]
fn file_times_counts_a_failure_for_each_file_run_that_failed() {
    let dir = scratch("file-times-fail");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::write(
        tree.join("blocks/a.test.lsc"),
        "describe \"a\" [log, proc]:\n  it \"says its counts, then dies\":\n    log(\"1 passed, 0 failed\")\n    _ <= proc.output(\"/bin/kill\", args: [\"-s\", \"KILL\", proc.selfPid().text()], timeout_ms: 5000)\n",
    )
    .unwrap();
    std::fs::write(
        tree.join("blocks/b.test.lsc"),
        "import lsc/testing\n\ndescribe \"b\":\n  it \"fails\":\n    testing.expect(false, \"b fails\")!\n",
    )
    .unwrap();
    let home = dir.join("cache");
    let ran =
        test_in(own_lsc(), &tree, &["--file-times", "blocks/a.test.lsc", "blocks/b.test.lsc"], &home, &[]);
    let stdout = text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{}", shown(&ran));
    let summary = stdout.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
    assert!(summary.contains(", 2 failed"), "the summary: {summary}\n{}", shown(&ran));
}

/// `--file-times` runs a folder's test build once for each test file, one
/// after another, and prints each file's own time under the build's line,
/// `  file <path>: <time>`, the lines our CI's steps mode is to read to
/// deal a split step's shares. Every file runs, whatever an
/// earlier one did, until a run meets the one `--timeout`: no file after
/// it runs or gets a line, and the summary still counts the tests of the
/// files before it; the counts are each test's once; a test name in two
/// files is refused by the build, before any run; without the flag no such
/// line is printed.
#[test]
fn file_times_runs_each_test_file_and_prints_its_time() {
    let dir = scratch("file-times");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::write(
        tree.join("blocks/a.test.lsc"),
        "describe \"a\":\n  it \"one\":\n    pass\n\n  it \"two\":\n    pass\n",
    )
    .unwrap();
    std::fs::write(tree.join("blocks/b.test.lsc"), "describe \"b\":\n  it \"three\":\n    pass\n").unwrap();
    let home = dir.join("cache");
    let both = ["blocks/a.test.lsc", "blocks/b.test.lsc"];
    let words: Vec<&str> = ["--file-times"].into_iter().chain(both).collect();
    let ran = test_in(own_lsc(), &tree, &words, &home, &[]);
    let stdout = text(&ran.stdout);
    assert!(ran.status.success(), "{}", shown(&ran));
    let lines: Vec<&str> = stdout.lines().collect();
    let at = lines.iter().position(|l| l.starts_with("PASS blocks (")).unwrap_or_else(|| panic!("{stdout}"));
    for (k, file) in both.iter().enumerate() {
        let line = lines.get(at + 1 + k).copied().unwrap_or("");
        let prefix = format!("  file {file}: ");
        assert!(line.starts_with(&prefix), "line {} is not {file}'s time:\n{stdout}", at + 1 + k);
        let time = &line[prefix.len()..];
        assert!(time.ends_with(" ms") || time.ends_with(" s"), "{line}");
    }
    assert!(stdout.contains("3 passed, 0 failed"), "{stdout}");

    // Without the flag, one run and no file lines.
    let plain = test_in(own_lsc(), &tree, &both, &home, &[]);
    assert!(plain.status.success(), "{}", shown(&plain));
    assert!(!text(&plain.stdout).contains("  file "), "{}", shown(&plain));

    // A file that fails: the later file still runs, both times show, and
    // the counts are each test's once.
    std::fs::write(
        tree.join("blocks/a.test.lsc"),
        "import lsc/testing\n\ndescribe \"a\":\n  it \"one\":\n    testing.expect(false, \"no\")!\n\n  it \"two\":\n    pass\n",
    )
    .unwrap();
    let failed = test_in(own_lsc(), &tree, &words, &home, &[]);
    let out = text(&failed.stdout);
    assert!(!failed.status.success(), "{}", shown(&failed));
    assert!(out.contains("FAIL blocks ("), "{out}");
    assert!(out.contains("  file blocks/a.test.lsc: "), "{out}");
    assert!(out.contains("  file blocks/b.test.lsc: "), "{out}");
    assert!(out.contains("2 passed, 1 failed"), "{out}");

    // A first file that outlasts the one limit: it times out, has its line,
    // and the second file never runs, so it has none.
    std::fs::write(
        tree.join("blocks/a.test.lsc"),
        "describe \"a\":\n  it \"slow\" [clock]:\n    await clock.sleepMs(20000)\n",
    )
    .unwrap();
    let limited: Vec<&str> = ["--file-times", "--timeout", "1s"].into_iter().chain(both).collect();
    let slow = test_in(own_lsc(), &tree, &limited, &home, &[]);
    let out = text(&slow.stdout);
    assert!(!slow.status.success(), "{}", shown(&slow));
    assert!(out.contains("FAIL blocks (timed out after 1s"), "{out}");
    assert!(out.contains("  file blocks/a.test.lsc: "), "{out}");
    assert!(!out.contains("  file blocks/b.test.lsc: "), "{out}");
    assert!(out.contains("0 passed, 1 failed"), "{out}");

    // A later file that outlasts the limit, after one that passed: the
    // limit's note comes before the summed counts, so the summary line
    // counts the first file's two passes and the slow test's failure, not
    // one failure for the build.
    std::fs::write(
        tree.join("blocks/a.test.lsc"),
        "describe \"a\":\n  it \"one\":\n    pass\n\n  it \"two\":\n    pass\n",
    )
    .unwrap();
    std::fs::write(
        tree.join("blocks/b.test.lsc"),
        "describe \"b\":\n  it \"slow\" [clock]:\n    await clock.sleepMs(20000)\n",
    )
    .unwrap();
    let late = test_in(own_lsc(), &tree, &limited, &home, &[]);
    let out = text(&late.stdout);
    assert!(!late.status.success(), "{}", shown(&late));
    assert!(out.contains("FAIL blocks (timed out after 1s"), "{out}");
    assert!(out.contains("  file blocks/a.test.lsc: "), "{out}");
    assert!(out.contains("  file blocks/b.test.lsc: "), "{out}");
    let note = out.find("[lsc test: the test ran past its 1s limit").unwrap_or_else(|| panic!("{out}"));
    let counts = out.rfind("\n2 passed, 1 failed\n").unwrap_or_else(|| panic!("{out}"));
    assert!(note < counts, "the limit's note is after the counts:\n{out}");
    assert!(out.lines().any(|l| l.starts_with("2 passed, 1 failed (")), "{out}");

    // One test name in two files of a folder: the build refuses it, so no
    // run reaches the per-file split (whose guard, `testFileRuns`, would
    // print why it gives no times).
    std::fs::write(tree.join("blocks/b.test.lsc"), "describe \"b\":\n  it \"three\":\n    pass\n").unwrap();
    std::fs::write(tree.join("blocks/a.test.lsc"), "describe \"b\":\n  it \"three\":\n    pass\n").unwrap();
    let twin = test_in(own_lsc(), &tree, &words, &home, &[]);
    let out = text(&twin.stdout);
    assert!(!twin.status.success(), "{}", shown(&twin));
    assert!(out.contains("FAIL blocks (does not build)"), "{out}");
    assert!(out.contains("two tests of this folder are named `b three`"), "{out}");
    assert!(!out.contains("  file blocks/"), "{out}");
}

/// A folder of `it` blocks whose test file does not parse is still one
/// discovered entry: `--list --shard k/n` prints no case for it, but the
/// shard that holds it builds it and fails, and the other shards run their
/// own tests and pass. Two program tests take places 0 and 1, the folder
/// `zz_bad` place 2.
#[test]
fn a_shard_builds_a_folder_whose_cases_do_not_parse() {
    let dir = scratch("shard-bad");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("zz_bad")).unwrap();
    for name in ["a", "b"] {
        std::fs::write(
            tree.join(format!("test_{name}.lsc")),
            format!("fn main():\n  print(\"ran {name}\")\n"),
        )
        .unwrap();
    }
    std::fs::write(tree.join("zz_bad/y.test.lsc"), "describe \"y\":\n  it \"one\"\n    pass\n").unwrap();
    let home = dir.join("cache");
    let listed = test_in(own_lsc(), &tree, &["--list", "--shard", "2/3"], &home, &[]);
    assert!(listed.status.success(), "{}", shown(&listed));
    assert_eq!(text(&listed.stdout), "", "--list --shard 2/3 prints no case of zz_bad: {}", shown(&listed));
    let bad = test_in(own_lsc(), &tree, &["--shard", "2/3"], &home, &[]);
    assert_eq!(bad.status.code(), Some(1), "--shard 2/3 builds zz_bad and fails: {}", shown(&bad));
    let printed = format!("{}{}", text(&bad.stdout), text(&bad.stderr));
    assert!(printed.contains("zz_bad"), "--shard 2/3 names zz_bad: {}", shown(&bad));
    assert!(!printed.contains("PASS test_"), "--shard 2/3 runs only zz_bad: {}", shown(&bad));
    for (shard, file) in [("0/3", "test_a.lsc"), ("1/3", "test_b.lsc")] {
        let out = test_in(own_lsc(), &tree, &["--shard", shard], &home, &[]);
        assert!(out.status.success(), "--shard {shard}: {}", shown(&out));
        assert!(text(&out.stdout).contains(&format!("PASS {file} (")), "--shard {shard}: {}", shown(&out));
    }
}

/// `lsc test` builds each test with `--reached-only` (tester.lsc, `testOptions`): a lowering gap, an
/// `int128` made a float, in a function the test's `main` never calls
/// doesn't stop the test. `LSC_REACHED_ONLY=off` builds every function,
/// so the same test does not build, and says why; the run cache's key
/// holds the flag, so that run is a build of its own, not the cut one's hit.
#[test]
fn a_test_lowers_only_what_it_reaches_unless_reached_only_is_off() {
    let dir = scratch("reached");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(
        tree.join("test_gap.lsc"),
        "fn unreached() -> float64:\n  0.to(int128, wrap).to(float64)\n\nfn main():\n  print(\"reached\")\n",
    )
    .unwrap();
    let home = dir.join("cache");
    let cut = test_in(own_lsc(), &tree, &[], &home, &[]);
    let stdout = text(&cut.stdout);
    assert!(cut.status.success(), "the cut test: {stdout}{}", text(&cut.stderr));
    assert!(stdout.contains("PASS test_gap.lsc ("), "the cut test: {stdout}");
    let whole = test_in(own_lsc(), &tree, &[], &home, &[("LSC_REACHED_ONLY", "off")]);
    let said = format!("{}{}", text(&whole.stdout), text(&whole.stderr));
    assert!(!whole.status.success(), "LSC_REACHED_ONLY=off passed: {said}");
    assert!(said.contains("FAIL test_gap.lsc (does not build)"), "LSC_REACHED_ONLY=off: {said}");
    assert!(said.contains("lsc has no `int128` to a float yet"), "LSC_REACHED_ONLY=off: {said}");
}

/// `compiler <words>` (`check`, or `build ... -o <out>`) in `dir`, with
/// `home` as the cache home and `extra` in its environment.
fn command_in(compiler: &Path, dir: &Path, words: &[&str], home: &Path, extra: &[(&str, &str)]) -> Output {
    let mut command = Command::new(compiler);
    command.args(words).current_dir(dir).stdin(Stdio::null());
    environment(&mut command, home);
    for (name, value) in extra {
        command.env(name, value);
    }
    cpu_limit::run(&mut command, LIMIT).unwrap_or_else(|error| panic!("{}: {error}", words.join(" ")))
}

/// Each `(path, text)` written under `dir`, its folders made.
fn write_tree(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
}

/// A library module, `util`, whose `broken` has a type error and is called
/// by nothing a test reaches.
const UTIL_PLANTED: &str = "pub fn used() -> int:\n  7\n\npub fn broken() -> int:\n  \"not an int\"\n";

/// Stage 1 of reached-only checking (A2): `lsc test` checks only the
/// library bodies its build reaches (reach_check.lsc), so a type error in
/// an imported module's function no test reaches no longer fails the test.
/// `lsc check` and `lsc build`, which check every body, still report it,
/// and so does `lsc test` with the kill switch, `LSC_REACHED_ONLY=off`.
#[test]
fn a_test_checks_only_the_library_bodies_it_reaches() {
    let dir = scratch("reached-check");
    let tree = dir.join("tree");
    write_tree(
        &tree,
        &[
            ("util/util.lsc", UTIL_PLANTED),
            ("test_planted.lsc", "import util\n\nfn main():\n  print(util.used())\n"),
        ],
    );
    let home = dir.join("cache");
    let cut = test_in(own_lsc(), &tree, &[], &home, &[]);
    assert!(cut.status.success(), "the reached test: {}", shown(&cut));
    assert!(text(&cut.stdout).contains("PASS test_planted.lsc ("), "the reached test: {}", shown(&cut));
    let whole = test_in(own_lsc(), &tree, &[], &home, &[("LSC_REACHED_ONLY", "off")]);
    let said = format!("{}{}", text(&whole.stdout), text(&whole.stderr));
    assert!(!whole.status.success(), "LSC_REACHED_ONLY=off passed: {said}");
    assert!(said.contains("util/util.lsc:5"), "LSC_REACHED_ONLY=off names the error: {said}");
    let check = command_in(own_lsc(), &tree, &["check", "--dev", "test_planted.lsc"], &home, &[]);
    assert!(!check.status.success(), "lsc check passed: {}", shown(&check));
    assert!(text(&check.stderr).contains("util/util.lsc:5"), "lsc check: {}", shown(&check));
    let out = dir.join("out");
    let build = command_in(
        own_lsc(),
        &tree,
        &["build", "--dev", "test_planted.lsc", "-o", out.to_str().unwrap()],
        &home,
        &[],
    );
    assert!(!build.status.success(), "lsc build built: {}", shown(&build));
    assert!(text(&build.stderr).contains("util/util.lsc:5"), "lsc build: {}", shown(&build));
}

/// `text` without the times `lsc test` prints, which differ between any two
/// runs: each `PASS`/`FAIL` line's and the summary's last ` (...)`.
fn untimed(text: &str) -> String {
    text.lines()
        .map(|line| {
            let timed = line.starts_with("PASS ") || line.starts_with("FAIL ") || line.contains(" passed, ");
            match (timed, line.rfind(" (")) {
                (true, Some(at)) if line.ends_with(')') => line[..at].to_string(),
                _ => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `LSC_REACHED_CHECK` (reach.lsc, `reachedCheckMode`): "auto" takes the cached full check, and where it
/// refuses, the reached check runs as under "reached". So a type error in
/// a library body no test reaches leaves `lsc test`'s status and output
/// the same under both, but for its times. "full", the plain form's check,
/// reports what the full check reports, as a whole build does, so under it the test fails at that error. A cut build with `--timings`
/// names the check auto chose: the cached full check where the walk
/// reaches at least `reachedAutoShare` of the library bodies, then the
/// reached check where the full check refuses; the reached check alone
/// where it reaches fewer.
#[test]
fn every_reached_check_mode_reports_what_the_reached_check_reports() {
    let dir = scratch("reached-mode");
    // `util`: `used` and the 19 helpers it calls, which the walk reaches,
    // and `broken`, which has a type error and nothing reaches: 20 of 21
    // bodies, over any threshold auto may take.
    let mut planted = String::from("pub fn used() -> int:\n  0");
    for i in 0..19 {
        planted.push_str(&format!(" + help{i}()"));
    }
    planted.push('\n');
    for i in 0..19 {
        planted.push_str(&format!("\nfn help{i}() -> int in 0..100:\n  {i}\n"));
    }
    planted.push_str("\npub fn broken() -> int:\n  \"not an int\"\n");
    let tree = dir.join("tree");
    write_tree(
        &tree,
        &[
            ("util/util.lsc", planted.as_str()),
            ("test_planted.lsc", "import util\n\nfn main():\n  print(util.used())\n"),
        ],
    );
    let full = test_in(own_lsc(), &tree, &[], &dir.join("cache-full"), &[("LSC_REACHED_CHECK", "full")]);
    let full_said = format!("{}{}", text(&full.stdout), text(&full.stderr));
    assert!(!full.status.success(), "LSC_REACHED_CHECK=full passed: {full_said}");
    assert!(full_said.contains("util/util.lsc:"), "LSC_REACHED_CHECK=full names the error: {full_said}");
    let mut seen: Vec<(String, Option<i32>, String)> = Vec::new();
    for mode in ["reached", "auto"] {
        let home = dir.join(format!("cache-{mode}"));
        let out = test_in(own_lsc(), &tree, &[], &home, &[("LSC_REACHED_CHECK", mode)]);
        assert!(out.status.success(), "LSC_REACHED_CHECK={mode}: {}", shown(&out));
        seen.push((
            mode.to_string(),
            out.status.code(),
            untimed(&format!("{}\n--- stderr\n{}", text(&out.stdout), text(&out.stderr))),
        ));
    }
    let (_, status, said) = &seen[0];
    for (mode, other_status, other) in &seen[1..] {
        assert_eq!(other_status, status, "LSC_REACHED_CHECK={mode}'s status");
        assert_eq!(other, said, "LSC_REACHED_CHECK={mode}'s output against reached's");
    }
    // Which check a cut build ran, by its `--timings` line, in a cache of
    // the tree's own: auto's memo is the program's, by its units' names,
    // which both trees share.
    let chose = |tree: &Path, mode: &str| -> String {
        let out = dir.join(format!("chose-{mode}"));
        let built = command_in(
            own_lsc(),
            tree,
            &[
                "build",
                "--dev",
                "--reached-only",
                "--timings",
                "test_planted.lsc",
                "-o",
                out.to_str().unwrap(),
            ],
            &dir.join(format!("cache-chose-{}-{mode}", tree.file_name().unwrap().to_string_lossy())),
            &[("LSC_REACHED_CHECK", mode)],
        );
        assert!(built.status.success(), "the cut build ({mode}): {}", shown(&built));
        text(&built.stderr)
            .lines()
            .filter(|line| line.starts_with("lsc reached check ("))
            .map(|line| line.split(')').next().unwrap_or(line).to_string() + ")")
            .collect::<Vec<_>>()
            .join(",")
    };
    // The walk reaches 20 of `util`'s 21 bodies, over the threshold, so
    // auto tries the cached full check, which refuses `broken` (its second
    // `(auto)` line says so), then the reached check.
    assert_eq!(
        chose(&tree, "auto"),
        "lsc reached check (auto),lsc reached check (auto),lsc reached check (reached)"
    );
    assert_eq!(chose(&tree, "reached"), "lsc reached check (reached)");
    // A library of many bodies of which the walk reaches one: auto runs the
    // reached check alone.
    let wide = dir.join("wide");
    let mut util = String::from("pub fn used() -> int:\n  7\n");
    for i in 0..19 {
        util.push_str(&format!("\npub fn spare{i}() -> int:\n  {i}\n"));
    }
    write_tree(
        &wide,
        &[
            ("util/util.lsc", util.as_str()),
            ("test_planted.lsc", "import util\n\nfn main():\n  print(util.used())\n"),
        ],
    );
    assert_eq!(chose(&wide, "auto"), "lsc reached check (reached)");
}

/// The `lsc reached check (...)` lines of a build's stderr, each cut at its
/// first ")": the memo's line tagged "memo", a refused full check's
/// "refused", and a build a refused mark sends to the reached check
/// "marked", with the modules the line names (build.lsc, `reachedMarkLine`).
fn reached_lines(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter(|line| line.starts_with("lsc reached check ("))
        .map(|line| {
            let head = line.split(')').next().unwrap_or(line).to_string() + ")";
            if line.contains("the last build reached") {
                format!("{head} memo")
            } else if let Some(rest) = line.split("the last full check refused in ").nth(1) {
                format!("{head} marked {}", rest.split(';').next().unwrap_or(rest))
            } else if line.contains("the last full check refused") {
                format!("{head} marked")
            } else if line.contains("full check refused") {
                format!("{head} refused")
            } else {
                head
            }
        })
        .collect()
}

/// Auto's main path and its memo (build.lsc, `ReachedMemo`), by each cut build's `--timings`
/// lines:
/// - a library the walk reaches 20 of 21 bodies of, with no type error,
///   takes the cached full check, the first build after its walk and the
///   second at once from the memo;
/// - with a type error in the body nothing reaches, the first build's full
///   check refuses and the reached check passes: the memo names the module
///   that holds the error and watches it with every module it imports, by
///   a digest of their text; later builds run the reached check alone,
///   each with a line naming that module, with no full check and no walk,
///   while the watched modules are unchanged, whatever else in the library
///   changes; an edit to one that leaves the error retries the full check
///   once, and a fix, in that module or in one it imports, takes it,
///   passes and clears the mark;
/// - with a type error in a body the walk reaches, both checks refuse:
///   later builds run the reached check alone until one passes, which
///   clears the mark;
/// - `reached`, the kill switch, writes no memo, so auto's first build
///   after it walks.
#[test]
fn auto_takes_the_full_check_from_its_memo_and_a_refusal_runs_the_reached_check_once() {
    let dir = scratch("reached-memo");
    const ROOT: &str = "import other\nimport util\n\nfn main():\n  print(util.used() + other.two())\n";
    // `broken`: "unreached" puts a type error in a body nothing calls,
    // "reached" in one `used` calls, "" none.
    let library = |broken: &str| -> String {
        let mut util = String::from("pub fn used() -> int:\n  0");
        for i in 0..19 {
            util.push_str(&format!(" + help{i}()"));
        }
        util.push('\n');
        for i in 0..19 {
            if i == 0 && broken == "reached" {
                util.push_str("\nfn help0() -> int in 0..100:\n  \"not an int\"\n");
            } else {
                util.push_str(&format!("\nfn help{i}() -> int in 0..100:\n  {i}\n"));
            }
        }
        if broken == "unreached" {
            util.push_str("\npub fn broken() -> int:\n  \"not an int\"\n");
        } else {
            util.push_str("\npub fn spare() -> int:\n  1\n");
        }
        util
    };
    let tree_of = |name: &str, broken: &str| -> PathBuf {
        let tree = dir.join(name);
        let util = library(broken);
        write_tree(
            &tree,
            &[
                ("util/util.lsc", util.as_str()),
                ("other/other.lsc", "pub fn two() -> int:\n  2\n"),
                ("test_planted.lsc", ROOT),
            ],
        );
        tree
    };
    // The memo files in `cache`'s folder, each file's text.
    let memos = |cache: &str| -> Vec<String> {
        let mut found = Vec::new();
        let mut folders = vec![dir.join(cache)];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("reached-memo")) {
                    found.push(std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        found
    };
    // The `lsc reached check (...)` lines of one cut build in `cache`, as
    // `reached_lines` tags them; the build must pass where `ok`, else fail.
    let lines = |tree: &Path, cache: &str, mode: &str, n: usize, ok: bool| -> Vec<String> {
        // An edit to the root each build, so the build cache misses and the
        // check runs; the memo, keyed by the units' names, stays.
        std::fs::write(tree.join("test_planted.lsc"), format!("// build {cache} {n}\n{ROOT}")).unwrap();
        let out = dir.join(format!("{cache}-{n}"));
        let built = command_in(
            own_lsc(),
            tree,
            &[
                "build",
                "--dev",
                "--reached-only",
                "--timings",
                "test_planted.lsc",
                "-o",
                out.to_str().unwrap(),
            ],
            &dir.join(cache),
            &[("LSC_REACHED_CHECK", mode)],
        );
        assert_eq!(built.status.success(), ok, "{cache} build {n} ({mode}): {}", shown(&built));
        reached_lines(&text(&built.stderr))
    };
    let auto_lines =
        |all: Vec<String>| -> Vec<String> { all.into_iter().filter(|l| l.contains("(auto)")).collect() };
    let clean = tree_of("clean", "");
    assert_eq!(lines(&clean, "cache-clean", "auto", 1, true), vec!["lsc reached check (auto)"]);
    assert_eq!(lines(&clean, "cache-clean", "auto", 2, true), vec!["lsc reached check (auto) memo"]);
    // An error only the full check sees.
    let unreached = tree_of("unreached", "unreached");
    assert_eq!(
        lines(&unreached, "cache-unreached", "auto", 1, true),
        vec!["lsc reached check (auto)", "lsc reached check (auto) refused", "lsc reached check (reached)"]
    );
    let marked = memos("cache-unreached");
    assert!(
        marked.len() == 1
            && marked[0].contains(" unreached ")
            && marked[0].trim_end().ends_with(" util util"),
        "the mark names and watches util alone: {marked:?}"
    );
    // The library unchanged: the reached check alone, build after build.
    assert_eq!(
        lines(&unreached, "cache-unreached", "auto", 2, true),
        vec!["lsc reached check (auto) marked util", "lsc reached check (reached)"]
    );
    assert_eq!(
        lines(&unreached, "cache-unreached", "auto", 3, true),
        vec!["lsc reached check (auto) marked util", "lsc reached check (reached)"]
    );
    // An edit to another library module: still the reached check alone.
    std::fs::write(unreached.join("other/other.lsc"), "pub fn two() -> int:\n  2 + 0\n").unwrap();
    assert_eq!(
        lines(&unreached, "cache-unreached", "auto", 4, true),
        vec!["lsc reached check (auto) marked util", "lsc reached check (reached)"]
    );
    // An edit to util that leaves the error: the full check once more,
    // which refuses, then the reached check alone again.
    let util = unreached.join("util/util.lsc");
    let text_now = std::fs::read_to_string(&util).unwrap();
    std::fs::write(&util, format!("{text_now}\n// edited\n")).unwrap();
    assert_eq!(
        lines(&unreached, "cache-unreached", "auto", 5, true),
        vec!["lsc reached check (auto) refused", "lsc reached check (reached)"]
    );
    assert_eq!(
        lines(&unreached, "cache-unreached", "auto", 6, true),
        vec!["lsc reached check (auto) marked util", "lsc reached check (reached)"]
    );
    // util fixed: the memo's full check passes and clears the mark.
    tree_of("unreached", "");
    assert_eq!(lines(&unreached, "cache-unreached", "auto", 7, true), vec!["lsc reached check (auto) memo"]);
    let cleared = memos("cache-unreached");
    assert!(
        cleared.len() == 1 && cleared[0].split_whitespace().count() == 2,
        "a pass leaves no mark: {cleared:?}"
    );
    assert_eq!(lines(&unreached, "cache-unreached", "auto", 8, true), vec!["lsc reached check (auto) memo"]);
    // An unreached body of util that breaks through a module it imports
    // (`base`), and is fixed there: the mark names util and watches base
    // too, so the fix takes the memo's full check, which passes and clears
    // the mark.
    let imported = tree_of("imported", "");
    let with_base =
        library("").replace("pub fn spare() -> int:\n  1\n", "pub fn spare() -> int:\n  base.three()\n");
    std::fs::write(imported.join("util/util.lsc"), format!("import base\n\n{with_base}")).unwrap();
    write_tree(&imported, &[("base/base.lsc", "pub fn three() -> int:\n  3\n")]);
    assert_eq!(lines(&imported, "cache-imported", "auto", 1, true), vec!["lsc reached check (auto)"]);
    assert_eq!(lines(&imported, "cache-imported", "auto", 2, true), vec!["lsc reached check (auto) memo"]);
    write_tree(&imported, &[("base/base.lsc", "pub fn three() -> str:\n  \"3\"\n")]);
    assert_eq!(
        lines(&imported, "cache-imported", "auto", 3, true),
        vec!["lsc reached check (auto) refused", "lsc reached check (reached)"]
    );
    let watched = memos("cache-imported");
    assert!(
        watched.len() == 1 && watched[0].trim_end().ends_with(" util base|util"),
        "the mark names util and watches base and util: {watched:?}"
    );
    assert_eq!(
        lines(&imported, "cache-imported", "auto", 4, true),
        vec!["lsc reached check (auto) marked util", "lsc reached check (reached)"]
    );
    write_tree(&imported, &[("base/base.lsc", "pub fn three() -> int:\n  3\n")]);
    assert_eq!(lines(&imported, "cache-imported", "auto", 5, true), vec!["lsc reached check (auto) memo"]);
    let fixed = memos("cache-imported");
    assert!(fixed.len() == 1 && fixed[0].split_whitespace().count() == 2, "a pass leaves no mark: {fixed:?}");
    // An error the reached check also reports: no full check and no walk
    // while it stays; the build that passes clears the mark.
    let reached = tree_of("reached", "reached");
    assert_eq!(
        auto_lines(lines(&reached, "cache-reached", "auto", 1, false)),
        vec!["lsc reached check (auto)", "lsc reached check (auto) refused"]
    );
    assert_eq!(
        auto_lines(lines(&reached, "cache-reached", "auto", 2, false)),
        vec!["lsc reached check (auto) marked"]
    );
    tree_of("reached", "");
    assert_eq!(
        lines(&reached, "cache-reached", "auto", 3, true),
        vec!["lsc reached check (auto) marked", "lsc reached check (reached)"]
    );
    assert_eq!(lines(&reached, "cache-reached", "auto", 4, true), vec!["lsc reached check (auto) memo"]);
    // `reached` writes no memo: auto's first build in that cache walks.
    assert_eq!(lines(&clean, "cache-kill", "reached", 1, true), vec!["lsc reached check (reached)"]);
    assert_eq!(lines(&clean, "cache-kill", "auto", 2, true), vec!["lsc reached check (auto)"]);
}

/// Auto's refused mark names the module that holds the refused body, from
/// the refusal's own error lines, with no rule on paths: here a path dependency's top module (`lsc/a2_dep`, path []),
/// whose body nothing reaches has a type error. The mark holds while only
/// another module changes; an edit to the dependency that leaves the error
/// retries the full check once; its fix takes the full check, which passes
/// and clears the mark.
#[test]
fn auto_marks_the_module_that_holds_a_refused_body_even_a_packages_top_module() {
    let dir = scratch("reached-mark");
    let tree = dir.join("tree");
    let mut dep = String::from("pub fn used() -> int:\n  0");
    for i in 0..19 {
        dep.push_str(&format!(" + help{i}()"));
    }
    dep.push('\n');
    for i in 0..19 {
        dep.push_str(&format!("\nfn help{i}() -> int in 0..100:\n  {i}\n"));
    }
    dep.push_str("\npub fn broken() -> int:\n  \"not an int\"\n");
    write_tree(
        &tree,
        &[
            (
                "package.lsc",
                "Package(\n  name: \"lsc/a2_mark\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: [\n    Dep(name: \"dep\", path: \"deps/dep\")\n  ]\n)\n",
            ),
            (
                "deps/dep/package.lsc",
                "Package(\n  name: \"lsc/a2_dep\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n",
            ),
            ("deps/dep/dep.lsc", dep.as_str()),
            ("other/other.lsc", "pub fn two() -> int:\n  2\n"),
        ],
    );
    let cache = dir.join("cache");
    // One build: the root edited, so the build cache misses, the lock
    // written, and the `lsc reached check (...)` lines, as `reached_lines`
    // tags them.
    let build = |n: usize| -> Vec<String> {
        std::fs::write(
            tree.join("main.lsc"),
            format!("// build {n}\nimport dep\nimport other\n\nfn main():\n  print(dep.used())\n  print(other.two())\n"),
        )
        .unwrap();
        let locked = command_in(own_lsc(), &tree, &["pkg", "lock", tree.to_str().unwrap()], &cache, &[]);
        assert!(locked.status.success(), "lock {n}: {}", shown(&locked));
        let out = dir.join(format!("out-{n}"));
        let built = command_in(
            own_lsc(),
            &tree,
            &["build", "--dev", "--reached-only", "--timings", "main.lsc", "-o", out.to_str().unwrap()],
            &cache,
            &[("LSC_REACHED_CHECK", "auto")],
        );
        assert!(built.status.success(), "build {n}: {}", shown(&built));
        reached_lines(&text(&built.stderr))
    };
    assert_eq!(
        build(1),
        vec!["lsc reached check (auto)", "lsc reached check (auto) refused", "lsc reached check (reached)"]
    );
    assert_eq!(build(2), vec!["lsc reached check (auto) marked lsc/a2_dep", "lsc reached check (reached)"]);
    // Another module edited: the mark holds.
    std::fs::write(tree.join("other/other.lsc"), "pub fn two() -> int:\n  2 + 0\n").unwrap();
    assert_eq!(build(3), vec!["lsc reached check (auto) marked lsc/a2_dep", "lsc reached check (reached)"]);
    // The dependency edited, its error left: one full check, refused.
    std::fs::write(tree.join("deps/dep/dep.lsc"), format!("{dep}\n// edited\n")).unwrap();
    assert_eq!(build(4), vec!["lsc reached check (auto) refused", "lsc reached check (reached)"]);
    assert_eq!(build(5), vec!["lsc reached check (auto) marked lsc/a2_dep", "lsc reached check (reached)"]);
    // Fixed: the memo's full check, which passes and clears the mark.
    std::fs::write(tree.join("deps/dep/dep.lsc"), dep.replace("  \"not an int\"", "  4")).unwrap();
    assert_eq!(build(6), vec!["lsc reached check (auto) memo"]);
    assert_eq!(build(7), vec!["lsc reached check (auto) memo"]);
}

/// The program's own sources are checked whole under `lsc test`: a broken function
/// no test calls is still reported where it is in the folder beside the
/// test (`foo.lsc` beside `foo.test.lsc`, the module under test), in a
/// package root's other file, or in a file named on the command line,
/// even one of an imported module. Each folder also imports a library, so
/// the reached check runs and skips what it may.
#[test]
fn a_test_still_checks_every_body_of_its_own_sources() {
    let dir = scratch("reached-own");
    let home = dir.join("cache");
    let broken = "\nfn brokenHelper() -> int:\n  \"not an int\"\n";
    // The module under test, beside its test file.
    let beside = dir.join("beside");
    write_tree(
        &beside,
        &[
            ("util/util.lsc", "pub fn used() -> int:\n  7\n"),
            (
                "foo.lsc",
                &format!(
                    "import util\n\nfn double(n: int in 0..100) -> int:\n  if util.used() > 0: n + n else: 0\n{broken}"
                ),
            ),
            ("foo.test.lsc", "describe \"foo\":\n  it \"doubles\":\n    if double(2) != 9: print(\"bad\")\n"),
        ],
    );
    let out = test_in(own_lsc(), &beside, &["foo.test.lsc"], &home, &[]);
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(!out.status.success(), "the module under test's broken helper passed: {said}");
    assert!(said.contains("foo.lsc:7"), "the module under test: {said}");
    // A package root shaped like the jobs bench: curve.lsc beside
    // curve.test.lsc, with a package.lsc.
    let package = dir.join("package");
    write_tree(
        &package,
        &[
            (
                "package.lsc",
                "Package(\n  name: \"lsc/a2_own\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: []\n)\n",
            ),
            ("geom/geom.lsc", "pub fn one() -> int:\n  1\n"),
            (
                "curve.lsc",
                &format!(
                    "import geom\n\nfn area(n: int in 0..100) -> int:\n  if geom.one() > 0: n * n else: 0\n{broken}"
                ),
            ),
            (
                "curve.test.lsc",
                "describe \"curve\":\n  it \"squares\":\n    if area(3) != 9: print(\"bad\")\n",
            ),
        ],
    );
    let out = test_in(own_lsc(), &package, &[], &home, &[]);
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(!out.status.success(), "the package's broken helper passed: {said}");
    assert!(said.contains("curve.lsc:7"), "the package root: {said}");
    // Two files named on the command line: the second, a file of the
    // imported module `util`, is checked whole; without naming it, its
    // unreached broken function is skipped and the build passes. Both under
    // the reached check, `--reached-only`'s check in the test form; the
    // plain form's full check checks every body anyway.
    let named = dir.join("named");
    write_tree(
        &named,
        &[
            ("util/util.lsc", "pub fn used() -> int:\n  7\n"),
            ("util/extra.lsc", broken),
            ("main.lsc", "import util\n\nfn main():\n  print(util.used())\n"),
        ],
    );
    let o = dir.join("o").to_str().unwrap().to_string();
    let alone = command_in(
        own_lsc(),
        &named,
        &["build", "--reached-only", "--dev", "main.lsc", "-o", &o],
        &home,
        &[("LSC_REACHED_CHECK", "reached")],
    );
    assert!(alone.status.success(), "the reached build of main.lsc alone: {}", shown(&alone));
    let both = command_in(
        own_lsc(),
        &named,
        &["build", "--reached-only", "--dev", "main.lsc", "util/extra.lsc", "-o", &o],
        &home,
        &[("LSC_REACHED_CHECK", "reached")],
    );
    assert!(!both.status.success(), "the second named file's broken function passed: {}", shown(&both));
    assert!(text(&both.stderr).contains("extra.lsc:3"), "the second named file: {}", shown(&both));
}

/// A library that holds closures, a recursive cycle, an interface value
/// and a `.test.lsc` file's tests, whose written `main` takes their
/// inferred returns: under `LSC_REACHED_ONLY=verify` each build checks
/// every body, checks the reached ones again from a fresh start, and fails
/// on any difference in what the reached functions' checks found
/// (reach_check.lsc, `reachedCompare`), so each test passing is the
/// comparison's verdict. The build's own line says how many bodies it
/// checked, and that the conservative flag was only reported.
#[test]
fn a_reached_check_equals_the_full_one_under_verify() {
    let dir = scratch("reached-verify");
    let tree = dir.join("tree");
    let lib = concat!(
        "interface Shape:\n  fn area(self) -> int\n\n",
        "struct Sq impl Shape:\n  side: int in 0..100\n  fn area(self) -> int:\n    self.side * self.side\n\n",
        "pub fn even(n: int in 0..1000) -> bool:\n  if n < 1: return true\n  odd(n - 1)\n\n",
        "pub fn odd(n: int in 0..1000) -> bool:\n  if n < 1: return false\n  even(n - 1)\n\n",
        "pub fn summed(xs: List<int>) -> int:\n  add = (a, b) => a.add(b, saturate)\n  let total = 0\n  for x in xs:\n    now total = add(total, x)\n  total\n\n",
        "pub fn boxed(side: int in 0..100) -> int:\n  s = Sq(side: side) as Shape\n  s.area()\n\n",
        "pub fn unreached(xs: List<int>) -> int:\n  pick = (a, b) => if a > b: a else: b\n  let best = 0\n  for x in xs:\n    now best = pick(best, x)\n  best\n",
    );
    write_tree(
        &tree,
        &[
            ("lib/lib.lsc", lib),
            (
                "test_lib.lsc",
                "import lib\n\nfn main():\n  print(lib.even(10))\n  print(lib.summed([1, 2, 3]))\n  print(lib.boxed(4))\n",
            ),
        ],
    );
    // A folder of `.test.lsc` files is one program with a written `main`
    // that calls each test.
    let folder = dir.join("folder");
    write_tree(
        &folder,
        &[
            ("lib/lib.lsc", lib),
            (
                "inferred.test.lsc",
                "import lib\n\ndescribe \"lib\":\n  it \"is even\":\n    if not lib.even(4): print(\"bad\")\n  it \"sums\":\n    if lib.summed([2, 2]) != 4: print(\"bad\")\n",
            ),
        ],
    );
    let home = dir.join("cache");
    let verify = [("LSC_REACHED_ONLY", "verify"), ("LSC_RUN_CACHE_LOG", "1")];
    // The build below checks anew, not as a hit of the test's build.
    // `LSC_REACHED_CHECK=auto`, the test form's check, as `lsc test` hands
    // its build child: an explicit `--reached-only` build alone is the plain
    // form, whose full check compares none (reach.lsc, `reachedVerifyOf`).
    let verify_uncached =
        [("LSC_REACHED_ONLY", "verify"), ("LSC_BUILD_CACHE", "off"), ("LSC_REACHED_CHECK", "auto")];
    // A warm run cache first, then `lsc test` under verify with the same
    // cache home: it builds each test again (a hit would start no build
    // child, so nothing would be compared), and each build's verify line
    // reaches `lsc test`'s standard error.
    let warm = test_in(own_lsc(), &tree, &[], &home, &[]);
    assert!(warm.status.success(), "the warm run: {}", shown(&warm));
    for at in [&tree, &folder] {
        let out = test_in(own_lsc(), at, &[], &home, &verify);
        assert!(out.status.success(), "the verified tests in {at:?}: {}", shown(&out));
        assert!(text(&out.stdout).contains("PASS"), "the verified tests in {at:?}: {}", shown(&out));
        let said = text(&out.stderr);
        assert!(
            said.contains("lsc test: cache off: LSC_REACHED_ONLY=verify\n"),
            "the run cache stayed on in {at:?}: {said}"
        );
        assert!(
            said.contains("lsc reached-only verify: ") && said.contains(" 0 differences"),
            "no verify line from the test builds in {at:?}: {said}"
        );
    }
    let o = dir.join("o").to_str().unwrap().to_string();
    let built = command_in(
        own_lsc(),
        &tree,
        &["build", "--reached-only", "--dev", "test_lib.lsc", "-o", &o],
        &home,
        &verify_uncached,
    );
    assert!(built.status.success(), "the verified build: {}", shown(&built));
    let err = text(&built.stderr);
    assert!(err.contains("lsc reached-only verify: ") && err.contains(" 0 differences"), "{err}");
    assert!(!err.contains(" 0 of "), "the reached check checked some library bodies: {err}");
    // A test's build child, in the form `lsc test` starts it (run.lsc,
    // `nativeWords`: no `build` word), takes `LSC_REACHED_ONLY=verify` too.
    let child = command_in(
        own_lsc(),
        &tree,
        &["--tests", "--reached-only", "test_lib.lsc", "-o", &o],
        &home,
        &verify_uncached,
    );
    assert!(child.status.success(), "the verified child build: {}", shown(&child));
    let child_err = text(&child.stderr);
    assert!(
        child_err.contains("lsc reached-only verify: ") && child_err.contains(" 0 differences"),
        "a test's build child under verify compared nothing: {child_err}"
    );
}

/// The walk's kill switch:
/// `LSC_REACHED_WALK=off` brings discovery back on both build paths, in
/// the forms `lsc build` and `lsc test` start them (a test's build child,
/// run.lsc's `nativeWords`, has no `build` word and inherits the
/// variable). `--timings` names the first step, and the log line says what found
/// the set. `lsc test` passes either way. The builds force
/// `LSC_REACHED_CHECK=reached`, since auto would send this small library to
/// the cached full check, which runs no walk.
#[test]
fn the_walk_kill_switch_reaches_both_build_paths() {
    let dir = scratch("reached-walk-off");
    let tree = dir.join("tree");
    write_tree(
        &tree,
        &[
            ("lib/lib.lsc", "pub fn used() -> int:\n  3\n\npub fn dead() -> int:\n  4\n"),
            ("test_lib.lsc", "import lib\n\nfn main():\n  print(lib.used())\n"),
        ],
    );
    let home = dir.join("cache");
    let o = dir.join("o").to_str().unwrap().to_string();
    let forms: [&[&str]; 2] = [
        &["build", "--reached-only", "--dev", "--timings", "test_lib.lsc", "-o", &o],
        &["--tests", "--reached-only", "--timings", "test_lib.lsc", "-o", &o],
    ];
    for words in forms {
        for (mode, step, found) in [
            (None, "reached-walk", "found by the walk"),
            (Some("off"), "reached-discovery", "found by discovery"),
        ] {
            // The reached check itself, whose step 1 the switch picks: under
            // auto this two-body library (the walk reaches 1 of 2, over
            // `reachedAutoShare`) takes the cached full check, which has no
            // step 1.
            let mut extra = vec![("LSC_BUILD_CACHE", "off"), ("LSC_REACHED_CHECK", "reached")];
            if let Some(m) = mode {
                extra.push(("LSC_REACHED_WALK", m));
            }
            let out = command_in(own_lsc(), &tree, words, &home, &extra);
            assert!(out.status.success(), "{words:?} {mode:?}: {}", shown(&out));
            let err = text(&out.stderr);
            assert!(
                err.contains(step) && err.contains(found),
                "{words:?} {mode:?}: no `{step}` or `{found}`: {err}"
            );
        }
    }
    for extra in [&[][..], &[("LSC_REACHED_WALK", "off")][..]] {
        let out = test_in(own_lsc(), &tree, &[], &home, extra);
        assert!(out.status.success(), "lsc test {extra:?}: {}", shown(&out));
    }
}

/// A type error in a library body the test reaches fails the test with the
/// same error as the full check gives (`LSC_REACHED_ONLY=off`): the reached
/// check stands aside on any error and the full check's is reported.
#[test]
fn a_reached_error_is_reported_as_the_full_check_reports_it() {
    let dir = scratch("reached-error");
    let tree = dir.join("tree");
    write_tree(
        &tree,
        &[
            ("util/util.lsc", "pub fn used() -> int:\n  \"not an int\"\n\npub fn other() -> int:\n  1\n"),
            ("test_err.lsc", "import util\n\nfn main():\n  print(util.used())\n"),
        ],
    );
    let home = dir.join("cache");
    let error_line = |o: &Output| -> String {
        format!("{}{}", text(&o.stdout), text(&o.stderr))
            .lines()
            .find(|line| line.contains(": error: "))
            .unwrap_or("")
            .to_string()
    };
    let cut = test_in(own_lsc(), &tree, &[], &home, &[]);
    let whole = test_in(own_lsc(), &tree, &[], &home, &[("LSC_REACHED_ONLY", "off")]);
    assert!(!cut.status.success() && !whole.status.success(), "{}\n{}", shown(&cut), shown(&whole));
    assert!(error_line(&whole).contains("util/util.lsc:2"), "{}", shown(&whole));
    assert_eq!(error_line(&cut), error_line(&whole));
}

/// A test that ends with lsc/testing's `TestSkipped` (`testing.skip(why)`)
/// is a skip, counted apart and shown in normal output: an `it` block as
/// `  SKIP <name>: <why>` under its build's verdict, a test program as its
/// own `SKIP` verdict. A skip is no failure, so a run whose only other
/// tests pass exits 0. Nothing else is a skip: a passing `it` still
/// passes, and an error struct of a program's own named `TestSkipped`
/// still fails, ending a test program or an `it` block.
#[test]
fn a_test_that_skips_is_counted_and_shown_as_a_skip() {
    let dir = scratch("skip");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("cases")).unwrap();
    std::fs::write(
        tree.join("cases/skips.test.lsc"),
        "import lsc/testing\n\ndescribe \"skips\":\n  it \"passes\":\n    testing.expect(1 + 1 == 2, \"sums\")!\n\n  it \"skips here\":\n    testing.skip(\"needs a thing this host lacks\")!\n",
    )
    .unwrap();
    std::fs::write(
        tree.join("test_program_skips.lsc"),
        "import lsc/testing\n\nfn main() -> null | testing.TestSkipped:\n  testing.skip(\"no node here\")!\n  null\n",
    )
    .unwrap();
    std::fs::write(tree.join("test_passes.lsc"), PASS).unwrap();
    let output = test_in(own_lsc(), &tree, &["--jobs", "1"], &dir.join("cache"), &[]);
    let printed = shown(&output);
    assert_eq!(output.status.code(), Some(0), "a skip is no failure:\n{printed}");
    let stdout = text(&output.stdout);
    assert!(stdout.contains("\n  SKIP skips skips here: needs a thing this host lacks\n"), "{printed}");
    assert!(stdout.contains("SKIP test_program_skips.lsc (no node here, "), "{printed}");
    assert!(stdout.contains("PASS test_passes.lsc ("), "{printed}");
    assert!(stdout.contains("\n2 passed, 0 failed, 2 skipped ("), "{printed}");

    // A program's own `TestSkipped` is its error, not lsc/testing's: a
    // failure, as before.
    let own = dir.join("own");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("test_own.lsc"),
        "error struct TestSkipped:\n  message: str\n\nfn main() -> null | TestSkipped:\n  TestSkipped(message: \"mine\")!\n  null\n",
    )
    .unwrap();
    // So is an `it` block's: its build fails.
    std::fs::create_dir_all(own.join("cases")).unwrap();
    std::fs::write(
        own.join("cases/own.test.lsc"),
        "error struct TestSkipped:\n  message: str\n\ndescribe \"own\":\n  it \"ends with its own struct\":\n    TestSkipped(message: \"mine\")!\n",
    )
    .unwrap();
    let mine = test_in(own_lsc(), &own, &["--jobs", "1"], &dir.join("cache"), &[]);
    let printed = shown(&mine);
    assert_eq!(mine.status.code(), Some(1), "a program's own error fails:\n{printed}");
    let stdout = text(&mine.stdout);
    assert!(stdout.contains("FAIL test_own.lsc ("), "{printed}");
    assert!(stdout.contains("FAIL cases ("), "{printed}");
    assert!(!stdout.contains("SKIP"), "{printed}");
    assert!(stdout.contains("\n0 passed, 2 failed ("), "{printed}");
}

/// A run's load turns (tester.lsc, `testLoadsAtOnce`) go back: with one
/// turn (`LSC_TEST_LOADS=1`) and four tests at once, six tests that import
/// a module that isn't there (each misses the cache and fails in its
/// build) all fail; six passing tests then build; and on a third run the
/// six, each now a run-cache hit, all pass. `buildNativeTest` takes and
/// gives the turn in one place each, around `testLoadPhase`, so no path
/// inside it (a failed read, a refusal, no key, a hit, a miss) can keep
/// one; this test runs the miss and the hit. A turn kept would leave every
/// later test waiting for it until `LIMIT`.
#[test]
fn a_run_s_load_turns_go_back_after_misses_and_hits() {
    let dir = scratch("load-turns");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    let home = dir.join("cache");
    let one = [("LSC_TEST_LOADS", "1")];
    for i in 0..6 {
        std::fs::write(tree.join(format!("test_broken_{i}.lsc")), BROKEN_IMPORT).unwrap();
    }
    let broken = test_in(own_lsc(), &tree, &["--jobs", "4"], &home, &one);
    let out = text(&broken.stdout);
    assert!(!broken.status.success(), "{out}");
    assert!(out.contains("0 passed, 6 failed"), "{out}{}", text(&broken.stderr));
    for i in 0..6 {
        std::fs::remove_file(tree.join(format!("test_broken_{i}.lsc"))).unwrap();
        std::fs::write(tree.join(format!("test_pass_{i}.lsc")), PASS).unwrap();
    }
    let built = test_in(own_lsc(), &tree, &["--jobs", "4"], &home, &one);
    assert!(built.status.success(), "{}{}", text(&built.stdout), text(&built.stderr));
    let hits = test_in(own_lsc(), &tree, &["--jobs", "4"], &home, &one);
    let out = text(&hits.stdout);
    assert!(hits.status.success(), "{out}{}", text(&hits.stderr));
    assert!(out.contains("6 passed, 0 failed") && !out.contains("built in"), "{out}");
}

/// `lsc test` keeps discovery's parse facts between runs
/// (compiler/lsc/discovery_facts.lsc): over a folder build of four test
/// files and two test programs, `--list --shard 1/2` lists the same with
/// the facts off (`LSC_TEST_FACTS=off`, which leaves no facts folder),
/// cold (which writes one facts file) and warm (which learns nothing and
/// so leaves the file as it was). A run given a copy of that folder
/// through `LSC_TEST_FACTS_READ`, with a cache home of its own, lists the
/// same, writes nothing there (every text is a hit) and leaves the copy
/// as it was.
#[test]
fn lsc_test_keeps_discovery_facts() {
    let dir = scratch("discovery-facts");
    let tree = dir.join("tree");
    let build = tree.join("cases");
    std::fs::create_dir_all(&build).unwrap();
    for i in 0..4 {
        std::fs::write(
            build.join(format!("c{i}.test.lsc")),
            format!("describe \"c{i}\":\n  it \"one\":\n    pass\n\n  it \"two\":\n    pass\n"),
        )
        .unwrap();
    }
    std::fs::write(tree.join("test_a.lsc"), PASS).unwrap();
    std::fs::write(tree.join("test_b.lsc"), PASS).unwrap();
    let list = ["--list", "--shard", "1/2"];
    let off_home = dir.join("off");
    let off = test_in(own_lsc(), &tree, &list, &off_home, &[("LSC_TEST_FACTS", "off")]);
    assert!(off.status.success(), "{}{}", text(&off.stdout), text(&off.stderr));
    assert!(!off_home.join("lsc/test-facts").exists(), "the kill switch writes no facts");
    let home = dir.join("cache");
    let cold = test_in(own_lsc(), &tree, &list, &home, &[]);
    assert!(cold.status.success(), "{}{}", text(&cold.stdout), text(&cold.stderr));
    assert_eq!(text(&cold.stdout), text(&off.stdout), "cold lists what off lists");
    let folder = home.join("lsc/test-facts");
    let files: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 1, "one facts file, and no temporary one: {files:?}");
    let written = std::fs::read(&files[0]).unwrap();
    let stamp = |path: &Path| {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(path).unwrap();
        (meta.ino(), meta.mtime(), meta.mtime_nsec())
    };
    let before = stamp(&files[0]);
    let warm = test_in(own_lsc(), &tree, &list, &home, &[]);
    assert!(warm.status.success(), "{}{}", text(&warm.stdout), text(&warm.stderr));
    assert_eq!(text(&warm.stdout), text(&off.stdout), "warm lists what off lists");
    assert_eq!(std::fs::read(&files[0]).unwrap(), written, "a warm run writes nothing");
    assert_eq!(
        stamp(&files[0]),
        before,
        "a warm run learns nothing, so it neither renames nor rewrites the file"
    );
    let copy = dir.join("copy");
    std::fs::create_dir_all(&copy).unwrap();
    let name = files[0].file_name().unwrap();
    std::fs::write(copy.join(name), &written).unwrap();
    let pull_home = dir.join("pull");
    let read = [("LSC_TEST_FACTS_READ", copy.to_str().unwrap())];
    let pull = test_in(own_lsc(), &tree, &list, &pull_home, &read);
    assert!(pull.status.success(), "{}{}", text(&pull.stdout), text(&pull.stderr));
    assert_eq!(text(&pull.stdout), text(&off.stdout), "a run given the copy lists what off lists");
    assert!(!pull_home.join("lsc/test-facts").exists(), "every text a hit: nothing written");
    assert_eq!(std::fs::read(copy.join(name)).unwrap(), written, "the copy is only read");
}

/// A test that parses but fails in its build: it imports a module that isn't there.
const BROKEN_IMPORT: &str = "import no_such_module_here\n\nfn main():\n  print(\"never\")\n";

/// A test file of the folder build `blocks` whose one test takes
/// `$TMPDIR/shared-marker` for itself: it writes its name there, waits
/// 1.5 s, reads it back and fails where another file wrote it in between,
/// as two files of one folder that share a temp path would at once.
fn claims_tmp(name: &str) -> String {
    format!(
        "import lsc/testing\n\ndescribe \"{name}\" [clock, env, fs.read, fs.write]:\n  it \"has the temp path to itself\":\n    path = env.tempDir() + \"/shared-marker\"\n    await fs.writeText(path, \"{name}\")!\n    await clock.sleepMs(1500)\n    got <= fs.readTextStrict(path)!\n    testing.expect(got == \"{name}\", f'another file wrote ${{path}}: ${{got}}')!\n    _ <= fs.remove(path)\n"
    )
}

/// A folder whose deps.lsc says `// lsc test: parallel` runs its test
/// files at once, each with a TMPDIR of its own (compiler/lsc/tester.lsc,
/// `testRunFilesParallel`): two files that each take one path under
/// TMPDIR for 1.5 s pass, though lsc test's own TMPDIR is one folder, and
/// leave nothing in it. Run one after another (`LSC_TEST_FILES=serial`,
/// the kill switch) they pass too. Given one TMPDIR at once they would
/// fail: that is the case this guards.
#[test]
fn files_at_once_each_get_a_tmpdir_of_their_own() {
    let dir = scratch("files-at-once-tmp");
    let tree = dir.join("tree");
    let shared = dir.join("tmp");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(tree.join("blocks/deps.lsc"), "// lsc test: parallel\n[]\n").unwrap();
    std::fs::write(tree.join("blocks/a.test.lsc"), claims_tmp("a")).unwrap();
    std::fs::write(tree.join("blocks/b.test.lsc"), claims_tmp("b")).unwrap();
    let home = dir.join("cache");
    let tmp = shared.to_str().unwrap();
    let ran = test_in(own_lsc(), &tree, &["--jobs", "4", "blocks"], &home, &[("TMPDIR", tmp)]);
    assert!(ran.status.success(), "{}", shown(&ran));
    assert!(text(&ran.stdout).contains("2 passed, 0 failed"), "{}", shown(&ran));
    let left: Vec<_> = std::fs::read_dir(&shared).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(
        !left.iter().any(|n| n.to_string_lossy().starts_with("lsc-test-file-") || n == "shared-marker"),
        "left in TMPDIR: {left:?}"
    );
    let serial = test_in(
        own_lsc(),
        &tree,
        &["--jobs", "4", "blocks"],
        &home,
        &[("TMPDIR", tmp), ("LSC_TEST_FILES", "serial")],
    );
    assert!(serial.status.success(), "{}", shown(&serial));
}

/// A file's run under the opt-in sees a TMPDIR of its own, inside lsc
/// test's; without the line in the folder's manifest, or with
/// `LSC_TEST_FILES=serial` or `--jobs 1`, the build runs once, with the
/// one TMPDIR of that run, inside lsc test's (`testRunOnce`), which both
/// files see.
#[test]
fn files_at_once_only_where_the_folder_asks_and_the_switch_allows() {
    let dir = scratch("files-at-once-switch");
    let tree = dir.join("tree");
    let shared = dir.join("tmp");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    let says = "describe \"t\" [env, log]:\n  it \"says its tmp\":\n    log(\"tmp=\" + env.tempDir())\n";
    std::fs::write(tree.join("blocks/a.test.lsc"), says).unwrap();
    std::fs::write(tree.join("blocks/b.test.lsc"), says.replace("\"t\"", "\"u\"")).unwrap();
    let home = dir.join("cache");
    let tmp = shared.to_str().unwrap();
    let run_prefix = format!("tmp={tmp}/lt-");
    let one_run = |got: Vec<String>, out: &Output| {
        assert_eq!(got.len(), 2, "{}", shown(out));
        assert!(got[0].starts_with(&run_prefix), "{got:?}");
        assert_eq!(got[0], got[1], "one run, one TMPDIR: {got:?}");
    };
    let tmps = |out: &Output| -> Vec<String> {
        text(&out.stdout)
            .lines()
            .filter(|l| l.trim_start().starts_with("tmp="))
            .map(|l| format!("{}\n", l.trim_start()))
            .collect()
    };
    // No line: one run, that run's TMPDIR.
    std::fs::write(tree.join("blocks/deps.lsc"), "[]\n").unwrap();
    let plain = test_in(own_lsc(), &tree, &["--verbose", "--jobs", "4", "blocks"], &home, &[("TMPDIR", tmp)]);
    assert!(plain.status.success(), "{}", shown(&plain));
    one_run(tmps(&plain), &plain);
    // The line: each file its own.
    std::fs::write(tree.join("blocks/deps.lsc"), "// lsc test: parallel\n[]\n").unwrap();
    let at_once =
        test_in(own_lsc(), &tree, &["--verbose", "--jobs", "4", "blocks"], &home, &[("TMPDIR", tmp)]);
    assert!(at_once.status.success(), "{}", shown(&at_once));
    let got = tmps(&at_once);
    assert_eq!(got.len(), 2, "{}", shown(&at_once));
    let prefix = format!("tmp={tmp}/lsc-test-file-");
    assert!(got.iter().all(|l| l.starts_with(&prefix)), "{got:?}");
    assert_ne!(got[0], got[1], "{got:?}");
    // The kill switches: one run, that run's TMPDIR.
    let off = test_in(
        own_lsc(),
        &tree,
        &["--verbose", "--jobs", "4", "blocks"],
        &home,
        &[("TMPDIR", tmp), ("LSC_TEST_FILES", "serial")],
    );
    assert!(off.status.success(), "{}", shown(&off));
    one_run(tmps(&off), &off);
    let one = test_in(own_lsc(), &tree, &["--verbose", "--jobs", "1", "blocks"], &home, &[("TMPDIR", tmp)]);
    assert!(one.status.success(), "{}", shown(&one));
    one_run(tmps(&one), &one);
}

/// Files at once print in file order, whatever order they end in: here
/// a.test.lsc's failing test waits 1.5 s, so b.test.lsc's failure ends
/// first, and a's failure still prints first. The output and status are
/// the same as the build's one run (`LSC_TEST_FILES=serial`, and `--jobs
/// 1`), each failure with its file and test, and under `--file-times` the
/// same as that flag's runs one after another, the times left out.
#[test]
fn files_at_once_print_in_file_order_as_one_run_does() {
    let dir = scratch("files-at-once-order");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::write(tree.join("blocks/deps.lsc"), "// lsc test: parallel\n[]\n").unwrap();
    std::fs::write(
        tree.join("blocks/a.test.lsc"),
        "import lsc/testing\n\ndescribe \"a\" [clock]:\n  it \"passes\":\n    pass\n\n  it \"fails late\":\n    await clock.sleepMs(1500)\n    testing.expect(false, \"a fails\")!\n",
    )
    .unwrap();
    std::fs::write(
        tree.join("blocks/b.test.lsc"),
        "import lsc/testing\n\ndescribe \"b\":\n  it \"fails at once\":\n    testing.expect(false, \"b fails\")!\n",
    )
    .unwrap();
    std::fs::write(tree.join("blocks/c.test.lsc"), "describe \"c\":\n  it \"passes\":\n    pass\n").unwrap();
    let home = dir.join("cache");
    let serial_env = [("LSC_TEST_FILES", "serial")];
    // A first run builds, so no later line says `built in`.
    let _ = test_in(own_lsc(), &tree, &["--jobs", "4", "blocks"], &home, &serial_env);
    for extra in [&[][..], &["--file-times"][..]] {
        let words: Vec<&str> = extra.iter().copied().chain(["--jobs", "4", "blocks"]).collect();
        let at_once = test_in(own_lsc(), &tree, &words, &home, &[]);
        let serial = test_in(own_lsc(), &tree, &words, &home, &serial_env);
        assert_eq!(at_once.status.code(), Some(1), "{}", shown(&at_once));
        let out = text(&at_once.stdout);
        let a = out.find("a fails").unwrap_or_else(|| panic!("{out}"));
        let b = out.find("b fails").unwrap_or_else(|| panic!("{out}"));
        assert!(a < b, "a's failure is not first:\n{out}");
        assert!(out.contains("FAIL blocks/a.test.lsc:"), "{out}");
        assert!(out.contains("2 passed, 2 failed"), "{out}");
        assert_eq!(shown(&at_once), shown(&serial), "at once vs one after another, {extra:?}");
        if extra.is_empty() {
            let one: Vec<&str> = ["--jobs", "1", "blocks"].to_vec();
            let jobs_one = test_in(own_lsc(), &tree, &one, &home, &[]);
            let serial_one = test_in(own_lsc(), &tree, &one, &home, &serial_env);
            assert_eq!(shown(&jobs_one), shown(&serial_one), "--jobs 1");
            assert_eq!(shown(&at_once), shown(&jobs_one), "at once vs --jobs 1");
        }
    }
}

/// The seconds a `--file-times` line gives `file`, as `  file <file>: 2.1 s`
/// or `  file <file>: 980 ms`; None where there is no such line.
fn file_seconds(stdout: &str, file: &str) -> Option<f64> {
    let prefix = format!("  file {file}: ");
    let line = stdout.lines().find(|l| l.starts_with(&prefix))?;
    let time = &line[prefix.len()..];
    if let Some(ms) = time.strip_suffix(" ms") {
        return ms.parse::<f64>().ok().map(|m| m / 1000.0);
    }
    time.strip_suffix(" s")?.parse::<f64>().ok()
}

/// Files at once share the test's one `--timeout`: each starts with what
/// is left of it. Here, two at once, a and b each take 2 s and pass, so c,
/// which hangs, starts about 2 s in with about 2 s left of the 4 s limit:
/// it is killed about 2 s after it starts (its file time well under the
/// whole limit), the build's verdict is `timed out`, the limit's note
/// follows its output, and the counts are a's and b's passes and c's
/// failure. Under `--jobs 1` the build runs once, as without the line, and
/// times out the same way.
#[test]
fn files_at_once_share_the_one_limit() {
    let dir = scratch("files-at-once-limit");
    let tree = dir.join("tree");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::write(tree.join("blocks/deps.lsc"), "// lsc test: parallel\n[]\n").unwrap();
    let takes = |name: &str, ms: u32| {
        format!("describe \"{name}\" [clock]:\n  it \"takes {ms} ms\":\n    await clock.sleepMs({ms})\n")
    };
    std::fs::write(tree.join("blocks/a.test.lsc"), takes("a", 2000)).unwrap();
    std::fs::write(tree.join("blocks/b.test.lsc"), takes("b", 2000)).unwrap();
    std::fs::write(tree.join("blocks/c.test.lsc"), takes("c", 60000)).unwrap();
    let home = dir.join("cache");
    // A first run builds, so the timed runs start at once.
    let _ = test_in(own_lsc(), &tree, &["--jobs", "2", "--timeout", "4s", "blocks"], &home, &[]);
    let started = Instant::now();
    let ran =
        test_in(own_lsc(), &tree, &["--file-times", "--jobs", "2", "--timeout", "4s", "blocks"], &home, &[]);
    let took = started.elapsed();
    let out = text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(1), "{}", shown(&ran));
    assert!(out.contains("FAIL blocks (timed out after 4s"), "{out}");
    assert!(out.contains("[lsc test: the test ran past its 4s limit"), "{out}");
    assert!(out.contains("2 passed, 1 failed"), "{out}");
    let c = file_seconds(&out, "blocks/c.test.lsc").unwrap_or_else(|| panic!("no time for c:\n{out}"));
    assert!(c < 3.2, "c ran {c} s: it had the whole limit, not what was left of it\n{out}");
    assert!(took < Duration::from_secs(10), "the run took {took:?}, past about one limit\n{out}");
    let one = test_in(own_lsc(), &tree, &["--jobs", "1", "--timeout", "4s", "blocks"], &home, &[]);
    let out = text(&one.stdout);
    assert_eq!(one.status.code(), Some(1), "{}", shown(&one));
    assert!(out.contains("FAIL blocks (timed out after 4s"), "{out}");
    assert!(out.contains("[lsc test: the test ran past its 4s limit"), "{out}");
}

/// A test file that holds `$LIVE_DIR/<name>` for 1.5 s and fails where it
/// sees more than `$LIVE_MOST` names there: the tests and file runs going
/// at once.
fn counts_live(name: &str) -> String {
    format!(
        "import lsc/testing\n\ndescribe \"{name}\" [clock, env, fs.read, fs.write]:\n  it \"sees few at once\":\n    dir = env.getRaw(\"LIVE_DIR\")?.textLossy() ?: \"\"\n    most = int.parse(env.getRaw(\"LIVE_MOST\")?.textLossy() ?: \"0\")!\n    path = dir + \"/{name}\"\n    await fs.writeText(path, \"x\")!\n    await clock.sleepMs(1500)\n    names <= fs.list(dir)!\n    _ <= fs.remove(path)\n    testing.expect(names.length() <= most, f'${{names.length()}} live at once')!\n"
    )
}

/// An opted-in folder's file runs take slots from the run's jobs, which
/// LSC_JOBS caps at its cores, beside the other tests: with LSC_JOBS=2 and
/// `--jobs 4`, a plain folder's test and a three-file opted-in folder never
/// have more than two tests or file runs going at once. Without LSC_JOBS,
/// `--jobs 4` lets all four go at once, which the same files see. (Where
/// the caller gives LSC_CPU_WORKERS, LSC_JOBS caps neither the tests nor
/// the file runs, as `childrenAtOnce` has it.)
#[test]
fn files_at_once_take_the_runs_slots() {
    let dir = scratch("files-at-once-slots");
    let tree = dir.join("tree");
    let live = dir.join("live");
    std::fs::create_dir_all(tree.join("blocks")).unwrap();
    std::fs::create_dir_all(tree.join("plain")).unwrap();
    std::fs::create_dir_all(&live).unwrap();
    std::fs::write(tree.join("blocks/deps.lsc"), "// lsc test: parallel\n[]\n").unwrap();
    for name in ["a", "b", "c"] {
        std::fs::write(tree.join(format!("blocks/{name}.test.lsc")), counts_live(name)).unwrap();
    }
    std::fs::write(tree.join("plain/p.test.lsc"), counts_live("p")).unwrap();
    let home = dir.join("cache");
    let live_dir = live.to_str().unwrap();
    let words = ["--jobs", "4", "blocks", "plain"];
    let _ = test_in(own_lsc(), &tree, &words, &home, &[("LIVE_DIR", live_dir), ("LIVE_MOST", "99")]);
    let capped = test_in(
        own_lsc(),
        &tree,
        &words,
        &home,
        // LSC_CPU_WORKERS empty, as unset: a caller's own workers leave
        // `--jobs` uncapped (`childrenAtOnce`), and a host reservation's
        // harness sets them in this process (support/pick_jobs.rs).
        &[("LIVE_DIR", live_dir), ("LIVE_MOST", "2"), ("LSC_JOBS", "2"), ("LSC_CPU_WORKERS", "")],
    );
    assert!(capped.status.success(), "{}", shown(&capped));
    assert!(text(&capped.stdout).contains("4 passed, 0 failed"), "{}", shown(&capped));
    let open = test_in(own_lsc(), &tree, &words, &home, &[("LIVE_DIR", live_dir), ("LIVE_MOST", "2")]);
    assert_eq!(open.status.code(), Some(1), "four at once were not seen:\n{}", shown(&open));
    assert!(text(&open.stdout).contains("live at once"), "{}", shown(&open));
}

/// Two opted-in folders under LSC_JOBS=2 hold both of the run's slots, one
/// each, so neither folder's second file-run worker ever gets one. Each
/// folder's first worker still runs all its files on its own slot, and the
/// waiting worker ends once they are taken (`fileRunSlot`): the run
/// finishes, all four tests passing, well within two minutes. Before, each
/// waiting worker held a file while it waited, so both tests waited on
/// each other until a signal.
#[test]
fn files_at_once_never_wait_for_a_slot_holding_a_file() {
    let dir = scratch("files-at-once-no-hang");
    let tree = dir.join("tree");
    let sleeps =
        |name: &str| format!("describe \"{name}\" [clock]:\n  it \"waits\":\n    await clock.sleepMs(500)\n");
    for folder in ["x", "y"] {
        std::fs::create_dir_all(tree.join(folder)).unwrap();
        std::fs::write(tree.join(format!("{folder}/deps.lsc")), "// lsc test: parallel\n[]\n").unwrap();
        for file in ["a", "b"] {
            let path = tree.join(format!("{folder}/{file}.test.lsc"));
            std::fs::write(path, sleeps(&format!("{folder}{file}"))).unwrap();
        }
    }
    let home = dir.join("cache");
    let mut command = Command::new(own_lsc());
    command
        .arg("test")
        .args(["--jobs", "4", "x", "y"])
        .current_dir(&tree)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    environment(&mut command, &home);
    command.env("LSC_JOBS", "2").env("LSC_CPU_WORKERS", "");
    let mut child = command.spawn().unwrap();
    let started = Instant::now();
    let bound = Duration::from_secs(120);
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > bound {
            let _ = child.kill();
            let out = child.wait_with_output().unwrap();
            panic!("lsc test still ran after {bound:?}: a file run waits for a slot\n{}", shown(&out));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", shown(&out));
    assert!(text(&out.stdout).contains("4 passed, 0 failed"), "{}", shown(&out));
}

/// Snapshot a directory tree recursively (relative paths, sizes and mtimes)
/// so a read-layer test can verify `lsc test` never writes or touches it.
fn test_layer_tree_state(root: &Path) -> Vec<(String, u64, i64, i64)> {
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

fn test_chmod_dirs(root: &Path, dir_mode: u32) {
    use std::os::unix::fs::PermissionsExt;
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

/// `lsc test` validates `LSC_RUN_CACHE_READ` once per invocation, refuses an
/// own-user or relative folder with one warning line, leaves a read-only
/// (`0555`) layer untouched, respects `LSC_RUN_CACHE=off`, and keeps identical
/// pass/fail verdicts (including a failing test).
#[test]
fn test_run_cache_read_layer_admission_and_verdicts() {
    use std::os::unix::fs::MetadataExt;
    let dir = scratch("test-run-layer");
    let tree = dir.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(tree.join("test_pass.lsc"), "fn main[log]():\n  log(\"pass-ok\")\n").unwrap();
    std::fs::write(tree.join("test_fail.lsc"), "fn main[proc]():\n  proc.exit(1)\n").unwrap();

    let filled_home = dir.join("filled-cache");
    let warm = test_in(own_lsc(), &tree, &[], &filled_home, &[]);
    assert_eq!(warm.status.code(), Some(1), "{}", shown(&warm));
    assert!(text(&warm.stdout).contains("1 passed, 1 failed"), "{}", shown(&warm));
    assert!(text(&warm.stdout).contains("PASS test_pass.lsc"), "{}", shown(&warm));
    assert!(text(&warm.stdout).contains("FAIL test_fail.lsc"), "{}", shown(&warm));

    let layer = filled_home.join("lsc/run");
    assert!(layer.is_dir(), "expected populated run cache at {}", layer.display());
    test_chmod_dirs(&layer, 0o555);
    let before = test_layer_tree_state(&layer);
    let layer_str = layer.to_str().unwrap().to_string();

    for given in [layer_str.as_str(), "relative/run"] {
        let fresh_home = dir.join("fresh-cache");
        let _ = std::fs::remove_dir_all(&fresh_home);
        let out = test_in(
            own_lsc(),
            &tree,
            &[],
            &fresh_home,
            &[("LSC_RUN_CACHE_READ", given), ("LSC_RUN_CACHE_LOG", "1")],
        );
        assert_eq!(out.status.code(), Some(1), "{given}: {}", shown(&out));
        assert!(text(&out.stdout).contains("1 passed, 1 failed"), "{given}: {}", shown(&out));
        assert!(text(&out.stdout).contains("PASS test_pass.lsc"), "{given}: {}", shown(&out));
        assert!(text(&out.stdout).contains("FAIL test_fail.lsc"), "{given}: {}", shown(&out));
        let err = text(&out.stderr);
        let warnings: Vec<&str> = err.lines().filter(|line| line.contains("LSC_RUN_CACHE_READ=")).collect();
        assert_eq!(warnings.len(), 1, "{given}: one warning line: {err}");
        assert!(warnings[0].contains("is not used"), "{given}: {}", warnings[0]);
        if given == layer_str {
            assert!(warnings[0].contains("this user owns"), "{}", warnings[0]);
        }
        assert_eq!(test_layer_tree_state(&layer), before, "{given}: layer was modified");
    }

    // `LSC_RUN_CACHE=off` ignores `LSC_RUN_CACHE_READ` with zero warning.
    let off_home = dir.join("off-cache");
    let off = test_in(
        own_lsc(),
        &tree,
        &[],
        &off_home,
        &[("LSC_RUN_CACHE", "off"), ("LSC_RUN_CACHE_READ", layer_str.as_str()), ("LSC_RUN_CACHE_LOG", "1")],
    );
    assert_eq!(off.status.code(), Some(1), "{}", shown(&off));
    assert!(text(&off.stdout).contains("1 passed, 1 failed"), "{}", shown(&off));
    assert!(!text(&off.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&off));
    assert_eq!(test_layer_tree_state(&layer), before, "LSC_RUN_CACHE=off modified layer");

    // Another user's non-writable directory (`/usr`, unless owned by this uid)
    // opens cleanly with zero warning and keeps identical pass/fail verdicts.
    let my_uid = std::fs::metadata(&dir).unwrap().uid();
    if let Ok(usr) = std::fs::symlink_metadata("/usr")
        && usr.is_dir()
        && usr.uid() != my_uid
        && (usr.mode() & 0o022) == 0
    {
        let usr_home = dir.join("usr-cache");
        let usr_out = test_in(
            own_lsc(),
            &tree,
            &[],
            &usr_home,
            &[("LSC_RUN_CACHE_READ", "/usr"), ("LSC_RUN_CACHE_LOG", "1")],
        );
        assert_eq!(usr_out.status.code(), Some(1), "{}", shown(&usr_out));
        assert!(text(&usr_out.stdout).contains("1 passed, 1 failed"), "{}", shown(&usr_out));
        assert!(!text(&usr_out.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&usr_out));
        assert!(!text(&usr_out.stderr).contains("read layer entry refused"), "{}", shown(&usr_out));

        // Unusable private cache (`XDG_CACHE_HOME` is a regular file) with an
        // open read layer logs `private cache not used`, falls back cleanly to
        // an unkept build, and keeps identical pass/fail verdicts.
        let blocked_home = dir.join("blocked-cache-file");
        std::fs::write(&blocked_home, "not a dir\n").unwrap();
        let no_priv = test_in(own_lsc(), &tree, &[], &blocked_home, &[("LSC_RUN_CACHE_READ", "/usr")]);
        assert_eq!(no_priv.status.code(), Some(1), "{}", shown(&no_priv));
        assert!(text(&no_priv.stdout).contains("1 passed, 1 failed"), "{}", shown(&no_priv));
        assert!(!text(&no_priv.stderr).contains("LSC_RUN_CACHE_READ"), "{}", shown(&no_priv));
        assert!(text(&no_priv.stderr).contains("lsc test: private cache not used"), "{}", shown(&no_priv));
    }

    test_chmod_dirs(&layer, 0o700);
}

fn is_hex64(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// On a warm 1-line edit to a test importing an unchanged local library,
/// `lsc test` misses `lsc/run/` and its native build child (`testBuildIn`,
/// passing `--build-cache`) reuses `lsc/build/`'s incremental caches without
/// storing whole executables in `lsc/build/`, keeps passing builds quiet on
/// stderr by default, relays `lsc build: ` diagnostics under
/// `LSC_BUILD_CACHE_LOG=1`, and preserves `lsc reached-only verify: ` notes
/// under `LSC_REACHED_ONLY=verify`.
#[test]
fn warm_edit_lsc_test_hits_build_cache_and_keeps_stderr_quiet() {
    let dir = scratch("warm-edit-test-build-cache");
    let tree = dir.join("tree");
    let home = dir.join("cache");
    write_tree(
        &tree,
        &[
            (
                "helper/helper.lsc",
                "fn bump(n: int) -> int:\n  n.add(10, saturate)\n\npub fn compute(n: int) -> int:\n  bump(n).mul(2, saturate)\n",
            ),
            (
                "suite.test.lsc",
                "import helper\n\ndescribe \"helper\":\n  it \"computes v1\":\n    if helper.compute(1) != 22: print(\"bad\")\n",
            ),
        ],
    );

    // 1. Cold run without LSC_BUILD_CACHE_LOG: quiet stderr, populates lsc/build/,
    //    and stores no whole executables (`lsc2-build-cache 1`).
    let cold = test_in(own_lsc(), &tree, &[], &home, &[]);
    assert!(cold.status.success(), "cold test: {}", shown(&cold));
    assert!(text(&cold.stdout).contains("PASS . ("), "{}", shown(&cold));
    assert_eq!(text(&cold.stderr), "", "cold passing test must keep stderr quiet: {}", shown(&cold));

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
        "lsc test build child must not store whole executables (`lsc2-build-cache 1`) in lsc/build/: {exe_metas:?}"
    );

    // 2. Warm 1-line edit without LSC_BUILD_CACHE_LOG: still quiet on stderr.
    std::fs::write(
        tree.join("suite.test.lsc"),
        "import helper\n\ndescribe \"helper\":\n  it \"computes v2\":\n    if helper.compute(2) != 24: print(\"bad\")\n",
    )
    .unwrap();
    let warm_quiet = test_in(own_lsc(), &tree, &[], &home, &[]);
    assert!(warm_quiet.status.success(), "warm quiet test: {}", shown(&warm_quiet));
    assert!(text(&warm_quiet.stdout).contains("PASS . ("), "{}", shown(&warm_quiet));
    assert_eq!(
        text(&warm_quiet.stderr),
        "",
        "warm passing test must keep stderr quiet without LSC_BUILD_CACHE_LOG: {}",
        shown(&warm_quiet)
    );

    // 3. Warm 1-line edit WITH LSC_BUILD_CACHE_LOG=1: relays incremental cache hits.
    std::fs::write(
        tree.join("suite.test.lsc"),
        "import helper\n\ndescribe \"helper\":\n  it \"computes v3\":\n    if helper.compute(3) != 26: print(\"bad\")\n",
    )
    .unwrap();
    let warm_log = test_in(own_lsc(), &tree, &[], &home, &[("LSC_BUILD_CACHE_LOG", "1")]);
    assert!(warm_log.status.success(), "warm logged test: {}", shown(&warm_log));
    let log_err = text(&warm_log.stderr);
    assert!(
        log_err.contains("lsc build: executables not used: run build child\n"),
        "expected run_child log: {log_err}"
    );
    assert!(log_err.contains("lsc build: link cache hit helper"), "expected link cache hit: {log_err}");
    assert!(log_err.contains("lsc build: units cache hit"), "expected units cache hit: {log_err}");
    assert!(
        log_err.contains("lsc build: lowering cache hit helper"),
        "expected lowering cache hit: {log_err}"
    );
    assert!(log_err.contains("lsc build: encode cache: kept "), "expected encode cache hit: {log_err}");

    // 4. Warm edit WITH LSC_REACHED_ONLY=verify and LSC_BUILD_CACHE_LOG=1: relays
    //    both reached-only verify notes and build cache diagnostics cleanly.
    std::fs::write(
        tree.join("suite.test.lsc"),
        "import helper\n\ndescribe \"helper\":\n  it \"computes v4\":\n    if helper.compute(4) != 28: print(\"bad\")\n",
    )
    .unwrap();
    let verified = test_in(
        own_lsc(),
        &tree,
        &[],
        &home,
        &[("LSC_REACHED_ONLY", "verify"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(verified.status.success(), "verified test: {}", shown(&verified));
    let ver_err = text(&verified.stderr);
    assert!(
        ver_err.contains("lsc reached-only verify: ") && ver_err.contains(" 0 differences"),
        "expected reached-only verify line: {ver_err}"
    );
    assert!(
        ver_err.contains("lsc build: units cache hit"),
        "expected build cache hit under verify: {ver_err}"
    );
}

/// `lsc test` build-cache kill switches: `LSC_RUN_CACHE=off` creates neither
/// `lsc/run/` nor `lsc/build/`; `LSC_BUILD_CACHE=off` keeps `lsc/run/` exact
/// hits working while never creating or consulting `lsc/build/`.
#[test]
fn lsc_test_build_cache_respects_kill_switches() {
    let dir = scratch("test-build-cache-kill-switches");
    let tree = dir.join("tree");
    write_tree(
        &tree,
        &[("suite.test.lsc", "describe \"ks\":\n  it \"v1\":\n    if 1 + 1 != 2: print(\"bad\")\n")],
    );

    // 1. LSC_RUN_CACHE=off: neither lsc/run/ nor lsc/build/ is created.
    let home_run_off = dir.join("cache-run-off");
    let r_off = test_in(
        own_lsc(),
        &tree,
        &[],
        &home_run_off,
        &[("LSC_RUN_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(r_off.status.success(), "LSC_RUN_CACHE=off: {}", shown(&r_off));
    assert!(!home_run_off.join("lsc").join("run").exists(), "LSC_RUN_CACHE=off must not create lsc/run/");
    assert!(!home_run_off.join("lsc").join("build").exists(), "LSC_RUN_CACHE=off must not create lsc/build/");
    assert!(text(&r_off.stderr).contains("lsc build: cache off\n"), "{}", shown(&r_off));

    // 2. LSC_BUILD_CACHE=off: lsc/run/ works (cold miss then exact hit), lsc/build/ never created.
    let home_build_off = dir.join("cache-build-off");
    let b1 = test_in(
        own_lsc(),
        &tree,
        &[],
        &home_build_off,
        &[("LSC_BUILD_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(b1.status.success(), "LSC_BUILD_CACHE=off cold: {}", shown(&b1));
    assert!(text(&b1.stdout).contains("built in"), "{}", shown(&b1));
    assert!(text(&b1.stderr).contains("lsc build: cache off\n"), "{}", shown(&b1));
    assert!(home_build_off.join("lsc").join("run").is_dir(), "LSC_BUILD_CACHE=off keeps lsc/run/");
    assert!(
        !home_build_off.join("lsc").join("build").exists(),
        "LSC_BUILD_CACHE=off must not create lsc/build/"
    );

    let b2 = test_in(
        own_lsc(),
        &tree,
        &[],
        &home_build_off,
        &[("LSC_BUILD_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(b2.status.success(), "LSC_BUILD_CACHE=off hit: {}", shown(&b2));
    assert!(!text(&b2.stdout).contains("built in"), "expected lsc/run/ hit: {}", shown(&b2));
    assert!(
        !home_build_off.join("lsc").join("build").exists(),
        "LSC_BUILD_CACHE=off hit must not create lsc/build/"
    );

    // Edit test with LSC_BUILD_CACHE=off: misses lsc/run/, builds storeless, still no lsc/build/.
    std::fs::write(
        tree.join("suite.test.lsc"),
        "describe \"ks\":\n  it \"v2\":\n    if 2 + 2 != 4: print(\"bad\")\n",
    )
    .unwrap();
    let b3 = test_in(
        own_lsc(),
        &tree,
        &[],
        &home_build_off,
        &[("LSC_BUILD_CACHE", "off"), ("LSC_BUILD_CACHE_LOG", "1")],
    );
    assert!(b3.status.success(), "LSC_BUILD_CACHE=off edit: {}", shown(&b3));
    assert!(text(&b3.stderr).contains("lsc build: cache off\n"), "{}", shown(&b3));
    assert!(
        !home_build_off.join("lsc").join("build").exists(),
        "LSC_BUILD_CACHE=off edit must not create lsc/build/"
    );
}

/// When `lsc/build/` cannot be written on an `lsc test` warm edit, the test
/// still builds and passes AND relays the single build-cache store warning
/// line to stderr even without `LSC_BUILD_CACHE_LOG=1`.
#[test]
fn warm_edit_lsc_test_warns_when_build_cache_is_unwritable() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch("warm-edit-test-unwritable-build-cache");
    let tree = dir.join("tree");
    let home = dir.join("cache");
    write_tree(
        &tree,
        &[
            ("helper/helper.lsc", "pub fn val(n: int) -> int:\n  n.add(1, saturate)\n"),
            (
                "suite.test.lsc",
                "import helper\n\ndescribe \"helper\":\n  it \"v1\":\n    if helper.val(1) != 2: print(\"bad\")\n",
            ),
        ],
    );

    // 1. Cold test populates lsc/build/.
    let cold = test_in(own_lsc(), &tree, &[], &home, &[]);
    assert!(cold.status.success(), "cold test: {}", shown(&cold));
    let build_dir = home.join("lsc").join("build");
    assert!(build_dir.is_dir(), "cold test must populate lsc/build/");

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
    std::fs::write(
        tree.join("suite.test.lsc"),
        "import helper\n\ndescribe \"helper\":\n  it \"v2\":\n    if helper.val(41) != 42: print(\"bad\")\n",
    )
    .unwrap();
    let warm = test_in(own_lsc(), &tree, &[], &home, &[]);

    // Restore permissions before asserting so cleanup never leaves unwritable dirs.
    for path in &locked {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }

    assert!(warm.status.success(), "warm edit test must still succeed: {}", shown(&warm));
    assert!(text(&warm.stdout).contains("PASS . ("), "{}", shown(&warm));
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
