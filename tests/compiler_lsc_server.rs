//! The resident build server (compiler/lsc/server.lsc).
//!
//! 1. A build in a checkout under `LSC_SERVER=on` starts a server, which
//!    `lsc server status` lists. A second build, after a body edit, is
//!    served from the first's link: the link patch takes it, under
//!    `LSC_LINK_PATCH=verify`, and the program is the edited one. A build
//!    under one more variable gets its own server, and the churn log
//!    names that variable alone, never its value.
//! 2. `LSC_SERVER=off` starts none, nor does CI with `LSC_SERVER` unset.
//! 3. A build in no git checkout starts none.
//! 4. Two environments at a budget that fits one server: the second
//!    build's client asks the first, idle, server to exit, then starts
//!    its own, so one server runs (a ruling of Nov 25, 11:21 PM ET).
//!    An idle server that does not answer the ask, or that answers and
//!    keeps its lock past 5 s: the client asks no more, `budget.log`
//!    names why, and the build runs in a child.
//! 5. Under `LSC_SERVER=verify`, each served build is built again in a
//!    child with no server and the caches' verify modes, and its program
//!    compared: the shadow log has an `ok` for each, and nothing else.
//! 6. A shadow that differs (`LSC_SERVER_SHADOW_TEST=differ`): the build
//!    exits 1 saying it may be stale, the shadow log has the line, and the
//!    server exits.
//! 7. A stand-aside in a served build is the user's error, as in
//!    `wrappedRun`'s child.
//! 8. A busy server leaves the client to build its own.
//! 9. `lsc server stop` stops this folder's servers alone.
//! 10. A server killed mid-build, by a signal to its client (Ctrl-C) or
//!     by its pid: the client exits as the signal says, and the next
//!     build is served by a new server, its stale busy mark cleared.
//! 11. A request with other words than the kept build's has no prior.
//! 12. With `LSC_SERVER` unset in CI, no server starts, and `lsc server
//!     status` says it is CI that keeps it off, the rule ahead of the
//!     runners' (the default is on).
//! 13. `LSC_SERVER=0`, a value the switch does not take: the build exits 1
//!     naming `off, verify or on`, and no server starts. This pins
//!     main.lsc's refusal, which comes before the front door and so before
//!     the client (`mainCommand`): 1c makes unset mean on, so a value read
//!     as unset must never get that far.
//! 14. Under `LSC_SERVER_RECYCLE_BUILDS=2`, the server exits after its
//!     second build's reply, saying so, and the next build starts another;
//!     a recycle setting that is no number starts none, saying why.
//! 15. A server records its peak in `<name>.peak` (the largest a server
//!     of its name reaches), which admission reads.
//! 16. The shadow's sample counts across recycled servers of a name: with
//!     a rate of 2 (`LSC_SERVER_SHADOW_EVERY`, the tests' alone) and a
//!     recycle after each build, the second server's build is shadowed; a
//!     rate that is no whole number of 1 or more starts no server, saying
//!     why.
//! 17. On Linux, lsc starts its own children tied (`fixChildTied`), so each ends with the lsc that started it, a SIGKILL
//!     included. `LSC_CHILD_TEST_HOLD=<which>` (the tests' alone) makes
//!     that child `/bin/sleep 120`, and each test SIGKILLs the sleep's
//!     direct parent and asserts the sleep ends within 5 s: the shadow
//!     under a server; and, in a plain `lsc build` with no server, the
//!     front door's child, `lsc fix`'s dry run, the fix itself and
//!     quoteNext's check. A shadow past its limit
//!     (`LSC_SERVER_SHADOW_TEST_MS`) is killed and reaped, and shadow.log
//!     says it did not finish.
//! 18. On Linux, a client whose lsc another was renamed over while it ran
//!     starts no server (it would be the new lsc's): it says so and builds
//!     in a child (server.lsc, `serverClient`; home.lsc, `ownFileReplaced`).
//! 19. The daemon planner's shadow (`LSC_SERVER_DAEMON_SHADOW_EVERY`,
//!     server_daemon.lsc): at 1, the first served build builds its
//!     workspace, and the next, after a body edit of `util/util.lsc`, plans
//!     that one file on the body-only path with the shadow parity check
//!     finding no difference, each a line of `daemon.log`. At 2, with
//!     servers recycled after two builds, the plans are counted across
//!     the servers, so the second server's plan is the second plan and is
//!     checked. A rate that is no whole number of 1 or more starts no
//!     server, saying why.
//!
//! 20. Under `LSC_SERVER_FORK=on` (on by default: unset, a warm build forks;
//!     `off` runs every build in the server's process, as before), a warm
//!     build, one with the kept build's words, runs in a forked child of
//!     the server, which replies and exits (server.lsc, `serverForkDue`):
//!     twelve edit builds so, one of them a compile error, each give a
//!     plain cold build's binary and status (`LSC_SERVER=off
//!     LSC_BUILD_CACHE=off`); the server
//!     is left no child, zombie or other; its resident memory stays flat
//!     and it never recycles, even at a recycle of 2 builds; a client that
//!     comes while a forked build runs builds in a child of its own; a
//!     refused fork (`LSC_SERVER_TEST_FORK=refuse`) builds in the server's
//!     own process; a forked child killed mid-build leaves its client to
//!     build in a child, no zombie, and the server serving the next build;
//!     a forked build's sampled shadow that differs stops the server; a
//!     failed wait on a forked child (`LSC_SERVER_TEST_FORK=wait_error`)
//!     kills and reaps the child and stops the server; and once ten modules
//!     have changed since the prime (a file edited, or a file or module
//!     added), the next warm build primes again in the server's process and
//!     the builds after it fork from the new prime.
//!     The tests that pin chained in-process state (lowering, the kept
//!     check, link keys, recycles) run with `LSC_SERVER_FORK=off`.
//!
//! Each test's guard stops its servers and removes its folders however it
//! ends, so a failing run leaves no server behind.

#[path = "support/ci.rs"]
mod ci;
mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/stopped_at_exec.rs"]
mod stopped_at_exec;

use cpu_limit::{CheckedOutput, CheckedStatus};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `LSC_SERVER_FORK=on`, which the fork tests pass though it is the
/// default, so each still forks if the default changes.
const FORK: (&str, &str) = ("LSC_SERVER_FORK", "on");

fn scratch(name: &str) -> PathBuf {
    // The system's temporary folder, outside the repository, so a build
    // there is in no checkout unless the test makes one.
    let directory =
        std::env::temp_dir().join("compiler-lsc-server").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn util(greeting: &str) -> String {
    format!("pub fn greeting() -> str:\n  \"{greeting}\"\n")
}

/// `main.lsc` and `util/util.lsc` in `directory`, a checkout when
/// `checkout`.
fn program(directory: &Path, checkout: bool) {
    if checkout {
        std::fs::create_dir_all(directory.join(".git")).unwrap();
    }
    std::fs::write(directory.join("main.lsc"), "import util\n\nfn main[log]():\n  log(util.greeting())\n")
        .unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("hello")).unwrap();
}

/// `lsc <args>` in `directory`, with the server's folder and the caches
/// under `home`, and `server` as `LSC_SERVER`. The same environment for
/// every call, so its builds share one server.
fn lsc(directory: &Path, home: &Path, server: &str, args: &[&str]) -> Output {
    lsc_with(directory, home, server, args, &[])
}

/// The compiler under test as a file named `lsc` under `home`, since the
/// front door asks a server only for an lsc started as `lsc`.
fn lsc_named(home: &Path) -> PathBuf {
    let bin = home.join("bin");
    let lsc = bin.join("lsc");
    if !lsc.exists() {
        std::fs::create_dir_all(&bin).unwrap();
        // Copied beside it, then renamed in place, so the copy never writes
        // into a file a process runs ("Text file busy").
        // A hard link writes nothing, so no other test's fork holds it open
        // for writing; where the folders are on two devices, a copy beside
        // it, renamed in place.
        if std::fs::hard_link(lsc_test_compiler::path(), &lsc).is_err() {
            let aside = bin.join(format!("lsc.{}", std::process::id()));
            std::fs::copy(lsc_test_compiler::path(), &aside).unwrap();
            std::fs::rename(&aside, &lsc).unwrap();
        }
    }
    lsc
}

/// The client `Command` every test's `lsc` runs as: `lsc <args>` in
/// `directory`, with the server's folder and the caches under `home`,
/// `server` as `LSC_SERVER` ("" leaves it unset, the default), then
/// `extra`'s (name, value) pairs. A server's name holds the client's whole
/// environment, so `lsc_with` and `lsc_spawn` share this one list and
/// always name the same server.
fn lsc_command(
    directory: &Path,
    home: &Path,
    server: &str,
    args: &[&str],
    extra: &[(&str, &str)],
) -> Command {
    let mut command = Command::new(lsc_named(home));
    command
        .env_remove("LSC_TEST_COMPILER")
        .current_dir(directory)
        .args(args)
        .env("LSC_SERVER", server)
        // A budget of its own, so a small test host's quarter of its memory
        // (under the 7 GiB a new server is expected to peak at) doesn't
        // refuse every server; the budget test gives its own in
        // `extra`, which comes later.
        .env("LSC_SERVER_MEMORY", "64G")
        .env("XDG_RUNTIME_DIR", short_run(home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_LINK_PATCH", "verify")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        // The not-served notice, which a piped build leaves out by
        // default; a test of that gives "" in `extra`.
        .env("LSC_SERVER_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        // The fork's kill switch, so a host that sets it does not turn the
        // tests of the default (`unset_the_server_forks`) red; a test of a
        // value gives it in `extra`.
        .env_remove("LSC_SERVER_FORK")
        .env_remove("CI")
        .envs(extra.iter().copied());
    if server.is_empty() {
        command.env_remove("LSC_SERVER");
    }
    command
}

/// `start` run on `lsc_command`'s command, tried again while it meets
/// "Text file busy": another test's fork can still hold the compiler's file
/// open from its copy.
fn lsc_started<T>(
    directory: &Path,
    home: &Path,
    server: &str,
    args: &[&str],
    extra: &[(&str, &str)],
    start: impl Fn(&mut Command) -> std::io::Result<T>,
) -> (Command, T) {
    for _ in 0..50 {
        let mut command = lsc_command(directory, home, server, args, extra);
        match start(&mut command) {
            Ok(started) => return (command, started),
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(100))
            }
            Err(e) => panic!("lsc did not start: {e}"),
        }
    }
    panic!("lsc did not start: its file stayed busy")
}

/// `lsc` with `extra` (name, value) set too, run to its end; a fault
/// (`cpu_limit::check_fault`) fails the test.
fn lsc_with(directory: &Path, home: &Path, server: &str, args: &[&str], extra: &[(&str, &str)]) -> Output {
    let (command, output) = lsc_started(directory, home, server, args, extra, |c| c.output());
    cpu_limit::check_fault(command.get_program(), &output);
    output
}

/// A runtime folder of the test's own with a short path, since a socket's
/// path must fit `sun_path` and the test's scratch folder may be deep: one
/// per `home`, named by its last part, under /tmp.
fn short_run(home: &Path) -> PathBuf {
    let run = short_run_path(home);
    std::fs::create_dir_all(&run).unwrap();
    run
}

fn short_run_path(home: &Path) -> PathBuf {
    let tag = home.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    PathBuf::from(format!("/tmp/lscs-{tag}"))
}

/// The server folder's files and each `.err` log, for a failure's message.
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
    } else {
        out.push_str(&format!("no folder {}\n", dir.display()));
    }
    out
}

fn servers(directory: &Path, home: &Path, server: &str) -> String {
    let status = lsc(directory, home, server, &["server", "status"]);
    assert!(status.status.success(), "status failed: {}", text(&status.stderr));
    text(&status.stdout)
}

/// The lowering cache's line a build logs under `LSC_BUILD_CACHE_LOG=1`,
/// which says how many entries came from the last served build's memory.
fn lowering_line(err: &str) -> String {
    err.lines().find(|l| l.starts_with("lsc build: lowering cache start")).unwrap_or("").to_string()
}

/// Sequential served builds of one program under `vars`, an edit before each
/// after the first: returns the last build's standard error, once its program
/// printed the last edit's greeting. The server keeps the entries a build read
/// and those it lowered afresh, so the second build already takes the first's
/// from memory and the third the second's (`LSC_SERVER_LOWER`).
fn served_builds(name: &str, greetings: &[&str], vars: &[(&str, &str)]) -> String {
    let (directory, home, _guard) = setup(name, true);
    let mut last = String::new();
    for (at, greeting) in greetings.iter().enumerate() {
        if at > 0 {
            std::fs::write(directory.join("util/util.lsc"), util(greeting)).unwrap();
            wait_idle(&home);
        }
        let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], vars);
        last = text(&built.stderr);
        assert!(built.status.success(), "build {} failed: {last}", at + 1);
        assert!(!last.contains("is not served"), "build {} was not served: {last}", at + 1);
        let ran = Command::new(directory.join("out")).checked_output();
        assert_eq!(text(&ran.stdout), format!("{greeting}\n"));
    }
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    last
}

fn served_thrice(name: &str, vars: &[(&str, &str)]) -> String {
    served_builds(name, &["hello", "hello again", "hello a third time"], vars)
}

#[test]
fn a_second_served_build_takes_the_firsts_fresh_lowering_from_memory() {
    // Build 1 (cold) lowers all runs afresh and populates `lowered_by_key`,
    // so Build 2 immediately reuses unchanged runs from memory without
    // reading them back from disk.
    let two = ["hello", "hello again"];
    let err = served_builds("lowered-second", &two, &[("LSC_BUILD_CACHE_LOG", "1")]);
    let line = lowering_line(&err);
    assert!(line.contains("from the last served build's memory"), "no lowering line: {err}");
    assert!(
        !line.contains("(0 from the last served build's memory)"),
        "second served build missed memory after cold first build: {line}"
    );
    // Kill switch and verify mode still read 0 from memory.
    let off = served_builds(
        "lowered-second-off",
        &two,
        &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_SERVER_LOWER", "off")],
    );
    let off_line = lowering_line(&off);
    assert!(
        off_line.contains("(0 from the last served build's memory)"),
        "the kill switch took entries from memory: {off_line}"
    );
    let verify = served_builds(
        "lowered-second-verify",
        &two,
        &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_LOWER_CACHE", "verify")],
    );
    let verify_line = lowering_line(&verify);
    assert!(
        verify_line.contains("(0 from the last served build's memory)"),
        "verify took entries from memory: {verify_line}"
    );
}

