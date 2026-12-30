//! The warm `lsc check` of a real build server (compiler/lsc/server_check.lsc),
//! under `LSC_SERVER=on` and `LSC_CHECK_DAEMON=on`, `verify`, `auto` or unset
//! (the default, `auto`); "the unserved check" is one under
//! `LSC_CHECK_DAEMON=off`, the kill switch:
//!
//! 1. The first check runs cold and primes the server (`cold:first` in
//!    `daemon-check.log`); the next, with no edit, passes warm (`no_edits`),
//!    exit 0 and nothing printed.
//! 2. A body edit that stays valid passes warm (`fast_body_only`), exit 0 and
//!    nothing printed.
//! 3. A body edit that brings a type error falls back to the cold check
//!    (`fallback:diags` or `fallback:fns_not_native`), with the status and
//!    the bytes of a check with `LSC_CHECK_DAEMON=off`.
//! 4. The fix after it primes again (`cold:not_clean`), and the next body edit
//!    passes warm again.
//! 5. A syntax error falls back the same way (`fallback:slow_path:syntax_error`),
//!    and its fix recovers.
//! 6. A new `.lsc` file with an error, and a `package.lsc` made beside the
//!    program, fall back (`fallback:slow_path:new_or_deleted_file`,
//!    `fallback:package_changed`): the new file's error is never missed.
//! 7. A `print` in a prod check and hand-built JSON are never passed warm
//!    (`fallback:soundness_guard`): each check says what the unserved one does.
//! 8. Under `verify`, a warm pass is checked cold too (`verify:ok`), and a type
//!    error still says what the unserved check does.
//! 9. With `LSC_CHECK_DAEMON=off`, the kill switch, `lsc check` starts no
//!    server.
//! 10. A program of 40 modules: a cold check against a warm body edit, and the
//!     server's resident size, printed for the PR.
//! 11. A root-module file with a hand-built JSON site its `lsc-baselines.txt`
//!     line allows: taking the site out (a stale baseline) falls back on the
//!     guard, and editing the baseline file, which no watch sees, falls back
//!     too (`fallback:baseline_changed`); each says what the unserved check does.
//! 12. Under `verify`, a fast pass the cold check fails (made with the
//!     test-only `LSC_TEST_CHECK_DAEMON_MISS=1`, which drops check_file's
//!     diagnostics) is `verify:MISMATCH`: the cold check's bytes and status,
//!     the alarm on standard error, and the next check runs cold.
//! 13. Warm answers count toward no recycle, cold ones do: under
//!     `LSC_SERVER_RECYCLE_BUILDS=2` the server outlives many warm checks
//!     after its first, and exits after its second cold check, one whose
//!     words changed (`cold:arg_change`), each in its own process
//!     (`LSC_SERVER_FORK=off`). A forked cold check counts toward none: the
//!     server outlives three of them.
//! 14. A check that passed with a warning primes: a warm pass, under `on` and
//!     `verify`, says the cold check's warning again byte for byte; an edit of
//!     the warned file falls back (`guard=warned_file:`) and primes again.
//! 15. An edit of a clean file that brings a warning (a capability's last use
//!     taken out, a local's case, a `?:` whose value comes to be never null,
//!     an allow line naming no lint, a return type that drops null under
//!     callers in the file and another) never passes warm: under `on` and
//!     `verify` each says what the unserved check says, and `verify` finds
//!     no mismatch.
//! 16. A busy host's line (`LSC_LOADAVG_FILE`): said warm as cold, and not
//!     said once the load is gone.
//! 17. A refused fork (`LSC_SERVER_TEST_FORK=refuse`) checks cold in the
//!     server's own process: it primes, warm passes follow, and each cold
//!     check counts toward the recycle.
//! 18. A forked cold check's child killed before it hands back
//!     (`LSC_SERVER_TEST_FORK=hold:<ms>`), or a failed wait on it
//!     (`wait_error`): a failed status, never a pass; nothing primes; the
//!     child is reaped; the same server serves the next check cold. Under
//!     `verify`, an oracle's child killed so is `verify:oracle_died`, not a
//!     mismatch, and the state is dropped.
//! 19. Under `verify`, a forked oracle (`forked=1`) and one in the server's
//!     process say the same bytes and status at each step, the unserved
//!     check's.
//! 20. The soak's own count: it credits a check only with the one
//!     `daemon-check.log` line it owns (idle before and after, one new
//!     line), and says when a wait for an idle server runs out.
//! 21. The soak's eligible sites pass the guards that read a whole file
//!     (prod `print`, hand-built JSON's prefilter, flag getters, a test
//!     program's file) as the guards read them, and a fallback's guard is
//!     counted by its kind.
//! 22. `LSC_CHECK_DAEMON=auto`: on Linux with the fork on, as `on`, each
//!     cold check in a forked child; with `LSC_SERVER_FORK=off`, no check is
//!     served; a fork refused at run time answers cold, byte for byte the
//!     unserved check, primes nothing, leaves no `.check-loaded`, and the
//!     server exits after its reply, so the next check is a new server's
//!     first.
//! 23. Under `verify`, a save that lands after the warm pass and before its
//!     oracle ends is `verify:raced`, not a mismatch: the cold check's bytes
//!     and status alone, the state dropped (test hook
//!     `LSC_TEST_CHECK_DAEMON_RACE`).
//! 24. With `LSC_CHECK_DAEMON` unset, the default is `auto`: on Linux with the
//!     fork on, a check is served (its cold check forked, then warm, byte
//!     for byte the unserved check); with `LSC_SERVER_FORK=off` no check is
//!     served; a fork refused at run time answers cold, primes nothing and
//!     the server exits. macOS, where `auto` is `off`, is server_check.test.lsc's.
//!
//! Linux only: the watch is inotify's, and the resident size reads /proc.

#![cfg(target_os = "linux")]

mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cpu_limit::CheckedStatus;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    // The system's temporary folder, outside the repository, so a check
    // there is in no checkout unless the test makes one.
    let directory =
        std::env::temp_dir().join("compiler-lsc-check-daemon").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn util(body: &str) -> String {
    format!("pub fn greeting() -> str:\n  {body}\n")
}

/// `main.lsc` and `util/util.lsc` in a checkout at `directory`.
fn program(directory: &Path) {
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), "import util\n\nfn main[log]():\n  log(util.greeting())\n")
        .unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("\"hello\"")).unwrap();
}

/// The compiler under test as a file named `lsc` under `home`, since the
/// front door asks a server only for an lsc started as `lsc`.
fn lsc_named(home: &Path) -> PathBuf {
    let bin = home.join("bin");
    let lsc = bin.join("lsc");
    if !lsc.exists() {
        std::fs::create_dir_all(&bin).unwrap();
        if std::fs::hard_link(lsc_test_compiler::path(), &lsc).is_err() {
            let aside = bin.join(format!("lsc.{}", std::process::id()));
            std::fs::copy(lsc_test_compiler::path(), &aside).unwrap();
            std::fs::rename(&aside, &lsc).unwrap();
        }
    }
    lsc
}

/// A runtime folder of the test's own with a short path, since a socket's
/// path must fit `sun_path`.
fn short_run_path(home: &Path) -> PathBuf {
    let tag = home.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    PathBuf::from(format!("/tmp/lscc-{tag}"))
}

fn short_run(home: &Path) -> PathBuf {
    let run = short_run_path(home);
    std::fs::create_dir_all(&run).unwrap();
    run
}

