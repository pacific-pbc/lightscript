//! The daemon's file watcher (compiler/lsc/daemon_watch.lsc) in a real
//! build server, under `LSC_SERVER_DAEMON_SHADOW_EVERY=1`:
//!
//! 1. The first served build opens one recursive watch of the program's
//!    folder, and `daemon-watch.log` says so; the server then holds one
//!    inotify descriptor.
//! 2. A body edit, then a signature edit made beside ignored files (in
//!    `.git`, a note, an editor's swap file): each build's watch line
//!    names the one changed file, reads it alone, overflows nothing, and
//!    misses nothing against the step's own scan of the disk.
//! 3. A new file opens the watch again for the new files (the old watch
//!    closed: still one inotify descriptor), and the edit after it is seen
//!    as before.
//! 4. `lsc server stop` ends the server and leaves no process; the server's
//!    log names no file the watch missed.
//! 5. With the variable unset, a served build opens no watch at all: no
//!    inotify descriptor and no `daemon-watch.log`.
//!
//! Linux only: the descriptor counts read /proc.

#![cfg(target_os = "linux")]

mod cpu_limit;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use cpu_limit::CheckedOutput;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    // The system's temporary folder, outside the repository, so a build
    // there is in no checkout unless the test makes one.
    let directory =
        std::env::temp_dir().join("compiler-lsc-daemon-watch").join(format!("{name}-{}", std::process::id()));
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

/// `main.lsc` and `util/util.lsc` in a checkout at `directory`.
fn program(directory: &Path) {
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), "import util\n\nfn main[log]():\n  log(util.greeting())\n")
        .unwrap();
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("hello")).unwrap();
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
    PathBuf::from(format!("/tmp/lscw-{tag}"))
}

fn short_run(home: &Path) -> PathBuf {
    let run = short_run_path(home);
    std::fs::create_dir_all(&run).unwrap();
    run
}