#[test]
fn a_third_served_build_takes_the_seconds_lowering_from_memory() {
    // The resident server's lowering from memory: the entries the second build read are taken from
    // memory by the third, and each build's program prints its edit's
    // greeting.
    // In one process (`LSC_SERVER_FORK=off`): a forked child's lowering goes
    // with it, so under the default the third takes the first's (the prime's).
    let err = served_thrice("lowered", &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_SERVER_FORK", "off")]);
    let line = lowering_line(&err);
    assert!(line.contains("from the last served build's memory"), "no lowering line: {err}");
    assert!(!line.contains("(0 from the last served build's memory)"), "none from memory: {line}");
    // `LSC_SERVER_LOWER=off`, the kill switch: every entry is read.
    let off = served_thrice("lowered-off", &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_SERVER_LOWER", "off")]);
    let off_line = lowering_line(&off);
    assert!(
        off_line.contains("(0 from the last served build's memory)"),
        "the kill switch took entries from memory: {off_line}"
    );
    // Under `LSC_LOWER_CACHE=verify` every entry is read and compared.
    let verify =
        served_thrice("lowered-verify", &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_LOWER_CACHE", "verify")]);
    let verify_line = lowering_line(&verify);
    assert!(
        verify_line.contains("(0 from the last served build's memory)"),
        "verify took entries from memory: {verify_line}"
    );
}

#[test]
fn a_third_served_build_splices_the_kept_check() {
    // The check kept resident (`LSC_CHECK_RESIDENT`, check_resident.lsc): a
    // served build keeps its check, and the next one checks again only the
    // run the body edit moved and splices it in. Each build's program
    // prints its edit's greeting, and the third's binary is a plain build's.
    let err = served_thrice_beside_plain("resident", &[("LSC_BUILD_CACHE_LOG", "1")]);
    assert!(
        err.lines().any(|l| l.starts_with("lsc build: check resident: spliced")),
        "the third build did not splice: {err}"
    );
    // Under `verify` the loop runs too, and the splice must be its state.
    let verify = served_thrice_beside_plain(
        "resident-verify",
        &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_CHECK_RESIDENT", "verify")],
    );
    assert!(
        verify.lines().any(|l| l.starts_with("lsc build: check resident verify: the splice of")),
        "verify compared no splice: {verify}"
    );
    // `LSC_CHECK_CACHE=verify` checks every function beside the loop, so
    // no build splices.
    let cache_verify = served_thrice_beside_plain(
        "resident-cache-verify",
        &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_CHECK_CACHE", "verify")],
    );
    assert!(
        cache_verify.lines().any(|l| l == "lsc build: check resident: the loop, as LSC_CHECK_CACHE=verify"),
        "LSC_CHECK_CACHE=verify spliced or said nothing: {cache_verify}"
    );
    // `LSC_CHECK_RESIDENT=off`, the kill switch: no build keeps its check.
    let off = served_thrice("resident-off", &[("LSC_BUILD_CACHE_LOG", "1"), ("LSC_CHECK_RESIDENT", "off")]);
    assert!(!off.contains("check resident"), "the kill switch kept the check: {off}");
}

#[test]
fn a_served_build_that_adds_a_function_or_moves_many_runs_takes_the_loop() {
    let vars = [("LSC_BUILD_CACHE_LOG", "1")];
    // A function added changes the start (its runs, types or entries): the
    // loop, and the program is the plain build's.
    let (directory, home, _guard) = setup("resident-added", true);
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    std::fs::write(
        directory.join("util/util.lsc"),
        format!("{}\npub fn other() -> str:\n  \"other\"\n", util("hello")),
    )
    .unwrap();
    wait_idle(&home);
    let added = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    let err = text(&added.stderr);
    assert!(added.status.success(), "the build after the function was added failed: {err}");
    assert!(
        err.lines().any(|l| l.starts_with("lsc build: check resident: the loop, as ")),
        "a function added did not take the loop: {err}"
    );
    same_as_plain(&directory, &home);
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    // Five modules' bodies edited at once move more runs than a splice
    // redoes: the loop.
    let (wide, wide_home, _wide_guard) = setup("resident-wide", true);
    let names = ["m1", "m2", "m3", "m4", "m5"];
    let main: String = names.iter().map(|n| format!("import {n}\n")).collect::<String>()
        + "import util\n\nfn main[log]():\n  log(util.greeting())\n"
        + &names.iter().map(|n| format!("  log({n}.word())\n")).collect::<String>();
    std::fs::write(wide.join("main.lsc"), main).unwrap();
    for (at, name) in names.iter().enumerate() {
        std::fs::create_dir_all(wide.join(name)).unwrap();
        std::fs::write(
            wide.join(format!("{name}/{name}.lsc")),
            format!("pub fn word() -> str:\n  \"{at}\"\n"),
        )
        .unwrap();
    }
    let built = lsc_with(&wide, &wide_home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(built.status.success(), "the wide program's first build failed: {}", text(&built.stderr));
    for (at, name) in names.iter().enumerate() {
        std::fs::write(
            wide.join(format!("{name}/{name}.lsc")),
            format!("pub fn word() -> str:\n  \"{at}{at}\"\n"),
        )
        .unwrap();
    }
    wait_idle(&wide_home);
    let moved = lsc_with(&wide, &wide_home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    let moved_err = text(&moved.stderr);
    assert!(moved.status.success(), "the wide program's edit build failed: {moved_err}");
    assert!(
        moved_err.lines().any(|l| l.starts_with("lsc build: check resident: the loop, as")
            && l.contains("runs moved, more than 4")),
        "five modules edited did not take the loop: {moved_err}"
    );
    same_as_plain(&wide, &wide_home);
    let _ = lsc(&wide, &wide_home, "on", &["server", "stop", "--all"]);
}

#[test]
fn a_splice_of_an_early_run_verifies_after_the_last_function() {
    // Under `LSC_CHECK_RESIDENT=verify` the splice is compared with the
    // loop's state after the last function's check: at the loop's end the
    // main typer's per-function scratch (`function_name`, `next_local`,
    // `ret`, `calls`) is what the loop's runs left there and what the
    // splice's tail re-check left, which differ. Here each edit moves m1's
    // and m3's runs, two of six, and each edit after the first splices on
    // a splice.
    // The third edit puts back the first's text, so the loop replays m1's
    // and m3's runs from the cache, which leaves the main typer's scratch
    // as it was, while the splice checks them again in the main typer, as
    // T2C's loop did with its jobs. One check job keeps the loop's order
    // fixed.
    // In one process (`LSC_SERVER_FORK=off`), so each splice is on the last
    // build's check: a forked child's check goes with it.
    let vars = [
        ("LSC_BUILD_CACHE_LOG", "1"),
        ("LSC_CHECK_RESIDENT", "verify"),
        ("LSC_CHECK_JOBS", "1"),
        ("LSC_SERVER_FORK", "off"),
    ];
    let (wide, home, _guard) = setup("resident-early-verify", true);
    let names = ["m1", "m2", "m3", "m4", "m5"];
    // main.lsc has functions of its own besides `main`, as clip's has.
    let main: String = names.iter().map(|n| format!("import {n}\n")).collect::<String>()
        + "import util\n\nfn twice(s: str) -> str:\n  t = s + s\n  t\n\nfn shout(s: str) -> str:\n  n = s.length()\n  s + \"!\" + n.text()\n\nfn main[log]():\n  log(util.greeting())\n"
        + &names.iter().map(|n| format!("  log(shout(twice({n}.word())))\n")).collect::<String>();
    std::fs::write(wide.join("main.lsc"), main).unwrap();
    for (at, name) in names.iter().enumerate() {
        std::fs::create_dir_all(wide.join(name)).unwrap();
        std::fs::write(
            wide.join(format!("{name}/{name}.lsc")),
            format!("pub fn word() -> str:\n  n = {at}\n  \"w\" + n.text()\n"),
        )
        .unwrap();
    }
    let first = lsc_with(&wide, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    for edit in ["a", "b", "a"] {
        for (at, name) in [(0, "m1"), (2, "m3")] {
            std::fs::write(
                wide.join(format!("{name}/{name}.lsc")),
                format!("pub fn word() -> str:\n  n = {at}\n  \"{edit}\" + n.text()\n"),
            )
            .unwrap();
        }
        wait_idle(&home);
        let built = lsc_with(&wide, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
        let err = text(&built.stderr);
        assert!(built.status.success(), "the edit build ({edit}) failed: {err}");
        assert!(
            err.lines().any(|l| l.starts_with("lsc build: check resident verify: the splice of")),
            "the edit build ({edit}) compared no splice: {err}"
        );
    }
    same_as_plain(&wide, &home);
    let _ = lsc(&wide, &home, "on", &["server", "stop", "--all"]);
}

/// `served_thrice`, then a plain build of the same tree, whose binary must
/// be the third served build's, byte for byte.
fn served_thrice_beside_plain(name: &str, vars: &[(&str, &str)]) -> String {
    let (directory, home, _guard) = setup(name, true);
    let mut last = String::new();
    for (at, greeting) in ["hello", "hello again", "hello a third time"].iter().enumerate() {
        if at > 0 {
            std::fs::write(directory.join("util/util.lsc"), util(greeting)).unwrap();
            wait_idle(&home);
        }
        let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], vars);
        last = text(&built.stderr);
        assert!(built.status.success(), "build {} failed: {last}", at + 1);
        assert!(!last.contains("is not served"), "build {} was not served: {last}", at + 1);
        let ran = Command::new(directory.join("out")).checked_output();
        assert_eq!(text(&ran.stdout), format!("{greeting}\n"));
    }
    same_as_plain(&directory, &home);
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    last
}

/// A plain build of `directory`'s tree must make `out`, the last served
/// build's binary, byte for byte.
fn same_as_plain(directory: &Path, home: &Path) {
    let plain = lsc(directory, home, "off", &["build", "main.lsc", "-o", "out-plain"]);
    assert!(plain.status.success(), "the plain build failed: {}", text(&plain.stderr));
    let served = std::fs::read(directory.join("out")).unwrap();
    let built = std::fs::read(directory.join("out-plain")).unwrap();
    assert!(served == built, "the served binary differs from the plain build's");
}

#[test]
fn a_second_build_is_served_from_the_first_link() {
    let (directory, home, _guard) = setup("served", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(
        !listed.contains("none running"),
        "no server after the first build: {listed}\nfirst build: {}\n{}",
        text(&first.stderr),
        server_logs(&home)
    );
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let second = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "the second build failed: {err}");
    assert!(
        err.lines().any(|l| l == "lsc build: link patch: patched"),
        "the second build did not patch: {err}"
    );
    // Served builds say nothing of the server.
    assert!(!text(&first.stderr).contains("is not served"), "the first build: {}", text(&first.stderr));
    assert!(!err.contains("is not served"), "the second build: {err}");
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "hello again\n");
    // A build under one more variable gets a server of its own, and the
    // churn log names the variable, never its value.
    let other = lsc_with(
        &directory,
        &home,
        "on",
        &["build", "main.lsc", "-o", "out"],
        &[("SERVER_TEST_CHURN", "a-value-never-written")],
    );
    assert!(other.status.success(), "the third build failed: {}", text(&other.stderr));
    let churn = std::fs::read_to_string(short_run(&home).join("lsc/churn.log")).unwrap_or_default();
    assert!(
        churn.trim_end().ends_with("which differs in SERVER_TEST_CHURN"),
        "the churn log names other variables than the one: {churn}"
    );
    assert!(!churn.contains("a-value-never-written"), "the churn log holds a value: {churn}");
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    // A server answers its stop, then leaves, dropping its lock as it
    // exits: up to 30 s for both to go, as
    // `lsc_server_stop_stops_this_folders_servers_alone` waits. Listing at
    // once caught one still exiting on loaded CI hosts (5 flaky reruns,
    // Nov 26 to 27 2026).
    assert!(
        gone_within(&directory, &home, 30),
        "a server still runs 30 s after `lsc server stop --all`: {}",
        servers(&directory, &home, "on")
    );
}

/// An lsc installed over the one a server runs (an upgrade): when a new
/// server starts beside it, the churn log says the two differ in their lsc,
/// and the old server stops at once rather than idling on its memory until
/// its idle limit (Nov 28: a second server for one checkout
/// doubles the user's memory after every upgrade). The test's new file is a
/// copy of the same compiler, whose code (and so its server's name) is the
/// same, so the second build adds a variable to get the new server an
/// upgrade's new code would.
#[test]
fn an_lsc_installed_over_a_servers_own_stops_that_server() {
    let (directory, home, _guard) = setup("replaced", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert_eq!(
        listed.lines().filter(|l| l.contains(" pid ")).count(),
        1,
        "one server after the first build: {listed}"
    );
    wait_idle(&home);
    // A new file over the old name, as an install renames one in place.
    let installed = lsc_named(&home);
    let aside = installed.with_file_name(format!("lsc.new.{}", std::process::id()));
    std::fs::copy(lsc_test_compiler::path(), &aside).unwrap();
    std::fs::rename(&aside, &installed).unwrap();
    let second = lsc_with(
        &directory,
        &home,
        "on",
        &["build", "main.lsc", "-o", "out"],
        &[("SERVER_TEST_CHURN", "a-new-server")],
    );
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    let churn = std::fs::read_to_string(short_run(&home).join("lsc/churn.log")).unwrap_or_default();
    assert!(
        churn
            .trim_end()
            .ends_with("which differs in the lsc SERVER_TEST_CHURN; its lsc was replaced, so it stops"),
        "the churn log does not say the old server's lsc was replaced: {churn}\n{}",
        server_logs(&home)
    );
    // The old server answered and left: within 30 s only the new one is
    // listed (a server drops its lock as it exits).
    let began = std::time::Instant::now();
    let mut count = 2;
    while began.elapsed() < std::time::Duration::from_secs(30) {
        count = servers(&directory, &home, "on").lines().filter(|l| l.contains(" pid ")).count();
        if count == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(count, 1, "the replaced lsc's server still runs: {}", servers(&directory, &home, "on"));
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    assert!(
        gone_within(&directory, &home, 30),
        "a server still runs 30 s after `lsc server stop --all`: {}",
        servers(&directory, &home, "on")
    );
}

/// A client renamed over while it runs (held at its exec, so the rename
/// comes before its first line): `args.executable()` now names the new
/// lsc, so without the client's check it would start a server of the new
/// lsc to build for this older one. It starts none, says why, and builds
/// in a child, whose program is the right one.
#[cfg(target_os = "linux")]
#[test]
fn a_client_renamed_over_while_it_runs_starts_no_server() {
    let (directory, home, _guard) = setup("client-replaced", true);
    let installed = lsc_named(&home);
    let aside = installed.with_file_name(format!("lsc.new.{}", std::process::id()));
    std::fs::copy(lsc_test_compiler::path(), &aside).unwrap();
    let mut command = Command::new(&installed);
    command
        .env_remove("LSC_TEST_COMPILER")
        .current_dir(&directory)
        .args(["build", "main.lsc", "-o", "out"])
        .env("LSC_SERVER", "on")
        .env("LSC_SERVER_MEMORY", "64G")
        .env("XDG_RUNTIME_DIR", short_run(&home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_SERVER_LOG", "1")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("CI");
    let Some(built) = stopped_at_exec::held(&mut command, |pid| {
        std::fs::rename(&aside, &installed).unwrap();
        assert!(stopped_at_exec::named_deleted(pid), "the client's file was not replaced");
    }) else {
        return;
    };
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build failed: {err}");
    assert!(
        err.contains("lsc: this build is not served (this lsc was replaced while it ran)"),
        "the client did not say why it is not served: {err}"
    );
    assert!(servers(&directory, &home, "on").contains("none running"), "{}", server_logs(&home));
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "hello\n", "the program");
}

/// A server no client asks (another checkout's) stops at its next idle
/// tick once its lsc is replaced, rather than holding its memory on the old
/// lsc until its idle limit (`serverTickMs`, `serverIdleStopOf`).
#[test]
fn an_idle_server_whose_lsc_was_replaced_stops_at_its_next_tick() {
    let (directory, home, _guard) = setup("ticked", true);
    let first = lsc_with(
        &directory,
        &home,
        "on",
        &["build", "main.lsc", "-o", "out"],
        &[("LSC_SERVER_TICK_MS", "300")],
    );
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert_eq!(
        listed.lines().filter(|l| l.contains(" pid ")).count(),
        1,
        "one server after the build: {listed}"
    );
    wait_idle(&home);
    // Its lsc is replaced, as an install renames a new file over the old
    // name, and no client asks it anything.
    let installed = lsc_named(&home);
    let aside = installed.with_file_name(format!("lsc.new.{}", std::process::id()));
    std::fs::copy(lsc_test_compiler::path(), &aside).unwrap();
    std::fs::rename(&aside, &installed).unwrap();
    assert!(
        gone_within(&directory, &home, 30),
        "the replaced lsc's idle server still runs 30 s later: {}\n{}",
        servers(&directory, &home, "on"),
        server_logs(&home)
    );
    assert!(server_logs(&home).contains("stops: its lsc was replaced"), "{}", server_logs(&home));
}

/// A server's idle time begins when it comes back to wait after serving,
/// never when it accepted the request: a build held past the idle limit
/// (`LSC_SERVER_TEST_HOLD_MS`, `LSC_SERVER_IDLE_MS`) leaves the server
/// still waiting just after it, and it stops once a whole limit has passed.
/// Were idle time counted from the accept, it would stop at the first tick
/// after the build.
#[test]
fn a_build_longer_than_the_idle_limit_leaves_its_server_waiting() {
    let (directory, home, _guard) = setup("idle-after", true);
    let settings =
        [("LSC_SERVER_TICK_MS", "200"), ("LSC_SERVER_IDLE_MS", "6000"), ("LSC_SERVER_TEST_HOLD_MS", "8000")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &settings);
    assert!(first.status.success(), "the build failed: {}", text(&first.stderr));
    wait_idle(&home);
    // A second after the 8 s build, five ticks have passed: idle time
    // counted from the accept (8 s) would have stopped it by now.
    std::thread::sleep(std::time::Duration::from_secs(1));
    let listed = servers(&directory, &home, "on");
    assert_eq!(
        listed.lines().filter(|l| l.contains(" pid ")).count(),
        1,
        "the server stopped within a second of a build that outlasted its idle limit: {listed}\n{}",
        server_logs(&home)
    );
    assert!(
        gone_within(&directory, &home, 30),
        "the server still runs 30 s after its 6 s idle limit: {}",
        servers(&directory, &home, "on")
    );
}

#[test]
fn lsc_server_off_starts_none() {
    let (directory, home, _guard) = setup("off", true);
    let built = lsc(&directory, &home, "off", &["build", "main.lsc", "-o", "out"]);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    assert!(servers(&directory, &home, "off").contains("none running"));
    // Off by the switch: no server was wanted, so nothing is said.
    assert!(!text(&built.stderr).contains("is not served"), "{}", text(&built.stderr));
}

/// lsc's own children run with `LSC_FRONT_DOOR=off` (run.lsc's
/// `lscChildEnv`, quote_next.lsc, the server's shadow), which skips the
/// front door, where the server client sits (front.lsc, `frontDoor`).
/// A served child could wait on the server that is running its parent
/// (a ruling of Nov 26), so this pins it: under an explicit
/// `LSC_SERVER=on`, which overrides every default refusal, such a build
/// makes no server connection, starts no server and binds no socket.
#[test]
fn a_build_under_lsc_compiler_lsc_never_reaches_a_server() {
    let (directory, home, _guard) = setup("lsc-child", true);
    let child = [("LSC_FRONT_DOOR", "off")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &child);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    let ran = Command::new(directory.join("out")).checked_output();
    assert!(ran.status.success(), "the program failed: {}", text(&ran.stderr));
    assert!(servers(&directory, &home, "on").contains("none running"), "{}", server_logs(&home));
    let run = short_run_path(&home).join("lsc");
    let sockets: Vec<String> = std::fs::read_dir(&run)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "sock"))
                .map(|e| e.path().display().to_string())
                .collect()
        })
        .unwrap_or_default();
    assert!(sockets.is_empty(), "a socket was bound: {sockets:?}");
}

#[test]
fn a_build_in_no_checkout_starts_none() {
    let (directory, home, _guard) = setup("bare", false);
    let built = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    assert!(servers(&directory, &home, "on").contains("none running"));
    // `LSC_SERVER=on` asked for a server, so the refusal is said.
    let err = text(&built.stderr);
    assert!(
        err.contains("lsc: this build is not served (the build is in no git checkout); it builds in a child"),
        "{err}"
    );
}

/// Stops every server under `home` and removes the test's folders when
/// dropped, as a test passes or fails.
struct Cleanup {
    directory: PathBuf,
    home: PathBuf,
}

impl Drop for Cleanup {
    // Never panics: a panic here, during a failed test's unwinding, would
    // abort every test.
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

/// The scratch folders of test `name`, and their guard.
fn setup(name: &str, checkout: bool) -> (PathBuf, PathBuf, Cleanup) {
    let directory = scratch(name);
    let home = scratch(&format!("{name}-home"));
    program(&directory, checkout);
    let guard = Cleanup { directory: directory.clone(), home: home.clone() };
    (directory, home, guard)
}

/// Waits, up to 30 s, until no server under `home` is busy or resetting: a
/// server drops dead post-build state after replying under `.resetting`, so a
/// test that needs the server completely idle waits for both marks to clear.
fn wait_idle(home: &Path) {
    let dir = short_run_path(home).join("lsc");
    let began = std::time::Instant::now();
    while began.elapsed() < std::time::Duration::from_secs(30) {
        let active = std::fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .flatten()
                    .any(|e| e.path().extension().is_some_and(|x| x == "busy" || x == "resetting"))
            })
            .unwrap_or(false);
        if !active {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Waits up to 30 s for the stopped server `pid`'s process to exit (its
/// lock goes with it, after its state), and fails the test if it is still
/// there, so the next client finds the lock free and starts a server.
fn wait_pid_gone(pid: &str) {
    let alive = || Path::new(&format!("/proc/{pid}")).exists();
    let began = std::time::Instant::now();
    while alive() && began.elapsed() < std::time::Duration::from_secs(30) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!alive(), "the stopped server {pid} still runs");
}

/// Whether, within `seconds`, `lsc server status` lists no server under
/// `home`: a server exits after its reply and its heap's reset.
fn gone_within(directory: &Path, home: &Path, seconds: u64) -> bool {
    let began = std::time::Instant::now();
    while began.elapsed() < std::time::Duration::from_secs(seconds) {
        if servers(directory, home, "on").contains("none running") {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// The bytes after `word` (`peak` or `resident`) for the one server
/// `status` lists.
fn status_bytes(listed: &str, word: &str) -> u64 {
    let words: Vec<&str> = listed.split_whitespace().collect();
    let at = words.iter().position(|w| *w == word).unwrap_or_else(|| panic!("no {word} in status"));
    words[at + 1].parse().unwrap_or_else(|_| panic!("{word} is a number"))
}

/// The peak bytes of the one server `status` lists.
fn peak_of(listed: &str) -> u64 {
    status_bytes(listed, "peak")
}

/// What a new server is expected to peak at with none recorded for its
/// name: 7 GiB (`serverExpectedPeakOf`, server.lsc).
const EXPECTED_PEAK: u64 = 7 * 1024 * 1024 * 1024;

/// A stand-in for a server of this user, named `name`: its state (idle
/// longest, or busy where `busy`, 4 GiB resident) and its lock, which a `flock` child
/// holds until this is dropped, so `lsc server status` and the budget list
/// it; and, where `answers`, a socket that answers each ask to exit with
/// "stopped", as a server does, but never lets its lock go. It counts the
/// asks it accepts (`asks`): a client should ask it once and then wait for
/// its lock. A client that misread the lock as free asked it again
/// (server.lsc's `serverAwaitExit`, before it confirmed with a take), so
/// `budget_stops_at` holds it to exactly one. The `flock` leads a process
/// group of its own, which dropping this kills whole, so the `sleep` it
/// runs, which holds the lock and the test's output, goes too.
struct FakeServer {
    holder: std::process::Child,
    asks: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        let group = format!("-{}", self.holder.id());
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
        let _ = self.holder.kill();
        let _ = self.holder.wait();
    }
}

fn fake_server(home: &Path, name: &str, answers: bool, busy: bool) -> FakeServer {
    use std::io::{Read, Write};
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = short_run(home).join("lsc");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let lock = dir.join(format!("{name}.lock"));
    std::fs::write(&lock, "").unwrap();
    let holder = {
        use std::os::unix::process::CommandExt;
        Command::new("flock").arg(&lock).args(["sleep", "300"]).process_group(0).spawn().unwrap()
    };
    let asks = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let fake = FakeServer { holder, asks: asks.clone() };
    // Held once `flock -n` can't take it: up to 5 s.
    let began = std::time::Instant::now();
    loop {
        let free = Command::new("flock").arg("-n").arg(&lock).arg("true").checked_status();
        if !free.success() {
            break;
        }
        assert!(began.elapsed() < std::time::Duration::from_secs(5), "the stand-in's lock was never held");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let gib: u64 = 1 << 30;
    let mark = if busy { "busy" } else { "idle" };
    let state = format!("{}\n1\n/\n{}\n{}\n{mark}\n\n", fake.holder.id(), 4 * gib, 4 * gib);
    std::fs::write(dir.join(format!("{name}.state")), state).unwrap();
    if answers {
        let listener = std::os::unix::net::UnixListener::bind(dir.join(format!("{name}.sock"))).unwrap();
        std::thread::spawn(move || {
            for accepted in listener.incoming() {
                let Ok(mut conn) = accepted else { break };
                asks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut got = Vec::new();
                let mut piece = [0u8; 4096];
                // A request ends with its last word's NUL and a newline.
                while !got.ends_with(b"\0\n") {
                    match conn.read(&mut piece) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&piece[..n]),
                    }
                }
                let _ = conn.write_all(b"stopped\n");
            }
        });
    }
    fake
}

/// A build beside the stand-in `fake` at a budget of 8 GiB, where its
/// 4 GiB and a new server's expected 7 GiB don't fit: the client asks it to
/// exit, and `budget.log` must hold `line`, the build ran in a child, and
/// no server of its own runs.
fn budget_stops_at(name: &str, answers: bool, line: &str) {
    let (directory, home, _guard) = setup(name, true);
    let fake = fake_server(&home, "fake", answers, false);
    let budget = [("LSC_SERVER_MEMORY", "8G")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &budget);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    let log = std::fs::read_to_string(short_run(&home).join("lsc/budget.log")).unwrap_or_default();
    assert!(log.contains(&format!("no room: fake {line}")), "budget.log: {log}\n{}", server_logs(&home));
    let err = text(&built.stderr);
    assert!(
        err.contains("lsc: this build is not served (this user's servers are over the memory budget; "),
        "{err}"
    );
    let listed = servers(&directory, &home, "on");
    assert!(listed.lines().all(|l| l.starts_with("fake ")), "a server started: {listed}");
    // Asked once, and waited for: a second ask means the client read a
    // lock it still held as free.
    if answers {
        let asked = fake.asks.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(asked, 1, "the client asked the stand-in {asked} times, not once: {log}");
    }
}

#[test]
fn a_budget_ask_that_is_not_answered_stops_the_asks() {
    budget_stops_at("budget-silent", false, "did not answer an ask to exit");
}

#[test]
fn a_server_that_answers_but_keeps_its_lock_stops_the_asks() {
    budget_stops_at("budget-stays", true, "did not exit within 5000 ms");
}

/// A build beside one busy stand-in and one idle one, 4 GiB each, at a
/// budget of 10 GiB: the busy one's 4 GiB and a new server's expected
/// 7 GiB pass it even with the idle one gone, so the client asks neither:
/// `budget.log` holds the busy-only refusal's own line, the idle
/// stand-in got no ask, and the build ran in a child.
#[test]
fn a_budget_the_busy_servers_alone_pass_asks_no_idle_server() {
    let (directory, home, _guard) = setup("budget-busy", true);
    let hot = fake_server(&home, "hot", true, true);
    let cold = fake_server(&home, "cold", true, false);
    let budget = [("LSC_SERVER_MEMORY", "10G")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &budget);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    let log = std::fs::read_to_string(short_run(&home).join("lsc/budget.log")).unwrap_or_default();
    let line = "no room, no idle server asked: the busy servers hold 4096 MiB, 7168 MiB more is needed, the budget is 10240 MiB";
    assert!(log.contains(line), "budget.log: {log}\n{}", server_logs(&home));
    let err = text(&built.stderr);
    assert!(
        err.contains("lsc: this build is not served (this user's servers are over the memory budget; "),
        "{err}"
    );
    assert!(!log.contains("no room: the servers hold"), "the old refusal line too: {log}");
    let asked = cold.asks.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(asked, 0, "the idle stand-in was asked {asked} times: {log}");
    let asked_hot = hot.asks.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(asked_hot, 0, "the busy stand-in was asked {asked_hot} times: {log}");
    let listed = servers(&directory, &home, "on");
    assert!(
        listed.lines().all(|l| l.starts_with("hot ") || l.starts_with("cold ")),
        "a server started: {listed}"
    );
}

#[test]
fn a_budget_that_fits_one_server_keeps_one() {
    let (directory, home, _guard) = setup("budget", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    // Idle, so the second client may ask it to exit: a busy server is never
    // asked, and it stays busy through its heap's reset after the reply.
    wait_idle(&home);
    let listed = servers(&directory, &home, "on");
    assert_eq!(listed.lines().count(), 1, "one server after the first build: {listed}");
    let first_name = listed.split_whitespace().next().unwrap().to_string();
    let peak = peak_of(&listed);
    assert!(peak > 0, "the first server recorded no peak: {listed}");
    let resident = status_bytes(&listed, "resident");
    assert!(resident > 0, "the first server holds nothing: {listed}");
    // The second server, of another environment and so another name, has
    // no peak recorded and is expected to peak at 7 GiB: with half the
    // first one's resident bytes more, it fits only once the first has
    // exited, which the client waits for before it counts again.
    let budget = (EXPECTED_PEAK + resident / 2).to_string();
    let extra = [("LSC_SERVER_MEMORY", budget.as_str()), ("SERVER_TEST_OTHER", "1")];
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    let after = servers(&directory, &home, "on");
    assert_eq!(after.lines().count(), 1, "one server after the second build: {after}");
    assert!(!after.contains("none running"), "the second build was not served: {}", server_logs(&home));
    assert!(!after.starts_with(&first_name), "the first server still runs: {after}");
}

#[test]
fn under_verify_each_served_build_is_shadowed_and_matches() {
    let (directory, home, _guard) = setup("verify", true);
    // With `LSC_SERVER_FORK=on`, so the warm build is forked.
    let first = lsc_with(&directory, &home, "verify", &["build", "main.lsc", "-o", "out"], &[FORK]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let second = lsc_with(&directory, &home, "verify", &["build", "main.lsc", "-o", "out"], &[FORK]);
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    let log = std::fs::read_to_string(short_run(&home).join("lsc/shadow.log")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "a shadow line for each build: {log}\n{}", server_logs(&home));
    assert!(lines.iter().all(|l| l.ends_with(": ok")), "a shadow differed: {log}");
    // The second build, a warm one, ran its build and its shadow in a forked
    // child (`LSC_SERVER_FORK=on`). The server logs it once it
    // has reaped the child, after the reply: wait for that.
    wait_idle(&home);
    let logs = server_logs(&home);
    assert_eq!(logs.matches("served a build in child").count(), 1, "the warm build was not forked: {logs}");
}

#[test]
fn ci_with_lsc_server_unset_starts_none() {
    let (directory, home, _guard) = setup("ci", true);
    let ci = [("CI", "true")];
    let built = lsc_with(&directory, &home, "", &["build", "main.lsc", "-o", "out"], &ci);
    assert!(built.status.success(), "the build failed: {}", text(&built.stderr));
    // The status under the build's own environment: none runs, and CI is
    // why. CI is checked before the runner and PR-runner rules, so the line
    // names it on a test host that is a runner too; without the CI rule it
    // would name the runner, or nothing where the default serves.
    let status = lsc_with(&directory, &home, "", &["server", "status"], &ci);
    let listed = text(&status.stdout);
    assert!(listed.contains("none running"), "{listed}");
    assert!(listed.contains("lsc server: a build here is not served: in CI\n"), "{listed}");
}

/// With `LSC_SERVER` unset, each mark of a runner keeps the server off, the
/// neutral names (`LSC_STRICT_RUNNER=1`, `LSC_RESERVED_HOST`) and the older
/// ones (`USER=pr-run`, `MAC_CI_SANDBOX`, `PICK_HOST`), alone or together
/// (fix_on_build.lsc, `fixOnOurRunnerOf`; server_start.lsc, `serverRefusedOf`).
#[test]
fn a_runners_marks_start_no_server() {
    let (directory, home, _guard) = setup("runner-marks", true);
    let marks: [&[(&str, &str)]; 7] = [
        &[("LSC_STRICT_RUNNER", "1")],
        &[("LSC_RESERVED_HOST", "build-5")],
        &[("USER", "pr-run")],
        &[("MAC_CI_SANDBOX", "1")],
        &[("PICK_HOST", "build-5")],
        &[("LSC_RESERVED_HOST", "build-5"), ("PICK_HOST", "build-6")],
        &[("LSC_STRICT_RUNNER", "1"), ("USER", "pr-run"), ("PICK_HOST", "build-5")],
    ];
    for set in marks {
        let built = lsc_with(&directory, &home, "", &["build", "main.lsc", "-o", "out"], set);
        assert!(built.status.success(), "{set:?}: the build failed: {}", text(&built.stderr));
        let status = lsc_with(&directory, &home, "", &["server", "status"], set);
        let listed = text(&status.stdout);
        assert!(listed.contains("none running"), "{set:?}: {listed}");
        assert!(
            listed.contains("lsc server: a build here is not served: on one of our runners"),
            "{set:?}: {listed}"
        );
    }
}

#[test]
fn a_value_the_switch_does_not_take_is_refused_and_starts_none() {
    let (directory, home, _guard) = setup("bad-switch", true);
    let built = lsc(&directory, &home, "0", &["build", "main.lsc", "-o", "out"]);
    let err = text(&built.stderr);
    assert_eq!(built.status.code(), Some(1), "LSC_SERVER=0 built: {err}");
    assert!(err.contains("off, verify or on"), "{err}");
    assert!(servers(&directory, &home, "on").contains("none running"), "{}", server_logs(&home));
}

#[test]
fn a_server_recycles_after_its_builds() {
    let (directory, home, _guard) = setup("recycle", true);
    // In one process (`LSC_SERVER_FORK=off`): a forked build is no build of
    // the server's own and never counts toward a recycle
    // (`forked_builds_keep_parent_rss_flat`).
    let two = [("LSC_SERVER_RECYCLE_BUILDS", "2"), ("LSC_SERVER_FORK", "off")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &two);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &two);
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "hello again\n");
    // It exits after its reply and its reset: up to 30 s.
    let gone = gone_within(&directory, &home, 30);
    let logs = server_logs(&home);
    assert!(gone, "the server did not recycle: {logs}");
    assert!(logs.contains("exits to recycle: 2 builds"), "{logs}");
    // The next build starts another.
    let third = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &two);
    assert!(third.status.success(), "the third build failed: {}", text(&third.stderr));
    let status = lsc_with(&directory, &home, "on", &["server", "status"], &two);
    assert!(
        !text(&status.stdout).contains("none running"),
        "no server after a recycle: {}",
        server_logs(&home)
    );
}

#[test]
fn a_server_records_its_peak() {
    let (directory, home, _guard) = setup("peak", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let peak_file = short_run(&home).join(format!("lsc/{name}.peak"));
    let recorded = std::fs::read_to_string(&peak_file).unwrap_or_default();
    let peak: u64 = recorded.trim().parse().unwrap_or(0);
    assert!(peak > 0, "no peak recorded: {recorded:?}\n{}", server_logs(&home));
}

/// On a 32 GB host a large program's recorded peak, 13 GiB, is larger than
/// the whole budget (a quarter of RAM, 7844 MiB). As the user's only
/// server it still starts, and is served: the budget never stops a
/// user's only server. Every build runs under the same budget variable,
/// since a server's name holds the whole environment: the `.peak` written
/// here is the one the next build's server reads.
#[test]
fn a_peak_over_the_budget_still_starts_the_only_server() {
    let (directory, home, _guard) = setup("only-server", true);
    let budget = [("LSC_SERVER_MEMORY", "7844M")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &budget);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let pid = pid_of(&listed);
    let stopped = lsc(&directory, &home, "on", &["server", "stop"]);
    assert!(text(&stopped.stdout).contains("stopped 1"), "{}", text(&stopped.stdout));
    assert!(
        gone_within(&directory, &home, 30),
        "the server did not stop: {}",
        servers(&directory, &home, "on")
    );
    // Its lock goes with its process, after its state: wait for that too,
    // so the next client finds the lock free and starts a server.
    wait_pid_gone(&pid);
    let peak_file = short_run(&home).join(format!("lsc/{name}.peak"));
    assert!(peak_file.exists(), "no peak recorded for {name}: {}", server_logs(&home));
    std::fs::write(&peak_file, (13u64 << 30).to_string()).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &budget);
    let err = text(&second.stderr);
    assert!(second.status.success(), "the second build failed: {err}");
    assert!(!err.contains("is not served"), "the build was not served: {err}\n{}", server_logs(&home));
    let after = servers(&directory, &home, "on");
    assert!(!after.contains("none running"), "no server started: {after}\n{}", server_logs(&home));
    assert!(after.starts_with(&name), "the build's server is not the one whose peak was set: {after}");
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "hello again\n");
}

#[test]
fn the_shadow_counts_across_recycled_servers() {
    let (directory, home, _guard) = setup("shadow-count", true);
    let set = [("LSC_SERVER_RECYCLE_BUILDS", "1"), ("LSC_SERVER_SHADOW_EVERY", "2")];
    // Builds until two servers have each run one and recycled: a build
    // that meets the last one still leaving (its lock not yet released)
    // runs in a child, as it should, and is not counted, so it may take
    // more than two.
    let mut logs = String::new();
    for round in 0..6 {
        std::fs::write(directory.join("util/util.lsc"), util(&format!("hello {round}"))).unwrap();
        let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &set);
        assert!(built.status.success(), "build {round} failed: {}", text(&built.stderr));
        assert!(gone_within(&directory, &home, 60), "a server did not recycle: {}", server_logs(&home));
        logs = server_logs(&home);
        if logs.matches("exits to recycle: 1 builds").count() >= 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    assert_eq!(logs.matches("exits to recycle: 1 builds").count(), 2, "two servers, one build each: {logs}");
    let log = std::fs::read_to_string(short_run(&home).join("lsc/shadow.log")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1, "one shadow, of the second server's build: {log}\n{logs}");
    assert!(lines[0].ends_with(": ok"), "the shadow differed: {log}");
}

#[test]
fn a_shadow_rate_that_is_no_number_starts_none() {
    let (directory, home, _guard) = setup("shadow-bad", true);
    let bad = [("LSC_SERVER_SHADOW_EVERY", "0")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &bad);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build failed: {err}");
    assert!(
        err.contains("lsc: no build server: LSC_SERVER_SHADOW_EVERY=0 is not a whole number of 1 or more"),
        "{err}"
    );
    assert!(servers(&directory, &home, "on").contains("none running"));
}

#[test]
fn the_daemon_planner_shadow_plans_each_served_build() {
    let (directory, home, _guard) = setup("daemon-plan", true);
    let set = [("LSC_SERVER_DAEMON_SHADOW_EVERY", "1")];
    for (at, greeting) in ["hello", "hello again"].iter().enumerate() {
        if at > 0 {
            std::fs::write(directory.join("util/util.lsc"), util(greeting)).unwrap();
            wait_idle(&home);
        }
        let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &set);
        let err = text(&built.stderr);
        assert!(built.status.success(), "build {} failed: {err}", at + 1);
        assert!(!err.contains("is not served"), "build {} was not served: {err}", at + 1);
        let ran = Command::new(directory.join("out")).checked_output();
        assert_eq!(text(&ran.stdout), format!("{greeting}\n"));
    }
    wait_idle(&home);
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    let log = std::fs::read_to_string(short_run(&home).join("lsc/daemon.log")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 3, "a workspace, then a plan and its check: {log}\n{}", server_logs(&home));
    assert!(lines[0].contains("workspace built (first): "), "no workspace: {log}");
    assert!(lines[0].contains(" 0 unread"), "a file did not read: {log}");
    assert!(
        lines[1].contains("plan 1 fast_body_only: 1 files in 1 modules, 1 edited"),
        "not the body-only plan of util.lsc: {log}"
    );
    assert!(lines[1].ends_with("; shadow: 0 differences"), "the shadow differed: {log}");
    assert!(lines[2].contains(": check_file: 1 files ("), "check_file did not check util.lsc: {log}");
    assert!(
        lines[2].contains(" 0 differences against the cold check"),
        "check_file differed from the served build's check: {log}"
    );
}

#[test]
fn the_daemon_planner_counts_its_plans_across_recycled_servers() {
    let (directory, home, _guard) = setup("daemon-plan-count", true);
    let set = [("LSC_SERVER_RECYCLE_BUILDS", "2"), ("LSC_SERVER_DAEMON_SHADOW_EVERY", "2")];
    // Builds until the second plan: a build that meets a server still
    // leaving (its lock not yet released) runs in a child, as it should,
    // and steps nothing, so it may take more than four.
    let mut log = String::new();
    let mut recycled = 0;
    for round in 0..10 {
        std::fs::write(directory.join("util/util.lsc"), util(&format!("hello {round}"))).unwrap();
        wait_idle(&home);
        let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &set);
        assert!(built.status.success(), "build {round} failed: {}", text(&built.stderr));
        wait_idle(&home);
        log = std::fs::read_to_string(short_run(&home).join("lsc/daemon.log")).unwrap_or_default();
        if log.contains(": plan 2 ") {
            break;
        }
        // A server that has just recycled is let go before the next build.
        let now = server_logs(&home).matches("exits to recycle").count();
        if now > recycled {
            recycled = now;
            let _ = gone_within(&directory, &home, 60);
        }
    }
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    let logs = server_logs(&home);
    assert!(logs.contains("exits to recycle: 2 builds"), "no server recycled: {logs}");
    let lines: Vec<&str> = log.lines().collect();
    let built = lines.iter().filter(|l| l.contains(": workspace built (first): ")).count();
    assert!(built >= 2, "each server builds its own workspace: {log}\n{logs}");
    let first = lines.iter().find(|l| l.contains(": plan 1 ")).unwrap_or_else(|| panic!("no plan 1: {log}"));
    assert!(first.ends_with("; shadow not due"), "plan 1 was checked at the rate 2: {log}");
    let second = lines.iter().find(|l| l.contains(": plan 2 ")).unwrap_or_else(|| panic!("no plan 2: {log}"));
    assert!(second.contains("fast_body_only"), "plan 2 is not a body-only plan: {log}");
    assert!(second.ends_with("; shadow: 0 differences"), "plan 2 was not checked, or differed: {log}");
    let checks: Vec<&&str> = lines.iter().filter(|l| l.contains(": check_file: ")).collect();
    assert!(checks.len() >= 2, "check_file did not check each plan: {log}");
    assert!(
        checks.iter().all(|l| l.contains(" 0 differences against the cold check")),
        "check_file differed from the served build's check: {log}"
    );
    assert!(
        !log.contains("failed") && !log.contains("not built"),
        "a plan failed or a workspace was not built: {log}"
    );
}

#[test]
fn a_daemon_planner_rate_that_is_no_number_starts_none() {
    let (directory, home, _guard) = setup("daemon-plan-bad", true);
    let bad = [("LSC_SERVER_DAEMON_SHADOW_EVERY", "often")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &bad);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build failed: {err}");
    assert!(
        err.contains(
            "lsc: no build server: LSC_SERVER_DAEMON_SHADOW_EVERY=often is not a whole number of 1 or more"
        ),
        "{err}"
    );
    assert!(servers(&directory, &home, "on").contains("none running"));
}

#[test]
fn a_recycle_setting_that_is_no_number_starts_none() {
    let (directory, home, _guard) = setup("recycle-bad", true);
    let bad = [("LSC_SERVER_RECYCLE_BUILDS", "five")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &bad);
    let err = text(&built.stderr);
    assert!(built.status.success(), "the build failed: {err}");
    assert!(
        err.contains("lsc: no build server: LSC_SERVER_RECYCLE_BUILDS=five is not a whole number"),
        "{err}"
    );
    assert!(servers(&directory, &home, "on").contains("none running"));
}

#[test]
fn a_shadow_that_differs_fails_the_build_and_stops_the_server() {
    let (directory, home, _guard) = setup("differ", true);
    let extra = [("LSC_SERVER_SHADOW_TEST", "differ")];
    let built = lsc_with(&directory, &home, "verify", &["build", "main.lsc", "-o", "out"], &extra);
    let err = text(&built.stderr);
    assert_eq!(built.status.code(), Some(1), "a differing shadow passed: {err}");
    assert!(err.contains("this build may be stale"), "no word of the difference: {err}");
    let log = std::fs::read_to_string(short_run(&home).join("lsc/shadow.log")).unwrap_or_default();
    assert!(log.contains("told to differ"), "the shadow log has no difference: {log}");
    // It exits after its reply and its heap's reset: up to 30 s.
    assert!(gone_within(&directory, &home, 30), "the server still runs: {}", server_logs(&home));
}

#[test]
fn a_stand_aside_in_a_served_build_is_the_users_error() {
    let (directory, home, _guard) = setup("aside", true);
    // A folder whose source is not UTF-8, which `build` stands aside at
    // (tests/compiler_lsc_front.rs, `write_asides`).
    std::fs::create_dir_all(directory.join("bad")).unwrap();
    std::fs::write(directory.join("bad/main.lsc"), b"fn main[log]():\n  log(\"\xff\")\n").unwrap();
    let built = lsc(&directory, &home, "on", &["build", "bad", "-o", "out"]);
    let err = text(&built.stderr);
    assert_eq!(built.status.code(), Some(1), "{err}");
    assert_eq!(text(&built.stdout), "", "{err}");
    assert!(err.contains("bad: lsc does not support a source that is not UTF-8 yet"), "{err}");
    // A server built it: it is listed, and its error file holds the line.
    let listed = servers(&directory, &home, "on");
    let name = listed.split_whitespace().next().unwrap().to_string();
    assert!(!listed.contains("none running"), "no server built it: {listed}");
    let served =
        std::fs::read_to_string(short_run(&home).join(format!("lsc/{name}.err"))).unwrap_or_default();
    assert!(served.contains("stands aside"), "the server's output has no stand-aside: {served}");
}

#[test]
fn a_busy_server_leaves_the_client_to_build_its_own() {
    let (directory, home, _guard) = setup("busy", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let run = short_run(&home).join("lsc");
    std::fs::write(run.join(format!("{name}.busy")), "").unwrap();
    let served_err = std::fs::metadata(run.join(format!("{name}.err"))).unwrap().len();
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    let second = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    let err = text(&second.stderr);
    assert!(
        err.contains("lsc: this build is not served (its server is busy, building or still resetting from its last build); it builds in a child"),
        "{err}"
    );
    let after = std::fs::metadata(run.join(format!("{name}.err"))).unwrap().len();
    assert_eq!(after, served_err, "the busy server built the second build");
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "hello again\n");
    std::fs::remove_file(run.join(format!("{name}.busy"))).unwrap();
}

/// A build whose output a program captures gets no not-served notice:
/// standard error is a pipe and `LSC_SERVER_LOG` is unset, so a busy
/// server leaves the build to a child, which says nothing extra
/// (`serverNoticeShown`). The server's name leaves `LSC_SERVER_LOG` out, so
/// both builds name one server.
#[test]
fn a_piped_build_that_is_not_served_says_nothing() {
    let (directory, home, _guard) = setup("quiet", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let run = short_run(&home).join("lsc");
    std::fs::write(run.join(format!("{name}.busy")), "").unwrap();
    let served_err = std::fs::metadata(run.join(format!("{name}.err"))).unwrap().len();
    std::fs::write(directory.join("util/util.lsc"), util("hello quietly")).unwrap();
    let quiet = [("LSC_SERVER_LOG", "")];
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &quiet);
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    let err = text(&second.stderr);
    assert!(!err.contains("is not served"), "a piped build printed the notice: {err}");
    // One server: had `LSC_SERVER_LOG` named another, the second build
    // would have started and been served by it, quietly.
    let listed = servers(&directory, &home, "on");
    assert_eq!(
        listed.lines().filter(|l| l.contains(" pid ")).count(),
        1,
        "a second server started for the quiet build: {listed}"
    );
    assert!(listed.starts_with(&name), "the one server is not the first build's: {listed}");
    let after = std::fs::metadata(run.join(format!("{name}.err"))).unwrap().len();
    assert_eq!(after, served_err, "the busy server built the second build");
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "hello quietly\n");
    std::fs::remove_file(run.join(format!("{name}.busy"))).unwrap();
}