/// `lsc <args>` in `directory` under `LSC_SERVER=on`, with the server's
/// folder and the caches under `home`, and `extra` set too. The fix that a
/// failed check runs outside CI is off, so a check never writes the
/// program it checks.
fn lsc(directory: &Path, home: &Path, args: &[&str], extra: &[(&str, &str)]) -> Output {
    for _ in 0..50 {
        let mut command = lsc_command(directory, home, args, extra);
        match command.output() {
            Ok(output) => {
                cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
            // "Text file busy": another test's fork still holds the file.
            Err(e) if e.raw_os_error() == Some(26) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => panic!("lsc did not start: {e}"),
        }
    }
    panic!("lsc did not start: its file stayed busy")
}

/// The command `lsc` runs.
fn lsc_command(directory: &Path, home: &Path, args: &[&str], extra: &[(&str, &str)]) -> Command {
    let mut command = Command::new(lsc_named(home));
    command
        .env_remove("LSC_TEST_COMPILER")
        .current_dir(directory)
        .args(args)
        .env("LSC_SERVER", "on")
        .env("LSC_SERVER_MEMORY", "64G")
        .env("LSC_FIX", "off")
        .env("XDG_RUNTIME_DIR", short_run(home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_TIMINGS_LOG", "off")
        .env("LSC_SERVER_LOG", "1")
        .env_remove("LSC_CHECK_DAEMON")
        .env_remove("LSC_SERVER_DAEMON_SHADOW_EVERY")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_BUILD_SUMMARY")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("CI")
        .env_remove("LSC_PARENT_IDENTITY")
        .env_remove("LSC_PARENT_IDENTITY_ACK")
        .envs(extra.iter().copied());
    command
}

/// The server folder's files and each `.err` and `.log`, for a failure's
/// message.
fn server_logs(home: &Path) -> String {
    let dir = short_run(home).join("lsc");
    let mut out = String::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            out.push_str(&format!("{}\n", path.display()));
            if path.extension().is_some_and(|e| e == "err" || e == "log") {
                out.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }
    out
}

/// Waits, up to 60 s, until no server under `home` is busy or resetting:
/// the prime runs after the reply, while busy.
fn wait_idle(home: &Path) {
    let _ = wait_idle_up_to(home, Duration::from_secs(60));
}

/// `wait_idle` up to `limit`: how long it waited, and whether the server was
/// idle by then.
fn wait_idle_up_to(home: &Path, limit: Duration) -> (Duration, bool) {
    let dir = short_run_path(home).join("lsc");
    let began = Instant::now();
    while began.elapsed() < limit {
        let active = std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .flatten()
                    .any(|e| e.path().extension().is_some_and(|x| x == "busy" || x == "resetting"))
            })
            .unwrap_or(false);
        if !active {
            return (began.elapsed(), true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    (began.elapsed(), false)
}

fn check_log(home: &Path) -> String {
    check_log_read(home).unwrap_or_default()
}

/// `daemon-check.log` as it is, or why it can't be read: the soak's gates
/// fail on an unreadable log rather than read it as empty.
fn check_log_read(home: &Path) -> Result<String, String> {
    let path = short_run(home).join("lsc/daemon-check.log");
    std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The `path=` of the last line of `daemon-check.log`, and the line.
fn last_path(home: &Path) -> (String, String) {
    let log = check_log(home);
    let line = log.lines().last().unwrap_or("").to_string();
    let path = line.split_whitespace().find_map(|w| w.strip_prefix("path=")).unwrap_or("").to_string();
    (path, line)
}

/// The pid of the first server `lsc server status` lists, or None.
/// `lsc server status` lists every running server in the folder, whatever
/// its environment: `extra` does not pick one. A server's name holds its
/// environment, so a test that wants one server's pid starts that server
/// alone.
fn server_pid(directory: &Path, home: &Path, extra: &[(&str, &str)]) -> Option<String> {
    let status = lsc(directory, home, &["server", "status"], extra);
    let listed = text(&status.stdout);
    let words: Vec<&str> = listed.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "pid")?;
    Some(words[at + 1].to_string())
}

/// The resident size of process `pid`, in MiB.
fn rss_mb(pid: &str) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|kb| kb.parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}

/// Stops every server under `home` and removes the test's folders when
/// dropped, as a test passes or fails. Never panics.
struct Cleanup {
    directory: PathBuf,
    home: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let lsc = self.home.join("bin/lsc");
        if lsc.exists() {
            let _ = Command::new(&lsc)
                .current_dir(&self.directory)
                .args(["server", "stop", "--all"])
                .env("LSC_SERVER", "on")
                .env("XDG_RUNTIME_DIR", short_run_path(&self.home))
                .env_remove("LSC_TEST_COMPILER")
                .env_remove("LSC_COMPILER")
                .env_remove("LSC_FRONT_DOOR")
                .output();
        }
        let _ = std::fs::remove_dir_all(short_run_path(&self.home));
        let _ = std::fs::remove_dir_all(&self.home);
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn setup(name: &str) -> (PathBuf, PathBuf, Cleanup) {
    let directory = scratch(name);
    let home = scratch(&format!("{name}-home"));
    program(&directory);
    let guard = Cleanup { directory: directory.clone(), home: home.clone() };
    (directory, home, guard)
}

/// A served `lsc check main.lsc` under `set`, after the server is idle: its
/// output, the path `daemon-check.log` gives it, and its wall time.
fn served(directory: &Path, home: &Path, set: &[(&str, &str)], at: &str) -> (Output, String, Duration) {
    wait_idle(home);
    let lines_before = check_log(home).lines().count();
    let began = Instant::now();
    let out = lsc(directory, home, &["check", "main.lsc"], set);
    let took = began.elapsed();
    let err = text(&out.stderr);
    assert!(!err.contains("is not served"), "{at}: the check was not served: {err}\n{}", server_logs(home));
    wait_idle(home);
    let log = check_log(home);
    assert!(
        log.lines().count() > lines_before,
        "{at}: no line in daemon-check.log: {log}\n{}",
        server_logs(home)
    );
    let (path, _) = last_path(home);
    (out, path, took)
}

/// The same check with `LSC_CHECK_DAEMON=off`, the kill switch: a child of
/// the client, no server. (Unset is `auto`, which serves on Linux.)
fn unserved(directory: &Path, home: &Path) -> Output {
    lsc(directory, home, &["check", "main.lsc"], &[("LSC_CHECK_DAEMON", "off")])
}

/// A served check that passed, printing nothing.
fn passes(out: &Output, path: &str, want: &[&str], at: &str, home: &Path) {
    assert!(
        out.status.success(),
        "{at}: failed ({path}): {}{}\n{}",
        text(&out.stdout),
        text(&out.stderr),
        check_log(home)
    );
    assert!(want.contains(&path), "{at}: took {path}, not one of {want:?}\n{}", check_log(home));
    assert_eq!(text(&out.stdout), "", "{at}: printed on standard output");
    assert_eq!(text(&out.stderr), "", "{at}: printed on standard error");
}

/// A served check that fell back, saying byte for byte what the unserved one
/// says, with its status.
fn same_as_unserved(out: &Output, path: &str, want: &[&str], at: &str, directory: &Path, home: &Path) {
    assert!(
        want.iter().any(|w| path.starts_with(w)),
        "{at}: took {path}, not one of {want:?}\n{}",
        check_log(home)
    );
    let plain = unserved(directory, home);
    assert_eq!(out.status.code(), plain.status.code(), "{at}: the status differs from an unserved check");
    assert_eq!(text(&out.stdout), text(&plain.stdout), "{at}: standard output differs");
    assert_eq!(text(&out.stderr), text(&plain.stderr), "{at}: standard error differs");
}

#[test]
fn a_warm_check_passes_what_is_clean_and_falls_back_on_the_rest() {
    let (directory, home, _guard) = setup("warm");
    // Recycling off: a server exits after its fifth cold check by default,
    // and this test asks the same server many times.
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
    let edit = |body: &str| std::fs::write(directory.join("util/util.lsc"), util(body)).unwrap();

    // 1. Cold, then warm with no edit.
    let (out, path, cold_took) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    assert!(last_path(&home).1.contains(" primed: "), "the first check did not prime: {}", check_log(&home));
    let (out, path, _) = served(&directory, &home, &set, "no edit");
    passes(&out, &path, &["no_edits"], "no edit", &home);

    // 2. A body edit that stays valid.
    edit("\"hello again\"");
    let (out, path, warm_took) = served(&directory, &home, &set, "body edit");
    passes(&out, &path, &["fast_body_only"], "body edit", &home);
    assert!(
        last_path(&home).1.contains(" warm_rss_mb="),
        "a warm pass logs no warm size: {}",
        check_log(&home)
    );
    eprintln!("small program: cold check {cold_took:?}, warm body edit {warm_took:?}");

    // 3. A type error: the cold check's own words and status.
    edit("1");
    let (out, path, _) = served(&directory, &home, &set, "type error");
    assert!(!out.status.success(), "the type error passed: {}", check_log(&home));
    same_as_unserved(
        &out,
        &path,
        &["fallback:diags", "fallback:fns_not_native"],
        "type error",
        &directory,
        &home,
    );

    // 4. Fixed: cold again, primed, then warm again.
    edit("\"fixed\"");
    let (out, path, _) = served(&directory, &home, &set, "fixed");
    passes(&out, &path, &["cold:not_clean"], "fixed", &home);
    edit("\"fixed again\"");
    let (out, path, _) = served(&directory, &home, &set, "warm after the fix");
    passes(&out, &path, &["fast_body_only"], "warm after the fix", &home);

    // 5. A syntax error, and its fix.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  \"open\n").unwrap();
    let (out, path, _) = served(&directory, &home, &set, "syntax error");
    assert!(!out.status.success(), "the syntax error passed: {}", check_log(&home));
    same_as_unserved(&out, &path, &["fallback:slow_path:syntax_error"], "syntax error", &directory, &home);
    edit("\"parsed\"");
    let (out, path, _) = served(&directory, &home, &set, "syntax fixed");
    passes(&out, &path, &["cold:not_clean"], "syntax fixed", &home);

    // 6. A new file with an error in the module's folder.
    std::fs::write(directory.join("util/extra.lsc"), "fn extra() -> int:\n  \"not an int\"\n").unwrap();
    let (out, path, _) = served(&directory, &home, &set, "new file");
    assert!(!out.status.success(), "the new file's error was missed: {}", check_log(&home));
    same_as_unserved(
        &out,
        &path,
        &["fallback:slow_path:new_or_deleted_file", "fallback:watch_overflow"],
        "new file",
        &directory,
        &home,
    );
    std::fs::remove_file(directory.join("util/extra.lsc")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "new file gone");
    passes(&out, &path, &["cold:not_clean"], "new file gone", &home);
    // A package manifest made beside the program.
    std::fs::write(directory.join("package.lsc"), "this is no manifest\n").unwrap();
    let (out, path, _) = served(&directory, &home, &set, "package.lsc");
    same_as_unserved(
        &out,
        &path,
        &["fallback:package_changed", "fallback:watch_overflow"],
        "package.lsc",
        &directory,
        &home,
    );
    std::fs::remove_file(directory.join("package.lsc")).unwrap();
    let (out, _, _) = served(&directory, &home, &set, "package.lsc gone");
    assert!(out.status.success(), "the check after package.lsc went failed: {}", text(&out.stderr));
    // Primed again: a clean warm pass before the guards.
    edit("\"primed\"");
    let (out, path, _) = served(&directory, &home, &set, "before the guards");
    passes(&out, &path, &["fast_body_only", "cold:not_clean"], "before the guards", &home);
    if path == "cold:not_clean" {
        edit("\"primed again\"");
        let (out, path, _) = served(&directory, &home, &set, "before the guards, warm");
        passes(&out, &path, &["fast_body_only"], "before the guards, warm", &home);
    }

    // 7. A print in a prod check, then hand-built JSON: never passed warm.
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  print(\"x\")\n  \"p\"\n")
        .unwrap();
    let (out, path, _) = served(&directory, &home, &set, "prod print");
    assert!(!out.status.success(), "the prod print passed: {}", check_log(&home));
    same_as_unserved(
        &out,
        &path,
        &["fallback:soundness_guard", "fallback:fns_not_native"],
        "prod print",
        &directory,
        &home,
    );
    edit("\"clean\"");
    let (out, _, _) = served(&directory, &home, &set, "print gone");
    assert!(out.status.success(), "the check after the print went failed: {}", text(&out.stderr));
    std::fs::write(
        directory.join("util/util.lsc"),
        "pub fn greeting() -> str:\n  name = \"x\"\n  \"{\\\"name\\\":\\\"\" + name + \"\\\"}\"\n",
    )
    .unwrap();
    let (out, path, _) = served(&directory, &home, &set, "hand-built JSON");
    same_as_unserved(
        &out,
        &path,
        &["fallback:soundness_guard", "fallback:fns_not_native", "cold:not_clean"],
        "hand-built JSON",
        &directory,
        &home,
    );
    let log = check_log(&home);
    assert!(!log.contains("verify:MISMATCH"), "a mismatch without verify: {log}");
}

#[test]
fn verify_checks_each_warm_pass_cold_too() {
    let (directory, home, _guard) = setup("verify");
    let set = [("LSC_CHECK_DAEMON", "verify"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
    let edit = |body: &str| std::fs::write(directory.join("util/util.lsc"), util(body)).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    edit("\"verified\"");
    let (out, path, _) = served(&directory, &home, &set, "a verified body edit");
    passes(&out, &path, &["verify:ok"], "a verified body edit", &home);
    assert!(
        last_path(&home).1.contains(" fast=fast_body_only"),
        "verify:ok names no fast path: {}",
        check_log(&home)
    );
    // The warm path's own size, taken before the oracle's cold check.
    assert!(
        last_path(&home).1.contains(" warm_rss_mb="),
        "verify:ok logs no warm size: {}",
        check_log(&home)
    );
    edit("2");
    let (out, path, _) = served(&directory, &home, &set, "a type error under verify");
    assert!(!out.status.success(), "the type error passed under verify: {}", check_log(&home));
    same_as_unserved(
        &out,
        &path,
        &["fallback:diags", "fallback:fns_not_native"],
        "a type error under verify",
        &directory,
        &home,
    );
    let log = check_log(&home);
    assert!(!log.contains("verify:MISMATCH"), "the fast path missed an error: {log}");
}

/// `main.lsc` with one hand-built JSON site, which the root module's
/// baseline line must allow.
fn json_main(site: bool) -> String {
    let said = if site { "log(\"{\\\"name\\\":\\\"\" + name + \"\\\"}\")" } else { "log(name)" };
    format!("import util\n\nfn main[log]():\n  name = util.greeting()\n  {said}\n")
}

#[test]
fn a_baseline_judges_what_the_warm_check_passes() {
    let (directory, home, _guard) = setup("baseline");
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
    let baseline = |count: u32| {
        std::fs::write(directory.join("lsc-baselines.txt"), format!("hand-json main.lsc {count}\n")).unwrap()
    };
    std::fs::write(directory.join("main.lsc"), json_main(true)).unwrap();
    baseline(1);
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    assert!(last_path(&home).1.contains(" primed: "), "the first check did not prime: {}", check_log(&home));
    let (out, path, _) = served(&directory, &home, &set, "no edit");
    passes(&out, &path, &["no_edits"], "no edit", &home);

    // The site taken out: the line is stale, an error in the root module.
    std::fs::write(directory.join("main.lsc"), json_main(false)).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "site taken out");
    assert!(!out.status.success(), "the stale baseline passed: {}", check_log(&home));
    assert!(last_path(&home).1.contains("guard=hand_json"), "no guard named: {}", check_log(&home));
    same_as_unserved(&out, &path, &["fallback:soundness_guard"], "site taken out", &directory, &home);
    std::fs::write(directory.join("main.lsc"), json_main(true)).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "site back");
    passes(&out, &path, &["cold:not_clean"], "site back", &home);
    let (out, path, _) = served(&directory, &home, &set, "site back, no edit");
    passes(&out, &path, &["no_edits"], "site back, no edit", &home);

    // The baseline file edited alone: outside every watched folder.
    baseline(2);
    let (out, path, _) = served(&directory, &home, &set, "baseline raised");
    assert!(!out.status.success(), "the raised baseline passed: {}", check_log(&home));
    same_as_unserved(&out, &path, &["fallback:baseline_changed"], "baseline raised", &directory, &home);
    baseline(1);
    let (out, path, _) = served(&directory, &home, &set, "baseline back");
    passes(&out, &path, &["cold:not_clean"], "baseline back", &home);
    // A body edit of a file the baseline does not list still passes warm.
    std::fs::write(directory.join("util/util.lsc"), util("\"warm\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "util edit");
    passes(&out, &path, &["fast_body_only"], "util edit", &home);
}

#[test]
fn verify_reports_a_fast_pass_the_cold_check_fails() {
    let (directory, home, _guard) = setup("miss");
    let set = [
        ("LSC_CHECK_DAEMON", "verify"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_TEST_CHECK_DAEMON_MISS", "1"),
    ];
    let edit = |body: &str| std::fs::write(directory.join("util/util.lsc"), util(body)).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    // A type error, whose diagnostic the test hook drops from the fast path.
    edit("3");
    let (out, path, _) = served(&directory, &home, &set, "a missed type error");
    let (_, line) = last_path(&home);
    assert_eq!(path, "verify:MISMATCH", "{}", check_log(&home));
    assert!(line.contains(" fast=fast_body_only"), "the mismatch names no fast path: {line}");
    assert!(!line.contains("raced_file="), "a save before the check named a race: {line}");
    let plain = unserved(&directory, &home);
    assert!(!plain.status.success(), "the unserved check passed the type error");
    assert_eq!(out.status.code(), plain.status.code(), "the status differs from an unserved check");
    assert_eq!(text(&out.stdout), text(&plain.stdout), "standard output differs");
    let err = text(&out.stderr);
    let alarm = "lsc check daemon: fast path missed an error; re-run with LSC_CHECK_DAEMON=off\n";
    assert_eq!(
        err,
        format!("{}{alarm}", text(&plain.stderr)),
        "standard error is not the cold check's and the alarm"
    );
    // The state is dropped: the next check runs cold, with the same answer.
    let (out, path, _) = served(&directory, &home, &set, "after the mismatch");
    same_as_unserved(&out, &path, &["cold:not_clean"], "after the mismatch", &directory, &home);
    edit("\"fixed\"");
    let (out, path, _) = served(&directory, &home, &set, "fixed");
    passes(&out, &path, &["cold:not_clean"], "fixed", &home);
}

/// A save that lands after a `verify` warm pass and before its oracle ends
/// (the test hook `LSC_TEST_CHECK_DAEMON_RACE` makes one on cue) is
/// `verify:raced`, not a mismatch: the client has the cold check's bytes and
/// status as they are, with no alarm, and the next check runs cold.
#[test]
fn verify_names_a_save_during_its_oracle_raced_not_a_mismatch() {
    let (directory, home, _guard) = setup("raced");
    let raced = directory.join("util/util.lsc");
    let raced_text = raced.display().to_string();
    let set = [
        ("LSC_CHECK_DAEMON", "verify"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_TEST_CHECK_DAEMON_RACE", raced_text.as_str()),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    std::fs::write(&raced, util("\"warm\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "a save during the oracle");
    let (_, line) = last_path(&home);
    assert_eq!(path, "verify:raced", "{}", check_log(&home));
    assert!(line.contains(" fast=fast_body_only"), "the raced line names no fast path: {line}");
    assert!(line.contains("raced_file="), "the raced line names no file: {line}");
    assert!(std::fs::read_to_string(&raced).unwrap().contains("scTestRaced"), "the hook saved nothing");
    let plain = unserved(&directory, &home);
    assert!(!plain.status.success(), "the unserved check passed the raced save");
    assert_eq!(out.status.code(), plain.status.code(), "the status differs from an unserved check");
    assert_eq!(text(&out.stdout), text(&plain.stdout), "standard output differs");
    assert_eq!(text(&out.stderr), text(&plain.stderr), "standard error is not the cold check's alone");
    assert!(!check_log(&home).contains("verify:MISMATCH"), "{}", check_log(&home));
    assert!(line.contains(" warm_status=0 cold_status=1 "), "the raced line names no statuses: {line}");
    assert!(!line.contains("agreed=1"), "a failed oracle read as agreeing: {line}");
    kept_both(&line, "verify:raced", &text(&plain.stderr));
    let (out, path, _) = served(&directory, &home, &set, "after the raced check");
    same_as_unserved(&out, &path, &["cold:not_clean"], "after the raced check", &directory, &home);
    // Put back (the hook saves once: its function is there): passes again.
    std::fs::write(&raced, util("\"back\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "put back");
    passes(&out, &path, &["cold:not_clean"], "put back", &home);
}

/// The file a `verify` line's `kept=` names holds the verdict's record: the
/// warm pass's answer and the oracle's, `cold_err` among them.
fn kept_both(line: &str, verdict: &str, cold_err: &str) {
    let kept = line.split(" kept=").nth(1).and_then(|s| s.split(' ').next()).unwrap_or("");
    assert!(!kept.is_empty(), "the line names no kept answers: {line}");
    let held = std::fs::read_to_string(kept).unwrap_or_else(|e| panic!("{kept}: {e}"));
    let last = held.rsplit("===== ").find(|r| r.contains(verdict)).unwrap_or("");
    assert!(last.contains("--- warm pass: status 0"), "no warm answer kept: {held}");
    assert!(last.contains("--- oracle: standard error:\n"), "no oracle answer kept: {held}");
    assert!(last.contains(cold_err), "the oracle's standard error is not kept whole: {held}");
}

/// A valid save during the oracle whose answer happens to match the warm
/// pass's is still `verify:raced` (`agreed=1`): two answers about other texts
/// prove nothing, so no `verify:ok` (and no `raw=1`) is logged for it.
#[test]
fn verify_credits_no_pass_when_a_save_during_its_oracle_agrees() {
    let (directory, home, _guard) = setup("raced-agree");
    let raced = directory.join("util/util.lsc");
    let hook = format!("valid:{}", raced.display());
    let set = [
        ("LSC_CHECK_DAEMON", "verify"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_TEST_CHECK_DAEMON_RACE", hook.as_str()),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    std::fs::write(&raced, util("\"warm\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "a valid save during the oracle");
    let (_, line) = last_path(&home);
    assert_eq!(path, "verify:raced", "{}", check_log(&home));
    assert!(out.status.success(), "the agreeing raced check failed: {}", text(&out.stderr));
    assert!(line.contains("agreed=1"), "the raced line does not say the answers agreed: {line}");
    assert!(!line.contains("raw=1"), "a raced check credited as raw: {line}");
    assert!(!check_log(&home).contains("path=verify:ok"), "{}", check_log(&home));
    assert!(
        std::fs::read_to_string(&raced).unwrap().contains("pub fn scTestRaced"),
        "the hook saved nothing"
    );
    let plain = unserved(&directory, &home);
    assert!(plain.status.success(), "the unserved check failed the valid save");
    assert_eq!(text(&out.stdout), text(&plain.stdout), "standard output differs");
    assert_eq!(text(&out.stderr), text(&plain.stderr), "standard error differs");
    kept_both(&line, "verify:raced", &text(&plain.stderr));
    let (out, path, _) = served(&directory, &home, &set, "after the raced check");
    passes(&out, &path, &["cold:not_clean"], "after the raced check", &home);
}

/// A save that lands after the warm pass looked at each file's stamp and
/// before the oracle starts (`warm:` makes one on cue, to a file the warm
/// pass did not edit and so did not read again) is `verify:raced`: the
/// window opens at the warm look, not after the warm pass. Before
/// bc215ef4 it opened after the warm pass and logged this save as the fast
/// path's miss (`verify:MISMATCH`), as the q5 smoke's concurrent round did.
#[test]
fn verify_names_a_save_after_the_warm_look_raced_not_a_mismatch() {
    let (directory, home, _guard) = setup("raced-warm");
    let saved = directory.join("main.lsc");
    let hook = format!("warm:{}", saved.display());
    let set = [
        ("LSC_CHECK_DAEMON", "verify"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_TEST_CHECK_DAEMON_RACE", hook.as_str()),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    std::fs::write(directory.join("util/util.lsc"), util("\"warm\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "a save after the warm look");
    let (_, line) = last_path(&home);
    assert!(std::fs::read_to_string(&saved).unwrap().contains("scTestRaced"), "the hook saved nothing");
    assert!(!check_log(&home).contains("verify:MISMATCH"), "the save read as a miss: {}", check_log(&home));
    assert_eq!(path, "verify:raced", "{}", check_log(&home));
    assert!(line.contains(" fast=fast_body_only"), "the raced line names no fast path: {line}");
    assert!(line.contains("raced_file="), "the raced line names no file: {line}");
    assert!(line.contains("main.lsc"), "the raced line names another file: {line}");
    assert!(line.contains(" warm_status=0 cold_status=1 "), "the raced line names no statuses: {line}");
    assert!(!line.contains("raw=1"), "a raced check credited as raw: {line}");
    assert!(!check_log(&home).contains("path=verify:ok"), "{}", check_log(&home));
    let plain = unserved(&directory, &home);
    assert!(!plain.status.success(), "the unserved check passed the save");
    assert_eq!(out.status.code(), plain.status.code(), "the status differs from an unserved check");
    assert_eq!(text(&out.stdout), text(&plain.stdout), "standard output differs");
    assert_eq!(text(&out.stderr), text(&plain.stderr), "standard error is not the cold check's alone");
    kept_both(&line, "verify:raced", &text(&plain.stderr));
    let (out, path, _) = served(&directory, &home, &set, "after the raced check");
    same_as_unserved(&out, &path, &["cold:not_clean"], "after the raced check", &directory, &home);
}

/// What never makes a missed error `verify:raced`, each with the forced miss
/// (`LSC_TEST_CHECK_DAEMON_MISS=1`): a save to a file the workspace does not
/// hold, and a stat that fails at the oracle's end (`stat_error:`). Each
/// stays `verify:MISMATCH`, with the alarm, the stat's failure named. (A
/// save before the warm look is `verify_reports_a_fast_pass_the_cold_
/// check_fails`: its edit lands before the check.)
#[test]
fn verify_keeps_a_miss_a_mismatch_beside_an_unrelated_save_or_a_stat_error() {
    let alarm = "lsc check daemon: fast path missed an error; re-run with LSC_CHECK_DAEMON=off\n";
    for case in ["outside", "stat_error"] {
        let (directory, home, _guard) = setup(&format!("miss-{case}"));
        let util_path = directory.join("util/util.lsc");
        let outside = home.join("outside.lsc");
        std::fs::write(&outside, util("\"outside\"")).unwrap();
        let hook = if case == "outside" {
            outside.display().to_string()
        } else {
            "stat_error:util/util.lsc".to_string()
        };
        let set = [
            ("LSC_CHECK_DAEMON", "verify"),
            ("LSC_SERVER_RECYCLE_BUILDS", "0"),
            ("LSC_TEST_CHECK_DAEMON_MISS", "1"),
            ("LSC_TEST_CHECK_DAEMON_RACE", hook.as_str()),
        ];
        let (out, path, _) = served(&directory, &home, &set, "first");
        passes(&out, &path, &["cold:first"], &format!("{case}: first"), &home);
        std::fs::write(&util_path, util("3")).unwrap();
        let (out, path, _) = served(&directory, &home, &set, "a missed type error");
        let (_, line) = last_path(&home);
        assert_eq!(path, "verify:MISMATCH", "{case}: {}", check_log(&home));
        assert!(!line.contains("raced_file="), "{case}: the mismatch names a race: {line}");
        if case == "outside" {
            assert!(
                std::fs::read_to_string(&outside).unwrap().contains("scTestRaced"),
                "the hook saved nothing outside"
            );
        } else {
            assert!(line.contains(" stat_error="), "the stat's failure is not named: {line}");
        }
        let plain = unserved(&directory, &home);
        assert!(!plain.status.success(), "{case}: the unserved check passed the type error");
        assert_eq!(text(&out.stdout), text(&plain.stdout), "{case}: standard output differs");
        assert_eq!(text(&out.stderr), format!("{}{alarm}", text(&plain.stderr)), "{case}: no alarm");
        kept_both(&line, "verify:MISMATCH", &text(&plain.stderr));
    }
}

#[test]
fn an_edit_after_a_guard_fallback_that_passed_is_seen() {
    let (directory, home, _guard) = setup("after-guard");
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    // A flags getter's name in a comment: the guard falls back, and the cold
    // check passes and primes again in the same request.
    std::fs::write(directory.join("util/util.lsc"), "// see getBool\n".to_string() + &util("\"guarded\""))
        .unwrap();
    let (out, path, _) = served(&directory, &home, &set, "guarded");
    passes(&out, &path, &["fallback:soundness_guard"], "guarded", &home);
    assert!(last_path(&home).1.contains(" primed: "), "the fallback did not prime: {}", check_log(&home));
    // Another file edited twice, the second time with a type error: seen.
    let main = |said: &str| format!("import util\n\nfn main[log]():\n  log({said})\n");
    std::fs::write(directory.join("main.lsc"), main("util.greeting() + \"!\"")).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    std::fs::write(directory.join("main.lsc"), main("util.greeting() + 1")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "a type error after the fallback");
    assert!(!out.status.success(), "the type error after a fallback passed: {}", check_log(&home));
    same_as_unserved(
        &out,
        &path,
        &["fallback:diags", "fallback:fns_not_native"],
        "a type error after the fallback",
        &directory,
        &home,
    );
}

/// Two saves by rename between checks, as an editor's save and its next,
/// after a guard fallback primed again (an earlier soak's `fallback:watch_missed`
/// with `events=0`): the second save's new file can get the first's freed
/// inode number, the replaced file's, which the watch's listing reads as
/// the same file and names in no event (runtime/watch.lsc compares a
/// folder's names by inode). The file's stamp moved, so the warm check reads
/// it as if an event had named it: warm, and what the unserved check says.
///
/// The file system picks the inode, so each round makes the reuse sure: a
/// hard link keeps the replaced file's inode alive through the first save,
/// and the second save writes that inode's file and renames it back. Before
/// the fix every round took `fallback:watch_missed`.
#[test]
fn two_saves_by_rename_between_checks_stay_warm() {
    use std::os::unix::fs::MetadataExt;
    let (directory, home, _guard) = setup("renames");
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
    let file = directory.join("util/util.lsc");
    let scratch_file = directory.join("util/util.lsc.tmp");
    let kept_file = directory.join("util/util.lsc.kept");
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    // A flags getter's name in a comment of `main.lsc`: the guard falls back,
    // and the cold check passes and primes again in the same request.
    std::fs::write(
        directory.join("main.lsc"),
        "// see getBool\nimport util\n\nfn main[log]():\n  log(util.greeting())\n",
    )
    .unwrap();
    let (out, path, _) = served(&directory, &home, &set, "guarded");
    passes(&out, &path, &["fallback:soundness_guard"], "guarded", &home);
    assert!(last_path(&home).1.contains(" primed: "), "the fallback did not prime: {}", check_log(&home));
    for round in 0..6 {
        let before = std::fs::metadata(&file).unwrap().ino();
        std::fs::hard_link(&file, &kept_file).unwrap();
        std::fs::write(&scratch_file, util(&format!("\"round {round} first\""))).unwrap();
        std::fs::rename(&scratch_file, &file).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(&kept_file, util(&format!("\"round {round} second\""))).unwrap();
        std::fs::rename(&kept_file, &file).unwrap();
        assert_eq!(
            std::fs::metadata(&file).unwrap().ino(),
            before,
            "round {round}: the inode did not come back"
        );
        let at = format!("round {round}");
        let (out, path, _) = served(&directory, &home, &set, &at);
        warm_as_unserved(&out, &path, &["fast_body_only"], &at, &directory, &home);
    }
}

/// `util/warn.lsc`: a function that holds `fs.read` and never uses it, which
/// a check warns of and passes.
fn warn_file(comment: &str) -> String {
    format!("{comment}pub fn helper[fs.read]() -> str:\n  \"unused\"\n")
}

/// A served check that passed warm, saying byte for byte what the unserved
/// check says: its warnings, on standard error.
fn warm_as_unserved(out: &Output, path: &str, want: &[&str], at: &str, directory: &Path, home: &Path) {
    assert!(out.status.success(), "{at}: failed ({path}): {}\n{}", text(&out.stderr), check_log(home));
    assert!(want.contains(&path), "{at}: took {path}, not one of {want:?}\n{}", check_log(home));
    let plain = unserved(directory, home);
    assert!(plain.status.success(), "{at}: the unserved check failed: {}", text(&plain.stderr));
    assert_eq!(text(&out.stdout), text(&plain.stdout), "{at}: standard output differs");
    assert_eq!(text(&out.stderr), text(&plain.stderr), "{at}: standard error differs");
}

#[test]
fn a_check_that_passed_with_warnings_primes_and_warm_passes_say_them_again() {
    let (directory, home, _guard) = setup("warnings");
    std::fs::write(directory.join("util/warn.lsc"), warn_file("")).unwrap();
    let plain = unserved(&directory, &home);
    assert!(plain.status.success(), "the program with a warning failed: {}", text(&plain.stderr));
    assert!(text(&plain.stderr).contains("warning:"), "no warning to replay: {}", text(&plain.stderr));
    for mode in ["on", "verify"] {
        let set = [("LSC_CHECK_DAEMON", mode), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
        let warm = if mode == "on" { "fast_body_only" } else { "verify:ok" };
        let at = |what: &str| format!("{mode}: {what}");
        let edit = |body: &str| std::fs::write(directory.join("util/util.lsc"), util(body)).unwrap();
        let (out, path, _) = served(&directory, &home, &set, &at("first"));
        warm_as_unserved(&out, &path, &["cold:first"], &at("first"), &directory, &home);
        assert!(
            last_path(&home).1.contains(" primed: "),
            "{mode}: a warned check did not prime: {}",
            check_log(&home)
        );
        let (out, path, _) = served(&directory, &home, &set, &at("no edit"));
        let quiet = if mode == "on" { "no_edits" } else { "verify:ok" };
        warm_as_unserved(&out, &path, &[quiet], &at("no edit"), &directory, &home);
        // A body edit of a file that held no warning: warm, the warning
        // said again.
        edit(&format!("\"{mode} warm\""));
        let (out, path, _) = served(&directory, &home, &set, &at("body edit"));
        warm_as_unserved(&out, &path, &[warm], &at("body edit"), &directory, &home);
        // An edit of the warned file: cold, so the warning's line is the
        // cold check's.
        std::fs::write(directory.join("util/warn.lsc"), warn_file(&format!("// {mode}\n"))).unwrap();
        let (out, path, _) = served(&directory, &home, &set, &at("warned file"));
        assert!(
            last_path(&home).1.contains("guard=warned_file:"),
            "{mode}: no warned-file guard: {}",
            check_log(&home)
        );
        warm_as_unserved(&out, &path, &["fallback:soundness_guard"], &at("warned file"), &directory, &home);
        // Primed again by that fallback: the next body edit is warm.
        edit(&format!("\"{mode} warm again\""));
        let (out, path, _) = served(&directory, &home, &set, &at("after the warned file"));
        warm_as_unserved(&out, &path, &[warm], &at("after the warned file"), &directory, &home);
        // The warning taken away: the warned file changed, cold again, and
        // it says nothing.
        std::fs::write(directory.join("util/warn.lsc"), "pub fn helper() -> str:\n  \"used\"\n").unwrap();
        let (out, path, _) = served(&directory, &home, &set, &at("warning gone"));
        warm_as_unserved(&out, &path, &["fallback:soundness_guard"], &at("warning gone"), &directory, &home);
        assert_eq!(text(&out.stderr), "", "{mode}: the warning outlived its fix");
        // A new server for the next mode, which starts from the warning.
        let _ = lsc(&directory, &home, &["server", "stop", "--all"], &set);
        assert!(
            gone_within(&directory, &home, &set, 30),
            "{mode}: the server did not stop: {}",
            server_logs(&home)
        );
        std::fs::write(directory.join("util/warn.lsc"), warn_file("")).unwrap();
    }
    let log = check_log(&home);
    assert!(!log.contains("verify:MISMATCH"), "a warm pass said other bytes than the cold check: {log}");
    // No summary line and no busy host's line here: the cold check's bytes
    // are the warm pass's as they are, not only after `verify` sets aside
    // its lines of the moment.
    for line in log.lines().filter(|l| l.contains("path=verify:ok")) {
        assert!(line.contains(" raw=1"), "a verify:ok whose bytes differ as they are: {line}");
    }
}

/// `util/cases.lsc`, `util/other.lsc` and `util/svc.lsc` as each
/// adversarial case starts: clean, so the cold check warns of none.
const CASES: &str = "const limit = 3\n\n\
pub fn say[log](m: str) -> int:\n  log(m)\n  m.length()\n\n\
pub fn count(n: int) -> int:\n  m = n\n  m\n\n\
pub fn pick(xs: List<int>) -> int:\n  v = xs.get(0)\n  v ?: 0\n\n\
pub fn num() -> int | null:\n  5\n\n\
pub fn useNum() -> int:\n  num() ?: 0\n";
const OTHER: &str = "pub fn otherNum() -> int:\n  num() ?: 1\n";
// A service after a function: its head and state are no function's lines.
const SVC: &str = "pub fn tally() -> int:\n  3\n\n\
service Tally:\n  let n: int = 0\n\n  fn add(k: int) -> int:\n    now n = n.add(k, saturate)\n    n\n";

/// Each edit of a clean file that may bring a warning the cold check did
/// not say, as (what, file, text before, text after).
const NEW_WARNINGS: &[(&str, &str, &str, &str)] = &[
    ("the last use of a capability taken out", "cases", "  log(m)\n  m.length()", "  m.length()"),
    ("a local with a capital", "cases", "  m = n\n  m\n", "  Big = n\n  Big\n"),
    (
        "a local named as a function, bound to one",
        "cases",
        "  m = n\n  m\n",
        "  pick_one = count\n  pick_one(n)\n",
    ),
    ("an unchanged `?:` whose value comes to be never null", "cases", "  v = xs.get(0)", "  v = 5"),
    ("an allow line naming no lint", "cases", "pub fn count", "// allow: namng\npub fn count"),
    (
        "a return type that drops null, its callers in the file and another",
        "cases",
        "-> int | null:",
        "-> int:",
    ),
    ("`?:` on a call that returns `int`", "cases", "  num() ?: 0\n", "  count(1) ?: 0\n"),
    ("`?:` on a local narrowed to `int`", "cases", "  v ?: 0", "  if v is null: return 0\n  v ?: 0"),
    ("a constant's name with a capital", "cases", "const limit = 3", "const LIMIT_x = 3"),
    ("a service method's `?:` on a value never null", "svc", "    n\n", "    n ?: 0\n"),
    (
        "a service's state named with a capital, after a function",
        "svc",
        "  let n: int = 0",
        "  let N: int = 0",
    ),
];

#[test]
fn an_edit_that_brings_a_warning_never_replays_the_old_ones() {
    let (directory, home, _guard) = setup("new-warnings");
    let files = [("cases", CASES), ("other", OTHER), ("svc", SVC)];
    let reset = || {
        for (name, body) in files {
            std::fs::write(directory.join(format!("util/{name}.lsc")), body).unwrap();
        }
    };
    reset();
    let plain = unserved(&directory, &home);
    assert!(plain.status.success(), "the clean program failed: {}", text(&plain.stderr));
    for mode in ["on", "verify"] {
        let set = [("LSC_CHECK_DAEMON", mode), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
        let warm = if mode == "on" { "fast_body_only" } else { "verify:ok" };
        let (out, path, _) = served(&directory, &home, &set, &format!("{mode}: first"));
        warm_as_unserved(&out, &path, &["cold:first"], &format!("{mode}: first"), &directory, &home);
        for (what, file, from, to) in NEW_WARNINGS {
            let at = format!("{mode}: {what}");
            let body = files.iter().find(|(name, _)| name == file).map(|(_, body)| *body).unwrap();
            assert!(body.contains(from), "{at}: the case's text is not in util/{file}.lsc");
            std::fs::write(directory.join(format!("util/{file}.lsc")), body.replacen(from, to, 1)).unwrap();
            let (out, path, _) = served(&directory, &home, &set, &at);
            let plain = unserved(&directory, &home);
            assert_eq!(
                out.status.code(),
                plain.status.code(),
                "{at} ({path}): the status differs\n{}",
                check_log(&home)
            );
            assert_eq!(text(&out.stdout), text(&plain.stdout), "{at} ({path}): standard output differs");
            assert_eq!(
                text(&out.stderr),
                text(&plain.stderr),
                "{at} ({path}): standard error differs\n{}",
                check_log(&home)
            );
            // A warning the clean program had no line of is never passed
            // warm, under `verify` too: its oracle would catch it.
            if text(&plain.stderr).contains("warning:") {
                assert!(
                    !path.starts_with("fast_") && path != "verify:ok",
                    "{at}: a new warning passed warm ({path})"
                );
            }
            // Back to clean: a cold check or a warm one, as clean as the first.
            reset();
            let (out, path, _) = served(&directory, &home, &set, &format!("{at}, undone"));
            let want: &[&str] =
                &[warm, "cold:not_clean", "fallback:soundness_guard", "fallback:fns_not_native"];
            warm_as_unserved(&out, &path, want, &format!("{at}, undone"), &directory, &home);
        }
        let _ = lsc(&directory, &home, &["server", "stop", "--all"], &set);
        assert!(
            gone_within(&directory, &home, &set, 30),
            "{mode}: the server did not stop: {}",
            server_logs(&home)
        );
    }
    let log = check_log(&home);
    assert!(!log.contains("verify:MISMATCH"), "a warm pass said other bytes than the cold check: {log}");
    assert!(!log.contains("bounds_audit"), "the kept wait bounds were not the store's: {log}");
}

/// A busy host's line, which `lsc check` prints before it checks: a warm
/// pass prints it too, as it reads the host's load, and says what the
/// unserved check says.
#[test]
fn a_busy_hosts_line_is_said_warm_as_cold() {
    let (directory, home, _guard) = setup("busy");
    let load = home.join("loadavg");
    let cpus = home.join("cpus");
    std::fs::write(&load, "99.00 99.00 99.00 1/100 4242\n").unwrap();
    std::fs::write(&cpus, "0-3\n").unwrap();
    let load_s = load.display().to_string();
    let cpus_s = cpus.display().to_string();
    let busy = [
        ("LSC_LOADAVG_FILE", load_s.as_str()),
        ("LSC_CPU_ONLINE_FILE", cpus_s.as_str()),
        ("LSC_LOAD_WARNING_HINT", "run it on a build host"),
        // On, though cargo turns it off for tests (.cargo/config.toml), and
        // none of the variables under which lsc says nothing (a build
        // host's reservation sets some; load_warning.lsc).
        // `LSC_PARENT_IDENTITY` is left out of every check (`lsc`): set,
        // even empty, it names a parent lsc.
        ("LSC_LOAD_WARNING", "on"),
        ("LSC_RESERVED_HOST", ""),
        ("LSC_RESERVED_JOBS", ""),
        ("PICK_HOST", ""),
        ("PICK_JOBS", ""),
        ("LSC_CI_PIDS", ""),
    ];
    let plain = lsc(&directory, &home, &["check", "main.lsc"], &busy);
    assert!(plain.status.success(), "the busy check failed: {}", text(&plain.stderr));
    assert!(
        text(&plain.stderr).starts_with("warning: this host is at 99.00"),
        "no busy line: {}",
        text(&plain.stderr)
    );
    for mode in ["on", "verify"] {
        let mut set = vec![("LSC_CHECK_DAEMON", mode), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
        set.extend_from_slice(&busy);
        let warm = if mode == "on" { "fast_body_only" } else { "verify:ok" };
        let quiet = if mode == "on" { "no_edits" } else { "verify:ok" };
        let check = |at: &str, want: &[&str]| {
            let (out, path, _) = served(&directory, &home, &set, at);
            assert!(
                want.contains(&path.as_str()),
                "{at}: took {path}, not one of {want:?}\n{}",
                check_log(&home)
            );
            let plain = lsc(&directory, &home, &["check", "main.lsc"], &busy);
            assert_eq!(out.status.code(), plain.status.code(), "{at}: the status differs");
            assert_eq!(text(&out.stdout), text(&plain.stdout), "{at}: standard output differs");
            assert_eq!(text(&out.stderr), text(&plain.stderr), "{at}: standard error differs");
        };
        check(&format!("{mode}: first"), &["cold:first"]);
        check(&format!("{mode}: no edit"), &[quiet]);
        std::fs::write(directory.join("util/util.lsc"), util(&format!("\"{mode} busy\""))).unwrap();
        check(&format!("{mode}: body edit"), &[warm]);
        // The load gone: no line, warm or cold.
        std::fs::write(&load, "0.10 0.10 0.10 1/100 4242\n").unwrap();
        std::fs::write(directory.join("util/util.lsc"), util(&format!("\"{mode} calm\""))).unwrap();
        check(&format!("{mode}: calm"), &[warm]);
        std::fs::write(&load, "99.00 99.00 99.00 1/100 4242\n").unwrap();
        let _ = lsc(&directory, &home, &["server", "stop", "--all"], &set);
        assert!(
            gone_within(&directory, &home, &set, 30),
            "{mode}: the server did not stop: {}",
            server_logs(&home)
        );
    }
    assert!(!check_log(&home).contains("verify:MISMATCH"), "{}", check_log(&home));
}

/// Whether, within `secs` seconds, no server answers `lsc server status`
/// under `set`.
fn gone_within(directory: &Path, home: &Path, set: &[(&str, &str)], secs: u64) -> bool {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(secs) {
        if server_pid(directory, home, set).is_none() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn warm_answers_count_toward_no_recycle() {
    let (directory, home, _guard) = setup("recycle");
    // Cold checks in the server's own process: a forked one leaves nothing
    // to recycle for, and counts toward none (`a_forked_cold_check_counts_toward_no_recycle`).
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "2"), ("LSC_SERVER_FORK", "off")];
    let edit = |body: &str| std::fs::write(directory.join("util/util.lsc"), util(body)).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    let first = server_pid(&directory, &home, &set);
    assert!(first.is_some(), "no server after the first check: {}", server_logs(&home));
    for round in 0..3 {
        edit(&format!("\"warm {round}\""));
        let (out, path, _) = served(&directory, &home, &set, &format!("warm {round}"));
        passes(&out, &path, &["fast_body_only"], &format!("warm {round}"), &home);
        let (out, path, _) = served(&directory, &home, &set, &format!("no edit {round}"));
        passes(&out, &path, &["no_edits"], &format!("no edit {round}"), &home);
    }
    assert_eq!(server_pid(&directory, &home, &set), first, "the server changed: {}", server_logs(&home));
    assert!(
        !server_logs(&home).contains("exits to recycle"),
        "warm answers recycled it: {}",
        server_logs(&home)
    );
    // Other words: cold again, the server's second cold check.
    wait_idle(&home);
    let out = lsc(&directory, &home, &["check", "./main.lsc"], &set);
    assert!(out.status.success(), "the check of other words failed: {}", text(&out.stderr));
    wait_idle(&home);
    let (path, _) = last_path(&home);
    assert_eq!(path, "cold:arg_change", "{}", check_log(&home));
    assert!(gone_within(&directory, &home, &set, 30), "the server did not recycle: {}", server_logs(&home));
    assert!(server_logs(&home).contains("exits to recycle: 2 builds"), "{}", server_logs(&home));
    // Its exit leaves no cold-start stamp behind.
    let stamps: Vec<_> = std::fs::read_dir(short_run(&home).join("lsc"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "check-stamp"))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    assert!(stamps.is_empty(), "the server left {stamps:?}");
}

#[test]
fn a_forked_cold_check_counts_toward_no_recycle() {
    let (directory, home, _guard) = setup("forkrecycle");
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "2"), ("LSC_SERVER_FORK", "on")];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    let first = server_pid(&directory, &home, &set);
    assert!(first.is_some(), "no server after the first check: {}", server_logs(&home));
    // Three more cold checks, each of other words than the one before.
    for (round, words) in ["./main.lsc", "main.lsc", "./main.lsc"].iter().enumerate() {
        wait_idle(&home);
        let out = lsc(&directory, &home, &["check", words], &set);
        assert!(out.status.success(), "cold {round} failed: {}", text(&out.stderr));
        wait_idle(&home);
        let (path, _) = last_path(&home);
        assert_eq!(path, "cold:arg_change", "cold {round}: {}", check_log(&home));
    }
    assert_eq!(server_pid(&directory, &home, &set), first, "the server changed: {}", server_logs(&home));
    assert!(
        !server_logs(&home).contains("exits to recycle"),
        "forked cold checks recycled it: {}",
        server_logs(&home)
    );
    assert!(
        check_log(&home).lines().all(|l| l.contains(" forked=1")),
        "a cold check that ran in a child is not marked so: {}",
        check_log(&home)
    );
}

/// The pids whose parent is `parent`, zombies included, from /proc.
fn children_of(parent: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|pid| pid.bytes().all(|b| b.is_ascii_digit()))
        .filter(|pid| {
            // After the command's `)`: the state, then the parent's pid.
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .and_then(|stat| stat.rsplit_once(')').map(|(_, rest)| rest.to_string()))
                .and_then(|rest| rest.split_whitespace().nth(1).map(str::to_string))
                .is_some_and(|ppid| ppid == parent)
        })
        .collect()
}

/// The first child of `parent` seen within `secs` seconds, or None.
fn child_within(parent: &str, secs: u64) -> Option<String> {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(secs) {
        if let Some(child) = children_of(parent).into_iter().next() {
            return Some(child);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// Whether, within `secs` seconds, `parent` has no child left, zombies
/// included.
fn no_children_within(parent: &str, secs: u64) -> bool {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(secs) {
        if children_of(parent).is_empty() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// A refused fork (`LSC_SERVER_TEST_FORK=refuse`) checks cold in the
/// server's own process, as `LSC_SERVER_FORK=off` does: it primes, the next
/// body edit passes warm, the server's log says why, and each cold check
/// counts toward the recycle (`LSC_SERVER_RECYCLE_BUILDS=2`).
#[test]
fn a_refused_fork_checks_cold_in_the_servers_own_process() {
    let (directory, home, _guard) = setup("forkrefused");
    let set = [
        ("LSC_CHECK_DAEMON", "on"),
        ("LSC_SERVER_RECYCLE_BUILDS", "2"),
        ("LSC_SERVER_FORK", "on"),
        ("LSC_SERVER_TEST_FORK", "refuse"),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    // Byte for byte the unserved check's: the server logs why after its
    // reply, never in the client's output.
    let plain = unserved(&directory, &home);
    assert_eq!(out.status.code(), plain.status.code(), "first: the status differs from an unserved check");
    assert_eq!(text(&out.stdout), text(&plain.stdout), "first: standard output differs");
    assert_eq!(text(&out.stderr), text(&plain.stderr), "first: standard error differs");
    let line = last_path(&home).1;
    assert!(line.contains(" primed: "), "the refused fork's cold check did not prime: {line}");
    assert!(!line.contains(" forked=1"), "a refused fork is marked forked: {line}");
    let logs = server_logs(&home);
    assert!(
        logs.contains(
            "the cold check runs in the server's own process: proc.fork: refused, as LSC_SERVER_TEST_FORK=refuse asks"
        ),
        "the server's log does not say why: {logs}"
    );
    let first = server_pid(&directory, &home, &set);
    assert!(first.is_some(), "no server after the first check: {logs}");
    std::fs::write(directory.join("util/util.lsc"), util("\"in the server\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "body edit");
    passes(&out, &path, &["fast_body_only"], "body edit", &home);
    // Other words: the second cold check in this process, which recycles it.
    wait_idle(&home);
    let out = lsc(&directory, &home, &["check", "./main.lsc"], &set);
    assert!(out.status.success(), "the check of other words failed: {}", text(&out.stderr));
    wait_idle(&home);
    assert_eq!(last_path(&home).0, "cold:arg_change", "{}", check_log(&home));
    assert!(gone_within(&directory, &home, &set, 30), "the server did not recycle: {}", server_logs(&home));
    assert!(server_logs(&home).contains("exits to recycle: 2 builds"), "{}", server_logs(&home));
}

/// `LSC_CHECK_DAEMON=auto` on Linux with the fork on serves as `on` does,
/// each cold check in a forked child; with `LSC_SERVER_FORK=off` it serves
/// no check at all.
#[test]
fn auto_serves_with_the_fork_and_not_without_it() {
    let (directory, home, _guard) = setup("auto");
    let set = [("LSC_CHECK_DAEMON", "auto"), ("LSC_SERVER_FORK", "on")];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    let line = last_path(&home).1;
    assert!(line.contains(" forked=1"), "auto's cold check did not fork: {line}");
    assert!(line.contains(" primed: "), "auto's cold check did not prime: {line}");
    std::fs::write(directory.join("util/util.lsc"), util("\"auto\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "body edit");
    passes(&out, &path, &["fast_body_only"], "body edit", &home);
    let plain = unserved(&directory, &home);
    assert_eq!(text(&out.stderr), text(&plain.stderr), "body edit: standard error differs");
    let off = [("LSC_CHECK_DAEMON", "auto"), ("LSC_SERVER_FORK", "off")];
    wait_idle(&home);
    let lines = check_log(&home).lines().count();
    let out = lsc(&directory, &home, &["check", "main.lsc"], &off);
    assert!(out.status.success(), "auto without the fork failed: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), text(&plain.stderr), "auto without the fork: standard error differs");
    wait_idle(&home);
    assert_eq!(
        check_log(&home).lines().count(),
        lines,
        "auto without the fork served a check: {}",
        check_log(&home)
    );
}

/// `LSC_CHECK_DAEMON=auto` where the runtime refuses the fork
/// (`LSC_SERVER_TEST_FORK=refuse`): the cold check runs in the server's own
/// process and answers byte for byte as the unserved check, but primes
/// nothing, leaves no `.check-loaded`, and the server exits after its reply,
/// so the next check is a new server's first and never warm. Explicit `on`
/// keeps its own reading (`a_refused_fork_checks_cold_in_the_servers_own_process`).
#[test]
fn auto_with_a_refused_fork_primes_nothing_and_the_server_exits() {
    let (directory, home, _guard) = setup("autorefused");
    let set = [("LSC_CHECK_DAEMON", "auto"), ("LSC_SERVER_FORK", "on"), ("LSC_SERVER_TEST_FORK", "refuse")];
    let plain = unserved(&directory, &home);
    for at in ["first", "again"] {
        let (out, path, _) = served(&directory, &home, &set, at);
        passes(&out, &path, &["cold:first"], at, &home);
        assert_eq!(out.status.code(), plain.status.code(), "{at}: the status differs from an unserved check");
        assert_eq!(text(&out.stdout), text(&plain.stdout), "{at}: standard output differs");
        assert_eq!(text(&out.stderr), text(&plain.stderr), "{at}: standard error differs");
        let line = last_path(&home).1;
        assert!(
            line.contains("not primed: LSC_CHECK_DAEMON=auto and the fork was refused"),
            "{at}: auto with a refused fork primed: {line}"
        );
        assert!(!line.contains(" forked=1"), "{at}: a refused fork is marked forked: {line}");
        assert!(
            gone_within(&directory, &home, &set, 30),
            "{at}: the server did not exit: {}",
            server_logs(&home)
        );
        let marks = live_server_marks(&home);
        assert!(marks.is_empty(), "{at}: the exited server left {marks:?}");
        let logs = server_logs(&home);
        assert!(
            logs.contains("exits: LSC_CHECK_DAEMON=auto and the cold check's fork was refused"),
            "{at}: the server's log does not say why it exits: {logs}"
        );
        std::fs::write(directory.join("util/util.lsc"), util(&format!("\"{at}\""))).unwrap();
    }
}

/// A forked cold check's child killed before it hands back: the client
/// gets a failed status (never a pass), nothing primes, the server reaps the
/// child and logs it, and the next check, by the same server, runs cold and
/// primes again. `LSC_SERVER_TEST_FORK=hold:<ms>` holds each child before
/// its check, so the test can kill it.
#[test]
fn a_forked_cold_check_whose_child_dies_primes_nothing() {
    let (directory, home, _guard) = setup("forkdies");
    let set = [
        ("LSC_CHECK_DAEMON", "on"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_SERVER_FORK", "on"),
        ("LSC_SERVER_TEST_FORK", "hold:5000"),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    assert!(last_path(&home).1.contains(" primed: "), "the first check did not prime: {}", check_log(&home));
    let pid = server_pid(&directory, &home, &set).expect("no server after the first check");
    // Other words, so the check is cold; its child is killed in its hold.
    wait_idle(&home);
    assert!(no_children_within(&pid, 10), "the first check's child was not reaped: {}", server_logs(&home));
    let held = lsc_command(&directory, &home, &["check", "./main.lsc"], &set)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("lsc did not start");
    let child = child_within(&pid, 30).expect("the cold check forked no child");
    let killed = Command::new("kill").args(["-KILL", &child]).checked_status();
    assert!(killed.success(), "kill -KILL {child} failed");
    let out = held.wait_with_output().expect("the client did not end");
    let err = text(&out.stderr);
    assert!(!err.contains("is not served"), "the killed check was not served: {err}");
    assert!(!out.status.success(), "a check whose child was killed passed: {err}\n{}", check_log(&home));
    wait_idle(&home);
    let (path, line) = last_path(&home);
    assert_eq!(path, "cold:arg_change", "{}", check_log(&home));
    assert!(line.contains(" forked=1"), "the killed check is not marked forked: {line}");
    assert!(line.contains(" not primed: status "), "a check whose child died primed: {line}");
    let logs = server_logs(&home);
    assert!(
        logs.contains(&format!("the cold check's child {child} ended "))
            && logs.contains("before it handed back"),
        "the server's log does not say the child died: {logs}"
    );
    assert!(no_children_within(&pid, 10), "the killed child was not reaped: {logs}");
    // The same words again: cold, since nothing primed, and it passes and
    // primes; the next check is warm.
    let out = lsc(&directory, &home, &["check", "./main.lsc"], &set);
    assert!(out.status.success(), "the check after the child died failed: {}", text(&out.stderr));
    wait_idle(&home);
    let (path, line) = last_path(&home);
    assert_eq!(path, "cold:not_clean", "{}", check_log(&home));
    assert!(line.contains(" primed: "), "the check after the child died did not prime: {line}");
    let out = lsc(&directory, &home, &["check", "./main.lsc"], &set);
    assert!(out.status.success(), "the warm check failed: {}", text(&out.stderr));
    wait_idle(&home);
    assert_eq!(last_path(&home).0, "no_edits", "{}", check_log(&home));
    assert_eq!(server_pid(&directory, &home, &set).as_deref(), Some(pid.as_str()), "another server serves");
    assert!(no_children_within(&pid, 10), "a child left: {}", server_logs(&home));
}

/// Under `verify`, the oracle's forked child killed before it hands back:
/// `verify:oracle_died` (not a mismatch), a failed status, never a pass; the
/// state is dropped, so the next check runs cold and primes again; the same
/// server serves it.
#[test]
fn verify_whose_oracle_child_dies_fails_and_drops_the_state() {
    let (directory, home, _guard) = setup("oracledies");
    let set = [
        ("LSC_CHECK_DAEMON", "verify"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_SERVER_FORK", "on"),
        ("LSC_SERVER_TEST_FORK", "hold:5000"),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    assert!(last_path(&home).1.contains(" primed: "), "the first check did not prime: {}", check_log(&home));
    let pid = server_pid(&directory, &home, &set).expect("no server after the first check");
    std::fs::write(directory.join("util/util.lsc"), util("\"oracle dies\"")).unwrap();
    wait_idle(&home);
    assert!(no_children_within(&pid, 10), "the first check's child was not reaped: {}", server_logs(&home));
    let held = lsc_command(&directory, &home, &["check", "main.lsc"], &set)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("lsc did not start");
    let child = child_within(&pid, 30).expect("the oracle forked no child");
    let killed = Command::new("kill").args(["-KILL", &child]).checked_status();
    assert!(killed.success(), "kill -KILL {child} failed");
    let out = held.wait_with_output().expect("the client did not end");
    let err = text(&out.stderr);
    assert!(!err.contains("is not served"), "the check was not served: {err}");
    assert!(!out.status.success(), "a check whose oracle died passed: {err}\n{}", check_log(&home));
    wait_idle(&home);
    let (path, line) = last_path(&home);
    assert_eq!(path, "verify:oracle_died", "{}", check_log(&home));
    assert!(line.contains(" forked=1"), "the oracle is not marked forked: {line}");
    assert!(line.contains(" fast=fast_body_only"), "the warm pass the oracle was to judge: {line}");
    assert!(
        !check_log(&home).contains("verify:MISMATCH"),
        "a dead oracle read as a mismatch: {}",
        check_log(&home)
    );
    assert!(no_children_within(&pid, 10), "the killed child was not reaped: {}", server_logs(&home));
    // The state was dropped: cold, and it primes again.
    let (out, path, _) = served(&directory, &home, &set, "after the oracle died");
    passes(&out, &path, &["cold:not_clean"], "after the oracle died", &home);
    assert!(last_path(&home).1.contains(" primed: "), "it did not prime again: {}", check_log(&home));
    let (out, path, _) = served(&directory, &home, &set, "warm again");
    passes(&out, &path, &["verify:ok"], "warm again", &home);
    assert_eq!(server_pid(&directory, &home, &set).as_deref(), Some(pid.as_str()), "another server serves");
}

/// A failed wait on a forked cold check's child
/// (`LSC_SERVER_TEST_FORK=wait_error`): the server kills and reaps the
/// child, the client gets status 1, nothing primes, and the server serves
/// the next check (cold again, as nothing primed).
#[test]
fn a_failed_wait_on_a_forked_cold_check_primes_nothing() {
    let (directory, home, _guard) = setup("forkwaiterror");
    let set = [
        ("LSC_CHECK_DAEMON", "on"),
        ("LSC_SERVER_RECYCLE_BUILDS", "0"),
        ("LSC_SERVER_FORK", "on"),
        ("LSC_SERVER_TEST_FORK", "wait_error"),
    ];
    let (out, path, _) = served(&directory, &home, &set, "first");
    assert_eq!(out.status.code(), Some(1), "the check whose wait failed: {}", text(&out.stderr));
    assert_eq!(path, "cold:first", "{}", check_log(&home));
    let line = last_path(&home).1;
    assert!(line.contains(" not primed: status 1"), "a check whose wait failed primed: {line}");
    let logs = server_logs(&home);
    assert!(
        logs.contains("could not be waited on: failed, as LSC_SERVER_TEST_FORK=wait_error asks"),
        "the server's log does not say the wait failed: {logs}"
    );
    let pid = server_pid(&directory, &home, &set).expect("no server after the failed wait");
    assert!(no_children_within(&pid, 10), "the child was not killed and reaped: {logs}");
    let (out, path, _) = served(&directory, &home, &set, "next");
    assert_eq!(out.status.code(), Some(1), "the next check: {}", text(&out.stderr));
    assert_eq!(path, "cold:not_clean", "{}", check_log(&home));
    assert_eq!(server_pid(&directory, &home, &set).as_deref(), Some(pid.as_str()), "another server serves");
    assert!(no_children_within(&pid, 10), "a child left: {}", server_logs(&home));
}

/// One served step: its status, standard output, standard error and path.
type Step = (Option<i32>, String, String, String);

/// Under `verify`, the oracle's cold check in a forked child
/// (`LSC_SERVER_FORK=on`, `forked=1`) and in the server's own process
/// (`off`) give the client the same status and bytes at each step, the
/// unserved check's, with a warning to replay; every warm pass is
/// `verify:ok` with `raw=1`, and none is a mismatch.
#[test]
fn verify_holds_a_forked_oracle_to_what_one_in_process_says() {
    let (directory, home, _guard) = setup("forkverify");
    let mut said: Vec<Vec<Step>> = Vec::new();
    for fork in ["on", "off"] {
        std::fs::write(directory.join("util/warn.lsc"), warn_file("")).unwrap();
        std::fs::write(directory.join("util/util.lsc"), util("\"hello\"")).unwrap();
        let set =
            [("LSC_CHECK_DAEMON", "verify"), ("LSC_SERVER_RECYCLE_BUILDS", "0"), ("LSC_SERVER_FORK", fork)];
        let edit = |body: &str| std::fs::write(directory.join("util/util.lsc"), util(body)).unwrap();
        let lines_before = check_log(&home).lines().count();
        let mut steps = Vec::new();
        let mut step = |at: &str| {
            let (out, path, _) = served(&directory, &home, &set, &format!("{fork}: {at}"));
            let plain = unserved(&directory, &home);
            assert_eq!(out.status.code(), plain.status.code(), "{fork}: {at} ({path}): the status differs");
            assert_eq!(
                text(&out.stdout),
                text(&plain.stdout),
                "{fork}: {at} ({path}): standard output differs"
            );
            assert_eq!(
                text(&out.stderr),
                text(&plain.stderr),
                "{fork}: {at} ({path}): standard error differs"
            );
            steps.push((out.status.code(), text(&out.stdout), text(&out.stderr), path));
        };
        step("first");
        step("no edit");
        edit("\"verified\"");
        step("a body edit");
        edit("2");
        step("a type error");
        edit("\"fixed\"");
        step("the fix");
        edit("\"verified again\"");
        step("a body edit after the fix");
        let log = check_log(&home);
        let lines: Vec<&str> = log.lines().skip(lines_before).collect();
        let oks: Vec<&&str> = lines.iter().filter(|l| l.contains("path=verify:ok")).collect();
        assert_eq!(oks.len(), 3, "{fork}: verify:ok lines: {log}");
        for line in &oks {
            assert!(line.contains(" raw=1"), "{fork}: a verify:ok whose bytes differ as they are: {line}");
            assert_eq!(line.contains(" forked=1"), fork == "on", "{fork}: where the oracle ran: {line}");
        }
        assert!(!log.contains("verify:MISMATCH"), "{fork}: a mismatch: {log}");
        said.push(steps);
        let _ = lsc(&directory, &home, &["server", "stop", "--all"], &set);
        assert!(
            gone_within(&directory, &home, &set, 30),
            "{fork}: the server did not stop: {}",
            server_logs(&home)
        );
    }
    let strip = |steps: &[Step]| {
        steps.iter().map(|(code, out, err, _)| (*code, out.clone(), err.clone())).collect::<Vec<_>>()
    };
    assert_eq!(
        strip(&said[0][..]),
        strip(&said[1][..]),
        "the forked oracle and the one in process said other things"
    );
    let paths = |steps: &[Step]| steps.iter().map(|(_, _, _, path)| path.clone()).collect::<Vec<_>>();
    assert_eq!(
        paths(&said[0][..]),
        paths(&said[1][..]),
        "the forked oracle and the one in process took other paths"
    );
}

#[test]
fn with_the_switch_off_a_check_starts_no_server() {
    let (directory, home, _guard) = setup("off");
    let out = unserved(&directory, &home);
    assert!(out.status.success(), "the check failed: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "an unserved check printed on standard error");
    let again = unserved(&directory, &home);
    assert!(again.status.success(), "the check failed: {}", text(&again.stderr));
    assert_eq!(
        server_pid(&directory, &home, &[("LSC_CHECK_DAEMON", "off")]),
        None,
        "a server started for a check under off: {}",
        server_logs(&home)
    );
    assert_eq!(check_log(&home), "", "a daemon-check.log with the switch off");
    // A value the switch does not take stops lsc, naming it.
    let bad = lsc(&directory, &home, &["check", "main.lsc"], &[("LSC_CHECK_DAEMON", "maybe")]);
    assert!(!bad.status.success(), "LSC_CHECK_DAEMON=maybe was taken");
    assert!(
        text(&bad.stderr).contains("LSC_CHECK_DAEMON"),
        "the refusal names no switch: {}",
        text(&bad.stderr)
    );
}

/// With `LSC_CHECK_DAEMON` unset the default is `auto`. With
/// `LSC_SERVER_FORK=off` no check is served and no server starts; where the
/// runtime refuses the fork, the cold check answers byte for byte the
/// unserved (`off`) check, primes nothing, and the server exits after its
/// reply; on Linux with the fork on a check is served, its cold check in a
/// forked child, and the next edit passes warm, each byte for byte the
/// unserved check. (`lsc server status` in `server_pid` lists every running
/// server in the folder regardless of `LSC_SERVER_FORK`, so the steps run in
/// this order: each starts with no server.)
#[test]
fn with_the_switch_unset_a_check_is_auto() {
    let (directory, home, _guard) = setup("unset");
    let plain = unserved(&directory, &home);

    // The fork off: the default serves no check and starts no server.
    let off = [("LSC_SERVER_FORK", "off")];
    let out = lsc(&directory, &home, &["check", "main.lsc"], &off);
    assert!(out.status.success(), "the default without the fork failed: {}", text(&out.stderr));
    assert_eq!(
        text(&out.stderr),
        text(&plain.stderr),
        "the default without the fork: standard error differs"
    );
    assert_eq!(
        server_pid(&directory, &home, &off),
        None,
        "a server started without the fork: {}",
        server_logs(&home)
    );
    assert_eq!(check_log(&home), "", "the default without the fork served a check");

    // A fork the runtime refuses: cold, nothing primed, and the server exits.
    let refused = [("LSC_SERVER_FORK", "on"), ("LSC_SERVER_TEST_FORK", "refuse")];
    let (out, path, _) = served(&directory, &home, &refused, "refused");
    passes(&out, &path, &["cold:first"], "refused", &home);
    assert_eq!(text(&out.stderr), text(&plain.stderr), "refused: standard error differs");
    let line = last_path(&home).1;
    assert!(
        line.contains("not primed: LSC_CHECK_DAEMON=auto and the fork was refused"),
        "the default with a refused fork primed: {line}"
    );
    assert!(!line.contains(" forked=1"), "a refused fork is marked forked: {line}");
    assert!(
        gone_within(&directory, &home, &refused, 30),
        "the default with a refused fork: the server did not exit: {}",
        server_logs(&home)
    );

    // The fork on: served, the cold check forked and primed, then warm.
    let set = [("LSC_SERVER_FORK", "on")];
    let (out, path, _) = served(&directory, &home, &set, "first");
    passes(&out, &path, &["cold:first"], "first", &home);
    assert_eq!(text(&out.stderr), text(&plain.stderr), "first: standard error differs");
    let line = last_path(&home).1;
    assert!(line.contains(" forked=1"), "the default's cold check did not fork: {line}");
    assert!(line.contains(" primed: "), "the default's cold check did not prime: {line}");
    assert!(
        server_pid(&directory, &home, &set).is_some(),
        "no server under the default: {}",
        server_logs(&home)
    );
    std::fs::write(directory.join("util/util.lsc"), util("\"unset\"")).unwrap();
    let (out, path, _) = served(&directory, &home, &set, "body edit");
    passes(&out, &path, &["fast_body_only"], "body edit", &home);
    let plain = unserved(&directory, &home);
    assert_eq!(text(&out.stderr), text(&plain.stderr), "body edit: standard error differs");
    assert_eq!(out.status.code(), plain.status.code(), "body edit: the status differs");
}

/// A program of `modules` modules of `files` files of `fns` functions each,
/// whose `main` imports every module.
fn many_modules(directory: &Path, modules: usize, files: usize, fns: usize) {
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    let mut main = String::new();
    for m in 0..modules {
        main.push_str(&format!("import m{m}\n"));
    }
    main.push_str("\nfn main[log]():\n");
    for m in 0..modules {
        main.push_str(&format!("  log(m{m}.n{m}f0g0())\n"));
    }
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    for m in 0..modules {
        let dir = directory.join(format!("m{m}"));
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..files {
            let mut body = String::new();
            for n in 0..fns {
                body.push_str(&format!("pub fn n{m}f{f}g{n}() -> str:\n  \"m{m} f{f} n{n}\"\n\n"));
            }
            std::fs::write(dir.join(format!("f{f}.lsc")), body).unwrap();
        }
    }
}

#[test]
fn a_warm_body_edit_of_a_large_program_beats_its_cold_check() {
    let directory = scratch("bench");
    let home = scratch("bench-home");
    let _guard = Cleanup { directory: directory.clone(), home: home.clone() };
    let (modules, files, fns) = (40, 5, 20);
    many_modules(&directory, modules, files, fns);
    let set = [("LSC_CHECK_DAEMON", "on"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];

    // Cold, unserved, twice (the second with the check cache warm). The
    // compiler under test is built first, so the cold time is the check's.
    let _ = lsc_named(&home);
    let began = Instant::now();
    let cold = unserved(&directory, &home);
    let cold_first = began.elapsed();
    assert!(cold.status.success(), "the cold check failed: {}", text(&cold.stderr));
    let target = directory.join("m17/f2.lsc");
    let original = std::fs::read_to_string(&target).unwrap();
    std::fs::write(&target, original.replace("\"m17 f2 n3\"", "\"m17 f2 n3, cold\"")).unwrap();
    let began = Instant::now();
    let cold = unserved(&directory, &home);
    let cold_edit = began.elapsed();
    assert!(cold.status.success(), "the cold edit check failed: {}", text(&cold.stderr));

    // Served: the prime, then warm body edits.
    let (out, path, primed_took) = served(&directory, &home, &set, "prime");
    passes(&out, &path, &["cold:first"], "prime", &home);
    let mut warm = Vec::new();
    for round in 0..5 {
        std::fs::write(&target, original.replace("\"m17 f2 n3\"", &format!("\"m17 f2 n3, warm {round}\"")))
            .unwrap();
        let (out, path, took) = served(&directory, &home, &set, &format!("warm {round}"));
        passes(&out, &path, &["fast_body_only"], &format!("warm {round}"), &home);
        warm.push(took);
    }
    warm.sort();
    let median = warm[warm.len() / 2];
    let pid = server_pid(&directory, &home, &set).unwrap_or_default();
    let rss = rss_mb(&pid);
    let line = last_path(&home).1;
    eprintln!(
        "bench: {modules} modules, {} files, {} functions: unserved cold check {cold_first:?}, unserved check after a \
         body edit {cold_edit:?}, served prime {primed_took:?}, warm body edit median {median:?} (all {warm:?}), \
         server resident {rss} MiB; last log line: {line}",
        modules * files + 1,
        modules * files * fns
    );
    assert!(
        median < cold_edit,
        "the warm check ({median:?}) was no faster than the cold one ({cold_edit:?})"
    );
    assert!(rss < 1536, "the server holds {rss} MiB, over 1.5 GiB");
}

/// Puts each file it holds back as it was when dropped, as the soak passes
/// or fails.
struct Restore {
    files: Vec<(PathBuf, String)>,
}

impl Drop for Restore {
    fn drop(&mut self) {
        for (path, original) in &self.files {
            let _ = std::fs::write(path, original);
        }
    }
}

/// A string literal of 7 to 41 letters, spaces, commas and dots, not after a
/// word's letter or `$`, in `line`: the literal's text. The seeded sites'.
fn soak_literal(line: &str) -> Option<String> {
    soak_literal_of(line, 7..=41, b" ,.")
}

/// The eligible sites' literal: 3 to 60 letters, digits, spaces, commas,
/// dots, `_` and `-`, starting with a letter. Wider than the seeded sites',
/// as few files pass the whole-file guards (`soak_eligible`).
fn soak_eligible_literal(line: &str) -> Option<String> {
    soak_literal_of(line, 3..=60, b" ,._-0123456789")
}

/// A string literal in `line` of a length in `lengths`, of letters and the
/// bytes `more`, starting with a letter, not after a word's letter or `$`.
fn soak_literal_of(line: &str, lengths: std::ops::RangeInclusive<usize>, more: &[u8]) -> Option<String> {
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'"'
            && (at == 0
                || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_' || bytes[at - 1] == b'$'))
        {
            let start = at + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end].is_ascii_alphabetic() || more.contains(&bytes[end])) {
                end += 1;
            }
            let length = end - start;
            if end < bytes.len()
                && bytes[end] == b'"'
                && lengths.contains(&length)
                && bytes[start].is_ascii_alphabetic()
            {
                return Some(line[start..end].to_string());
            }
            at = end.max(at + 1);
        } else {
            at += 1;
        }
    }
    None
}

/// The soak's sites: string literals in function bodies (an indented line)
/// of the non-test files of the folders `dirs` under `root` (by default
/// compiler/lsc and compiler/codegen), in an order a seed picks (xorshift,
/// then Fisher-Yates), the first `n`; `literal` finds a line's literal.
fn soak_sites(
    root: &Path,
    dirs: &[String],
    seed: u64,
    n: usize,
    literal: fn(&str) -> Option<String>,
) -> Vec<(String, usize, String)> {
    let mut sites = Vec::new();
    for dir in dirs {
        let dir = dir.as_str();
        let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".lsc") && !n.ends_with(".test.lsc") && !n.starts_with("test_"))
            .collect();
        names.sort();
        for name in names {
            let file = format!("{dir}/{name}");
            let body = std::fs::read_to_string(root.join(&file)).unwrap();
            for (i, line) in body.split('\n').enumerate() {
                if !line.starts_with("  ")
                    || line.trim_start().starts_with("//")
                    || line.contains("f'")
                    || line.contains("${")
                {
                    continue;
                }
                if let Some(literal) = literal(line) {
                    sites.push((file.clone(), i, literal));
                }
            }
        }
    }
    let mut state = seed.max(1);
    for i in (1..sites.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        sites.swap(i, (state % (i as u64 + 1)) as usize);
    }
    sites.truncate(n);
    sites
}

/// `text` with each line's `//` comment cut off where nothing before the
/// `//` is a quote, as the guards read code (server_check.lsc, `scCode`).
fn soak_code(text: &str) -> String {
    text.split('\n')
        .map(|l| match l.find("//") {
            Some(at) if !l[..at].contains('"') && !l[..at].contains('\'') => &l[..at],
            _ => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether `word` stands in `text` as a name of its own, not part of a
/// longer name and not a member after a `.` (server_check.lsc, `scHasWord`).
fn soak_has_word(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let name = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    text.match_indices(word).any(|(at, _)| {
        let end = at + word.len();
        (end >= bytes.len() || !name(bytes[end]))
            && (at == 0 || !(name(bytes[at - 1]) || bytes[at - 1] == b'.'))
    })
}

/// Whether some `quote` in `text` is followed, past any spaces, by a colon
/// (hand_json.lsc, `hjQuoteThenColon`).
fn soak_quote_then_colon(text: &str, quote: &str) -> bool {
    text.match_indices(quote).any(|(at, _)| text[at + quote.len()..].trim_start_matches(' ').starts_with(':'))
}

/// Hand-built JSON's prefilter, as the guard reads it (hand_json.lsc,
/// `hjMayHold`): whether `text` may hold a site, which sends any edit of
/// its file cold.
fn soak_hand_json_may_hold(text: &str) -> bool {
    if text.contains("hand-json") && text.contains("allow:") {
        return true;
    }
    if (text.contains("now ") || text.contains('(')) && (text.contains("\"{\"") || text.contains("\"[\"")) {
        return true;
    }
    if text.contains('+')
        && text.contains("\":\"")
        && ["quote(", "jcsString(", "\\\"\"", "f'\\\""].iter().any(|m| text.contains(m))
    {
        return true;
    }
    if text.contains("\\\":") || soak_quote_then_colon(text, "\\\" ") {
        return true;
    }
    if !(text.contains("f'") || text.contains("raw'") || text.contains("f\"")) {
        return false;
    }
    text.contains("\":") || soak_quote_then_colon(text, "\" ")
}

/// Whether a soak site's body edit is one the warm check may answer. Its
/// file passes the guards that read a whole file (server_check.lsc,
/// `serverCheckGuard`), as they read it, before the edit and after it (the
/// edit puts ` (e<n>)` in the literal): no cold warning (`warned`), no
/// `print` in its code (the prod guard), nothing hand-built JSON's
/// prefilter takes, no flag getter's name, not a test program's file; and
/// its function holds no `?:`. The guards that read a function's types
/// are not mirrored: one the site meets only falls back, and the soak
/// counts it by reason.
fn soak_eligible(root: &Path, file: &str, line_no: usize, literal: &str, warned: &[String]) -> bool {
    let name = file.rsplit('/').next().unwrap_or(file);
    if warned.iter().any(|w| w == file)
        || name.starts_with("test_")
        || name.starts_with("test-")
        || name.ends_with(".test.lsc")
    {
        return false;
    }
    let body = std::fs::read_to_string(root.join(file)).unwrap();
    let mut lines: Vec<&str> = body.split('\n').collect();
    let edited_line = lines[line_no].replacen(&format!("\"{literal}\""), &format!("\"{literal} (e0)\""), 1);
    lines[line_no] = &edited_line;
    let edited = lines.join("\n");
    let getters = ["getBool", "getInt", "getString", "getList", "optBool", "optInt", "optString"];
    for text in [body.as_str(), edited.as_str()] {
        if soak_has_word(&soak_code(text), "print")
            || soak_hand_json_may_hold(text)
            || getters.iter().any(|g| text.contains(g))
        {
            return false;
        }
    }
    let Some(head) = (0..=line_no).rev().find(|&i| !lines[i].starts_with(' ') && !lines[i].trim().is_empty())
    else {
        return false;
    };
    if !(lines[head].starts_with("fn ") || lines[head].starts_with("pub fn ")) {
        return false;
    }
    let end = (line_no + 1..lines.len())
        .find(|&i| !lines[i].starts_with(' ') && !lines[i].trim().is_empty())
        .unwrap_or(lines.len());
    !lines[head..end].iter().any(|l| l.contains("?:"))
}

/// 21. The soak's reading of the whole-file guards (`soak_eligible`) takes
///     what they take: each of hand-built JSON's prefilter branches, a
///     prod `print`, a flag getter, a test program's file; it passes a
///     plain function's literal. And a guard's kind is read out of the
///     log line's `detail=guard=`.
#[test]
fn soak_eligible_reads_the_whole_file_guards() {
    for (text, held) in [
        ("fn f() -> str:\n  \"plain text here\"\n", false),
        ("fn f() -> str:\n  \"plain text here\"\nfn g(x: str) -> str:\n  f'{\"a\": ${x}}'\n", true),
        ("fn f() -> str:\n  \"plain text here\"\nfn g(x: str) -> str:\n  \"{\" + x\n", true),
        ("fn f(k: str) -> str:\n  quote(k) + \":\" + \"1\"\n", true),
        ("fn f() -> str:\n  \"\\\": 1\"\n", true),
        ("// allow: hand-json\nfn f() -> str:\n  \"plain text here\"\n", true),
    ] {
        assert_eq!(soak_hand_json_may_hold(text), held, "{text:?}");
    }
    assert!(soak_has_word(&soak_code("fn f():\n  print(\"x\")\n"), "print"));
    assert!(!soak_has_word(&soak_code("fn f():\n  // print(\"x\")\n  io.print(1)\n  printed()\n"), "print"));
    let root = scratch("soak-eligible");
    let dir = root.join("compiler/lsc");
    std::fs::create_dir_all(&dir).unwrap();
    let site = "fn f() -> str:\n  \"plain text here\"\n";
    for (name, extra, eligible) in [
        ("plain.lsc", "", true),
        ("printed.lsc", "fn g():\n  print(\"x\")\n", false),
        ("json.lsc", "fn g(x: str) -> str:\n  f'{\"a\": ${x}}'\n", false),
        ("flags.lsc", "fn g(p: Parsed) -> bool:\n  p.getBool(\"x\")\n", false),
        ("test_plain.lsc", "", false),
        ("coalesce.lsc", "", false),
    ] {
        let text = if name == "coalesce.lsc" {
            "fn f(x: str | null) -> str:\n  \"plain text here\"\n  x ?: \"y\"\n".to_string()
        } else {
            format!("{site}{extra}")
        };
        std::fs::write(dir.join(name), text).unwrap();
        let file = format!("compiler/lsc/{name}");
        assert_eq!(soak_eligible(&root, &file, 1, "plain text here", &[]), eligible, "{name}");
        if eligible {
            assert!(
                !soak_eligible(&root, &file, 1, "plain text here", std::slice::from_ref(&file)),
                "{name}, warned"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(soak_eligible_literal("  arch(\"x86_64-linux\")"), Some("x86_64-linux".to_string()));
    assert_eq!(soak_literal("  arch(\"x86_64-linux\")"), None);
    let line = "1 lsc-x /t: path=fallback:soundness_guard status=0 edited=1 detail=guard=hand_json";
    assert_eq!(soak_reason("fallback:soundness_guard", line), "fallback:soundness_guard/hand_json");
}

/// A served check's path with its guard's kind or check_file's reason, as
/// the soak counts fallbacks.
fn soak_reason(path: &str, line: &str) -> String {
    for word in line.split_whitespace() {
        // The log line says a guard as `detail=guard=<kind>...`.
        let word = word.strip_prefix("detail=").unwrap_or(word);
        if let Some(guard) = word.strip_prefix("guard=") {
            let parts: Vec<&str> = guard.split(':').collect();
            let keep = if parts[0] == "may_warn" { 2 } else { 1 };
            return format!("{path}/{}", parts[..keep.min(parts.len())].join(":"));
        }
        if let Some(why) = word.strip_prefix("why=")
            && path == "fallback:fns_not_native"
        {
            return format!("{path}/{}", why.split(':').next().unwrap_or(""));
        }
    }
    path.to_string()
}

/// The `daemon-check.log` line a soak check owns, its path and the line: the
/// server writes a served check's one line after the check's prime and only
/// then goes idle, so the check owns it only when the server was idle before
/// it and idle again after it, and exactly one line came. Else none is
/// counted: a wait that ran out could leave the check before's line to come
/// late, read as this one's.
fn soak_owned_line(
    idle_before: bool,
    idle_after: bool,
    new_lines: &[&str],
) -> Result<(String, String), String> {
    if !idle_before {
        return Err("the server was busy before the check".to_string());
    }
    if !idle_after {
        return Err("the server was still busy after the check".to_string());
    }
    let [line] = new_lines else {
        return Err(format!("{} new log lines, not one", new_lines.len()));
    };
    match line.split_whitespace().find_map(|w| w.strip_prefix("path=")) {
        Some(path) if !path.is_empty() => Ok((path.to_string(), line.to_string())),
        _ => Err("the new log line has no path".to_string()),
    }
}

/// 20. The soak counts a check's line only when it owns it (one new line,
///     idle before and after): a late line from the check before, two lines,
///     none, or a wait that ran out is never counted.
#[test]
fn soak_counts_only_a_line_its_check_owns() {
    let line = "1 lsc-x /t: path=verify:ok status=0 raw=1";
    assert_eq!(soak_owned_line(true, true, &[line]), Ok(("verify:ok".to_string(), line.to_string())));
    let earlier = "1 lsc-x /t: path=fallback:diags status=1";
    for (idle_before, idle_after, lines) in [
        (false, true, vec![line]),
        (true, false, vec![line]),
        (true, true, vec![]),
        (true, true, vec![earlier, line]),
        (true, true, vec!["1 lsc-x /t: status=0"]),
        (true, true, vec!["1 lsc-x /t: path= status=0"]),
    ] {
        assert!(
            soak_owned_line(idle_before, idle_after, &lines).is_err(),
            "counted: idle {idle_before}/{idle_after}, {lines:?}"
        );
    }
}

/// 20. `wait_idle_up_to` says a wait ran out while a server stays busy or
///     resetting, and idle once neither is.
#[test]
fn wait_idle_up_to_says_a_wait_ran_out() {
    let home = scratch("idle-wait");
    let dir = short_run(&home).join("lsc");
    std::fs::create_dir_all(&dir).unwrap();
    assert!(wait_idle_up_to(&home, Duration::from_millis(200)).1);
    for mark in ["s.busy", "s.resetting"] {
        std::fs::write(dir.join(mark), "").unwrap();
        let (waited, idle) = wait_idle_up_to(&home, Duration::from_millis(200));
        assert!(!idle && waited >= Duration::from_millis(200), "{mark}: idle {idle} after {waited:?}");
        std::fs::remove_file(dir.join(mark)).unwrap();
    }
    assert!(wait_idle_up_to(&home, Duration::from_millis(200)).1);
    let _ = std::fs::remove_dir_all(short_run_path(&home));
    let _ = std::fs::remove_dir_all(&home);
}

/// A soak's counts by cohort: checks, warm passes (`fast_*` or `no_edits`
/// under `on`, `verify:ok` under `verify`), `verify:ok` with raw=1, the
/// client's wall times of warm passes and of cold checks (a cold path or a
/// fallback), and each path by reason.
#[derive(Default)]
struct SoakCohort {
    checks: usize,
    warm: usize,
    ok_raw: usize,
    warm_ms: Vec<u128>,
    cold_ms: Vec<u128>,
    reasons: std::collections::BTreeMap<String, usize>,
}

/// The median and p95 of `times`, in ms (0 for none).
fn soak_p50_p95(times: &[u128]) -> (u128, u128) {
    let mut sorted = times.to_vec();
    sorted.sort();
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0);
    let p95 =
        sorted.get(((sorted.len() as f64 - 1.0) * 0.95).round().max(0.0) as usize).copied().unwrap_or(0);
    (median, p95)
}

/// Whether a server of `home` holds its busy mark.
fn busy_mark(home: &Path) -> bool {
    std::fs::read_dir(short_run_path(home).join("lsc"))
        .map(|e| e.flatten().any(|e| e.path().extension().is_some_and(|x| x == "busy")))
        .unwrap_or(false)
}

/// Whether a served check's path is a warm answer: one no cold check ran
/// for before its reply (under `verify`, `verify:ok`, whose oracle ran after
/// a warm pass; never `verify:raced`, which proves nothing).
fn soak_is_warm(path: &str) -> bool {
    path.starts_with("fast_") || path == "no_edits" || path == "verify:ok"
}

/// The open file descriptors of process `pid`, or None once it is gone.
fn fd_count(pid: &str) -> Option<usize> {
    std::fs::read_dir(format!("/proc/{pid}/fd")).ok().map(|entries| entries.count())
}

/// Whether process `pid` is gone (or a zombie) within `secs` seconds.
fn pid_gone_within(pid: &str, secs: u64) -> bool {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(secs) {
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| stat.rsplit_once(')').map(|(_, rest)| rest.trim_start().chars().next()));
        match state {
            None | Some(Some('Z')) => return true,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    false
}

/// The marks of a live server in the server folder under `home`: its
/// socket, its busy, resetting and claim marks, its check's kept state and
/// cold-start stamp. A server that stopped leaves none.
fn live_server_marks(home: &Path) -> Vec<String> {
    let marks = ["sock", "busy", "resetting", "claim", "check-loaded", "check-stamp"];
    std::fs::read_dir(short_run_path(home).join("lsc"))
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| marks.iter().any(|m| x == *m)))
                // A client's `.claim` is a lock file (server.lsc
                // `serverClient`): it stays, by design, after its flock goes,
                // so it is live only while its lock is held.
                .filter(|p| p.extension().is_none_or(|x| x != "claim") || claim_held(p))
                .map(|p| p.display().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether some process holds the flock of the lock file `path`.
fn claim_held(path: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().read(true).open(path) else { return false };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

/// The soak's replay edits from `dir`, made off the soak from a checkout's
/// history (each the latest commit that changed a file the tree still holds
/// as that commit left it): `index.tsv`'s lines `<id>\t<file>\t<commit>`,
/// with `<id>.pre`, the file before that commit, and `<id>.post`, the file
/// as the commit left it and the tree holds it.
fn soak_replays(dir: &Path) -> Result<Vec<(String, String, String, String)>, String> {
    // A replay set that is named is never quietly empty or short: a missing
    // or unreadable index, a malformed line, or a missing side fails the soak.
    let index_path = dir.join("index.tsv");
    let index = std::fs::read_to_string(&index_path).map_err(|e| format!("{}: {e}", index_path.display()))?;
    let mut out = Vec::new();
    for (n, line) in index.lines().enumerate() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [id, file, commit] = parts[..] else {
            return Err(format!("index.tsv line {}: {line:?} is not an id, a file and a commit", n + 1));
        };
        if id.is_empty() || file.is_empty() || commit.is_empty() {
            return Err(format!("index.tsv line {}: {line:?} has an empty field", n + 1));
        }
        let pre =
            std::fs::read_to_string(dir.join(format!("{id}.pre"))).map_err(|e| format!("{id}.pre: {e}"))?;
        std::fs::read_to_string(dir.join(format!("{id}.post"))).map_err(|e| format!("{id}.post: {e}"))?;
        out.push((id.to_string(), file.to_string(), commit.to_string(), pre));
    }
    if out.is_empty() {
        return Err(format!("{} lists no replay", index_path.display()));
    }
    Ok(out)
}

/// Why a replay edit of `file` is outside a native check's module graph
/// (another target's file, or a tests folder's), or None. Such an edit is
/// counted as `replay_outside`, never as a forward replay.
fn soak_replay_outside(file: &str) -> Option<&'static str> {
    if [".js.lsc", ".node.lsc", ".dom.lsc", ".script.lsc"].iter().any(|ext| file.ends_with(ext)) {
        return Some("another target's file");
    }
    if file.starts_with("tests/") || file.contains("/tests/") {
        return Some("a tests folder's file");
    }
    None
}

/// Whether a raw `verify:ok` in `cohort` counts toward `MIN_OK`. These
/// cohorts never count:
/// - `replay_outside`: an edit outside a native check's graph;
/// - `replay_unseen`: a warm replay answer with no edited file seen
///   (`edited=0`), a no-edit answer;
/// - `concurrent`: a round's checks, whose reset check has no edit and
///   whose saves are judged by `verify:raced`.
///
/// Each is still counted in its cohort's own line.
fn soak_credited(cohort: &str) -> bool {
    !matches!(cohort, "replay_outside" | "replay_unseen" | "concurrent")
}

/// The `edited=` count of a `daemon-check.log` line, if it says one.
fn soak_edited(line: &str) -> Option<usize> {
    line.split_whitespace().find_map(|w| w.strip_prefix("edited=")).and_then(|n| n.parse().ok())
}

/// A client's standard error with the not-served notice that `LSC_SERVER_LOG=1`
/// (`lsc_command`) adds as its first line taken off, and whether it was there:
/// the rest is the unserved build's own, the bytes the oracle holds.
fn soak_unserved_notice(stderr: &[u8]) -> (bool, Vec<u8>) {
    let first_end = stderr.iter().position(|b| *b == b'\n').map_or(stderr.len(), |i| i + 1);
    let first = String::from_utf8_lossy(&stderr[..first_end]);
    let first = first.trim_end_matches('\n');
    if first.starts_with("lsc: this build is not served (") && first.ends_with("); it builds in a child") {
        (true, stderr[first_end..].to_vec())
    } else {
        (false, stderr.to_vec())
    }
}

/// The soak's label: `LSC_CHECK_DAEMON_SOAK_LABEL` (`given`) or `proof`, but
/// never `proof` under 100 raw `verify:ok` (`min_ok`): that is `smoke`.
fn soak_label(min_ok: usize, given: Option<&str>) -> String {
    let label = given.filter(|l| !l.is_empty()).unwrap_or("proof");
    if min_ok < 100 && label == "proof" { "smoke".to_string() } else { label.to_string() }
}

/// `name=n,...` floors of raw `verify:ok` by cohort.
fn soak_cohort_min(text: &str) -> Result<Vec<(String, usize)>, String> {
    let mut out = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, n) = part.split_once('=').ok_or_else(|| format!("{part:?} is not name=count"))?;
        let n = n.parse().map_err(|_| format!("{part:?}: {n:?} is not a count"))?;
        out.push((name.to_string(), n));
    }
    Ok(out)
}

/// Whether `path`, as a log line names it, is the tree's `file`.
fn soak_names_file(path: &str, file: &str) -> bool {
    path == file || path.ends_with(&format!("/{file}"))
}

/// What a concurrent round's own log lines show.
struct SoakRound {
    // `verify:raced` lines, and those naming a file other than the round's.
    raced: usize,
    wrong: Vec<String>,
    // A save shown to land during a check: a `verify:raced` naming the
    // round's file, or a cold check not primed because that file changed
    // during it. The busy mark and the answers alone never show it.
    mid_check: bool,
    why: String,
}

fn soak_round_evidence(lines: &[&str], file: &str) -> SoakRound {
    let mut round = SoakRound { raced: 0, wrong: Vec::new(), mid_check: false, why: String::new() };
    for line in lines {
        if line.contains("path=verify:raced") {
            round.raced += 1;
            let named = line.split(" raced_file=").nth(1).and_then(|s| s.split(' ').next()).unwrap_or("");
            if soak_names_file(named, file) {
                round.mid_check = true;
                round.why = "a verify:raced naming the round's file".to_string();
            } else {
                round.wrong.push(line.to_string());
            }
        }
        let changed = " changed during the cold check";
        let unprimed =
            line.split("not primed: ").nth(1).and_then(|rest| rest.find(changed).map(|at| &rest[..at]));
        if unprimed.is_some_and(|named| soak_names_file(named, file)) {
            round.mid_check = true;
            if round.why.is_empty() {
                round.why = "a cold check not primed: the round's file changed during it".to_string();
            }
        }
    }
    if round.why.is_empty() {
        round.why = "no log line shows the save during a check".to_string();
    }
    round
}

/// How a soak run is set up, for `soak_run_gates`.
#[derive(Clone, Copy)]
struct SoakRun<'a> {
    label: &'a str,
    modes: &'a [String],
    // A replay set was named, and how many of its edits the tree holds.
    replay_named: bool,
    kept: usize,
    min_kept: usize,
    restart_every: usize,
    concurrent: usize,
    // `LSC_CHECK_DAEMON_SOAK_COHORT_MIN` was given, not left to a default.
    cohort_min_declared: bool,
}

/// The run's own gates, before any mode: any run keeps at least `min_kept`
/// of its replay edits; a `proof` run checks under `verify`, names a replay
/// set and a kept minimum over 0, restarts the server, runs concurrent
/// rounds and declares its cohort floors, so the label never claims a part
/// the run left out.
fn soak_run_gates(r: &SoakRun) -> Vec<String> {
    let mut failures = Vec::new();
    if r.kept < r.min_kept {
        failures.push(format!("{} replay edits kept, under the {} wanted", r.kept, r.min_kept));
    }
    if r.label != "proof" {
        return failures;
    }
    if !r.modes.iter().any(|m| m == "verify") {
        failures.push(format!("a proof run without verify among its modes {:?}", r.modes));
    }
    if !r.replay_named || r.kept == 0 || r.min_kept == 0 {
        failures.push(format!(
            "a proof run needs a replay set with a kept minimum over 0 (named {}, kept {}, minimum {})",
            r.replay_named, r.kept, r.min_kept
        ));
    }
    if r.restart_every == 0 {
        failures.push("a proof run with no restarts (LSC_CHECK_DAEMON_SOAK_RESTART_EVERY 0)".to_string());
    }
    if r.concurrent == 0 {
        failures
            .push("a proof run with no concurrent round (LSC_CHECK_DAEMON_SOAK_CONCURRENT 0)".to_string());
    }
    if !r.cohort_min_declared {
        failures.push(
            "a proof run whose cohort floors are not declared (LSC_CHECK_DAEMON_SOAK_COHORT_MIN)".to_string(),
        );
    }
    failures
}

/// What one soak mode ended with, for `soak_gates`.
struct SoakEnd<'a> {
    label: &'a str,
    mode: &'a str,
    // This mode's lines of `daemon-check.log`, all of them, or why the log
    // could not be read at the end.
    log: &'a [&'a str],
    log_error: Option<&'a str>,
    // The checks whose log line the soak owned and counted.
    owned: usize,
    mismatch: usize,
    // Raw `verify:ok` in a credited cohort (`soak_credited`).
    ok_raw: usize,
    min_ok: usize,
    cohorts: &'a std::collections::BTreeMap<String, SoakCohort>,
    cohort_min: &'a [(String, usize)],
    adversarial_warm: &'a [String],
    rss_max: u64,
    rss_limit: u64,
    fds: &'a [(usize, String, usize)],
    concurrent_primes: &'a [usize],
    // Per concurrent round: a save shown by its own log lines to land during
    // a check (`soak_round_evidence`), and its `verify:raced` lines.
    concurrent_overlap: &'a [bool],
    concurrent_raced: &'a [usize],
    // Raced lines in a round that name a file other than the round's.
    raced_wrong: &'a [String],
    // Restarts by `lsc server stop --all` and by SIGKILL while idle.
    stops: usize,
    kills: usize,
    // Mid-check kills tried, and those whose server was still busy.
    kill_mid: (usize, usize),
    // The replay checks this mode owes (each kept edit's pre-image and
    // forward edit) and those it counted in a replay cohort.
    replays_expected: usize,
    replays_seen: usize,
    // Serial checks logged `verify:raced` (none may be).
    raced_serial: &'a [String],
    stopped: bool,
    marks: &'a [String],
    orphans: &'a [String],
}

/// The failures of one soak mode, each named.
fn soak_gates(e: &SoakEnd) -> Vec<String> {
    let mut failures = Vec::new();
    let mut fail = |ok: bool, what: String| {
        if !ok {
            failures.push(what);
        }
    };
    fail(e.adversarial_warm.is_empty(), format!("adversarial edits passed warm: {:?}", e.adversarial_warm));
    fail(e.rss_max <= e.rss_limit, format!("resident {} MiB, over {}", e.rss_max, e.rss_limit));
    let mut first = std::collections::BTreeMap::<&str, usize>::new();
    let mut growth = 0usize;
    for (_, pid, count) in e.fds {
        let at = *first.entry(pid.as_str()).or_insert(*count);
        growth = growth.max(count.saturating_sub(at));
    }
    fail(growth <= 32, format!("a server's descriptors grew by {growth} (most allowed 32)"));
    fail(e.stopped, "the server did not stop".to_string());
    fail(e.marks.is_empty(), format!("the stop left {:?}", e.marks));
    fail(e.orphans.is_empty(), format!("the stopped server's children {:?} live on", e.orphans));
    // Every MISMATCH the server logged in this mode, whichever check (a
    // concurrent one, a killed one's client) it was.
    let logged: Vec<&&str> = e.log.iter().filter(|l| l.contains("path=verify:MISMATCH")).collect();
    fail(
        logged.is_empty() && e.mismatch == 0,
        format!(
            "verify:MISMATCH: the log holds {}, the soak counted {}: {logged:?}",
            logged.len(),
            e.mismatch
        ),
    );
    fail(e.log_error.is_none(), format!("daemon-check.log could not be read: {:?}", e.log_error));
    let check_lines = e.log.iter().filter(|l| l.contains(" path=")).count();
    fail(
        check_lines >= e.owned,
        format!(
            "the log holds {check_lines} check lines in this mode, under the {} the soak counted",
            e.owned
        ),
    );
    for (round, primes) in e.concurrent_primes.iter().enumerate() {
        fail(*primes <= 1, format!("concurrent round {round} primed {primes} times"));
    }
    // `verify:raced` only where a save landed during a check: a concurrent
    // round's two checks at most, each naming the round's own file; never a
    // serial check, and never a line outside a round.
    let raced = e.log.iter().filter(|l| l.contains("path=verify:raced")).count();
    fail(e.raced_serial.is_empty(), format!("serial checks logged verify:raced: {:?}", e.raced_serial));
    fail(e.raced_wrong.is_empty(), format!("raced lines naming another file: {:?}", e.raced_wrong));
    for (round, n) in e.concurrent_raced.iter().enumerate() {
        fail(*n <= 2, format!("concurrent round {round} logged {n} verify:raced lines, over its two checks"));
    }
    let in_rounds: usize = e.concurrent_raced.iter().sum();
    fail(
        raced == in_rounds,
        format!("{raced} verify:raced lines in the log, {in_rounds} of them in a concurrent round"),
    );
    fail(
        e.replays_seen == e.replays_expected,
        format!("{} replay checks counted, not the {} owed", e.replays_seen, e.replays_expected),
    );
    if e.label == "proof" {
        let (tried, busy) = e.kill_mid;
        fail(e.stops > 0, "no restart by stop".to_string());
        fail(e.kills > 0, "no kill of an idle server".to_string());
        fail(busy > 0, format!("{tried} mid-check kills, none while the server was busy"));
        fail(!e.concurrent_primes.is_empty(), "no concurrent round".to_string());
        fail(
            e.concurrent_overlap.iter().any(|o| *o),
            format!(
                "no concurrent round's save landed during a check ({} rounds)",
                e.concurrent_overlap.len()
            ),
        );
    }
    if e.mode == "verify" {
        fail(e.ok_raw >= e.min_ok, format!("{} credited verify:ok with raw=1, under {}", e.ok_raw, e.min_ok));
        for (name, min) in e.cohort_min {
            let got = e.cohorts.get(name).map_or(0, |c| c.ok_raw);
            fail(got >= *min, format!("cohort {name}: {got} verify:ok with raw=1, under {min}"));
        }
    }
    failures
}

/// One soak mode against a real tree.
struct Soak {
    root: PathBuf,
    home: PathBuf,
    // The check's words after `check`: one or more sources.
    target: Vec<String>,
    base: Vec<(String, String)>,
    mode: String,
    idle_limit: Duration,
    checks: usize,
    ok: usize,
    // Raw `verify:ok` in a credited cohort (`soak_credited`), which
    // `MIN_OK` reads, and in any cohort.
    ok_raw: usize,
    ok_raw_all: usize,
    mismatch: usize,
    compared: usize,
    by_reason: std::collections::BTreeMap<String, usize>,
    cohorts: std::collections::BTreeMap<String, SoakCohort>,
    adversarial_warm: Vec<String>,
    // (check, pid, MiB) and (check, pid, descriptors), every `sample_every`
    // checks and after each restart.
    rss: Vec<(usize, String, u64)>,
    fds: Vec<(usize, String, usize)>,
    sample_every: usize,
    // What the lifecycle steps saw, said in the summary.
    events: Vec<String>,
    // The `primed:` notes of each concurrent round, and whether its own log
    // lines showed the save landed during a check (`soak_round_evidence`).
    concurrent_primes: Vec<usize>,
    concurrent_overlap: Vec<bool>,
    concurrent_raced: Vec<usize>,
    raced_wrong: Vec<String>,
    // Restarts by stop and by an idle kill.
    stops: usize,
    kills: usize,
    // Mid-check kills tried, and those whose server was still busy then.
    kill_mid: (usize, usize),
    // The checks whose own log line the soak counted.
    owned: usize,
    // Serial checks the server called `verify:raced`.
    raced_serial: Vec<String>,
}

impl Soak {
    fn env(&self, served: bool) -> Vec<(String, String)> {
        let mut env = self.base.clone();
        // Unserved, the kill switch: unset is `auto`, which serves on Linux.
        let mode = if served { self.mode.clone() } else { "off".to_string() };
        env.push(("LSC_CHECK_DAEMON".to_string(), mode));
        env
    }

    /// `check` and the target's words.
    fn check_args(&self) -> Vec<&str> {
        let mut args = vec!["check"];
        args.extend(self.target.iter().map(String::as_str));
        args
    }

    fn lsc_env(&self, args: &[&str], served: bool) -> Output {
        let env = self.env(served);
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        lsc(&self.root, &self.home, args, &pairs)
    }

    /// The check with `LSC_CHECK_DAEMON=off`: the oracle.
    fn plain(&self) -> Output {
        self.lsc_env(&self.check_args(), false)
    }

    fn pid(&self) -> Option<String> {
        let env = self.env(true);
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        server_pid(&self.root, &self.home, &pairs)
    }

    fn spawn_check(&self) -> std::process::Child {
        let env = self.env(true);
        let pairs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let mut command = lsc_command(&self.root, &self.home, &self.check_args(), &pairs);
        command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        command.spawn().unwrap()
    }

    fn sample(&mut self) {
        if let Some(pid) = self.pid() {
            let mb = rss_mb(&pid);
            let fds = fd_count(&pid).unwrap_or(0);
            self.rss.push((self.checks, pid.clone(), mb));
            self.fds.push((self.checks, pid, fds));
        }
    }

    /// A served check, counted in `cohort`: its path. `compare` runs the
    /// oracle after it and holds the two to the same status and bytes;
    /// `adversarial` marks an edit that must never pass warm; `after_crash`
    /// skips the wait for an idle server before it, as a killed server's
    /// marks stay until the next server takes them.
    fn serve(
        &mut self,
        cohort: &str,
        at: &str,
        compare: bool,
        adversarial: bool,
        after_crash: bool,
    ) -> String {
        let unwarned = |s: &str| {
            s.lines()
                .filter(|l| !l.contains(": warning: ") && !l.starts_with("  help: "))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mode = self.mode.clone();
        let (waited_before, idle_before) =
            if after_crash { (Duration::ZERO, true) } else { wait_idle_up_to(&self.home, self.idle_limit) };
        assert!(
            idle_before,
            "soak {mode}: {at}: the server stayed busy {waited_before:?} before the check; its files and logs, \
             warnings left out:\n{}",
            unwarned(&server_logs(&self.home))
        );
        let before = check_log(&self.home).lines().count();
        let began = Instant::now();
        let out = self.lsc_env(&self.check_args(), true);
        let took = began.elapsed().as_millis();
        let (waited, idle) = wait_idle_up_to(&self.home, self.idle_limit);
        let log = check_log(&self.home);
        let lines: Vec<&str> = log.lines().skip(before).collect();
        let owned = soak_owned_line(idle_before, idle, &lines);
        eprintln!(
            "soak {mode} #{}: {cohort}: {at}: {} {took} ms, busy {} ms before and {} ms after{}",
            self.checks,
            match &owned {
                Ok((path, _)) => path.clone(),
                Err(why) => format!("(not counted: {why})"),
            },
            waited_before.as_millis(),
            waited.as_millis(),
            if waited_before.as_secs() >= 60 || waited.as_secs() >= 60 { " (a wait over 60 s)" } else { "" }
        );
        let (path, line) = owned.unwrap_or_else(|why| {
            panic!(
                "soak {mode}: {at}: {why} (idle before the check: {idle_before} after {waited_before:?}; idle after: \
                 {idle} after {waited:?}; status {:?}); the new log lines:\n{}\nthe client's standard error, \
                 warnings left out:\n{}\nthe server's files and logs, warnings left out:\n{}",
                out.status.code(),
                lines.join("\n"),
                unwarned(&text(&out.stderr)).chars().take(4000).collect::<String>(),
                unwarned(&server_logs(&self.home))
            )
        });
        self.checks += 1;
        self.owned += 1;
        // A replay edit that passed warm without the server seeing an
        // edited file is outside the check's graph: counted apart.
        let replay = cohort == "replay_revert" || cohort == "replay_forward";
        let cohort = if replay && soak_is_warm(&path) && soak_edited(&line) == Some(0) {
            "replay_unseen"
        } else {
            cohort
        };
        let reason = soak_reason(&path, &line);
        *self.by_reason.entry(reason.clone()).or_default() += 1;
        let raw = path == "verify:ok" && line.contains(" raw=1");
        if path == "verify:ok" {
            self.ok += 1;
            if raw {
                self.ok_raw_all += 1;
                if soak_credited(cohort) {
                    self.ok_raw += 1;
                }
            }
        }
        if path == "verify:MISMATCH" {
            self.mismatch += 1;
            eprintln!("soak {mode}: {at}: verify:MISMATCH: {line}");
        }
        // A serial check has no save during it: `verify:raced` here is a
        // stamp that moved with nobody saving, never credited or let pass.
        if path == "verify:raced" {
            self.raced_serial.push(format!("{at}: {line}"));
        }
        let c = self.cohorts.entry(cohort.to_string()).or_default();
        c.checks += 1;
        if soak_is_warm(&path) {
            c.warm += 1;
            // Under `verify` a warm pass's time holds its oracle's.
            if mode != "verify" {
                c.warm_ms.push(took);
            }
        } else if path.starts_with("cold:") || path.starts_with("fallback:") {
            c.cold_ms.push(took);
        }
        if raw {
            c.ok_raw += 1;
        }
        *c.reasons.entry(reason).or_default() += 1;
        if adversarial && (path.starts_with("fast_") || path == "no_edits" || path == "verify:ok") {
            self.adversarial_warm.push(at.to_string());
        }
        if compare {
            let plain = self.plain();
            self.compared += 1;
            assert_eq!(
                out.status.code(),
                plain.status.code(),
                "soak {mode}: {at} ({path}): the status differs"
            );
            assert_eq!(
                text(&out.stdout),
                text(&plain.stdout),
                "soak {mode}: {at} ({path}): standard output differs"
            );
            assert_eq!(
                text(&out.stderr),
                text(&plain.stderr),
                "soak {mode}: {at} ({path}): standard error differs"
            );
        }
        if self.sample_every > 0 && self.checks.is_multiple_of(self.sample_every) {
            self.sample();
        }
        path
    }

    /// Kills the server with SIGKILL, after checking that the pid is a
    /// server of this soak's own `lsc`: the children it had then, and
    /// whether each is gone within 60 s (the server's `PR_SET_PDEATHSIG`).
    fn kill_server(&mut self, pid: &str, why: &str) {
        let exe = std::fs::read_link(format!("/proc/{pid}/exe"))
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let ours = self.home.join("bin").display().to_string();
        assert!(exe.starts_with(&ours), "soak: pid {pid} runs {exe:?}, not this soak's lsc under {ours}");
        let children = children_of(pid);
        let killed = Command::new("kill").args(["-KILL", pid]).checked_status();
        assert!(killed.success(), "soak: kill -KILL {pid} failed");
        assert!(pid_gone_within(pid, 30), "soak: the server {pid} outlived SIGKILL by 30 s");
        let orphans: Vec<&String> = children.iter().filter(|c| !pid_gone_within(c, 60)).collect();
        self.events.push(format!(
            "{why}: killed server {pid} ({} children: {children:?}; outliving it by 60 s: {orphans:?})",
            children.len()
        ));
        assert!(
            orphans.is_empty(),
            "soak: {why}: children {orphans:?} of the killed server {pid} outlived it"
        );
    }

    /// `lsc server stop --all`, which must leave no live server's mark.
    fn stop_server(&mut self, at: &str) {
        let mode = self.mode.clone();
        let _ = self.lsc_env(&["server", "stop", "--all"], true);
        let set = self.env(true);
        let pairs: Vec<(&str, &str)> = set.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert!(
            gone_within(&self.root, &self.home, &pairs, 30),
            "soak {mode}: {at}: the server did not stop"
        );
        let marks = live_server_marks(&self.home);
        assert!(marks.is_empty(), "soak {mode}: {at}: a stopped server left {marks:?}");
        self.stops += 1;
        self.events.push(format!("{at}: stopped; no live mark left"));
    }

    /// A restart of the server, then a check that must run cold and say
    /// what the oracle says. `how`: `stop` (`lsc server stop --all`, which
    /// must leave no live server's mark), `kill` (SIGKILL while idle) or
    /// `kill_mid` (SIGKILL while a cold check runs: that client must not
    /// pass where the oracle fails, nor say other bytes where it passes).
    fn restart(&mut self, how: &str, at: &str) {
        let mode = self.mode.clone();
        match how {
            "stop" => self.stop_server(at),
            "kill" => {
                wait_idle(&self.home);
                let pid = self.pid().unwrap_or_else(|| panic!("soak {mode}: {at}: no server to kill"));
                self.kill_server(&pid, at);
                self.kills += 1;
            }
            _ => {
                // A cold check to kill midway: a fresh server's first. Only
                // the stop, not `restart("stop")`, whose check after would
                // prime the server and leave a warm answer to catch busy.
                self.stop_server(&format!("{at} (before)"));
                let child = self.spawn_check();
                let began = Instant::now();
                let mut pid = None;
                while began.elapsed() < Duration::from_secs(120) && pid.is_none() {
                    if busy_mark(&self.home) {
                        pid = self.pid();
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let pid = pid.unwrap_or_else(|| panic!("soak {mode}: {at}: no busy server within 120 s"));
                std::thread::sleep(Duration::from_millis(200));
                // Credited as a mid-check kill only while the check still runs.
                let busy = busy_mark(&self.home);
                self.kill_mid.0 += 1;
                if busy {
                    self.kill_mid.1 += 1;
                }
                let kind =
                    if busy { "kill_mid" } else { "kill_mid (the server was idle by then: an idle kill)" };
                self.kill_server(&pid, &format!("{at}: {kind}"));
                let out = child.wait_with_output().unwrap();
                cpu_limit::check_fault(std::ffi::OsStr::new("lsc"), &out);
                let plain = self.plain();
                // A client whose server died builds in a child: under
                // `LSC_SERVER_LOG=1` it says so first, and the rest is the
                // unserved build's own.
                let (unserved, stderr) = soak_unserved_notice(&out.stderr);
                let first =
                    text(&out.stderr).lines().find(|l| !l.contains(": warning: ")).unwrap_or("").to_string();
                self.events.push(format!(
                    "{at}: the client of the killed check: status {:?} (the oracle's {:?}); {}; first line {first:?}",
                    out.status.code(),
                    plain.status.code(),
                    if unserved { "unserved after the kill" } else { "served" }
                ));
                if out.status.success() {
                    assert!(plain.status.success(), "soak {mode}: {at}: passed where the oracle fails");
                    assert_eq!(
                        text(&out.stdout),
                        text(&plain.stdout),
                        "soak {mode}: {at}: standard output differs"
                    );
                    let heads = |b: &[u8]| -> String {
                        text(b)
                            .lines()
                            .filter(|l| !l.contains(": warning: "))
                            .take(4)
                            .collect::<Vec<_>>()
                            .join(" | ")
                    };
                    assert!(
                        stderr == plain.stderr,
                        "soak {mode}: {at}: standard error differs (unserved notice {unserved}): client {:?}; oracle {:?}",
                        heads(&out.stderr),
                        heads(&plain.stderr)
                    );
                }
            }
        }
        let crashed = how != "stop";
        let path = self.serve("restart", &format!("{at}: after {how}"), true, false, crashed);
        assert!(path.starts_with("cold:"), "soak {mode}: {at}: the check after a {how} ran {path}, not cold");
        self.sample();
    }

    /// Two checks at once, with a save landing while they run: the file at
    /// `file` saved with `a` (valid), both checks started, then `b` (an
    /// error) saved by rename. Each says what the oracle says of `a` or of
    /// `b` (a client the busy server turned away builds unserved, and says
    /// so first in one line, as `LSC_SERVER_LOG=1` asks: that line aside);
    /// the next check says what it says of `b`; the file is put back. The
    /// round is credited as a mid-check save only when its own log lines
    /// show the save landed during a check (`soak_round_evidence`); each
    /// answer's oracle and whether it was served are logged, so a round that
    /// is two checks of one save says so.
    fn concurrent(&mut self, at: &str, file: &str, a: &str, b: &str, original: &str) {
        let mode = self.mode.clone();
        let path = self.root.join(file);
        std::fs::write(&path, a).unwrap();
        let oracle_a = self.plain();
        std::fs::write(&path, b).unwrap();
        let oracle_b = self.plain();
        std::fs::write(&path, original).unwrap();
        self.serve("concurrent", &format!("{at}: reset"), false, false, false);
        let before = check_log(&self.home).lines().count();
        std::fs::write(&path, a).unwrap();
        let first = self.spawn_check();
        let second = self.spawn_check();
        let spawned = Instant::now();
        std::thread::sleep(Duration::from_millis(40));
        let aside = path.with_extension("lsc.soak-tmp");
        std::fs::write(&aside, b).unwrap();
        // Report only: the server holds its busy mark while it primes after
        // a reply too, so the mark proves no save during a check.
        let busy_before = busy_mark(&self.home);
        std::fs::rename(&aside, &path).unwrap();
        let busy_after = busy_mark(&self.home);
        let saved_ms = spawned.elapsed().as_millis();
        let outs = [first.wait_with_output().unwrap(), second.wait_with_output().unwrap()];
        for out in &outs {
            cpu_limit::check_fault(std::ffi::OsStr::new("lsc"), out);
        }
        let (_, idle) = wait_idle_up_to(&self.home, self.idle_limit);
        assert!(idle, "soak {mode}: {at}: the server stayed busy after the two checks");
        let mut answers = Vec::new();
        for (n, out) in outs.iter().enumerate() {
            let (unserved, stderr) = soak_unserved_notice(&out.stderr);
            let same = |o: &Output| {
                out.status.code() == o.status.code() && out.stdout == o.stdout && stderr == o.stderr
            };
            let (is_a, is_b) = (same(&oracle_a), same(&oracle_b));
            assert!(
                is_a || is_b,
                "soak {mode}: {at}: check {n} says what neither save's oracle says (status {:?}):\n{}",
                out.status.code(),
                text(&out.stderr).chars().take(4000).collect::<String>()
            );
            let which = match (is_a, is_b) {
                (true, true) => "a=b",
                (true, false) => "a",
                _ => "b",
            };
            answers.push(format!("{which}{}", if unserved { " unserved" } else { " served" }));
        }
        let log = check_log(&self.home);
        let primes = log
            .lines()
            .skip(before)
            .filter(|l| l.contains(" primed: ") && !l.contains("not primed: "))
            .count();
        self.concurrent_primes.push(primes);
        let round_lines: Vec<&str> = log.lines().skip(before).collect();
        let evidence = soak_round_evidence(&round_lines, file);
        let overlap = evidence.mid_check;
        self.concurrent_overlap.push(overlap);
        self.concurrent_raced.push(evidence.raced);
        for wrong in evidence.wrong {
            self.raced_wrong.push(format!("{at}: {wrong}"));
        }
        let lines: Vec<String> = log
            .lines()
            .skip(before)
            .map(|l| l.split_whitespace().find_map(|w| w.strip_prefix("path=")).unwrap_or("?").to_string())
            .collect();
        self.events.push(format!(
            "{at}: two checks with a save between: statuses {:?}/{:?} (oracle a {:?}, b {:?}); answers {answers:?}; \
             saved {saved_ms} ms after the spawns, the server busy before/after the rename {busy_before}/{busy_after} \
             (report only); {} ({}); the server's paths {lines:?}; primed {primes}",
            outs[0].status.code(),
            outs[1].status.code(),
            oracle_a.status.code(),
            oracle_b.status.code(),
            if overlap { "a mid-check save" } else { "not shown to land mid-check: not credited" },
            evidence.why
        ));
        self.serve("concurrent", &format!("{at}: after"), true, false, false);
        std::fs::write(&path, original).unwrap();
        self.serve("concurrent", &format!("{at}: undo"), true, false, false);
    }
}

/// The soak and benchmark on a real tree, by hand on a build host (it takes
/// tens of minutes and edits the tree):
/// `LSC_CHECK_DAEMON_SOAK_ROOT=<a checkout of the soak's own>
/// cargo test --test compiler_lsc_check_daemon soak -- --ignored --nocapture`.
/// Its warnings stay as they are. It checks `LSC_CHECK_DAEMON_SOAK_TARGET`
/// (compiler/lsc; one or more sources split at spaces, as `lib/json lib/csv`)
/// and edits the files of the folders
/// `LSC_CHECK_DAEMON_SOAK_DIRS` (comma-separated; compiler/lsc and
/// compiler/codegen), in the modes `LSC_CHECK_DAEMON_SOAK_MODES` (on,verify; `auto` is timed as `on`).
/// Cohorts, each counted apart:
/// - `seeded`: `LSC_CHECK_DAEMON_SOAK_EDITS` (64) seeded body edits of string
///   literals, each then undone; every fourth an adversarial one (a `?:`,
///   or an allow line naming no lint) that must never pass warm; every
///   tenth an edit of a file that held a cold warning, a fallback that
///   primes again. The unfiltered warm rate.
/// - `eligible`: `LSC_CHECK_DAEMON_SOAK_ELIGIBLE` (64) body edits the warm
///   check may answer (`soak_eligible`, which only picks them: the oracle
///   judges each), every third saved by rename, each undone.
/// - `replay_revert` and `replay_forward`: under the modes
///   `LSC_CHECK_DAEMON_SOAK_REPLAY_MODES` (verify), the real edits of
///   `LSC_CHECK_DAEMON_SOAK_REPLAY` (a folder, `soak_replays`): each file
///   put back as it was before its latest commit (its pre-image,
///   `replay_revert`), then as the commit left it (the commit's own forward
///   edit, `replay_forward`), every third by rename; a file outside a
///   native graph counts in `replay_outside`, a warm answer that saw no
///   edited file in `replay_unseen`. Every check counts; a cold one is a
///   safe answer, never dropped.
/// - `restart`: every `LSC_CHECK_DAEMON_SOAK_RESTART_EVERY` (0, none)
///   eligible or replay edits, the server stopped, killed idle, or killed
///   during a cold check, in turn (`Soak::restart`).
/// - `concurrent`: `LSC_CHECK_DAEMON_SOAK_CONCURRENT` (0) rounds of two
///   checks at once with a save between (`Soak::concurrent`).
///
/// The server's resident size and open descriptors are read every 10 checks.
/// Under `on`: warm and cold times (median, p95) by cohort; under `verify`:
/// at least `LSC_CHECK_DAEMON_SOAK_MIN_OK` (100) `verify:ok` whose bytes were
/// the cold check's as they are (`raw=1`), in a credited cohort (never
/// `replay_outside`, `replay_unseen` or `concurrent`: `soak_credited`), and
/// no `verify:MISMATCH`. Each
/// mode: no adversarial edit warm, at most `LSC_CHECK_DAEMON_SOAK_RSS_MB`
/// (1536) MiB resident, a server's descriptors at most 32 over its first
/// reading, and a stop that leaves no live server's mark. A frozen load and
/// no summary line, so the two checks' bytes are the same. A run under
/// 100 raw `verify:ok` (`MIN_OK`) is labelled `smoke` on every summary line
/// (`LSC_CHECK_DAEMON_SOAK_LABEL` names another), never the rollout's soak.
/// A `proof` run (`soak_run_gates`) also names a replay set with a kept
/// minimum, restarts the server (a stop, an idle kill and a kill while busy
/// in every mode), runs concurrent rounds (one with its save during a check)
/// and declares its floors (`LSC_CHECK_DAEMON_SOAK_COHORT_MIN`, `name=n,...`
/// of raw `verify:ok` by cohort; no default).
#[test]
#[ignore]
fn soak_compiler_lsc() {
    let Ok(root) = std::env::var("LSC_CHECK_DAEMON_SOAK_ROOT") else {
        eprintln!("soak: LSC_CHECK_DAEMON_SOAK_ROOT is unset: nothing to do");
        return;
    };
    let root = PathBuf::from(root);
    let number =
        |name: &str, default: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
    let words = |name: &str, default: &str| -> Vec<String> {
        std::env::var(name)
            .unwrap_or_else(|_| default.to_string())
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let target_text =
        std::env::var("LSC_CHECK_DAEMON_SOAK_TARGET").unwrap_or_else(|_| "compiler/lsc".to_string());
    let target: Vec<String> = target_text.split_whitespace().map(str::to_string).collect();
    let dirs = words("LSC_CHECK_DAEMON_SOAK_DIRS", "compiler/lsc,compiler/codegen");
    let modes = words("LSC_CHECK_DAEMON_SOAK_MODES", "on,verify");
    let replay_modes = words("LSC_CHECK_DAEMON_SOAK_REPLAY_MODES", "verify");
    let n = number("LSC_CHECK_DAEMON_SOAK_EDITS", 64);
    let seed = number("LSC_CHECK_DAEMON_SOAK_SEED", 7) as u64;
    let min_ok = number("LSC_CHECK_DAEMON_SOAK_MIN_OK", 100);
    // A run that asks for fewer than 100 raw verify:ok, or says so, is a
    // smoke run: its every summary line says it, so it is never read as the
    // soak the default-on rollout needs.
    let label = soak_label(min_ok, std::env::var("LSC_CHECK_DAEMON_SOAK_LABEL").ok().as_deref());
    eprintln!("soak: label {label}{}", if label == "proof" { "" } else { " (not the rollout's soak)" });
    let restart_every = number("LSC_CHECK_DAEMON_SOAK_RESTART_EVERY", 0);
    let n_concurrent = number("LSC_CHECK_DAEMON_SOAK_CONCURRENT", 0);
    let rss_limit = number("LSC_CHECK_DAEMON_SOAK_RSS_MB", 1536) as u64;
    let replays = std::env::var("LSC_CHECK_DAEMON_SOAK_REPLAY")
        .map(|dir| {
            soak_replays(Path::new(&dir)).unwrap_or_else(|why| panic!("soak: the replay set {dir}: {why}"))
        })
        .unwrap_or_default();
    // The replay set's own rule and what its maker left out come first, so a
    // smaller denominator is never silent.
    if let Ok(dir) = std::env::var("LSC_CHECK_DAEMON_SOAK_REPLAY") {
        let dir = Path::new(&dir);
        let listed = replays.len();
        let skipped = std::fs::read_to_string(dir.join("skipped.tsv")).unwrap_or_default();
        let rule = std::fs::read_to_string(dir.join("rule.txt")).unwrap_or_default();
        eprintln!("soak: replay set {}: rule: {}", dir.display(), rule.trim());
        eprintln!(
            "soak: replay set: {listed} listed, each with both sides; its maker left out {}:",
            skipped.lines().count()
        );
        for line in skipped.lines() {
            eprintln!("soak: replay left out by its maker: {line}");
        }
    }
    let home = scratch("soak-home");
    let _guard = Cleanup { directory: scratch("soak-unused"), home: home.clone() };
    let load = home.join("loadavg");
    std::fs::write(&load, "0.00 0.00 0.00 1/100 1\n").unwrap();
    let base: Vec<(String, String)> = [
        ("LSC_LOADAVG_FILE", load.display().to_string()),
        ("LSC_BUILD_SUMMARY", "off".to_string()),
        ("LSC_SERVER_RECYCLE_BUILDS", "0".to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let probe = probe_clone(&base, &root, &home, &target);
    let began = Instant::now();
    let plain = probe.plain();
    let plain_ms = began.elapsed().as_millis();
    assert!(plain.status.success(), "soak: the tree's unserved check failed: {}", text(&plain.stderr));
    let plain_err = text(&plain.stderr);
    let warned_files: Vec<String> = plain_err
        .lines()
        .filter(|l| l.contains(": warning: "))
        .filter_map(|l| l.split(':').next().map(str::to_string))
        .collect();
    let warned = warned_files.iter().find(|f| root.join(f).is_file()).cloned();
    eprintln!(
        "soak: {target_text} in {}: {} warnings unserved ({plain_ms} ms); a warned file: {warned:?}; dirs {dirs:?}",
        root.display(),
        plain_err.matches("warning:").count()
    );
    let sites = soak_sites(&root, &dirs, seed, n, soak_literal);
    let n_eligible = number("LSC_CHECK_DAEMON_SOAK_ELIGIBLE", 64);
    let all_eligible = soak_sites(&root, &dirs, seed.wrapping_add(1), usize::MAX, soak_eligible_literal);
    let candidates = all_eligible.len();
    let eligible: Vec<(String, usize, String)> = all_eligible
        .into_iter()
        .filter(|(file, line_no, literal)| soak_eligible(&root, file, *line_no, literal, &warned_files))
        .take(n_eligible.max(n_concurrent))
        .collect();
    // The replay edits whose file the tree holds as the commit left it.
    let replays_listed = replays.len();
    let replays: Vec<_> = replays
        .into_iter()
        .filter(|(id, file, _, _)| {
            let post = std::env::var("LSC_CHECK_DAEMON_SOAK_REPLAY")
                .ok()
                .and_then(|dir| std::fs::read_to_string(Path::new(&dir).join(format!("{id}.post"))).ok());
            let now = std::fs::read_to_string(root.join(file)).ok();
            let held = post.is_some() && post == now;
            if !held {
                eprintln!(
                    "soak: replay {id} {file}: the tree no longer holds it as its commit left it: left out"
                );
            }
            held
        })
        .collect();
    let min_kept = number("LSC_CHECK_DAEMON_SOAK_REPLAY_MIN_KEPT", replays_listed);
    // The cohort floors are declared by the run, never a default: printed
    // before any count, with the denominators they stand against.
    let cohort_min_given = std::env::var("LSC_CHECK_DAEMON_SOAK_COHORT_MIN").ok();
    let cohort_min = soak_cohort_min(cohort_min_given.as_deref().unwrap_or(""))
        .unwrap_or_else(|why| panic!("soak: COHORT_MIN: {why}"));
    let native_kept = replays.iter().filter(|(_, file, _, _)| soak_replay_outside(file).is_none()).count();
    eprintln!(
        "soak [{label}]: declared raw verify:ok floors: total {min_ok}, by cohort {cohort_min:?}; denominators: \
         {} seeded and {} eligible edits (each undone), {} kept replay edits ({native_kept} in a native graph, each \
         checked as its pre-image (replay_revert) and as its commit's forward edit (replay_forward)), of {} listed, \
         kept minimum {min_kept}",
        n,
        n_eligible,
        replays.len(),
        replays_listed
    );
    let run = SoakRun {
        label: &label,
        modes: &modes,
        replay_named: std::env::var("LSC_CHECK_DAEMON_SOAK_REPLAY").is_ok(),
        kept: replays.len(),
        min_kept,
        restart_every,
        concurrent: n_concurrent,
        cohort_min_declared: cohort_min_given.is_some(),
    };
    let mut failures: Vec<String> = soak_run_gates(&run);
    for what in &failures {
        eprintln!("soak [{label}]: FAILED: {what}");
    }
    eprintln!(
        "soak: {} seeded sites, {} eligible sites (of {candidates} literals the guards' reading may take), {} \
         replay edits (of {replays_listed} with both sides)",
        sites.len(),
        eligible.len(),
        replays.len()
    );
    let mut restore = Restore { files: Vec::new() };
    let mut hold = |path: PathBuf| {
        if !restore.files.iter().any(|(p, _)| *p == path) {
            let original = std::fs::read_to_string(&path).unwrap();
            restore.files.push((path, original));
        }
    };
    for (file, _, _) in sites.iter().chain(eligible.iter()) {
        hold(root.join(file));
    }
    for (_, file, _, _) in &replays {
        hold(root.join(file));
    }
    if let Some(file) = &warned {
        hold(root.join(file));
    }
    let save = |path: &Path, text: &str, rename: bool| {
        if rename {
            let scratch_file = path.with_extension("lsc.soak-tmp");
            std::fs::write(&scratch_file, text).unwrap();
            std::fs::rename(&scratch_file, path).unwrap();
        } else {
            std::fs::write(path, text).unwrap();
        }
    };
    for mode in &modes {
        let log_from = check_log(&home).lines().count();
        let mut s = probe_clone(&base, &root, &home, &target);
        s.mode = mode.clone();
        // `on` and `auto` (which is `on` on Linux with the fork on) alike.
        let on = mode != "verify";
        s.serve("seeded", "cold:first", on, false, false);
        s.sample();
        let mut restarts = 0usize;
        let mut restart_due = |s: &mut Soak, done: usize| {
            if restart_every > 0 && done > 0 && done.is_multiple_of(restart_every) {
                let how = ["stop", "kill", "kill_mid"][restarts % 3];
                restarts += 1;
                s.restart(how, &format!("restart {restarts}"));
            }
        };
        for (i, (file, line_no, literal)) in sites.iter().enumerate() {
            let path = root.join(file);
            let original = std::fs::read_to_string(&path).unwrap();
            let mut lines: Vec<String> = original.split('\n').map(str::to_string).collect();
            let kind = match i % 4 {
                3 if i % 8 == 3 => "coalesce",
                3 => "allow_typo",
                _ => "body",
            };
            match kind {
                "coalesce" => {
                    lines[*line_no] = lines[*line_no].replacen(
                        &format!("\"{literal}\""),
                        &format!("(\"{literal}\" ?: \"s{i}\")"),
                        1,
                    )
                }
                "allow_typo" => lines.insert(0, "// allow: namng".to_string()),
                _ => {
                    lines[*line_no] = lines[*line_no].replacen(
                        &format!("\"{literal}\""),
                        &format!("\"{literal} (s{i})\""),
                        1,
                    )
                }
            }
            std::fs::write(&path, lines.join("\n")).unwrap();
            let at = format!("{kind} {file}:{} #{i}", line_no + 1);
            s.serve("seeded", &at, on && (kind != "body" || i % 5 == 0), kind != "body", false);
            std::fs::write(&path, &original).unwrap();
            s.serve("seeded", &format!("undo #{i}"), false, false, false);
            if i % 10 == 9
                && let Some(file) = &warned
            {
                // A warned file's edit: a fallback, a prime, then warm again.
                let path = root.join(file);
                let original = std::fs::read_to_string(&path).unwrap();
                std::fs::write(&path, format!("{original}// soak {i}\n")).unwrap();
                s.serve("warned", &format!("warned file #{i}"), on, false, false);
                std::fs::write(&path, &original).unwrap();
                s.serve("warned", &format!("warned file undone #{i}"), false, false, false);
            }
        }
        let mut done = 0usize;
        for (i, (file, line_no, literal)) in eligible.iter().take(n_eligible).enumerate() {
            let path = root.join(file);
            let original = std::fs::read_to_string(&path).unwrap();
            let mut lines: Vec<String> = original.split('\n').map(str::to_string).collect();
            lines[*line_no] =
                lines[*line_no].replacen(&format!("\"{literal}\""), &format!("\"{literal} (e{i})\""), 1);
            let rename = i % 3 == 2;
            save(&path, &lines.join("\n"), rename);
            let style = if rename { "rename" } else { "inplace" };
            s.serve(
                "eligible",
                &format!("eligible {style} {file}:{} #{i}", line_no + 1),
                on && i % 5 == 0,
                false,
                false,
            );
            save(&path, &original, rename);
            s.serve("eligible", &format!("eligible undo #{i}"), false, false, false);
            done += 1;
            restart_due(&mut s, done);
        }
        if replay_modes.contains(mode) {
            for (i, (id, file, commit, pre)) in replays.iter().enumerate() {
                let path = root.join(file);
                let post = std::fs::read_to_string(&path).unwrap();
                let rename = i % 3 == 2;
                save(&path, pre, rename);
                let outside = soak_replay_outside(file).is_some();
                let cohort = if outside { "replay_outside" } else { "replay_revert" };
                s.serve(
                    cohort,
                    &format!("replay {id} {file} before {commit}"),
                    on && i % 4 == 0,
                    false,
                    false,
                );
                save(&path, &post, rename);
                s.serve(
                    if outside { "replay_outside" } else { "replay_forward" },
                    &format!("replay {id} {file} at {commit}"),
                    on && i % 4 == 0,
                    false,
                    false,
                );
                done += 1;
                restart_due(&mut s, done);
            }
        }
        for (i, (file, line_no, literal)) in eligible.iter().take(n_concurrent).enumerate() {
            let path = root.join(file);
            let original = std::fs::read_to_string(&path).unwrap();
            let mut lines: Vec<String> = original.split('\n').map(str::to_string).collect();
            lines[*line_no] =
                lines[*line_no].replacen(&format!("\"{literal}\""), &format!("\"{literal} (c{i})\""), 1);
            let a = lines.join("\n");
            // An error no other check of the tree hides: a str for an int.
            let b = format!("{}\nfn soakConcurrentBad{i}() -> int:\n  \"c{i}\"\n", a.trim_end_matches('\n'));
            s.concurrent(&format!("concurrent {file}:{} #{i}", line_no + 1), file, &a, &b, &original);
        }
        s.sample();
        let pid = s.pid().unwrap_or_default();
        let _ = s.lsc_env(&["server", "stop", "--all"], true);
        let set = s.env(true);
        let pairs: Vec<(&str, &str)> = set.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let stopped = gone_within(&root, &home, &pairs, 30);
        let marks = live_server_marks(&home);
        let orphans = if pid.is_empty() { Vec::new() } else { children_of(&pid) };
        // The summary.
        let all_warm: Vec<u128> = s.cohorts.values().flat_map(|c| c.warm_ms.iter().copied()).collect();
        let (median, p95) = soak_p50_p95(&all_warm);
        let rss_max = s.rss.iter().map(|r| r.2).max().unwrap_or(0);
        eprintln!(
            "soak [{label}] {mode}: {} checks, {} compared with the oracle, {} warm (median {median} ms, p95 {p95} ms), verify:ok {} \
             (raw=1 {}, credited {}: not replay_outside, replay_unseen or concurrent), verify:MISMATCH {}, resident max \
             {rss_max} MiB; by reason {:?}",
            s.checks,
            s.compared,
            all_warm.len(),
            s.ok,
            s.ok_raw_all,
            s.ok_raw,
            s.mismatch,
            s.by_reason
        );
        for (name, c) in &s.cohorts {
            let (wm, wp) = soak_p50_p95(&c.warm_ms);
            let (cm, cp) = soak_p50_p95(&c.cold_ms);
            eprintln!(
                "soak [{label}] {mode} cohort {name}: {} checks, {} warm ({:.1}%), verify:ok raw=1 {}; warm median {wm} ms p95 \
                 {wp} ms ({}); cold median {cm} ms p95 {cp} ms ({}); by reason {:?}",
                c.checks,
                c.warm,
                100.0 * c.warm as f64 / c.checks.max(1) as f64,
                c.ok_raw,
                c.warm_ms.len(),
                c.cold_ms.len(),
                c.reasons
            );
        }
        eprintln!("soak {mode} resident (check, pid, MiB): {:?}", s.rss);
        eprintln!("soak {mode} descriptors (check, pid, count): {:?}", s.fds);
        for event in &s.events {
            eprintln!("soak {mode} lifecycle: {event}");
        }
        eprintln!(
            "soak {mode} shutdown: stopped {stopped}; live marks left {marks:?}; children of server {pid} left {orphans:?}"
        );
        let mut first_fds = std::collections::BTreeMap::<String, usize>::new();
        for (_, pid, count) in &s.fds {
            first_fds.entry(pid.clone()).or_insert(*count);
        }
        for (pid, first) in &first_fds {
            let readings: Vec<usize> =
                s.fds.iter().filter(|(_, p, _)| p == pid).map(|(_, _, c)| *c).collect();
            let last = readings.last().copied().unwrap_or(*first);
            let max = readings.iter().copied().max().unwrap_or(*first);
            eprintln!(
                "soak [{label}] {mode} descriptors server {pid}: first {first}, last {last}, max {max}, {} readings",
                readings.len()
            );
        }
        eprintln!(
            "soak [{label}] {mode}: restarts: {} stops, {} idle kills, mid-check kills {} tried, {} while busy; \
             concurrent primes {:?}, saves during a check {:?}",
            s.stops, s.kills, s.kill_mid.0, s.kill_mid.1, s.concurrent_primes, s.concurrent_overlap
        );
        for name in ["replay_revert", "replay_forward"] {
            if let Some(c) = s.cohorts.get(name) {
                eprintln!(
                    "soak [{label}] {mode} {name}: {} checks, {} warm ({:.1}%), {} raw verify:ok; every one compared \
                     with the oracle under verify; a cold answer is a safe one, counted, not dropped",
                    c.checks,
                    c.warm,
                    100.0 * c.warm as f64 / c.checks.max(1) as f64,
                    c.ok_raw
                );
            }
        }
        let read = check_log_read(&home);
        let log_error = read.as_ref().err().cloned();
        let log = read.unwrap_or_default();
        let mode_log: Vec<&str> = log.lines().skip(log_from).collect();
        let replays_expected = if replay_modes.contains(mode) { 2 * replays.len() } else { 0 };
        let replays_seen: usize = ["replay_revert", "replay_forward", "replay_outside", "replay_unseen"]
            .iter()
            .map(|n| s.cohorts.get(*n).map_or(0, |c| c.checks))
            .sum();
        let end = SoakEnd {
            label: &label,
            mode,
            log: &mode_log,
            log_error: log_error.as_deref(),
            owned: s.owned,
            mismatch: s.mismatch,
            ok_raw: s.ok_raw,
            min_ok,
            cohorts: &s.cohorts,
            cohort_min: &cohort_min,
            adversarial_warm: &s.adversarial_warm,
            rss_max,
            rss_limit,
            fds: &s.fds,
            concurrent_primes: &s.concurrent_primes,
            concurrent_overlap: &s.concurrent_overlap,
            concurrent_raced: &s.concurrent_raced,
            raced_wrong: &s.raced_wrong,
            stops: s.stops,
            kills: s.kills,
            kill_mid: s.kill_mid,
            replays_expected,
            replays_seen,
            raced_serial: &s.raced_serial,
            stopped,
            marks: &marks,
            orphans: &orphans,
        };
        for what in soak_gates(&end) {
            eprintln!("soak [{label}] {mode}: FAILED: {what}");
            failures.push(format!("{mode}: {what}"));
        }
    }
    drop(restore);
    assert!(failures.is_empty(), "soak [{label}]: {failures:?}");
}

/// A fresh `Soak` of no mode, for `soak_compiler_lsc`'s next mode.
fn probe_clone(base: &[(String, String)], root: &Path, home: &Path, target: &[String]) -> Soak {
    Soak {
        root: root.to_path_buf(),
        home: home.to_path_buf(),
        target: target.to_vec(),
        base: base.to_vec(),
        mode: "off".to_string(),
        idle_limit: Duration::from_secs(300),
        checks: 0,
        ok: 0,
        ok_raw: 0,
        ok_raw_all: 0,
        mismatch: 0,
        compared: 0,
        by_reason: Default::default(),
        cohorts: Default::default(),
        adversarial_warm: Vec::new(),
        rss: Vec::new(),
        fds: Vec::new(),
        sample_every: 10,
        events: Vec::new(),
        concurrent_primes: Vec::new(),
        concurrent_overlap: Vec::new(),
        concurrent_raced: Vec::new(),
        raced_wrong: Vec::new(),
        stops: 0,
        kills: 0,
        kill_mid: (0, 0),
        owned: 0,
        raced_serial: Vec::new(),
    }
}

/// A replay set that is named fails the soak when its index is missing, a
/// line is malformed or a side is missing; it is never quietly empty.
#[test]
fn soak_replays_fail_closed() {
    let dir = scratch("soak-replays");
    assert!(soak_replays(&dir).is_err(), "a missing index passed");
    std::fs::write(dir.join("index.tsv"), "").unwrap();
    assert!(soak_replays(&dir).is_err(), "an empty index passed");
    std::fs::write(dir.join("index.tsv"), "r0000\tlib/a/a.lsc\n").unwrap();
    assert!(soak_replays(&dir).is_err(), "a line with no commit passed");
    std::fs::write(dir.join("index.tsv"), "r0000\tlib/a/a.lsc\tc0ffee\n").unwrap();
    assert!(soak_replays(&dir).is_err(), "a missing .pre passed");
    std::fs::write(dir.join("r0000.pre"), "fn a() -> int:\n  1\n").unwrap();
    assert!(soak_replays(&dir).is_err(), "a missing .post passed");
    std::fs::write(dir.join("r0000.post"), "fn a() -> int:\n  2\n").unwrap();
    let got = soak_replays(&dir).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].0.as_str(), got[0].1.as_str(), got[0].2.as_str()), ("r0000", "lib/a/a.lsc", "c0ffee"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The label, the cohort floors, the run's gates and what counts as outside
/// a native check's graph.
#[test]
fn soak_labels_floors_and_run_gates() {
    assert_eq!(soak_label(100, None), "proof");
    assert_eq!(soak_label(1, None), "smoke");
    assert_eq!(soak_label(1, Some("proof")), "smoke");
    assert_eq!(soak_label(1, Some("lib-part")), "lib-part");
    assert_eq!(
        soak_cohort_min("replay=20, eligible=3").unwrap(),
        vec![("replay".to_string(), 20), ("eligible".to_string(), 3)]
    );
    assert!(soak_cohort_min("replay").is_err());
    assert!(soak_cohort_min("replay=x").is_err());
    let on = vec!["on".to_string()];
    let both = vec!["on".to_string(), "verify".to_string()];
    let good = SoakRun {
        label: "proof",
        modes: &both,
        replay_named: true,
        kept: 5,
        min_kept: 5,
        restart_every: 16,
        concurrent: 3,
        cohort_min_declared: true,
    };
    assert!(soak_run_gates(&good).is_empty(), "{:?}", soak_run_gates(&good));
    let cases: Vec<(&str, SoakRun)> = vec![
        ("a proof run without verify", SoakRun { modes: &on, ..good }),
        ("a short replay set", SoakRun { kept: 4, ..good }),
        ("no replay set", SoakRun { replay_named: false, kept: 0, min_kept: 0, ..good }),
        ("a replay set none of whose edits the tree holds", SoakRun { kept: 0, min_kept: 0, ..good }),
        ("a kept minimum of 0", SoakRun { min_kept: 0, ..good }),
        ("no restarts", SoakRun { restart_every: 0, ..good }),
        ("no concurrent round", SoakRun { concurrent: 0, ..good }),
        ("undeclared cohort floors", SoakRun { cohort_min_declared: false, ..good }),
    ];
    for (what, run) in cases {
        assert_eq!(soak_run_gates(&run).len(), 1, "{what}: {:?}", soak_run_gates(&run));
    }
    // A smoke run is held only to its kept minimum.
    let smoke = SoakRun {
        label: "smoke",
        modes: &on,
        replay_named: false,
        kept: 0,
        min_kept: 0,
        restart_every: 0,
        concurrent: 0,
        cohort_min_declared: false,
    };
    assert!(soak_run_gates(&smoke).is_empty());
    assert_eq!(soak_run_gates(&SoakRun { kept: 1, min_kept: 2, ..smoke }).len(), 1);
    let note =
        b"lsc: this build is not served (its server is busy, building or still resetting from its last \
build); it builds in a child\nerror: x\n";
    assert_eq!(soak_unserved_notice(note), (true, b"error: x\n".to_vec()));
    assert_eq!(soak_unserved_notice(b"error: x\n"), (false, b"error: x\n".to_vec()));
    let later = b"error: x\nlsc: this build is not served (y); it builds in a child\n";
    assert_eq!(soak_unserved_notice(later), (false, later.to_vec()), "only a first line is the notice");
    assert_eq!(soak_replay_outside("lib/json/quote.js.lsc"), Some("another target's file"));
    assert_eq!(soak_replay_outside("lib/csv/tests/main.lsc"), Some("a tests folder's file"));
    assert_eq!(soak_replay_outside("compiler/lsc/allocate.lsc"), None);
    for cohort in ["replay_outside", "replay_unseen", "concurrent"] {
        assert!(!soak_credited(cohort), "{cohort} counted toward MIN_OK");
    }
    for cohort in ["eligible", "replay_revert", "replay_forward", "seeded", "warned", "restart"] {
        assert!(soak_credited(cohort), "{cohort} not counted toward MIN_OK");
    }
    assert_eq!(soak_edited("path=verify:ok status=0 edited=0 check_ms=1"), Some(0));
    assert_eq!(soak_edited("path=fast_body status=0 edited=2"), Some(2));
}

/// Each of a soak mode's gates rejects the bad ending it is there for.
#[test]
fn soak_gates_reject_each_bad_ending() {
    let mut cohorts = std::collections::BTreeMap::<String, SoakCohort>::new();
    cohorts.insert("eligible".to_string(), SoakCohort { ok_raw: 20, ..Default::default() });
    let floors = vec![("eligible".to_string(), 20)];
    let fds = vec![(0, "7".to_string(), 40), (10, "7".to_string(), 72), (0, "8".to_string(), 50)];
    let ok_log = ["1 lsc /t: path=verify:ok status=0 edited=1 raw=1"];
    let none: Vec<String> = Vec::new();
    let good = SoakEnd {
        label: "proof",
        mode: "verify",
        log: &ok_log,
        log_error: None,
        owned: 1,
        mismatch: 0,
        ok_raw: 100,
        min_ok: 100,
        cohorts: &cohorts,
        cohort_min: &floors,
        adversarial_warm: &none,
        rss_max: 900,
        rss_limit: 1536,
        fds: &fds,
        concurrent_primes: &[1, 0],
        concurrent_overlap: &[false, true],
        concurrent_raced: &[0, 0],
        raced_wrong: &none,
        stops: 1,
        kills: 1,
        kill_mid: (2, 1),
        replays_expected: 10,
        replays_seen: 10,
        raced_serial: &none,
        stopped: true,
        marks: &none,
        orphans: &none,
    };
    assert!(soak_gates(&good).is_empty(), "{:?}", soak_gates(&good));
    let named = vec!["x".to_string()];
    let bad_log = ["1 lsc /t: path=verify:MISMATCH status=0 edited=1"];
    let raced_log = [
        "1 lsc /t: path=verify:ok status=0 edited=1 raw=1",
        "2 lsc /t: path=verify:raced status=1 edited=1",
        "3 lsc /t: path=verify:raced status=1 edited=1",
        "4 lsc /t: path=verify:raced status=1 edited=1",
    ];
    let short = vec![("eligible".to_string(), 21)];
    let missing = vec![("replay_forward".to_string(), 1)];
    let grew = vec![(0, "7".to_string(), 40), (10, "7".to_string(), 73)];
    let cases: Vec<(&str, SoakEnd)> = vec![
        ("a MISMATCH only the log holds", SoakEnd { log: &bad_log, ..good }),
        ("a counted MISMATCH", SoakEnd { mismatch: 1, ..good }),
        ("too few raw verify:ok", SoakEnd { ok_raw: 99, ..good }),
        ("a cohort under its floor", SoakEnd { cohort_min: &short, ..good }),
        ("a cohort that never ran", SoakEnd { cohort_min: &missing, ..good }),
        ("an adversarial warm pass", SoakEnd { adversarial_warm: &named, ..good }),
        ("too much resident", SoakEnd { rss_max: 1537, ..good }),
        ("descriptors grown by 33", SoakEnd { fds: &grew, ..good }),
        ("two primes in a round", SoakEnd { concurrent_primes: &[2], ..good }),
        ("no mid-check kill while busy", SoakEnd { kill_mid: (3, 0), ..good }),
        ("no mid-check kill tried", SoakEnd { kill_mid: (0, 0), ..good }),
        ("no stop", SoakEnd { stops: 0, ..good }),
        ("no idle kill", SoakEnd { kills: 0, ..good }),
        ("no concurrent round", SoakEnd { concurrent_primes: &[], concurrent_overlap: &[], ..good }),
        ("no round with a save during a check", SoakEnd { concurrent_overlap: &[false, false], ..good }),
        ("an unreadable log", SoakEnd { log_error: Some("gone"), ..good }),
        ("an empty log", SoakEnd { log: &[], ..good }),
        ("a log shorter than the checks counted", SoakEnd { owned: 2, ..good }),
        ("replay checks short of those owed", SoakEnd { replays_seen: 9, ..good }),
        ("a serial check raced", SoakEnd { raced_serial: &named, ..good }),
        (
            "more raced lines in a round than its two checks",
            SoakEnd { log: &raced_log, concurrent_raced: &[3, 0], ..good },
        ),
        ("raced lines outside a concurrent round", SoakEnd { log: &raced_log, ..good }),
        ("a raced line naming another file", SoakEnd { raced_wrong: &named, ..good }),
        ("a server that did not stop", SoakEnd { stopped: false, ..good }),
        ("a mark left", SoakEnd { marks: &named, ..good }),
        ("a child left", SoakEnd { orphans: &named, ..good }),
    ];
    for (what, end) in cases {
        assert!(!soak_gates(&end).is_empty(), "the gates passed {what}");
    }
    // Under `on`, the verify counts are not gated; a smoke run's lifecycle
    // is reported, not gated; its log, MISMATCH and replay counts still are.
    assert!(soak_gates(&SoakEnd { mode: "on", ok_raw: 0, ..good }).is_empty());
    let smoke = SoakEnd {
        label: "smoke",
        kill_mid: (0, 0),
        stops: 0,
        kills: 0,
        concurrent_primes: &[],
        concurrent_overlap: &[],
        concurrent_raced: &[],
        ..good
    };
    assert!(soak_gates(&smoke).is_empty(), "{:?}", soak_gates(&smoke));
    assert!(!soak_gates(&SoakEnd { log_error: Some("gone"), ..smoke }).is_empty());
    assert!(!soak_gates(&SoakEnd { replays_seen: 0, ..smoke }).is_empty());
}

#[test]
fn soak_round_evidence_reads_only_the_rounds_own_lines() {
    let file = "util/util.lsc";
    let raced = "1 lsc /t: path=verify:raced status=1 detail=x raced_file=/t/util/util.lsc warm_status=0";
    let other = "2 lsc /t: path=verify:raced status=1 detail=x raced_file=/t/main.lsc warm_status=0";
    let unprimed =
        "3 lsc /t: path=cold:not_clean status=0 not primed: /t/util/util.lsc changed during the cold check";
    let unprimed_other =
        "4 lsc /t: path=cold:not_clean status=0 not primed: /t/x/util.lsc.bak changed during the cold check";
    let plain = "5 lsc /t: path=fast_body_only status=0";
    let r = soak_round_evidence(&[raced], file);
    assert!(r.mid_check && r.raced == 1 && r.wrong.is_empty());
    let r = soak_round_evidence(&[other], file);
    assert!(!r.mid_check && r.raced == 1 && r.wrong.len() == 1, "another file's race credited");
    let r = soak_round_evidence(&[plain, unprimed], file);
    assert!(r.mid_check && r.raced == 0);
    let r = soak_round_evidence(&[plain, unprimed_other], file);
    assert!(!r.mid_check, "another file's change credited");
    let r = soak_round_evidence(&[plain, plain], file);
    assert!(!r.mid_check, "a round with no evidence credited");
    assert!(!soak_names_file("/t/xutil/util.lsc", file));
    assert!(!soak_is_warm("verify:raced"), "a raced check counted warm");
}
