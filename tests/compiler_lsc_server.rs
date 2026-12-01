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
//!    its own, so one server runs (Nov 25, 11:21 PM ET).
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
//! 17. On Linux, lsc2 starts its own children tied (`fixChildTied`), so each ends with the lsc that started it, a SIGKILL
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
//!
//! Each test's guard stops its servers and removes its folders however it
//! ends, so a failing run leaves no server behind.

mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/stopped_at_exec.rs"]
mod stopped_at_exec;

use cpu_limit::{CheckedOutput, CheckedStatus};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

/// `lsc` with `extra` (name, value) set too.
fn lsc_with(directory: &Path, home: &Path, server: &str, args: &[&str], extra: &[(&str, &str)]) -> Output {
    // A start can meet "Text file busy" where another test's fork still
    // holds the compiler's file open from its copy: it is tried again.
    for _ in 0..50 {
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
            .env_remove("CI")
            .envs(extra.iter().copied());
        // "" leaves it unset, the default.
        if server.is_empty() {
            command.env_remove("LSC_SERVER");
        }
        match command.output() {
            Ok(output) => {
                cpu_limit::check_fault(command.get_program(), &output);
                return output;
            }
            Err(e) if e.raw_os_error() == Some(26) => {
                std::thread::sleep(std::time::Duration::from_millis(100))
            }
            Err(e) => panic!("lsc did not start: {e}"),
        }
    }
    panic!("lsc did not start: its file stayed busy")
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
/// (Nov 26), so this pins it: under an explicit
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

/// Waits, up to 30 s, until no server under `home` is busy: a server drops
/// the builds before its last one after replying, marked busy meanwhile, and a build that
/// finds it busy builds in a child, as it should, so a test that needs the
/// server waits first.
fn wait_idle(home: &Path) {
    let dir = short_run_path(home).join("lsc");
    let began = std::time::Instant::now();
    while began.elapsed() < std::time::Duration::from_secs(30) {
        let busy = std::fs::read_dir(&dir)
            .map(|entries| entries.flatten().any(|e| e.path().extension().is_some_and(|x| x == "busy")))
            .unwrap_or(false);
        if !busy {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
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
    let first = lsc(&directory, &home, "verify", &["build", "main.lsc", "-o", "out"]);
    assert!(first.status.success(), "the first build failed: {}", text(&first.stderr));
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    wait_idle(&home);
    let second = lsc(&directory, &home, "verify", &["build", "main.lsc", "-o", "out"]);
    assert!(second.status.success(), "the second build failed: {}", text(&second.stderr));
    let log = std::fs::read_to_string(short_run(&home).join("lsc/shadow.log")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "a shadow line for each build: {log}\n{}", server_logs(&home));
    assert!(lines.iter().all(|l| l.ends_with(": ok")), "a shadow differed: {log}");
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
    let two = [("LSC_SERVER_RECYCLE_BUILDS", "2")];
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
    let began = std::time::Instant::now();
    while std::path::Path::new(&format!("/proc/{pid}")).exists()
        && began.elapsed() < std::time::Duration::from_secs(30)
    {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists(), "the stopped server {pid} still runs");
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
    // The server ends with its client's signal, then the kernel drops its
    // lock as it exits: up to 30 s for that on a loaded host, as the stop
    // tests wait, where a fixed 300 ms could catch it still exiting.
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
/// says it did not finish.
#[cfg(target_os = "linux")]
#[test]
fn a_shadow_past_its_limit_is_killed_and_reaped() {
    let (directory, home, _guard) = setup("shadow-limit", true);
    let extra = [
        ("LSC_SERVER_SHADOW_EVERY", "2"),
        ("LSC_CHILD_TEST_HOLD", "shadow"),
        ("LSC_SERVER_SHADOW_TEST_MS", "1500"),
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
            if let Some(found) = sleep_child_of(&pid) {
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
}

/// The pid of a `sleep` process whose parent is `parent`, from /proc.
#[cfg(target_os = "linux")]
fn sleep_child_of(parent: &str) -> Option<String> {
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let pid = entry.file_name().to_string_lossy().to_string();
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        // `pid (comm) state ppid ...`: comm may hold spaces, so split after its `)`.
        let Some(close) = stat.rfind(')') else { continue };
        let comm = &stat[stat.find('(').map_or(0, |i| i + 1)..close];
        let rest: Vec<&str> = stat[close + 1..].split_whitespace().collect();
        if comm == "sleep" && rest.get(1) == Some(&parent) {
            return Some(pid);
        }
    }
    None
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
/// kernel ends the tied child with it.
/// Before, a signal sent to the server alone, not to its unit or group,
/// left its build's children running.
#[cfg(target_os = "linux")]
#[test]
fn a_server_killed_mid_shadow_leaves_no_child_running() {
    let (directory, home, _guard) = setup("tied-shadow", true);
    // A rate of 2: the first build starts the server unshadowed, the second
    // is shadowed, and the hold makes its shadow `/bin/sleep 120`. The same
    // variables in both calls, so both name one server.
    let extra = [("LSC_SERVER_SHADOW_EVERY", "2"), ("LSC_CHILD_TEST_HOLD", "shadow")];
    let first = lsc_with(&directory, &home, "on", &["build", "main.lsc", "-o", "out"], &extra);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let listed = servers(&directory, &home, "on");
    assert!(!listed.contains("none running"), "no server after the first build: {listed}");
    let pid = pid_of(&listed);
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
        .envs(extra.iter().copied())
        .env_remove("LSC_BUILD_CACHE")
        .env_remove("LSC_COMPILER")
        .env_remove("LSC_FRONT_DOOR")
        .env_remove("LSC_TEST_COMPILER")
        .env_remove("CI")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // The build itself comes first, then the shadow: up to 60 s.
    let began = std::time::Instant::now();
    let mut shadow = sleep_child_of(&pid);
    while shadow.is_none() && began.elapsed() < std::time::Duration::from_secs(60) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        shadow = sleep_child_of(&pid);
    }
    let Some(shadow) = shadow else {
        let _ = client.kill();
        let _ = client.wait();
        panic!("the server started no shadow within 60 s\n{}", server_logs(&home));
    };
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
    let done = ends_within(&mut client, 60);
    if !done {
        let _ = client.kill();
    }
    let _ = client.wait();
    assert!(!left, "the shadow outlived its SIGKILLed server by 5 s");
    assert!(done, "the client did not end after its server was killed");
}