#[test]
fn lsc_server_stop_stops_this_folders_servers_alone() {
    let (directory, home, _guard) = setup("stop", true);
    let here = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(here.status.success(), "{}", text(&here.stderr));
    let sub = directory.join("util");
    let there = lsc(&sub, &home, "on", &["build", "../main.lsc", "-o", "../out2"]);
    assert!(there.status.success(), "{}", text(&there.stderr));
    assert_eq!(servers(&directory, &home, "on").lines().count(), 2);
    let stopped = lsc(&directory, &home, "on", &["server", "stop"]);
    assert!(text(&stopped.stdout).contains("stopped 1"), "{}", text(&stopped.stdout));
    // A server answers its stop, then leaves: up to 30 s for it to go.
    let began = std::time::Instant::now();
    let mut left = servers(&directory, &home, "on");
    while left.lines().count() > 1 && began.elapsed() < std::time::Duration::from_secs(30) {
        std::thread::sleep(std::time::Duration::from_millis(100));
        left = servers(&directory, &home, "on");
    }
    assert_eq!(left.lines().count(), 1, "{left}");
    assert!(left.trim_end().ends_with("/util"), "{left}");
}

/// The pid `lsc server status` gives for its one server.
fn pid_of(listed: &str) -> String {
    let words: Vec<&str> = listed.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "pid").expect("no pid in status");
    words[at + 1].to_string()
}