/// `lsc <args>` in `directory` under `LSC_SERVER=on`, with the server's
/// folder and the caches under `home`, and `extra` set too.
fn lsc(directory: &Path, home: &Path, args: &[&str], extra: &[(&str, &str)]) -> Output {
    for _ in 0..50 {
        let mut command = Command::new(lsc_named(home));
        command
            .env_remove("LSC_TEST_COMPILER")
            .current_dir(directory)
            .args(args)
            .env("LSC_SERVER", "on")
            .env("LSC_SERVER_MEMORY", "64G")
            .env("XDG_RUNTIME_DIR", short_run(home))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("LSC_DIAGNOSTICS_LOG", "off")
            .env("LSC_SERVER_LOG", "1")
            .env_remove("LSC_SERVER_DAEMON_SHADOW_EVERY")
            .env_remove("LSC_BUILD_CACHE")
            .env_remove("LSC_COMPILER")
            .env_remove("LSC_FRONT_DOOR")
            .env_remove("CI")
            .envs(extra.iter().copied());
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

/// Waits, up to 30 s, until no server under `home` is busy or resetting:
/// the daemon's step runs after the reply, while busy.
fn wait_idle(home: &Path) {
    let dir = short_run_path(home).join("lsc");
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(30) {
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
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The pid of the one server `lsc server status` lists, asked under
/// `extra` (a server is named by its environment).
fn server_pid(directory: &Path, home: &Path, extra: &[(&str, &str)]) -> String {
    let status = lsc(directory, home, &["server", "status"], extra);
    let listed = text(&status.stdout);
    let words: Vec<&str> = listed.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "pid").unwrap_or_else(|| {
        panic!(
            "no server: {listed}{}\nserver folder:\n{}\ndaemon-watch.log:\n{}",
            text(&status.stderr),
            server_logs(home),
            watch_log(home)
        )
    });
    words[at + 1].to_string()
}

/// How many inotify descriptors process `pid` holds.
fn inotify_fds(pid: &str) -> usize {
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return 0 };
    entries
        .flatten()
        .filter(|e| std::fs::read_link(e.path()).is_ok_and(|to| to.to_string_lossy() == "anon_inode:inotify"))
        .count()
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

/// A served build of `main.lsc` whose program prints `greeting`.
fn build(directory: &Path, home: &Path, extra: &[(&str, &str)], greeting: &str, at: usize) {
    let built = lsc(directory, home, &["build", "main.lsc", "-o", "out"], extra);
    let err = text(&built.stderr);
    assert!(built.status.success(), "build {at} failed: {err}");
    assert!(!err.contains("is not served"), "build {at} was not served: {err}");
    let ran = Command::new(directory.join("out")).checked_output();
    assert_eq!(text(&ran.stdout), format!("{greeting}\n"), "build {at}'s program");
    wait_idle(home);
}

fn watch_log(home: &Path) -> String {
    std::fs::read_to_string(short_run(home).join("lsc/daemon-watch.log")).unwrap_or_default()
}

/// The last line of `daemon-watch.log` that holds `watch_events=`.
fn last_watch_line(home: &Path) -> String {
    watch_log(home).lines().rfind(|l| l.contains("watch_events=")).unwrap_or("").to_string()
}

/// The folders the watch's open line for `why` names (`watch opened (<why>):
/// <n> folders`), or 0 when there is none.
fn opened_folders(log: &str, why: &str) -> usize {
    let mark = format!(": watch opened ({why}): ");
    let Some(line) = log.lines().find(|l| l.contains(&mark)) else { return 0 };
    let rest = &line[line.find(&mark).unwrap() + mark.len()..];
    rest.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// Waits, up to 30 s, until process `pid` is gone.
fn gone(pid: &str) -> bool {
    let began = Instant::now();
    while Path::new(&format!("/proc/{pid}")).exists() && began.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(100));
    }
    !Path::new(&format!("/proc/{pid}")).exists()
}

#[test]
fn the_daemon_watch_sees_each_edit_and_misses_none() {
    let (directory, home, _guard) = setup("watch");
    // Recycling off: a server exits after its fifth build by default, and
    // this test asks the same server after five.
    let set = [("LSC_SERVER_DAEMON_SHADOW_EVERY", "1"), ("LSC_SERVER_RECYCLE_BUILDS", "0")];
    build(&directory, &home, &set, "hello", 1);
    let pid = server_pid(&directory, &home, &set);
    let opened = watch_log(&home);
    let folders = opened_folders(&opened, "first");
    assert!(folders >= 1, "no watch opened: {opened}\n{}", server_logs(&home));
    assert_eq!(
        inotify_fds(&pid),
        folders,
        "one inotify descriptor a folder: {opened}\n{}",
        server_logs(&home)
    );

    // A body edit.
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    build(&directory, &home, &set, "hello again", 2);
    let body = last_watch_line(&home);
    assert!(body.contains("watch_changed=1 "), "the body edit: {body}");
    assert!(body.contains("watch_read=1 watch_edits=1"), "the body edit: {body}");
    assert!(body.contains("watch_overflow=0"), "the body edit: {body}");
    assert!(body.contains("watch_missed=0 "), "the body edit: {body}");

    // A signature edit, with ignored files beside it.
    std::fs::write(directory.join(".git/index"), "x").unwrap();
    std::fs::write(directory.join("notes.txt"), "x").unwrap();
    std::fs::write(directory.join("util/.util.lsc.swp"), "x").unwrap();
    std::fs::write(
        directory.join("util/util.lsc"),
        "pub fn greeting(name: str = \"signed\") -> str:\n  name\n",
    )
    .unwrap();
    build(&directory, &home, &set, "signed", 3);
    let signed = last_watch_line(&home);
    assert!(signed.contains("watch_changed=1 "), "the signature edit: {signed}");
    assert!(signed.contains("watch_edits=1"), "the signature edit: {signed}");
    assert!(!signed.contains("watch_dropped=0 "), "the ignored files were not dropped: {signed}");
    assert!(signed.contains("watch_overflow=0"), "the signature edit: {signed}");
    assert!(signed.contains("watch_missed=0 "), "the signature edit: {signed}");

    // A new file: the watch opens again, the old one closed.
    std::fs::write(directory.join("util/extra.lsc"), "pub fn extra() -> int:\n  1\n").unwrap();
    std::fs::write(directory.join("util/util.lsc"), util("with extra")).unwrap();
    build(&directory, &home, &set, "with extra", 4);
    let reopened = watch_log(&home);
    let again = opened_folders(&reopened, "the build's files changed");
    assert_eq!(again, folders, "the watch did not open again for the new file: {reopened}");
    assert_eq!(
        inotify_fds(&pid),
        folders,
        "the old watch was not closed: {reopened}\n{}",
        server_logs(&home)
    );

    // An edit after it is seen as before.
    std::fs::write(directory.join("util/util.lsc"), util("after")).unwrap();
    build(&directory, &home, &set, "after", 5);
    let after = last_watch_line(&home);
    assert!(after.contains("watch_changed=1 "), "the edit after the new file: {after}");
    assert!(after.contains("watch_missed=0 "), "the edit after the new file: {after}");
    assert_eq!(server_pid(&directory, &home, &set), pid, "one server served every build");

    // Stopped: no process left, and nothing missed.
    let stopped = lsc(&directory, &home, &["server", "stop", "--all"], &[]);
    assert!(stopped.status.success(), "stop failed: {}", text(&stopped.stderr));
    assert!(gone(&pid), "the stopped server {pid} still runs");
    let logs = server_logs(&home);
    assert!(!logs.contains("the daemon watch missed"), "the watch missed a file: {logs}");
    let all = watch_log(&home);
    assert!(!all.contains("missed by watch"), "the watch missed a file: {all}");
    assert!(!all.contains("watch degraded"), "the watch degraded: {all}");
}

#[test]
fn without_the_daemon_shadow_no_watch_opens() {
    let (directory, home, _guard) = setup("unwatched");
    build(&directory, &home, &[], "hello", 1);
    std::fs::write(directory.join("util/util.lsc"), util("hello again")).unwrap();
    build(&directory, &home, &[], "hello again", 2);
    let pid = server_pid(&directory, &home, &[]);
    assert_eq!(inotify_fds(&pid), 0, "a watch opened with the shadow off: {}", server_logs(&home));
    assert!(watch_log(&home).is_empty(), "a watch log with the shadow off: {}", watch_log(&home));
    let stopped = lsc(&directory, &home, &["server", "stop", "--all"], &[]);
    assert!(stopped.status.success(), "stop failed: {}", text(&stopped.stderr));
    assert!(gone(&pid), "the stopped server {pid} still runs");
}