#[test]
fn a_killed_server_leaves_no_busy_mark_in_the_way() {
    let (directory, home, _guard) = setup("killed", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    let name = listed.split_whitespace().next().unwrap().to_string();
    // A server killed mid-build leaves its busy mark behind.
    let run = short_run(&home).join("lsc");
    std::fs::write(run.join(format!("{name}.busy")), "").unwrap();
    let killed = Command::new("kill").args(["-KILL", &pid_of(&listed)]).checked_status();
    assert!(killed.success());
    // A SIGKILLed process holds its lock until the kernel has torn it down,
    // which frees its memory before it closes its files; on a loaded host
    // that took longer than the 300 ms this test slept, so the next client
    // still saw a live lock behind the busy mark, built in a child as it
    // should, and started no server (our CI's quarantine, Nov 26: each
    // failure's .err has one "started" line). So wait until the killed
    // server's lock is released, as `lsc server status` lists only servers
    // that hold theirs: up to 30 s.
    assert!(gone_within(&directory, &home, 30), "the killed server still held its lock after 30 s");
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    let second = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(second.status.success(), "{}", text(&second.stderr));
    // The client waits 5 s for a server it started to bind, then builds in
    // a child; on a loaded host the server binds later. It lists itself
    // within seconds: up to 30 s.
    let began = std::time::Instant::now();
    let mut after = servers(&directory, &home, "on");
    while after.contains("none running") && began.elapsed() < std::time::Duration::from_secs(30) {
        std::thread::sleep(std::time::Duration::from_millis(100));
        after = servers(&directory, &home, "on");
    }
    assert!(
        !after.contains("none running"),
        "no server within 30 s of the build after the kill: {after}\nthe build's stderr:\n{}\n{}",
        text(&second.stderr),
        server_logs(&home)
    );
    assert!(
        !run.join(format!("{name}.busy")).exists() || !after.contains(&pid_of(&listed)),
        "the stale mark stayed in the way"
    );
}

#[test]
fn a_signal_to_the_client_stops_the_served_build() {
    let (directory, home, _guard) = setup("signal", true);
    // The server holds each build 5 s once busy (`LSC_SERVER_TEST_HOLD_MS`),
    // so the signal lands mid-build on a fast host too: on a PR build host
    // the build finished first and the client exited 0. The same variable in
    // both calls, so both name one server.
    let hold = [("LSC_SERVER_TEST_HOLD_MS", "5000")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let name = servers(&directory, &home, "on").split_whitespace().next().unwrap().to_string();
    let busy = short_run(&home).join(format!("lsc/{name}.busy"));
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    // The second build, started and interrupted once the server is busy
    // with it.
    let mut child = Command::new(lsc_named(&home))
        .current_dir(&directory)
        .args(["build", "main.lsc", "-o", "out"])
        .env("LSC_SERVER", "on")
        .env("LSC_SERVER_MEMORY", "64G")
        .env("XDG_RUNTIME_DIR", short_run(&home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_LINK_PATCH", "verify")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_SERVER_TEST_HOLD_MS", "5000")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        // As `lsc_with` removes it: the server's name holds the whole
        // environment, so a `CI` the first build lacked names another
        // server (it failed so on our CI at b2812a9c).
        .env_remove("CI")
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    while !busy.exists() && began.elapsed() < std::time::Duration::from_secs(60) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(busy.exists(), "the server never started the build");
    // SIGTERM: a job's environment may start lsc with SIGINT ignored,
    // which then gives no event; SIGTERM takes the same path (Ctrl-C's).
    let sent = Command::new("kill").args(["-TERM", &child.id().to_string()]).checked_status();
    assert!(sent.success());
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(143), "the client did not exit as SIGTERM says: {status:?}");
    // The client kills the server on its signal, then the kernel drops the server's lock as it
    // exits: up to 30 s for that on a loaded host, as the stop tests wait, where a fixed 300 ms
    // could catch it still exiting.
    assert!(
        gone_within(&directory, &home, 30),
        "the server outlived the signal by 30 s: {}",
        servers(&directory, &home, "on")
    );
    // The next build is served by a new server.
    let third = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(third.status.success(), "{}", text(&third.stderr));
    assert!(!servers(&directory, &home, "on").contains("none running"), "no server after the signal");
}

#[test]
fn a_request_with_other_words_has_no_prior() {
    let (directory, home, _guard) = setup("words", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    // Other words: `--dev`. The kept build is another flag set's, so this
    // one links in full, with no patch.
    wait_idle(&home);
    let other = lsc(&directory, &home, "on", &["build", "--dev", "main.lsc", "-o", "out"]);
    let err = text(&other.stderr);
    assert!(other.status.success(), "{err}");
    // No prior at all: `linkPatch` is never asked, so no `link patch:`
    // line, patched or linked in full.
    assert!(!err.lines().any(|l| l.starts_with("lsc build: link patch:")), "a prior across flag sets: {err}");
    // The same words again, after an edit, patch from that build.
    std::fs::write(directory.join("util/util.lsc"), util("hello a third time")).unwrap();
    wait_idle(&home);
    let again = lsc(&directory, &home, "on", &["build", "--dev", "main.lsc", "-o", "out"]);
    let err = text(&again.stderr);
    assert!(again.status.success(), "{err}");
    assert!(
        err.lines().any(|l| l == "lsc build: link patch: patched"),
        "the same words did not patch: {err}"
    );
}

/// Whether `child` ends within `seconds`.
fn ends_within(child: &mut std::process::Child, seconds: u64) -> bool {
    let began = std::time::Instant::now();
    while began.elapsed() < std::time::Duration::from_secs(seconds) {
        if let Ok(Some(_)) = child.try_wait() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

/// A server that has served no build yet ends on SIGTERM at once, and
/// `lsc server status` shows none: a unit's or a scope's stop sends SIGTERM to every
/// process in it, and before this fix such a server took the signal as an
/// event nobody read and outlived its systemd unit until the stop timeout,
/// which failed the step (a p2ci step, Nov 26).
#[test]
fn a_server_that_has_served_nothing_ends_on_sigterm() {
    let (directory, home, _guard) = setup("sigterm-idle", true);
    let run = short_run(&home);
    let name = "0123456789abcdef";
    let mut server = Command::new(lsc_named(&home))
        .current_dir(&directory)
        .args(["server", "run", name])
        .env("LSC_SERVER", "on")
        .env("LSC_SERVER_MEMORY", "64G")
        .env("XDG_RUNTIME_DIR", &run)
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("CI")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let socket = run.join(format!("lsc/{name}.sock"));
    let began = std::time::Instant::now();
    while !socket.exists() && began.elapsed() < std::time::Duration::from_secs(30) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(socket.exists(), "the server never bound its socket\n{}", server_logs(&home));
    let sent = Command::new("kill").args(["-TERM", &server.id().to_string()]).checked_status();
    assert!(sent.success());
    let ended = ends_within(&mut server, 3);
    if !ended {
        let _ = server.kill();
        let _ = server.wait();
    }
    assert!(ended, "the server outlived SIGTERM by 3 s\n{}", server_logs(&home));
    // No cleanup runs on the signal (lsc's `main` holds `signals`): the
    // socket and state stay, and status goes by the lock, which the kernel
    // dropped with the process.
    assert!(servers(&directory, &home, "on").contains("none running"));
}

/// SIGTERM to a server mid-build ends it within a few seconds, its client
/// still ends, and the next build is served by a new server despite the
/// socket and busy mark the signalled one left.
#[test]
fn a_sigterm_mid_build_ends_the_server() {
    let (directory, home, _guard) = setup("sigterm-busy", true);
    // The server holds each build 5 s once busy, so the signal lands
    // mid-build (`LSC_SERVER_TEST_HOLD_MS`); the same variable in both
    // calls, so both name one server.
    let hold = [("LSC_SERVER_TEST_HOLD_MS", "5000")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    let name = listed.split_whitespace().next().unwrap().to_string();
    let pid = pid_of(&listed);
    let run = short_run(&home).join("lsc");
    let busy = run.join(format!("{name}.busy"));
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let mut client = Command::new(lsc_named(&home))
        .current_dir(&directory)
        .args(["build", "main.lsc", "-o", "out"])
        .env("LSC_SERVER", "on")
        .env("LSC_SERVER_MEMORY", "64G")
        .env("XDG_RUNTIME_DIR", short_run(&home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_BUILD_CACHE_LOG", "1")
        .env("LSC_LINK_PATCH", "verify")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_SERVER_TEST_HOLD_MS", "5000")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("CI")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    while !busy.exists() && began.elapsed() < std::time::Duration::from_secs(60) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(busy.exists(), "the server never started the build");
    let sent = Command::new("kill").args(["-TERM", &pid]).checked_status();
    assert!(sent.success());
    assert!(gone_within(&directory, &home, 5), "the server outlived SIGTERM mid-build by 5 s");
    let ended = ends_within(&mut client, 60);
    if !ended {
        let _ = client.kill();
    }
    let _ = client.wait();
    assert!(ended, "the client did not end after its server was stopped");
    // The same environment names the same server: the next build starts a
    // new one, which removes the stale socket before it binds, and is
    // served though the busy mark stayed.
    assert!(run.join(format!("{name}.sock")).exists(), "expected the signalled server's socket to stay");
    let third = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    assert!(third.status.success(), "{}", text(&third.stderr));
    let after = servers(&directory, &home, "on");
    assert!(!after.contains("none running"), "no server after the signal: {after}");
    assert_ne!(pid_of(&after), pid, "the old server is still listed: {after}");
}

/// The parent pid and command name of `pid`, from /proc/<pid>/stat.
#[cfg(target_os = "linux")]
fn parent_and_comm(pid: &str) -> Option<(String, String)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // `pid (comm) state ppid ...`: comm may hold spaces, so split after its `)`.
    let close = stat.rfind(')')?;
    let comm = stat[stat.find('(')? + 1..close].to_string();
    let ppid = stat[close + 1..].split_whitespace().nth(1)?.to_string();
    Some((ppid, comm))
}

/// A `sleep` process below `top` (its child, or a child's child, and so
/// on), with its direct parent: (sleep, parent).
#[cfg(target_os = "linux")]
fn sleep_below(top: &str) -> Option<(String, String)> {
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let pid = entry.file_name().to_string_lossy().to_string();
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some((parent, comm)) = parent_and_comm(&pid) else { continue };
        if comm != "sleep" {
            continue;
        }
        let mut at = parent.clone();
        for _ in 0..16 {
            if at == top {
                return Some((pid, parent));
            }
            match parent_and_comm(&at) {
                Some((up, _)) if up != "0" && up != at => at = up,
                _ => break,
            }
        }
    }
    None
}

/// A plain `lsc build` (no server) of `source` in a folder of its own
/// under `directory`, with `env` set, where `LSC_CHILD_TEST_HOLD` makes
/// one child `/bin/sleep 120`: SIGKILLs that sleep's direct parent and
/// asserts the sleep ends within 5 s, as its tie says.
#[cfg(target_os = "linux")]
fn held_child_ends_with_its_parent(name: &str, source: &str, env: &[(&str, &str)]) {
    let (directory, home, _guard) = setup(name, true);
    let folder = directory.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.lsc"), source).unwrap();
    let said = home.join(format!("{name}.stderr"));
    let mut client = Command::new(lsc_named(&home))
        .current_dir(&folder)
        .args(["build", "main.lsc", "-o", "out"])
        .env("LSC_SERVER", "off")
        .env("XDG_RUNTIME_DIR", short_run(&home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX_LOG", "off")
        // Our runners turn the fix off by construction (the PR
        // runner's `USER=pr-run`, the Mac runner's `MAC_CI_SANDBOX`, the
        // host picker's `PICK_HOST`: fix_on_build.lsc, `fixOnOurRunnerOf`), a CI's
        // variables do too, and .cargo/config.toml turns the dry fix off
        // (`LSC_FIX_VERIFY`), any of which would start no child to hold:
        // they go, as tests/fix_on_build.rs's `CI_VARIABLES` do, and each
        // test sets what it needs itself, below.
        .env_remove("USER")
        .env_remove("MAC_CI_SANDBOX")
        .env_remove("PICK_HOST")
        .env_remove("LSC_RESERVED_HOST")
        .env_remove("LSC_STRICT_RUNNER")
        .env_remove("JENKINS_URL")
        .env_remove("TF_BUILD")
        .env_remove("TEAMCITY_VERSION")
        .env_remove("LSC_FIX")
        .env_remove("LSC_FIX_VERIFY")
        .env_remove("LSC_QUOTE_NEXT")
        .envs(env.iter().copied())
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("CI")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::fs::File::create(&said).unwrap())
        .spawn()
        .unwrap();
    let top = client.id().to_string();
    let began = std::time::Instant::now();
    let mut found = sleep_below(&top);
    while found.is_none() && began.elapsed() < std::time::Duration::from_secs(90) {
        if client.try_wait().ok().flatten().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        found = sleep_below(&top);
    }
    let Some((sleep, parent)) = found else {
        let _ = client.kill();
        let _ = client.wait();
        let err = std::fs::read_to_string(&said).unwrap_or_default();
        panic!("no held child under the build within 90 s ({env:?}); the build said:\n{err}");
    };
    let killed = Command::new("kill").args(["-KILL", &parent]).checked_status();
    assert!(killed.success());
    let began = std::time::Instant::now();
    while !ended(&sleep) && began.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = !ended(&sleep);
    if left {
        let _ = Command::new("kill").args(["-KILL", &sleep]).status();
    }
    let _ = client.kill();
    let _ = client.wait();
    assert!(!left, "the held child ({env:?}) outlived its SIGKILLed parent by 5 s");
}

/// A program with a plain `'...'`, the error quoteNext checks the next
/// one behind, and that `lsc fix` repairs (so its dry run runs too).
#[cfg(target_os = "linux")]
const PLAIN_QUOTE: &str = "fn main[log]():\n  log('hi')\n";

/// A program whose one error `lsc fix` repairs: `log` not listed.
#[cfg(target_os = "linux")]
const UNLISTED_LOG: &str = "fn main():\n  log(\"hi\")\n";

#[cfg(target_os = "linux")]
#[test]
fn the_front_doors_child_ends_with_its_lsc() {
    held_child_ends_with_its_parent("tied-front", UNLISTED_LOG, &[("LSC_CHILD_TEST_HOLD", "front")]);
}

#[cfg(target_os = "linux")]
#[test]
fn the_fix_child_ends_with_its_build() {
    held_child_ends_with_its_parent("tied-fix", UNLISTED_LOG, &[("LSC_CHILD_TEST_HOLD", "fix")]);
}

#[cfg(target_os = "linux")]
#[test]
fn the_dry_fix_child_ends_with_its_build() {
    // With the fix off, a failed build checks the error's promise with a
    // dry `lsc fix` (fix_on_build.lsc, `fixFlushChecked`).
    held_child_ends_with_its_parent(
        "tied-dry",
        UNLISTED_LOG,
        &[("LSC_CHILD_TEST_HOLD", "dry"), ("LSC_FIX", "off")],
    );
}

/// A dry fix that runs past `LSC_BUILD_FIX_HINT_MS` is stopped, and the
/// build prints its error with the promise unchecked and a line that names
/// the dry run, instead of waiting for it (a large program's dry fix once ran for
/// minutes with every error held unprinted).
#[cfg(target_os = "linux")]
#[test]
fn a_dry_fix_past_its_limit_is_stopped_and_the_errors_print() {
    let name = "dry-limit";
    let (directory, home, _guard) = setup(name, true);
    let folder = directory.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.lsc"), UNLISTED_LOG).unwrap();
    // The compiler is built (or found) first, so `took` is the build's alone.
    let compiler = lsc_named(&home);
    let began = std::time::Instant::now();
    let out = Command::new(&compiler)
        .current_dir(&folder)
        .args(["build", "main.lsc", "-o", "out"])
        .env("LSC_SERVER", "off")
        .env("XDG_RUNTIME_DIR", short_run(&home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env("LSC_FIX_LOG", "off")
        // As `held_child_ends_with_its_parent`: nothing here turns the dry
        // fix off but the test's own variables.
        .env_remove("USER")
        .env_remove("MAC_CI_SANDBOX")
        .env_remove("PICK_HOST")
        .env_remove("LSC_RESERVED_HOST")
        .env_remove("LSC_STRICT_RUNNER")
        .env_remove("JENKINS_URL")
        .env_remove("TF_BUILD")
        .env_remove("TEAMCITY_VERSION")
        .env_remove("LSC_FIX_VERIFY")
        .env_remove("LSC_QUOTE_NEXT")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("CI")
        .env("LSC_FIX", "off")
        .env("LSC_CHILD_TEST_HOLD", "dry")
        .env("LSC_BUILD_FIX_HINT_MS", "1500")
        .stdin(std::process::Stdio::null())
        .checked_output();
    let took = began.elapsed();
    let err = text(&out.stderr);
    assert!(!out.status.success(), "a build with an error passed: {err}");
    // The held child sleeps 120 s: a build that waited for it would take that.
    assert!(took < std::time::Duration::from_secs(60), "the build waited {took:?} for its dry fix: {err}");
    assert!(err.contains(": error: "), "no error printed: {err}");
    assert!(
        err.contains("lsc build: the `lsc fix` promise above is unchecked: its dry run, `lsc fix --errors-only --check ")
            && err.contains("main.lsc`, ran past 1500 ms and was stopped"),
        "no line that says the promise is unchecked: {err}"
    );
}

/// A failing `lsc build` of `UNLISTED_LOG` with the fix on, its `lsc fix`
/// child held as `hold` names it, and `LSC_BUILD_FIX_MS=1500`: its
/// status, standard error, how long it took and the source after it.
#[cfg(target_os = "linux")]
fn fix_child_limited(name: &str, hold: &str) -> (bool, String, std::time::Duration, String, String) {
    let (directory, home, _guard) = setup(name, true);
    let folder = directory.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.lsc"), UNLISTED_LOG).unwrap();
    let diagnostics = directory.join(format!("{name}-diagnostics"));
    std::fs::create_dir_all(&diagnostics).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&diagnostics, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    // The compiler is built (or found) first, so `took` is the build's alone.
    let compiler = lsc_named(&home);
    let began = std::time::Instant::now();
    let out = Command::new(&compiler)
        .current_dir(&folder)
        .args(["build", "main.lsc", "-o", "out"])
        .env("LSC_SERVER", "off")
        .env("XDG_RUNTIME_DIR", short_run(&home))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", diagnostics.join("diagnostics.jsonl"))
        .env("LSC_FIX_LOG", "off")
        .env_remove("USER")
        .env_remove("MAC_CI_SANDBOX")
        .env_remove("PICK_HOST")
        .env_remove("LSC_RESERVED_HOST")
        .env_remove("LSC_STRICT_RUNNER")
        .env_remove("JENKINS_URL")
        .env_remove("TF_BUILD")
        .env_remove("TEAMCITY_VERSION")
        .env_remove("LSC_FIX_VERIFY")
        .env_remove("LSC_QUOTE_NEXT")
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("CI")
        .env("LSC_FIX", "on")
        .env("LSC_CHILD_TEST_HOLD", hold)
        .env("LSC_BUILD_FIX_MS", "1500")
        .stdin(std::process::Stdio::null())
        .checked_output();
    let source = std::fs::read_to_string(folder.join("main.lsc")).unwrap();
    let outcomes = std::fs::read_to_string(diagnostics.join("fix-outcomes.jsonl")).unwrap_or_default();
    (out.status.success(), text(&out.stderr), began.elapsed(), source, outcomes)
}

/// A build's `lsc fix` child still planning at the limit is stopped and
/// writes nothing; the build prints its error and says so.
#[cfg(target_os = "linux")]
#[test]
fn a_fix_child_past_its_limit_before_writing_is_stopped_and_writes_nothing() {
    let (passed, err, took, source, outcomes) = fix_child_limited("fix-limit", "fix");
    assert!(!passed, "a build with an error passed: {err}");
    assert!(took < std::time::Duration::from_secs(60), "the build waited {took:?} for its fix: {err}");
    assert!(err.contains(": error: "), "no error printed: {err}");
    assert!(
        err.contains(
            "lsc fix ran past 1500 ms and wrote nothing; run `lsc fix --errors-only --root-only --prod-prints main.lsc` yourself"
        ),
        "no stop line naming the build's own command: {err}"
    );
    assert_eq!(source, UNLISTED_LOG, "the stopped fix changed the source");
    assert!(!err.contains("waiting for it ("), "a fix that waited for no lock says it did: {err}");
    // Its fix-outcomes row says the limit stopped it.
    assert!(
        outcomes.contains("\"fix_outcome\":\"not_run\"") && outcomes.contains("\"fix_limit\":\"hit\""),
        "no row that says the limit stopped the fix: {outcomes:?}"
    );
}

/// A build's `lsc fix` child that began writing before the limit is never
/// stopped: the build waits for it (its held stand-in takes 3 s).
#[cfg(target_os = "linux")]
#[test]
fn a_fix_child_that_began_writing_is_not_stopped_at_its_limit() {
    let (_, err, took, _, outcomes) = fix_child_limited("fix-writing", "fix-writing");
    assert!(
        took >= std::time::Duration::from_secs(3),
        "the build did not wait for a writing fix ({took:?}): {err}"
    );
    assert!(!err.contains("wrote nothing"), "a writing fix was stopped: {err}");
    assert!(!outcomes.contains("fix_limit"), "a fix that wrote says the limit stopped it: {outcomes:?}");
}

/// A program for `lsc_fix_writes_only_where_it_wins_the_write_gate`: its
/// name, its files, the command, and a line that shows its path.
#[cfg(target_os = "linux")]
type GateProgram =
    (&'static str, &'static [(&'static str, &'static str)], &'static [&'static str], &'static str);

/// `lsc fix` under `LSC_FIX_WRITE_GATE`, on each of the six write paths
/// through its four gated writers (`fxWriteGateLost`), plus a declared local
/// dependency folder: a lone file (fix.lsc's own write), a program with an import
/// (fix_sources.lsc, `fxWriteFiles`), a lone file's partial write before an
/// error no rule repairs (fix.lsc), the same for a lone file that links
/// once read (fix_sources.lsc), a partial old-syntax rewrite (fix.lsc,
/// `fxLegacySyntax`), and old syntax rewritten past a stand-aside
/// (`fxPastStop`). With the build's "stopped" gate there it
/// writes nothing; with none it makes the gate, "writing", and writes its
/// edits; with its own "writing" gate there (made by its own earlier
/// write) it writes them too; with an empty gate, one in doubt, nothing.
#[cfg(target_os = "linux")]
#[test]
fn lsc_fix_writes_only_where_it_wins_the_write_gate() {
    let (directory, home, _guard) = setup("fix-gate", true);
    let compiler = lsc_named(&home);
    // Each program, its files, the command, and a line its run prints
    // where it may write, which shows it took that path ("" for none).
    let programs: [GateProgram; 7] = [
        ("lone", &[("main.lsc", UNLISTED_LOG)], &["fix", "--errors-only", "main.lsc"], ""),
        (
            "program",
            &[
                ("main.lsc", "import words\n\nfn main():\n  log(words.word())\n"),
                ("words/words.lsc", "pub fn word() -> str: \"hi\"\n"),
            ],
            &["fix", "--errors-only", "main.lsc"],
            "",
        ),
        // fix.lsc's partial write of a lone file before an error no rule
        // repairs (tests/fix_on_build.rs, "mut-param-lone").
        (
            "partial",
            &[(
                "main.lsc",
                "fn main[log]():\n  mut i = 0\n  now i = i + 1\n  log(step(\"a\"))\n\nfn step(mut state: str) -> str:\n  state\n",
            )],
            &["fix", "main.lsc"],
            "main.lsc:6:13: error: a `mut` parameter must be a struct",
        ),
        // fix_sources.lsc's partial write of a lone file that links once
        // read (`fxRelinks`; tests/fix_on_build.rs, "mut-param-linked").
        (
            "partial-linked",
            &[(
                "main.lsc",
                "fn main[log, fs]():\n  mut i = 0\n  now i = i + 1\n  _ <= fs.exists(\"x\")\n  log(step(\"a\"))\n\nfn step(mut state: str) -> str:\n  state\n",
            )],
            &["fix", "main.lsc"],
            "main.lsc:7:13: error: a `mut` parameter must be a struct",
        ),
        // fix.lsc's partial write where a lone file's old-syntax rewrite
        // (`'abc'`) stops at old syntax it cannot rewrite (`fxLegacySyntax`).
        (
            "legacy-partial",
            &[("main.lsc", "fn main[log]():\n  log('abc')\n  f = (x) => { x }\n")],
            &["fix", "main.lsc"],
            ": error: ",
        ),
        // A declared local dependency folder (`--dep`): its writer
        // takes the folder's lock, then the gate.
        (
            "dependency",
            &[
                (
                    "app/main.lsc",
                    "import ext\n\nfn main() -> int in 0..255:\n  if ext.value() == 2: return 0\n  1\n",
                ),
                ("shared/value.lsc", "pub fn value() -> int:\n  x = 1\n  x = 2\n  x\n"),
            ],
            &["fix", "--dep", "ext=shared", "app/main.lsc"],
            "",
        ),
        // `fxPastStop`: old syntax rewritten past a stand-aside.
        (
            "past-stop",
            &[("main.lsc", "import lsc/json\n\nfn main[log]():\n  log('abc')\n  log(json.foo(1))\n")],
            &["fix", "main.lsc"],
            // The stand-aside reads `lsc does not support a name ...` or
            // `stands aside: a name ...` by release; this part is in both.
            "a name of your own that takes a built-in name",
        ),
    ];
    for (program, sources, args, shows) in programs {
        for (case, gate_text) in
            [("lost", Some("stopped\n")), ("won", None), ("own", Some("writing\n")), ("doubt", Some(""))]
        {
            let folder = directory.join(format!("{program}-{case}"));
            std::fs::create_dir_all(folder.join(".git")).unwrap();
            for (name, text) in sources {
                let path = folder.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
            }
            let gate = folder.join("gate");
            if let Some(text) = gate_text {
                std::fs::write(&gate, text).unwrap();
            }
            let out = Command::new(&compiler)
                .current_dir(&folder)
                .args(args.iter())
                .env("LSC_SERVER", "off")
                .env("XDG_RUNTIME_DIR", short_run(&home))
                .env("XDG_CACHE_HOME", home.join("cache"))
                .env("LSC_DIAGNOSTICS_LOG", "off")
                .env("LSC_FIX_LOG", "off")
                .env("LSC_FIX_WRITE_GATE", &gate)
                .stdin(std::process::Stdio::null())
                .checked_output();
            let err = format!("{}{}", text(&out.stdout), text(&out.stderr));
            let changed: Vec<&str> = sources
                .iter()
                .filter(|(name, given)| std::fs::read_to_string(folder.join(name)).unwrap() != *given)
                .map(|(name, _)| *name)
                .collect();
            let held = std::fs::read_to_string(&gate).unwrap_or_default();
            match case {
                "lost" | "doubt" => {
                    assert!(
                        changed.is_empty(),
                        "{program}, {case}: a fix that lost the gate wrote {changed:?}: {err}"
                    );
                    assert_eq!(held, gate_text.unwrap(), "{program}, {case}: the gate changed");
                }
                _ => {
                    assert!(
                        !changed.is_empty(),
                        "{program}, {case}: a fix that may write wrote nothing: {err}"
                    );
                    assert!(err.contains(shows), "{program}, {case}: not the path this case is for: {err}");
                    assert_eq!(held, "writing\n", "{program}, {case}: the child's gate: {err}");
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_quote_check_child_ends_with_its_build() {
    held_child_ends_with_its_parent(
        "tied-quote",
        PLAIN_QUOTE,
        &[("LSC_CHILD_TEST_HOLD", "quote"), ("LSC_FIX", "off")],
    );
}

/// The `--dev` check child of a failure whose only error is `print`'s
/// refusal (print_next.lsc) ends with its build, as the quote's does.
#[cfg(target_os = "linux")]
#[test]
fn the_print_next_check_child_ends_with_its_build() {
    held_child_ends_with_its_parent(
        "tied-print",
        "fn main():\n  print(\"hi\")\n",
        &[("LSC_CHILD_TEST_HOLD", "print"), ("LSC_FIX", "off")],
    );
}

/// A shadow that runs past its limit is killed and reaped, and shadow.log
/// says it did not finish: in the server's process (the default), where the
/// shadow is the server's child.
#[cfg(target_os = "linux")]
#[test]
fn a_shadow_past_its_limit_is_killed_and_reaped() {
    shadow_past_its_limit("shadow-limit", "off");
}

/// As `a_shadow_past_its_limit_is_killed_and_reaped`, with
/// `LSC_SERVER_FORK=on`: the second build and its shadow run in a forked
/// child, so the shadow is the server's grandchild, which the child kills
/// and reaps.
#[cfg(target_os = "linux")]
#[test]
fn a_forked_builds_shadow_past_its_limit_is_killed_and_reaped() {
    shadow_past_its_limit("shadow-limit-fork", "on");
}

#[cfg(target_os = "linux")]
fn shadow_past_its_limit(name: &str, fork: &str) {
    let (directory, home, _guard) = setup(name, true);
    let extra = [
        ("LSC_SERVER_SHADOW_EVERY", "2"),
        ("LSC_CHILD_TEST_HOLD", "shadow"),
        ("LSC_SERVER_SHADOW_TEST_MS", "1500"),
        ("LSC_SERVER_FORK", fork),
    ];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {listed}");
    let pid = pid_of(&listed);
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let watcher = std::thread::spawn(move || {
        let began = std::time::Instant::now();
        while began.elapsed() < std::time::Duration::from_secs(60) {
            // Below the server: its child, or under `LSC_SERVER_FORK=on` its
            // forked child's.
            if let Some((found, _)) = sleep_below(&pid) {
                return Some(found);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    });
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    // The sampled shadow runs after the reply, so the build itself passed.
    assert!(second.status.success(), "{}", text(&second.stderr));
    let shadow = watcher.join().unwrap().expect("no shadow seen under the server");
    // Its 1.5 s limit, then the kill and the reap, then the log line: up to 30 s.
    let at = short_run(&home).join("lsc/shadow.log");
    let began = std::time::Instant::now();
    let mut log = std::fs::read_to_string(&at).unwrap_or_default();
    while !log.contains("the shadow did not finish") && began.elapsed() < std::time::Duration::from_secs(30) {
        std::thread::sleep(std::time::Duration::from_millis(50));
        log = std::fs::read_to_string(&at).unwrap_or_default();
    }
    assert!(log.contains("the shadow did not finish"), "shadow.log: {log}\n{}", server_logs(&home));
    assert!(ended(&shadow), "the shadow past its limit still runs");
    // A forked child is logged once the server has reaped it: wait for that.
    wait_idle(&home);
    let forked = server_logs(&home).matches("served a build in child").count();
    assert_eq!(forked, usize::from(fork == "on"), "forked builds under LSC_SERVER_FORK={fork}");
}

/// Whether process `pid` has ended: gone from /proc, or a zombie.
#[cfg(target_os = "linux")]
fn ended(pid: &str) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat.rfind(')').and_then(|i| stat[i + 1..].split_whitespace().next()) == Some("Z"),
    }
}

/// A server SIGKILLed while its shadow runs leaves no shadow behind: the
/// kernel ends the tied child with it. In the server's process (the
/// default), the shadow is the server's child.
/// Before, a signal sent to the server alone, not to its unit or group,
/// left its build's children running.
#[cfg(target_os = "linux")]
#[test]
fn a_server_killed_mid_shadow_leaves_no_child_running() {
    server_killed_mid_shadow("tied-shadow", "off");
}

/// As `a_server_killed_mid_shadow_leaves_no_child_running`, with
/// `LSC_SERVER_FORK=on`: the shadow is the server's grandchild, so the
/// kernel ends the forked child with the server, and the shadow with the
/// child.
#[cfg(target_os = "linux")]
#[test]
fn a_server_killed_mid_forked_shadow_leaves_no_child_running() {
    server_killed_mid_shadow("tied-shadow-fork", "on");
}

#[cfg(target_os = "linux")]
fn server_killed_mid_shadow(name: &str, fork: &str) {
    let (directory, home, _guard) = setup(name, true);
    // A rate of 2: the first build starts the server unshadowed, the second
    // is shadowed, and the hold makes its shadow `/bin/sleep 120`. The same
    // variables in both calls, so both name one server.
    let extra =
        [("LSC_SERVER_SHADOW_EVERY", "2"), ("LSC_CHILD_TEST_HOLD", "shadow"), ("LSC_SERVER_FORK", fork)];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {listed}");
    let pid = pid_of(&listed);
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let mut client = lsc_spawn(&directory, &home, &["build", "main.lsc", "-o", "out"], &extra);
    // The build itself comes first, then the shadow: up to 60 s. It is found
    // below the server: its child, or its forked child's.
    let began = std::time::Instant::now();
    let mut shadow = sleep_below(&pid);
    while shadow.is_none() && began.elapsed() < std::time::Duration::from_secs(60) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        shadow = sleep_below(&pid);
    }
    let Some((shadow, parent)) = shadow else {
        let _ = client.child.kill();
        let _ = client.child.wait();
        panic!("the server started no shadow within 60 s\n{}", server_logs(&home));
    };
    // Forked, the shadow's parent is the forked child, not the server.
    let grandchild = fork == "on" && parent != pid;
    let killed = Command::new("kill").args(["-KILL", &pid]).checked_status();
    assert!(killed.success());
    // The kernel sends the tied child SIGKILL as the server exits: up to 5 s.
    let began = std::time::Instant::now();
    while !ended(&shadow) && began.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = !ended(&shadow);
    if left {
        let _ = Command::new("kill").args(["-KILL", &shadow]).status();
    }
    let done = ends_within(&mut client.child, 60);
    if !done {
        let _ = client.child.kill();
    }
    let _ = client.child.wait();
    assert!(!left, "the shadow outlived its SIGKILLed server by 5 s");
    assert!(done, "the client did not end after its server was killed");
    assert!(fork != "on" || grandchild, "the forked build's shadow was the server's own child");
}

/// A served warm edit that patches the link preserves `link_keys` and
/// `link_after` for untouched modules (link_patch.lsc, `patchKeptLinkKeys`),
/// unlocking `lower_key_memo`, `check_digest_reuse`, and `rest_reuse` across
/// patched links and chained patches, while edited modules are invalidated and
/// the resulting executable matches a clean `LSC_BUILD_CACHE=off` build
/// byte-for-byte.
#[test]
fn patched_link_preserves_link_keys_for_untouched_modules() {
    let (directory, home, _guard) = setup("patch-link-keys", true);
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::create_dir_all(directory.join("b")).unwrap();
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), "pub fn joinAll(...xs: List<str>) -> str:\n  xs.join(\",\")\n")
        .unwrap();
    std::fs::write(directory.join("c/c.lsc"), "pub fn val() -> str:\n  \"v1\"\n").unwrap();
    std::fs::write(
        directory.join("b/b.lsc"),
        "import a\nimport c\n\npub fn render() -> str:\n  a.joinAll(\"x\", \"y\") + \":\" + c.val()\n",
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"), "import b\n\nfn main[log]():\n  log(b.render())\n").unwrap();

    // In one process (`LSC_SERVER_FORK=off`), so each build chains on the
    // last one's link and keys: a forked child's go with it.
    let verify_env = [
        ("LSC_SERVER_FORK", "off"),
        ("LSC_CHECK_RELOCATE", "on"),
        ("LSC_LINK_PATCH", "verify"),
        ("LSC_LOWER_KEY_MEMO", "verify"),
        ("LSC_CHECK_DIGEST_REUSE", "verify"),
        ("LSC_REST_REUSE", "verify"),
    ];

    // 1. Cold full link populates caches, key memo pack, check digest pack, and rest pack.
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &verify_env);
    let err1 = text(&first.stderr);
    assert!(first.status.success(), "cold build failed:\n{err1}");
    let run1 = Command::new(directory.join("out")).checked_output();
    assert!(run1.status.success());
    assert_eq!(text(&run1.stdout).trim(), "x,y:v1");

    // 2. First warm edit to c/c.lsc body: link patches, preserves link keys for untouched
    // modules, check_resident splices and populates module_keys, so 3 untouched runs are keyed
    // and written to the key-memo pack.
    std::fs::write(directory.join("c/c.lsc"), "pub fn val() -> str:\n  \"v2\"\n").unwrap();
    wait_idle(&home);
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &verify_env);
    let err2 = text(&second.stderr);
    assert!(second.status.success(), "patched build 2 failed:\n{err2}");
    assert!(
        err2.lines().any(|l| l == "lsc build: link patch: patched"),
        "expected patched link on build 2:\n{err2}"
    );
    assert!(
        err2.lines().any(|l| l.starts_with("lsc build: rest reuse: kept 3 of 4 modules")),
        "expected rest reuse of 3 untouched modules on build 2:\n{err2}"
    );
    assert!(
        err2.lines().any(|l| l.starts_with(
            "lsc build: check digest reuse: verify, 3 of 4 groups reused, 3 compared, 0 differ"
        )),
        "expected check digest reuse of 3 untouched groups on build 2:\n{err2}"
    );
    assert!(
        !err2.contains("the link kept no module keys this build"),
        "patched link unexpectedly dropped all module keys:\n{err2}"
    );
    assert!(
        err2.contains("(3 runs keyed,"),
        "expected 3 untouched runs keyed on first warm patched build:\n{err2}"
    );
    assert!(
        err2.lines().any(|l| l.starts_with("lsc build: check resident: spliced,")),
        "expected resident check splice on build 2:\n{err2}"
    );
    assert!(
        err2.lines().any(|l| l.starts_with("lsc build: check cache: 0 hits, 0 misses,")),
        "spliced build should keep 0 check cache hits:\n{err2}"
    );
    let run2 = Command::new(directory.join("out")).checked_output();
    assert!(run2.status.success());
    assert_eq!(text(&run2.stdout).trim(), "x,y:v2");

    // Verify byte-for-byte parity against a fresh uncached build.
    let fresh2 = lsc_with(
        &directory,
        &home,
        "off",
        &["build", "main.lsc", "-o", "out_fresh"],
        &[("LSC_BUILD_CACHE", "off")],
    );
    assert!(fresh2.status.success(), "fresh build 2 failed:\n{}", text(&fresh2.stderr));
    assert_eq!(
        std::fs::read(directory.join("out")).unwrap(),
        std::fs::read(directory.join("out_fresh")).unwrap(),
        "patched served binary differed from fresh uncached build"
    );

    // 3. Second warm edit to c/c.lsc body: all 3 untouched runs hit the key memo pack!
    std::fs::write(directory.join("c/c.lsc"), "pub fn val() -> str:\n  \"v2b\"\n").unwrap();
    wait_idle(&home);
    let second_b = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &verify_env);
    let err2b = text(&second_b.stderr);
    assert!(second_b.status.success(), "patched build 2b failed:\n{err2b}");
    assert!(
        err2b.lines().any(|l| l == "lsc build: link patch: patched"),
        "expected patched link on build 2b:\n{err2b}"
    );
    assert!(
        err2b.contains("key memo verify: 3 hits, 1 misses (3 runs keyed, 3 in the pack,"),
        "expected 3 untouched runs to hit key memo and 1 edited run unkeyed:\n{err2b}"
    );
    let run2b = Command::new(directory.join("out")).checked_output();
    assert!(run2b.status.success());
    assert_eq!(text(&run2b.stdout).trim(), "x,y:v2b");

    // 4. Chained patch editing b/b.lsc body: a and main still hit key memo; c stays unkeyed.
    std::fs::write(
        directory.join("b/b.lsc"),
        "import a\nimport c\n\npub fn render() -> str:\n  a.joinAll(\"z\", \"y\") + \":\" + c.val()\n",
    )
    .unwrap();
    wait_idle(&home);
    let third = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &verify_env);
    let err3 = text(&third.stderr);
    assert!(third.status.success(), "chained patched build 3 failed:\n{err3}");
    assert!(
        err3.lines().any(|l| l == "lsc build: link patch: patched"),
        "expected chained patched link on build 3:\n{err3}"
    );
    assert!(
        err3.contains("key memo verify: 2 hits, 2 misses (2 runs keyed,"),
        "expected 2 untouched runs to hit key memo on chained patch:\n{err3}"
    );
    let run3 = Command::new(directory.join("out")).checked_output();
    assert!(run3.status.success());
    assert_eq!(text(&run3.stdout).trim(), "z,y:v2b");

    // 5. Revert c/c.lsc back to v1 in a chained patch: c stays unkeyed and output updates cleanly.
    std::fs::write(directory.join("c/c.lsc"), "pub fn val() -> str:\n  \"v1\"\n").unwrap();
    wait_idle(&home);
    let fourth = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &verify_env);
    let err4 = text(&fourth.stderr);
    assert!(fourth.status.success(), "reverted patched build 4 failed:\n{err4}");
    assert!(
        err4.lines().any(|l| l == "lsc build: link patch: patched"),
        "expected patched link on build 4:\n{err4}"
    );
    assert!(
        err4.contains("key memo verify: 2 hits, 2 misses (2 runs keyed,"),
        "reverted module must not resurrect its cleared link key:\n{err4}"
    );
    let run4 = Command::new(directory.join("out")).checked_output();
    assert!(run4.status.success());
    assert_eq!(text(&run4.stdout).trim(), "z,y:v1");
    same_as_plain(&directory, &home);

    // 6. Signature change in c/c.lsc + caller update in b/b.lsc: links in full, no stale reuse.
    std::fs::write(directory.join("c/c.lsc"), "pub fn val(tag: str) -> str:\n  tag + \"-v3\"\n").unwrap();
    std::fs::write(
        directory.join("b/b.lsc"),
        "import a\nimport c\n\npub fn render() -> str:\n  a.joinAll(\"z\", \"y\") + \":\" + c.val(\"ok\")\n",
    )
    .unwrap();
    wait_idle(&home);
    let fifth = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &verify_env);
    let err5 = text(&fifth.stderr);
    assert!(fifth.status.success(), "signature-change build 5 failed:\n{err5}");
    assert!(
        !err5.lines().any(|l| l == "lsc build: link patch: patched"),
        "signature change across two modules should not patch:\n{err5}"
    );
    let run5 = Command::new(directory.join("out")).checked_output();
    assert!(run5.status.success());
    assert_eq!(text(&run5.stdout).trim(), "z,y:ok-v3");
    same_as_plain(&directory, &home);
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
}

/// A chained splice after an earlier splice redid a non-last run (`b`, moved
/// to the tables' tail) must preserve that run's slice when cutting the last
/// function's tail (`residentLoopEnd`), verified under `LSC_CHECK_RESIDENT=verify`.
#[test]
fn chained_resident_splice_preserves_earlier_redone_run() {
    let (directory, home, _guard) = setup("resident-chained-tail", true);
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::create_dir_all(directory.join("b")).unwrap();
    std::fs::create_dir_all(directory.join("c")).unwrap();
    std::fs::write(directory.join("a/a.lsc"), "pub fn joinAll(...xs: List<str>) -> str:\n  xs.join(\",\")\n")
        .unwrap();
    std::fs::write(directory.join("c/c.lsc"), "pub fn val() -> str:\n  \"v1\"\n").unwrap();
    std::fs::write(
        directory.join("b/b.lsc"),
        "import a\nimport c\n\npub fn render() -> str:\n  a.joinAll(\"x\", \"y\") + \":\" + c.val()\n",
    )
    .unwrap();
    std::fs::write(directory.join("main.lsc"), "import b\n\nfn main[log]():\n  log(b.render())\n").unwrap();
    // In one process (`LSC_SERVER_FORK=off`), so the third build's splice
    // chains on the second's.
    let extra = [("LSC_CHECK_RESIDENT", "verify"), ("LSC_SERVER_FORK", "off")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    assert!(first.status.success(), "first build failed:\n{}", text(&first.stderr));
    // Edit non-last run `b`: splice redoes `b` at the tail.
    std::fs::write(
        directory.join("b/b.lsc"),
        "import a\nimport c\n\npub fn render() -> str:\n  a.joinAll(\"z\", \"y\") + \":\" + c.val()\n",
    )
    .unwrap();
    wait_idle(&home);
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    let err2 = text(&second.stderr);
    assert!(second.status.success(), "second build failed:\n{err2}");
    assert!(
        err2.lines().any(|l| l.starts_with("lsc build: check resident verify: the splice of 1 runs")),
        "expected verified splice of 1 run:\n{err2}"
    );
    // Edit `c` (the last function): chained splice must keep `b`'s tail slice intact.
    std::fs::write(directory.join("c/c.lsc"), "pub fn val() -> str:\n  \"v2\"\n").unwrap();
    wait_idle(&home);
    let third = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    let err3 = text(&third.stderr);
    assert!(third.status.success(), "chained splice failed:\n{err3}");
    assert!(
        err3.lines().any(|l| l.starts_with("lsc build: check resident verify: the splice of 0 runs")),
        "expected verified chained splice of 0 runs:\n{err3}"
    );
    let ran = Command::new(directory.join("out")).checked_output();
    assert!(ran.status.success());
    assert_eq!(text(&ran.stdout).trim(), "z,y:v2");
    same_as_plain(&directory, &home);
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
}

/// A client arriving while its server holds `.resetting` waits cleanly and is
/// served by the warm server instead of falling back to a cold child build,
/// while `LSC_SERVER_RESET_WAIT_MS=0` refuses to queue in the socket backlog
/// and falls back immediately.
#[test]
fn a_client_waits_on_a_resetting_server_instead_of_falling_back() {
    let (directory, home, _guard) = setup("reset-wait", true);
    let hold = [("LSC_SERVER_TEST_RESET_HOLD_MS", "2500")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    assert!(first.status.success(), "first build failed: {}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let pid = pid_of(&listed);
    let run = short_run(&home).join("lsc");
    let reset_mark = run.join(format!("{name}.resetting"));
    let mark_wait = std::time::Instant::now();
    while !reset_mark.exists() && mark_wait.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(reset_mark.exists(), "server never created resetting mark");
    let err_before = std::fs::metadata(run.join(format!("{name}.err"))).unwrap().len();
    // Prove `serverWaitResetting` actively gates the socket instead of letting
    // clients queue in the Unix socket backlog: with wait=0 while `.resetting`
    // is held for 2.5 s, a probe client falls back to a child immediately.
    let probe_began = std::time::Instant::now();
    let zero_wait = [("LSC_SERVER_TEST_RESET_HOLD_MS", "2500"), ("LSC_SERVER_RESET_WAIT_MS", "0")];
    let probe = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out-probe"], &zero_wait);
    let probe_ms = probe_began.elapsed().as_millis();
    let probe_err = text(&probe.stderr);
    assert!(probe.status.success(), "zero-wait probe failed: {probe_err}");
    assert!(
        probe_err.contains("is not served"),
        "wait=0 probe should fall back instead of queuing in socket backlog: {probe_err}"
    );
    assert!(
        probe_ms < 2000,
        "wait=0 probe waited {probe_ms} ms instead of falling back while .resetting was held"
    );
    // Immediately edit and build with default wait while `.resetting` is still
    // held: this client must wait out the reset and be served by the same PID.
    std::fs::write(directory.join("util/util.lsc"), util("served after reset")).unwrap();
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    let err2 = text(&second.stderr);
    assert!(second.status.success(), "second build failed: {err2}");
    assert!(!err2.contains("is not served"), "second build fell back to child instead of waiting: {err2}");
    let after = servers(&directory, &home, "on");
    assert_eq!(pid_of(&after), pid, "second build did not reuse the resetting server: {after}");
    let err_after = std::fs::metadata(run.join(format!("{name}.err"))).unwrap().len();
    assert!(err_after >= err_before, "server log shrank");
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), "served after reset\n");
    same_as_plain(&directory, &home);
}

/// When two clients arrive concurrently while `.resetting` is held, at most one
/// claims the server and waits to be served while the other falls back at once
/// to a parallel child build instead of queuing behind the first build in the
/// socket backlog.
#[test]
fn two_clients_arriving_during_reset_claim_exclusively() {
    let (directory, home, _guard) = setup("reset-exclusive-claim", true);
    let hold = [("LSC_SERVER_TEST_RESET_HOLD_MS", "2500")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    assert!(first.status.success(), "first build failed: {}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let pid = pid_of(&listed);
    let reset_mark = short_run(&home).join(format!("lsc/{name}.resetting"));
    let mark_wait = std::time::Instant::now();
    while !reset_mark.exists() && mark_wait.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(reset_mark.exists(), "server never created resetting mark");
    std::fs::write(directory.join("util/util.lsc"), util("exclusive claim")).unwrap();

    let dir_a = directory.clone();
    let home_a = home.clone();
    let handle_a = std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let out = lsc_with(
            &dir_a,
            &home_a,
            "on",
            &["build", "main.lsc", "-o", "out-a"],
            &[("LSC_SERVER_TEST_RESET_HOLD_MS", "2500"), ("LSC_SERVER_RESET_WAIT_MS", "10000")],
        );
        (out, t0.elapsed().as_millis())
    });
    let dir_b = directory.clone();
    let home_b = home.clone();
    let handle_b = std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let out = lsc_with(
            &dir_b,
            &home_b,
            "on",
            &["build", "main.lsc", "-o", "out-b"],
            &[("LSC_SERVER_TEST_RESET_HOLD_MS", "2500"), ("LSC_SERVER_RESET_WAIT_MS", "10000")],
        );
        (out, t0.elapsed().as_millis())
    });
    let (out_a, ms_a) = handle_a.join().unwrap();
    let (out_b, ms_b) = handle_b.join().unwrap();
    let err_a = text(&out_a.stderr);
    let err_b = text(&out_b.stderr);
    assert!(out_a.status.success(), "client A failed: {err_a}");
    assert!(out_b.status.success(), "client B failed: {err_b}");

    let a_served = !err_a.contains("is not served");
    let b_served = !err_b.contains("is not served");
    assert!(
        a_served ^ b_served,
        "expected exactly one served client and one immediate fallback during .resetting:\nA (served={a_served}, {ms_a} ms): {err_a}\nB (served={b_served}, {ms_b} ms): {err_b}"
    );
    let (served_ms, fallback_ms) = if a_served { (ms_a, ms_b) } else { (ms_b, ms_a) };
    assert!(
        fallback_ms < 2000 && fallback_ms < served_ms,
        "concurrent arrival queued behind reset/build instead of falling back immediately (fallback={fallback_ms} ms, served={served_ms} ms)"
    );
    let after = servers(&directory, &home, "on");
    assert_eq!(pid_of(&after), pid, "served client did not reuse the resetting server: {after}");
    assert_eq!(text(&Command::new(directory.join("out-a")).checked_output().stdout), "exclusive claim\n");
    assert_eq!(text(&Command::new(directory.join("out-b")).checked_output().stdout), "exclusive claim\n");
    assert_eq!(
        std::fs::read(directory.join("out-a")).unwrap(),
        std::fs::read(directory.join("out-b")).unwrap(),
        "served and concurrent fallback child produced different binaries"
    );
}

/// When `LSC_SERVER_RESET_WAIT_MS` expires while a live server still holds
/// `.resetting`, the client falls back cleanly to a child build; and a stale
/// `.resetting` mark left after the server exits is cleared automatically.
#[test]
fn a_client_falls_back_when_reset_wait_expires_and_clears_stale_resetting() {
    let (directory, home, _guard) = setup("reset-timeout-stale", true);
    let hold = [("LSC_SERVER_TEST_RESET_HOLD_MS", "1500")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    assert!(first.status.success(), "first build failed: {}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after first build: {}", server_logs(&home));
    let name = listed.split_whitespace().next().unwrap().to_string();
    let run = short_run(&home).join("lsc");
    // Wait until `.resetting` appears, then run with a tiny 50 ms wait budget:
    // `LSC_SERVER_RESET_WAIT_MS` is client-only so it targets the same server.
    let reset_mark = run.join(format!("{name}.resetting"));
    let began = std::time::Instant::now();
    while !reset_mark.exists() && began.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(reset_mark.exists(), "server never created resetting mark");
    std::fs::write(directory.join("util/util.lsc"), util("timeout child")).unwrap();
    let short_wait = [("LSC_SERVER_TEST_RESET_HOLD_MS", "1500"), ("LSC_SERVER_RESET_WAIT_MS", "50")];
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &short_wait);
    let err2 = text(&second.stderr);
    assert!(second.status.success(), "timeout fallback build failed: {err2}");
    assert!(err2.contains("is not served"), "expected child fallback when reset wait expired: {err2}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "timeout child\n");
    wait_idle(&home);

    // Stop the server and plant a stale `.resetting` mark: the next build must
    // clear it and be served cleanly by a new server.
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    assert!(gone_within(&directory, &home, 30), "server did not stop");
    std::fs::write(&reset_mark, "").unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("after stale reset")).unwrap();
    let third = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &hold);
    let err3 = text(&third.stderr);
    assert!(third.status.success(), "build after stale resetting failed: {err3}");
    assert!(!err3.contains("is not served"), "stale resetting mark blocked serving: {err3}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "after stale reset\n");
    same_as_plain(&directory, &home);
}

/// Rapid back-to-back builds crossing multiple recycle boundaries (8 builds at
/// `LSC_SERVER_RECYCLE_BUILDS=3`, with no `wait_idle`) must all be served with
/// zero cold child fallbacks, bounded RSS, and bit-exact binary parity.
#[test]
fn rapid_back_to_back_builds_past_recycle_all_serve_with_bit_exact_parity() {
    let (directory, home, _guard) = setup("rapid-recycle", true);
    // In one process (`LSC_SERVER_FORK=off`), whose builds recycle; forked
    // builds never do (`forked_builds_keep_parent_rss_flat`).
    let recycle = [("LSC_SERVER_RECYCLE_BUILDS", "3"), ("LSC_SERVER_FORK", "off")];
    let mut peaks: Vec<u64> = Vec::new();
    for step in 1..=8 {
        let msg = format!("rapid step {step}");
        std::fs::write(directory.join("util/util.lsc"), util(&msg)).unwrap();
        let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &recycle);
        let err = text(&built.stderr);
        assert!(built.status.success(), "step {step} failed: {err}");
        assert!(
            !err.contains("is not served"),
            "step {step} fell back to child on rapid back-to-back sequence: {err}\n{}",
            server_logs(&home)
        );
        let ran = Command::new(directory.join("out")).checked_output();
        assert_eq!(text(&ran.stdout), format!("{msg}\n"));
        let status = servers(&directory, &home, "on");
        if !status.contains("none running") {
            peaks.push(peak_of(&status));
        }
    }
    let logs = server_logs(&home);
    assert!(
        logs.matches("exits to recycle: 3 builds").count() >= 2,
        "expected at least 2 recycles across 8 builds: {logs}"
    );
    assert!(!peaks.is_empty(), "expected live server peak samples");
    let max_peak = *peaks.iter().max().unwrap();
    // Bounded RSS on the small test program: well under 2 GiB even across 8 builds.
    assert!(max_peak < 2u64 << 30, "server peak RSS grew unexpectedly across rapid builds: {max_peak} bytes");
    same_as_plain(&directory, &home);
}

/// Error-recovery builds and concurrent overlapping requests keep the server
/// healthy: a failed build leaves subsequent fixed builds served with bit-exact
/// parity, and an overlapping request during an active `.busy` build falls back
/// to a child cleanly without breaking the server.
#[test]
fn error_recovery_and_concurrent_builds_stay_served_and_accurate() {
    let (directory, home, _guard) = setup("err-and-concurrent", true);
    let first = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "first build failed: {}", text(&first.stderr));

    // Break util.lsc with a type error (no wait_idle before or after).
    std::fs::write(directory.join("util/util.lsc"), "pub fn greeting() -> str:\n  123\n").unwrap();
    let broken = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    assert!(!broken.status.success(), "broken build unexpectedly succeeded");
    assert!(
        !text(&broken.stderr).contains("is not served"),
        "broken build should still be served: {}",
        text(&broken.stderr)
    );

    // Fix util.lsc immediately and rebuild without wait_idle.
    std::fs::write(directory.join("util/util.lsc"), util("recovered ok")).unwrap();
    let fixed = lsc(&directory, &home, "on", &["build", "main.lsc", "-o", "out"]);
    let fixed_err = text(&fixed.stderr);
    assert!(fixed.status.success(), "recovery build failed: {fixed_err}");
    assert!(!fixed_err.contains("is not served"), "recovery build fell back to child: {fixed_err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "recovered ok\n");
    same_as_plain(&directory, &home);

    // Concurrent overlapping builds: hold build A in `.busy` while build B arrives.
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    assert!(gone_within(&directory, &home, 30), "server did not stop before concurrent test");
    let hold_env = [("LSC_SERVER_TEST_HOLD_MS", "1500")];
    let warm = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out-a"], &hold_env);
    assert!(warm.status.success(), "warm hold build failed: {}", text(&warm.stderr));
    wait_idle(&home);
    let listed = servers(&directory, &home, "on");
    let name = listed.split_whitespace().next().unwrap().to_string();
    let busy_mark = short_run(&home).join(format!("lsc/{name}.busy"));

    let dir_a = directory.clone();
    let home_a = home.clone();
    let handle_a = std::thread::spawn(move || {
        lsc_with(&dir_a, &home_a, "on", &["build", "main.lsc", "-o", "out-a"], &hold_env)
    });
    let began = std::time::Instant::now();
    while !busy_mark.exists() && began.elapsed() < std::time::Duration::from_secs(15) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(busy_mark.exists(), "build A never marked server busy");
    let out_b = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out-b"], &hold_env);
    let out_a = handle_a.join().unwrap();
    assert!(out_a.status.success(), "build A failed: {}", text(&out_a.stderr));
    assert!(out_b.status.success(), "build B failed: {}", text(&out_b.stderr));
    assert!(!text(&out_a.stderr).contains("is not served"), "build A was not served");
    assert!(
        text(&out_b.stderr).contains("is not served"),
        "build B should fall back to child while build A holds .busy: {}",
        text(&out_b.stderr)
    );
    assert_eq!(
        std::fs::read(directory.join("out-a")).unwrap(),
        std::fs::read(directory.join("out-b")).unwrap(),
        "concurrent served and child builds produced different binaries"
    );
}

#[test]
fn bad_reset_wait_setting_refuses_server_loudly() {
    let (directory, home, _guard) = setup("bad-reset-wait", true);
    let bad = [("LSC_SERVER_RESET_WAIT_MS", "abc")];
    let built = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &bad);
    let err = text(&built.stderr);
    assert!(built.status.success(), "build failed: {err}");
    assert!(
        err.contains(
            "lsc: no build server: LSC_SERVER_RESET_WAIT_MS=abc is not a whole number from 0 to 60000"
        ),
        "{err}"
    );
    assert!(servers(&directory, &home, "on").contains("none running"));
}

/// The pids whose parent is `parent`, zombies included, from /proc.
#[cfg(target_os = "linux")]
fn children_of(parent: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|pid| pid.bytes().all(|b| b.is_ascii_digit()))
        .filter(|pid| parent_and_comm(pid).is_some_and(|(ppid, _)| ppid == parent))
        .collect()
}

/// The resident bytes of process `pid` (`VmRSS` in /proc/<pid>/status), or 0.
#[cfg(target_os = "linux")]
fn resident_of(pid: &str) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|kib| kib.parse::<u64>().ok())
        })
        .map_or(0, |kib| kib * 1024)
}

/// A client started and not yet waited for (`lsc_spawn`): `wait` gives its
/// output, with the fault check every `lsc_with` client gets.
#[cfg(target_os = "linux")]
struct Spawned {
    program: std::ffi::OsString,
    child: std::process::Child,
}

#[cfg(target_os = "linux")]
impl Spawned {
    fn wait(self) -> Output {
        let output = self.child.wait_with_output().unwrap();
        cpu_limit::check_fault(&self.program, &output);
        output
    }
}

/// `lsc <args>` started in `directory` with `lsc_command`'s environment for
/// `LSC_SERVER=on` and `extra`, so it names the same server as `lsc_with`,
/// with its output piped.
#[cfg(target_os = "linux")]
fn lsc_spawn(directory: &Path, home: &Path, args: &[&str], extra: &[(&str, &str)]) -> Spawned {
    let (command, child) = lsc_started(directory, home, "on", args, extra, |c| {
        c.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
    });
    Spawned { program: command.get_program().to_os_string(), child }
}

/// The first child of `pid` within 60 s, or a failure naming the logs.
#[cfg(target_os = "linux")]
fn first_child_of(pid: &str, home: &Path) -> String {
    let began = std::time::Instant::now();
    while began.elapsed() < std::time::Duration::from_secs(60) {
        if let Some(child) = children_of(pid).into_iter().next() {
            return child;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the server {pid} forked no child within 60 s\n{}", server_logs(home));
}

/// The twelve edits of the forked-build series, each util/util.lsc's whole
/// text and, where it changes, main.lsc's: body edits, a function added, a
/// compile error and the fix after it, and an edit of the root module.
#[cfg(target_os = "linux")]
fn forked_edits() -> Vec<(String, Option<&'static str>)> {
    let main_more = "import util\n\nfn main[log]():\n  log(util.greeting())\n  log(\"and more\")\n";
    (1..=12)
        .map(|at| match at {
            4 => (format!("{}\npub fn other() -> str:\n  \"other\"\n", util("hello 4")), None),
            7 => ("pub fn greeting() -> str:\n  123\n".to_string(), None),
            9 => (format!("{}\npub fn shout(s: str) -> str:\n  s + \"!\"\n", util("hello 9")), None),
            10 => (util("hello 10"), Some(main_more)),
            _ => (util(&format!("hello {at}")), None),
        })
        .collect()
}

/// What a forked-build series measured: the server's pid, its resident
/// bytes after its first build and after each edit's, and each edit
/// build's time.
#[cfg(target_os = "linux")]
struct ForkedSeries {
    pid: String,
    resident: Vec<u64>,
    millis: Vec<u128>,
}

/// A first build, then `forked_edits`' twelve, each served under `vars`
/// by the one server the first started, which is left no child after each.
/// With `plain`, each edit's build is compared with a plain cold one
/// (`LSC_SERVER=off LSC_BUILD_CACHE=off`): the same status and, where it
/// built, the same binary, byte for byte.
#[cfg(target_os = "linux")]
fn forked_series(directory: &Path, home: &Path, vars: &[(&str, &str)], plain: bool) -> ForkedSeries {
    let first = lsc_with(directory, home, "on", &["build", "main.lsc", "-o", "out"], vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(home);
    let listed = servers(directory, home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {}", server_logs(home));
    let pid = pid_of(&listed);
    let mut resident = vec![resident_of(&pid)];
    let mut millis = Vec::new();
    for (at, (util_text, main_text)) in forked_edits().into_iter().enumerate() {
        std::fs::write(directory.join("util/util.lsc"), &util_text).unwrap();
        if let Some(main) = main_text {
            std::fs::write(directory.join("main.lsc"), main).unwrap();
        }
        wait_idle(home);
        let began = std::time::Instant::now();
        let served = lsc_with(directory, home, "on", &["build", "main.lsc", "-o", "out"], vars);
        millis.push(began.elapsed().as_millis());
        let err = text(&served.stderr);
        assert!(
            !err.contains("is not served"),
            "edit {} was not served: {err}\n{}",
            at + 1,
            server_logs(home)
        );
        if plain {
            let cold = lsc_with(
                directory,
                home,
                "off",
                &["build", "main.lsc", "-o", "out-plain"],
                &[("LSC_BUILD_CACHE", "off")],
            );
            assert_eq!(
                served.status.code(),
                cold.status.code(),
                "edit {}: the served build's status is not the plain build's: {err}\nplain: {}",
                at + 1,
                text(&cold.stderr)
            );
            if served.status.success() {
                assert!(
                    std::fs::read(directory.join("out")).unwrap()
                        == std::fs::read(directory.join("out-plain")).unwrap(),
                    "edit {}: the forked build's binary differs from the plain build's",
                    at + 1
                );
            }
        }
        // Edit 7 is the compile error.
        assert_eq!(served.status.success(), at + 1 != 7, "edit {}: {err}", at + 1);
        wait_idle(home);
        assert_eq!(
            children_of(&pid),
            Vec::<String>::new(),
            "edit {}: the server has a child left, a zombie or one still running\n{}",
            at + 1,
            server_logs(home)
        );
        resident.push(resident_of(&pid));
        assert_eq!(pid_of(&servers(directory, home, "on")), pid, "edit {}: another server serves", at + 1);
    }
    ForkedSeries { pid, resident, millis }
}

/// Twelve edit builds, each served in a forked child (`LSC_SERVER_FORK=on`),
/// one a compile error: each gives a plain cold build's status and binary.
#[cfg(target_os = "linux")]
#[test]
fn forked_builds_match_plain_builds() {
    let (directory, home, _guard) = setup("fork-parity", true);
    let vars = [FORK];
    forked_series(&directory, &home, &vars, true);
    let logs = server_logs(&home);
    assert_eq!(logs.matches("served a build in child").count(), 12, "not every edit was forked: {logs}");
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
}

/// After each of twelve forked builds the server has no child, zombie or
/// other: it reaps each before it serves again.
#[cfg(target_os = "linux")]
#[test]
fn forked_builds_leave_no_zombie() {
    let (directory, home, _guard) = setup("fork-zombie", true);
    let series = forked_series(&directory, &home, &[FORK], false);
    assert!(children_of(&series.pid).is_empty(), "a child left: {}", server_logs(&home));
    let logs = server_logs(&home);
    assert_eq!(logs.matches("served a build in child").count(), 12, "not every edit was forked: {logs}");
}

/// Twelve forked builds leave the server's resident memory where its first
/// build left it, within 64 MiB, and never count toward its recycle: at
/// `LSC_SERVER_RECYCLE_BUILDS=2` one server serves them all, and it never
/// resets (no `exits to recycle`). Each build's time and the server's
/// resident bytes go to standard error, for the PR's numbers.
#[cfg(target_os = "linux")]
#[test]
fn forked_builds_keep_parent_rss_flat() {
    let (directory, home, _guard) = setup("fork-rss", true);
    let vars = [FORK, ("LSC_SERVER_RECYCLE_BUILDS", "2")];
    let series = forked_series(&directory, &home, &vars, false);
    for (at, bytes) in series.resident.iter().enumerate() {
        let took = if at == 0 { String::from("-") } else { format!("{} ms", series.millis[at - 1]) };
        eprintln!("fork rss: build {}: server resident {} KiB, build {took}", at + 1, bytes / 1024);
    }
    let logs = server_logs(&home);
    assert!(!logs.contains("exits to recycle"), "a forked build counted toward a recycle: {logs}");
    let first = series.resident[0];
    assert!(first > 0, "no resident size read for {}", series.pid);
    let most = *series.resident.iter().max().unwrap();
    assert!(
        most <= first + (64 << 20),
        "the server grew from {first} to {most} bytes over forked builds: {:?}",
        series.resident
    );
}

/// A client that comes while a forked build runs builds in a child of its
/// own at once, and gets the same binary as the forked build.
#[cfg(target_os = "linux")]
#[test]
fn forked_builds_serialize_clients() {
    let (directory, home, _guard) = setup("fork-serial", true);
    // The server's first forked child waits 4 s before its build.
    let vars = [FORK, ("LSC_SERVER_TEST_FORK", "hold:4000")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let pid = pid_of(&servers(&directory, &home, "on"));
    std::fs::write(directory.join("util/util.lsc"), util("one at a time")).unwrap();
    let held = lsc_spawn(&directory, &home, &["build", "main.lsc", "-o", "out"], &vars);
    let _child = first_child_of(&pid, &home);
    let other = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out-b"], &vars);
    let other_err = text(&other.stderr);
    assert!(other.status.success(), "the second client failed: {other_err}");
    assert!(
        other_err.contains("is not served (its server is busy"),
        "the second client did not build its own while the forked build ran: {other_err}"
    );
    let served = held.wait();
    let served_err = text(&served.stderr);
    assert!(served.status.success(), "the forked build failed: {served_err}");
    assert!(!served_err.contains("is not served"), "the held build was not served: {served_err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "one at a time\n");
    assert_eq!(
        std::fs::read(directory.join("out")).unwrap(),
        std::fs::read(directory.join("out-b")).unwrap(),
        "the forked build and the client's own differ"
    );
    wait_idle(&home);
    assert!(children_of(&pid).is_empty(), "a child left: {}", server_logs(&home));
}

/// A refused fork (`LSC_SERVER_TEST_FORK=refuse`) builds in the server's own
/// process, as `LSC_SERVER_FORK=off` does, and the server's log, not the
/// client's output, says why.
#[cfg(target_os = "linux")]
#[test]
fn fork_refusal_falls_back_in_process() {
    let (directory, home, _guard) = setup("fork-refused", true);
    let vars = [FORK, ("LSC_SERVER_TEST_FORK", "refuse")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    std::fs::write(directory.join("util/util.lsc"), util("in the server")).unwrap();
    wait_idle(&home);
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    let err = text(&second.stderr);
    assert!(second.status.success(), "the build after the refusal failed: {err}");
    assert!(!err.contains("is not served"), "the build after the refusal was not served: {err}");
    assert!(!err.contains("proc.fork"), "the server's refusal reached the client: {err}");
    assert!(err.lines().any(|l| l == "lsc build: link patch: patched"), "it did not patch: {err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "in the server\n");
    let logs = server_logs(&home);
    assert!(
        logs.contains("builds in its own process: proc.fork: refused, as LSC_SERVER_TEST_FORK=refuse asks"),
        "the server's log does not say why: {logs}"
    );
    assert!(!logs.contains("served a build in child"), "a refused fork forked: {logs}");
    same_as_plain(&directory, &home);
}

/// A forked child killed mid-build: its client gets no reply and builds in
/// a child of its own; the server reaps it (no zombie) and serves the next
/// build in a new child.
#[cfg(target_os = "linux")]
#[test]
fn forked_child_crash_gives_clean_recovery() {
    let (directory, home, _guard) = setup("fork-crash", true);
    // The server's first forked child waits a minute before its build.
    let vars = [FORK, ("LSC_SERVER_TEST_FORK", "hold:60000")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let pid = pid_of(&servers(&directory, &home, "on"));
    std::fs::write(directory.join("util/util.lsc"), util("after the crash")).unwrap();
    let mut held = lsc_spawn(&directory, &home, &["build", "main.lsc", "-o", "out"], &vars);
    let child = first_child_of(&pid, &home);
    let killed = Command::new("kill").args(["-KILL", &child]).checked_status();
    assert!(killed.success());
    let done = ends_within(&mut held.child, 60);
    if !done {
        let _ = held.child.kill();
    }
    let out = held.wait();
    assert!(done, "the client did not end after its forked build was killed");
    let err = text(&out.stderr);
    assert!(out.status.success(), "the client did not build its own: {err}");
    assert!(err.contains("is not served (its server gave no reply)"), "{err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "after the crash\n");
    wait_idle(&home);
    assert!(children_of(&pid).is_empty(), "the killed child was not reaped: {}", server_logs(&home));
    assert!(ended(&child), "the killed child {child} still runs");
    let logs = server_logs(&home);
    assert!(logs.contains(&format!("served a build in child {child}, which ended")), "{logs}");
    // The next build is served, by the same server, in a new child.
    std::fs::write(directory.join("util/util.lsc"), util("served again")).unwrap();
    let next = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    let next_err = text(&next.stderr);
    assert!(next.status.success(), "the next build failed: {next_err}");
    assert!(!next_err.contains("is not served"), "the next build was not served: {next_err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "served again\n");
    assert_eq!(pid_of(&servers(&directory, &home, "on")), pid, "another server serves");
    wait_idle(&home);
    assert!(children_of(&pid).is_empty(), "a child left: {}", server_logs(&home));
    same_as_plain(&directory, &home);
}

/// A forked build's sampled shadow that differs stops the server, as an
/// in-process build's does: the child tells its parent by its exit status
/// (`serverForkStaleStatus`).
#[cfg(target_os = "linux")]
#[test]
fn a_forked_builds_shadow_that_differs_stops_the_server() {
    let (directory, home, _guard) = setup("fork-differ", true);
    // A rate of 2: the first build, the prime, is not shadowed; the second,
    // forked, is, after its reply, and differs.
    let vars = [FORK, ("LSC_SERVER_SHADOW_EVERY", "2"), ("LSC_SERVER_SHADOW_TEST", "differ")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    let err = text(&second.stderr);
    assert!(second.status.success(), "the second build failed: {err}");
    assert!(!err.contains("is not served"), "the second build was not served: {err}");
    assert!(gone_within(&directory, &home, 30), "the server still runs: {}", server_logs(&home));
    let logs = server_logs(&home);
    assert!(logs.contains("exits: its forked build's shadow found a difference"), "{logs}");
    let log = std::fs::read_to_string(short_run(&home).join("lsc/shadow.log")).unwrap_or_default();
    assert!(log.contains("told to differ"), "the shadow log has no difference: {log}");
}

/// The drift bound (`serverForkReprimeModules`, 10): with twelve modules,
/// edits of m1 to m9 are each forked from the prime; the edit of m10, the
/// tenth module changed since it, primes again in the server's process; the
/// edits after it (m11, then m1 again) fork from the new prime, which sees
/// two modules changed. Each build gives the plain cold build's binary.
#[cfg(target_os = "linux")]
#[test]
fn forked_builds_prime_again_past_the_drift_bound() {
    let (directory, home, _guard) = setup("fork-reprime", true);
    let names: Vec<String> = (1..=12).map(|i| format!("m{i}")).collect();
    let main: String = names.iter().map(|n| format!("import {n}\n")).collect::<String>()
        + "\nfn main[log]():\n"
        + &names.iter().map(|n| format!("  log({n}.word())\n")).collect::<String>();
    std::fs::write(directory.join("main.lsc"), main).unwrap();
    let word = |name: &str, edit: usize| format!("pub fn word() -> str:\n  \"{name} edit {edit}\"\n");
    for name in &names {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), word(name, 0)).unwrap();
    }
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[FORK]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let pid = pid_of(&servers(&directory, &home, "on"));
    let edited = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 1];
    for (at, m) in edited.iter().enumerate() {
        let name = format!("m{m}");
        // Each edit makes the file longer, so its stamp's size changes too.
        std::fs::write(directory.join(format!("{name}/{name}.lsc")), word(&name, 100 + at)).unwrap();
        wait_idle(&home);
        let served = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[FORK]);
        let err = text(&served.stderr);
        assert!(served.status.success(), "edit {} of {name} failed: {err}", at + 1);
        assert!(
            !err.contains("is not served"),
            "edit {} was not served: {err}\n{}",
            at + 1,
            server_logs(&home)
        );
        let run = text(&Command::new(directory.join("out")).checked_output().stdout);
        assert!(run.contains(&format!("{name} edit {}", 100 + at)), "edit {}: {run}", at + 1);
        same_as_plain(&directory, &home);
        wait_idle(&home);
        let logs = server_logs(&home);
        let forked = logs.matches("served a build in child").count();
        let primed = logs.matches("primes again in its own process").count();
        // Edits 1 to 9 fork, the tenth primes again, the eleventh and twelfth fork.
        let want = if at + 1 < 10 { (at + 1, 0) } else { (at, 1) };
        assert_eq!((forked, primed), want, "after edit {} of {name}, forks and primes: {logs}", at + 1);
        assert_eq!(pid_of(&servers(&directory, &home, "on")), pid, "edit {}: another server serves", at + 1);
    }
    let logs = server_logs(&home);
    assert!(
        logs.contains("primes again in its own process: 10 modules changed since its prime"),
        "the reprime's line does not count 10 modules: {logs}"
    );
    assert!(children_of(&pid).is_empty(), "a child left: {}", server_logs(&home));
}

/// A failed wait on a forked child (`LSC_SERVER_TEST_FORK=wait_error`,
/// whose child holds a minute before its build): the server serves no more;
/// it kills the child, still running, with SIGKILL and reaps it before it
/// exits and clears its marks (`PR_SET_PDEATHSIG` besides); the client,
/// given no reply, builds in a child of its own.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_wait_on_a_forked_child_stops_the_server() {
    let (directory, home, _guard) = setup("fork-wait-error", true);
    let vars = [FORK, ("LSC_SERVER_TEST_FORK", "wait_error")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let pid = pid_of(&servers(&directory, &home, "on"));
    std::fs::write(directory.join("util/util.lsc"), util("after the failed wait")).unwrap();
    let out = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &vars);
    let err = text(&out.stderr);
    assert!(out.status.success(), "the client did not build its own: {err}");
    assert!(err.contains("is not served (its server gave no reply)"), "{err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "after the failed wait\n");
    assert!(gone_within(&directory, &home, 30), "the server still runs: {}", server_logs(&home));
    assert!(ended(&pid), "the server {pid} still runs");
    // The child's pid, from the server's last line.
    let logs = server_logs(&home);
    let child: String = logs
        .split("its wait on child ")
        .nth(1)
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_digit()).collect())
        .unwrap_or_default();
    assert!(!child.is_empty(), "the server's log names no child: {logs}");
    let began = std::time::Instant::now();
    while !ended(&child) && began.elapsed() < std::time::Duration::from_secs(30) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(ended(&child), "the forked child {child} still runs after its server exited");
    assert!(
        logs.contains(&format!("exits: its wait on child {child} failed after"))
            && logs.contains("failed, as LSC_SERVER_TEST_FORK=wait_error asks"),
        "the server's log does not say why it exited: {logs}"
    );
    assert!(!logs.contains("served a build in child"), "a failed wait counted as served: {logs}");
    assert!(
        logs.contains(&format!("killed and reaped child {child}")),
        "the server did not reap the child it killed: {logs}"
    );
}

/// Files and a module added count toward the drift bound as edits do
/// (`serverForkFolderStamp`): with twelve modules, a second file added to
/// each of m1 to m9 and a new module, m13, that main.lsc imports, make ten
/// modules changed since the prime (m1 to m9 and the root), so that one
/// build primes again in the server's process; the next edit forks from it.
#[cfg(target_os = "linux")]
#[test]
fn files_and_modules_added_since_the_prime_count_toward_its_drift() {
    let (directory, home, _guard) = setup("fork-reprime-added", true);
    let names: Vec<String> = (1..=12).map(|i| format!("m{i}")).collect();
    let main_of = |names: &[String]| {
        names.iter().map(|n| format!("import {n}\n")).collect::<String>()
            + "\nfn main[log]():\n"
            + &names.iter().map(|n| format!("  log({n}.word())\n")).collect::<String>()
    };
    std::fs::write(directory.join("main.lsc"), main_of(&names)).unwrap();
    for name in &names {
        std::fs::create_dir_all(directory.join(name)).unwrap();
        std::fs::write(
            directory.join(format!("{name}/{name}.lsc")),
            format!("pub fn word() -> str:\n  \"{name}\"\n"),
        )
        .unwrap();
    }
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[FORK]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    wait_idle(&home);
    let pid = pid_of(&servers(&directory, &home, "on"));
    for name in &names[..9] {
        std::fs::write(
            directory.join(format!("{name}/more.lsc")),
            format!("pub fn more() -> str:\n  \"{name} more\"\n"),
        )
        .unwrap();
    }
    std::fs::create_dir_all(directory.join("m13")).unwrap();
    std::fs::write(directory.join("m13/m13.lsc"), "pub fn word() -> str:\n  \"m13 added\"\n").unwrap();
    let mut all = names.clone();
    all.push("m13".to_string());
    std::fs::write(directory.join("main.lsc"), main_of(&all)).unwrap();
    let added = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[FORK]);
    let err = text(&added.stderr);
    assert!(added.status.success(), "the build after the additions failed: {err}");
    assert!(!err.contains("is not served"), "the build after the additions was not served: {err}");
    assert!(text(&Command::new(directory.join("out")).checked_output().stdout).contains("m13 added"));
    same_as_plain(&directory, &home);
    wait_idle(&home);
    let logs = server_logs(&home);
    assert!(
        logs.contains("primes again in its own process: 10 modules changed since its prime"),
        "the additions did not count ten modules: {logs}"
    );
    assert!(!logs.contains("served a build in child"), "the build after the additions forked: {logs}");
    // The next edit forks from the new prime, which holds the additions.
    std::fs::write(directory.join("m1/m1.lsc"), "pub fn word() -> str:\n  \"m1 again\"\n").unwrap();
    wait_idle(&home);
    let next = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[FORK]);
    let next_err = text(&next.stderr);
    assert!(next.status.success(), "the next build failed: {next_err}");
    assert!(text(&Command::new(directory.join("out")).checked_output().stdout).contains("m1 again"));
    wait_idle(&home);
    let logs = server_logs(&home);
    assert_eq!(logs.matches("served a build in child").count(), 1, "the next edit did not fork: {logs}");
    assert_eq!(pid_of(&servers(&directory, &home, "on")), pid, "another server serves");
    same_as_plain(&directory, &home);
}

/// A server restarted over an unchanged tree primes from its first build:
/// a served build never takes a whole executable from the build cache (it
/// keeps its link for the next), so that build keeps its sources and
/// records a prime, and the next edit forks from it. A kept build without a
/// prime would never fork (`serverForkDue`'s `primed`, unit-tested in
/// server.test.lsc).
#[cfg(target_os = "linux")]
#[test]
fn a_restart_over_an_unchanged_tree_primes_and_the_next_edit_forks() {
    let (directory, home, _guard) = setup("fork-after-restart", true);
    let build = |says: &str| {
        let output = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[FORK]);
        let err = text(&output.stderr);
        assert!(output.status.success(), "{says}: {err}");
        assert!(!err.contains("is not served"), "{says} was not served: {err}");
        wait_idle(&home);
        err
    };
    build("the first build");
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {}", server_logs(&home));
    let pid = pid_of(&listed);
    let _ = lsc(&directory, &home, "on", &["server", "stop", "--all"]);
    // The stop removes the server's state, then its process exits: wait for
    // both, so the next client starts a server of its own and does not reach
    // the stopping one, which gives no reply (on loaded CI hosts, 3 failures:
    // "this build is not served (its server gave no reply)").
    assert!(
        gone_within(&directory, &home, 30),
        "the server did not stop: {}",
        servers(&directory, &home, "on")
    );
    wait_pid_gone(&pid);
    let again = build("the unchanged build after the restart");
    assert!(
        again.lines().any(|l| l == "lsc build: executables not used: the build keeps its link for the next"),
        "the served build looked for a whole executable: {again}"
    );
    assert!(!again.lines().any(|l| l == "lsc build: cache hit"), "a whole-executable hit: {again}");
    std::fs::write(directory.join("util/util.lsc"), util("forked")).unwrap();
    build("the edit");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "forked\n");
    let logs = server_logs(&home);
    assert_eq!(
        logs.matches("served a build in child").count(),
        1,
        "the edit after the restart did not fork: {logs}"
    );
}

/// `LSC_SERVER_FORK` is on by default: with it unset, a warm build is
/// served in a forked child.
#[cfg(target_os = "linux")]
#[test]
fn unset_the_server_forks() {
    let (directory, home, _guard) = setup("fork-default", true);
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    std::fs::write(directory.join("util/util.lsc"), util("forked")).unwrap();
    wait_idle(&home);
    let second = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &[]);
    let err = text(&second.stderr);
    assert!(second.status.success(), "the second build failed: {err}");
    assert!(!err.contains("is not served"), "the second build was not served: {err}");
    assert_eq!(text(&Command::new(directory.join("out")).checked_output().stdout), "forked\n");
    wait_idle(&home);
    let logs = server_logs(&home);
    assert_eq!(
        logs.matches("served a build in child").count(),
        1,
        "the warm build did not fork with the switch unset: {logs}"
    );
}
