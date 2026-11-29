//! lsc2's diagnostics log (compiler/lsc2/diag_log.lsc,
//! docs/a2-diagnostics-log.md): each case runs lsc2 in a directory set up
//! for it and holds what it prints and the log it leaves to what the case
//! expects. Its comparisons with the Rust lsc's log, byte for byte, went
//! with the Rust lsc's sources. Standard error is read
//! without its `help:` lines: tests/compiler_lsc2_n13_tools.rs holds lsc2 to
//! those, and the log keeps none.

#[path = "support/lsc2.rs"]
mod shared_lsc2;

#[path = "support/leading_dot.rs"]
mod leading_dot;

#[path = "support/json.rs"]
mod json;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use shared_lsc2::cpu_limit::{CheckedOutput, CheckedStatus};
use shared_lsc2::lsc2;

const UNKNOWN_METHOD: &str = "fn main[log]():\n  s = \"abc\"\n  print(s.toUpperCase())\n  print(s)\n";

/// One command of a case: its arguments, and the environment it changes,
/// a `None` value removing the variable.
struct Step {
    args: Vec<String>,
    env: Vec<(String, Option<String>)>,
    /// Whether it runs in the repository, as `lsc2 caps` must for now to
    /// find the node runtime, rather than in the case's directory.
    in_repository: bool,
}

fn step(args: &[&str]) -> Step {
    Step { args: args.iter().map(|a| a.to_string()).collect(), env: Vec::new(), in_repository: false }
}

/// `caps --target node <dir>/<file>`, run in the repository.
fn caps(dir_file: &str) -> Step {
    let mut s = step(&["caps", "--target", "node", dir_file]);
    s.in_repository = true;
    s
}

fn step_env(args: &[&str], env: &[(&str, Option<&str>)]) -> Step {
    let mut s = step(args);
    s.env = env.iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).collect();
    s
}

/// A case's directory.
fn workspace(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("compiler-lsc2-diag-log")
        .join(format!("{name}-{}", std::process::id()))
}

/// `program` in `dir` with the log at `dir/log/d.jsonl`, no caller label,
/// no node-gap warnings, and the
/// step's environment.
fn command(program: &Path, dir: &Path, step: &Step) -> Command {
    let mut cmd = Command::new(program);
    let args = step.args.iter().map(|a| a.replace("$DIR", dir.to_str().unwrap()));
    cmd.current_dir(if step.in_repository { Path::new(env!("CARGO_MANIFEST_DIR")) } else { dir })
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", dir.join("log/d.jsonl"))
        .env("LSC_NODE_GAPS", "off")
        .env_remove("LSC_AGENT")
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("LSC_DIAGNOSTICS_LOG_MAX_BYTES");
    for (name, value) in &step.env {
        match value {
            Some(value) => cmd.env(name, value.replace("$DIR", dir.to_str().unwrap())),
            None => cmd.env_remove(name),
        };
    }
    cmd
}

/// What one run of a case left: each step's status and output, then each
/// listed file's mode and text, records with their `time` as `T`.
#[derive(Debug, PartialEq)]
struct Ran {
    steps: Vec<(Option<i32>, String, String)>,
    files: Vec<(String, Option<u32>, String)>,
}

/// `text` with each record's `"time":<digits>` as `"time":T`, once the
/// digits are checked to be Unix seconds from this test run.
fn timeless(text: &str) -> String {
    static STARTED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let seconds = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let started = *STARTED.get_or_init(|| seconds().saturating_sub(7200));
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\"time\":") {
        let after = at + "\"time\":".len();
        out.push_str(&rest[..after]);
        let digits = rest[after..].bytes().take_while(u8::is_ascii_digit).count();
        let time: u64 = rest[after..after + digits].parse().unwrap_or(0);
        assert!(
            (started..=seconds() + 1).contains(&time),
            "a time that is no Unix seconds of this run: {text}"
        );
        out.push('T');
        rest = &rest[after + digits..];
    }
    out.push_str(rest);
    out
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Standard error without its `help:` lines.
fn helpless(bytes: &[u8]) -> String {
    text(bytes).lines().filter(|l| !l.starts_with("  help: ")).map(|l| format!("{l}\n")).collect()
}

/// Runs a case with `program`: `setup` fills a fresh `dir`, then each step
/// runs in turn; `files` are read after, relative to `dir`, each with its
/// mode as `symlink_metadata` gives it.
fn run(program: &Path, name: &str, setup: &dyn Fn(&Path), steps: &[Step], files: &[&str]) -> Ran {
    let dir = workspace(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    setup(&dir);
    let mut ran = Ran { steps: Vec::new(), files: Vec::new() };
    for s in steps {
        let output: Output = command(program, &dir, s).checked_output();
        ran.steps.push((output.status.code(), text(&output.stdout), helpless(&output.stderr)));
    }
    for file in files {
        let path = dir.join(file);
        let mode = std::fs::symlink_metadata(&path).ok().map(|m| m.permissions().mode() & 0o7777);
        let content = timeless(&text(&std::fs::read(&path).unwrap_or_default()));
        ran.files.push((file.to_string(), mode, content));
    }
    ran
}

/// The case run with lsc2: what it left.
fn lsc2_case(name: &str, setup: &dyn Fn(&Path), steps: &[Step], files: &[&str]) -> Ran {
    let ran = run(lsc2(), name, setup, steps, files);
    let _ = std::fs::remove_dir_all(workspace(name));
    ran
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn private_dir(dir: &Path, name: &str) {
    std::fs::create_dir_all(dir.join(name)).unwrap();
    std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(0o700)).unwrap();
}

const LOG: &[&str] = &["log/d.jsonl", "log"];

#[test]
fn a_success_after_failures_records_the_fix_once() {
    let setup = |dir: &Path| {
        write(dir, "main.lsc", UNKNOWN_METHOD);
        write(dir, "other.lsc", "fn main[log]():\n  print(1)\n");
        write(dir, "fixed.lsc", &UNKNOWN_METHOD.replace("s.toUpperCase()", "s"));
    };
    // The fix: `cp` replaces main.lsc between steps.
    let fix = |dir: &Path| {
        std::fs::copy(dir.join("fixed.lsc"), dir.join("main.lsc")).unwrap();
    };
    // A success with no failure before it writes nothing; two failures,
    // then a success, then a second success that writes nothing.
    let (_, log) = fix_case(lsc2(), &setup, &fix);
    assert!(log.contains("\"fixed\":{"), "{log}");
}

/// The fix case of `a_success_after_failures_records_the_fix_once` with
/// `program`: the outputs, then the log.
fn fix_case(program: &Path, setup: &dyn Fn(&Path), fix: &dyn Fn(&Path)) -> (Vec<String>, String) {
    let dir = workspace("fix");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    setup(&dir);
    let mut outputs = Vec::new();
    let mut go = |args: &[&str]| {
        let o = command(program, &dir, &step(args)).checked_output();
        outputs.push(format!("{:?} {} {}", o.status.code(), text(&o.stdout), helpless(&o.stderr)));
    };
    go(&["check", "--dev", "other.lsc"]);
    go(&["check", "--dev", "main.lsc"]);
    go(&["check", "--dev", "main.lsc"]);
    fix(&dir);
    go(&["check", "--dev", "main.lsc"]);
    go(&["check", "--dev", "main.lsc"]);
    go(&["check", "main.lsc"]);
    let log = timeless(&text(&std::fs::read(dir.join("log/d.jsonl")).unwrap_or_default()));
    let _ = std::fs::remove_dir_all(&dir);
    (outputs, log)
}

#[test]
fn concurrent_processes_write_whole_lines() {
    let dir = workspace("concurrent");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir, "main.lsc", UNKNOWN_METHOD);
    let children: Vec<_> = (0..20)
        .map(|_| {
            command(lsc2(), &dir, &step(&["check", "--dev", "main.lsc"]))
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(!child.wait().unwrap().success());
    }
    let log = text(&std::fs::read(dir.join("log/d.jsonl")).unwrap());
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 20, "{log}");
    let mut compile_ids = std::collections::BTreeSet::new();
    let mut root_ids = std::collections::BTreeSet::new();
    let mut comparable = |line: &str| {
        // Keep the timestamp validation and parse each whole line strictly.
        timeless(line);
        let record = json::parse(line).unwrap_or_else(|error| panic!("{error}: {line}"));
        for name in ["compile_id", "root_compile_id"] {
            let id = record.get(name).and_then(json::Json::as_str).expect(name);
            assert!(!id.is_empty(), "empty `{name}` in {record:?}");
            if name == "compile_id" {
                compile_ids.insert(id.to_owned());
            } else {
                root_ids.insert(id.to_owned());
            }
        }
        match record {
            json::Json::Object(members) => json::Json::Object(
                members
                    .into_iter()
                    .filter(|(name, _)| !matches!(name.as_str(), "time" | "compile_id" | "root_compile_id"))
                    .collect(),
            ),
            other => panic!("not an object: {other:?}"),
        }
    };
    let first = comparable(lines[0]);
    assert!(lines.iter().all(|line| comparable(line) == first), "{log}");
    assert_eq!(compile_ids.len(), 20, "{log}");
    assert_eq!(root_ids.len(), 20, "{log}");
    // Each process wrote the same error payload with its own opaque request IDs.
    assert_eq!(first.get("kind").and_then(json::Json::as_str), Some("unknown method `_` for `_`"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unlocked_appender_beside_lsc2_loses_no_record() {
    // An older lsc appends to the log with O_APPEND and takes no lock.
    // This test process plays it: a thread appends by path, and only once
    // its first line is in are the 20 lsc2 processes started; it makes
    // its last append after it is told they have all exited. So its
    // appends bracket every lsc2 write, checked below by where the lines
    // fall, and every line of both survives whole.
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = workspace("unlocked-appender");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir, "main.lsc", UNKNOWN_METHOD);
    private_dir(&dir, "log");
    let log_path = dir.join("log/d.jsonl");
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let (ready, started) = std::sync::mpsc::channel();
    let appender = {
        let stop = stop.clone();
        let log_path = log_path.clone();
        std::thread::spawn(move || {
            let mut n = 0usize;
            loop {
                let last = stop.load(Ordering::SeqCst);
                let mut file = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .mode(0o600)
                    .open(&log_path)
                    .unwrap();
                file.write_all(format!("{{\"old\":{n}}}\n").as_bytes()).unwrap();
                n += 1;
                if n == 1 {
                    ready.send(()).unwrap();
                }
                if last {
                    return n;
                }
                // Paced, so the log stays far below its 8 MiB rotation limit.
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
        })
    };
    started.recv().unwrap();
    let children: Vec<_> = (0..20)
        .map(|_| {
            command(lsc2(), &dir, &step(&["check", "--dev", "main.lsc"]))
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(!child.wait().unwrap().success());
    }
    stop.store(true, Ordering::SeqCst);
    let old_lines = appender.join().unwrap();
    let log = text(&std::fs::read(&log_path).unwrap());
    let lines: Vec<&str> = log.lines().collect();
    let is_record = |l: &str| l.contains("\"kind\":\"unknown method `_` for `_`\"");
    let is_old = |l: &str| l.starts_with("{\"old\":");
    let records = lines.iter().filter(|l| is_record(l)).count();
    let old: Vec<&&str> = lines.iter().filter(|l| is_old(l)).collect();
    assert_eq!(records, 20, "{log}");
    assert_eq!(old.len(), old_lines, "{log}");
    assert!(old.iter().all(|l| l.ends_with('}') && l.matches('{').count() == 1), "{log}");
    assert_eq!(lines.len(), 20 + old_lines, "{log}");
    // The appends bracket the records: one before the first, one after
    // the last.
    let first_record = lines.iter().position(|l| is_record(l)).unwrap();
    let last_record = lines.iter().rposition(|l| is_record(l)).unwrap();
    assert!(lines.iter().position(|l| is_old(l)).unwrap() < first_record, "{log}");
    assert!(lines.iter().rposition(|l| is_old(l)).unwrap() > last_record, "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rotation's lock, `<log>.lock` (compiler/lsc2/diag_log.lsc,
/// `diagRotate`), against a log already full: a FIFO at its name, a lock
/// another process holds and lets go, and one it never lets go. Linux
/// only: lsc2 holding the lock file open is read from /proc.
#[cfg(target_os = "linux")]
mod rotation_lock {
    use super::*;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    use std::process::{Child, ExitStatus};
    use std::time::{Duration, Instant};

    /// Linux's `struct flock`.
    #[repr(C)]
    struct Flock {
        l_type: i16,
        l_whence: i16,
        l_start: i64,
        l_len: i64,
        l_pid: i32,
    }

    unsafe extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }

    const F_SETLK: i32 = 6;
    const F_WRLCK: i16 = 1;
    const F_UNLCK: i16 = 2;
    const FULL: &str = "{\"full\":1}\n";

    /// Takes (`F_WRLCK`) or gives back (`F_UNLCK`) the record lock of the
    /// first byte, the one lsc2's `timingsLock` tries for.
    fn set_lock(file: &std::fs::File, kind: i16) {
        let mut lock = Flock { l_type: kind, l_whence: 0, l_start: 0, l_len: 1, l_pid: 0 };
        let got = unsafe { fcntl(file.as_raw_fd(), F_SETLK, &mut lock as *mut Flock) };
        assert_eq!(got, 0, "fcntl: {}", std::io::Error::last_os_error());
    }

    /// A case's directory with a log past its limit of 8 bytes.
    fn full_log(name: &str) -> PathBuf {
        let dir = workspace(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir, "main.lsc", UNKNOWN_METHOD);
        private_dir(&dir, "log");
        let log = dir.join("log/d.jsonl");
        std::fs::write(&log, FULL).unwrap();
        std::fs::set_permissions(&log, std::fs::Permissions::from_mode(0o600)).unwrap();
        dir
    }

    fn spawn_check(dir: &Path) -> Child {
        command(lsc2(), dir, &step(&["check", "--dev", "main.lsc"]))
            .env("LSC_DIAGNOSTICS_LOG_MAX_BYTES", "8")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// The child's exit, or `None`, the child killed, if it runs past `limit`.
    fn exit_within(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
        let start = Instant::now();
        while start.elapsed() < limit {
            if let Some(status) = child.try_wait().unwrap() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = child.kill();
        let _ = child.wait();
        None
    }

    /// Whether process `pid` has a descriptor open on a file named `name`.
    fn holds_open(pid: u32, name: &str) -> bool {
        let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { return false };
        fds.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to.ends_with(name)))
    }

    fn read(path: PathBuf) -> String {
        text(&std::fs::read(path).unwrap())
    }

    const RECORD: &str = "\"kind\":\"unknown method `_` for `_`\"";

    #[test]
    fn a_fifo_at_the_lock_path_does_not_hang_a_rotation() {
        let dir = full_log("fifo-lock");
        let made = Command::new("mkfifo").arg(dir.join("log/d.jsonl.lock")).checked_status();
        assert!(made.success());
        let mut child = spawn_check(&dir);
        let status = exit_within(&mut child, Duration::from_secs(30));
        assert!(status.is_some_and(|s| !s.success()), "lsc2 hung on a FIFO at the lock path");
        // With no lock to be had, the rotation goes on unlocked.
        assert_eq!(read(dir.join("log/d.jsonl.1")), FULL);
        let log = read(dir.join("log/d.jsonl"));
        assert!(log.lines().count() == 1 && log.contains(RECORD), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rotation_waits_for_the_lock_and_checks_the_log_again() {
        let dir = full_log("lock-wait");
        let log_path = dir.join("log/d.jsonl");
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(dir.join("log/d.jsonl.lock"))
            .unwrap();
        set_lock(&lock, F_WRLCK);
        let mut child = spawn_check(&dir);
        // lsc2 opens the lock file once it found the log full, then tries
        // the lock every 10 ms for half a second.
        let start = Instant::now();
        while !holds_open(child.id(), "d.jsonl.lock") {
            assert!(child.try_wait().unwrap().is_none(), "lsc2 ended before it opened the lock");
            assert!(start.elapsed() < Duration::from_secs(60), "lsc2 never opened the lock");
            std::thread::sleep(Duration::from_millis(1));
        }
        // Another writer's rotation, done while lsc2 waits: the full log
        // to `.1`, and a new log below the limit.
        std::fs::rename(&log_path, dir.join("log/d.jsonl.1")).unwrap();
        std::fs::write(&log_path, "{}\n").unwrap();
        std::fs::set_permissions(&log_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        set_lock(&lock, F_UNLCK);
        let status = exit_within(&mut child, Duration::from_secs(60));
        assert!(status.is_some_and(|s| !s.success()));
        // Under the lock, lsc2 found the new log below its limit and left
        // it: the archive is still the full log.
        assert_eq!(read(dir.join("log/d.jsonl.1")), FULL);
        let log = read(log_path);
        assert!(log.starts_with("{}\n") && log.lines().count() == 2 && log.contains(RECORD), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lock_held_past_half_a_second_lets_the_rotation_go_on_unlocked() {
        let dir = full_log("lock-held");
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(dir.join("log/d.jsonl.lock"))
            .unwrap();
        set_lock(&lock, F_WRLCK);
        let mut child = spawn_check(&dir);
        let start = Instant::now();
        let status = exit_within(&mut child, Duration::from_secs(60));
        let took = start.elapsed();
        assert!(status.is_some_and(|s| !s.success()), "lsc2 waited on the lock without end");
        // It tried the lock for about half a second before giving up.
        assert!(took >= Duration::from_millis(450), "{took:?}");
        assert_eq!(read(dir.join("log/d.jsonl.1")), FULL);
        let log = read(dir.join("log/d.jsonl"));
        assert!(log.lines().count() == 1 && log.contains(RECORD), "{log}");
        set_lock(&lock, F_UNLCK);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_summary_counts_kinds_guesses_and_fixes() {
    let setup = |dir: &Path| {
        write(dir, "eq.lsc", "fn main[log]():\n  x = 1\n  if x === 1: print(x)\n");
        write(dir, "main.lsc", UNKNOWN_METHOD);
        write(dir, "fixed.lsc", &UNKNOWN_METHOD.replace("s.toUpperCase()", "s"));
        write(dir, "warn.lsc", "fn read_value() -> int: 7\n\nfn main[log]():\n  print(read_value())\n");
        write(dir, "print.lsc", "fn main[log]():\n  print(1)\n");
    };
    // print.lsc fails as a prod build and then passes as a dev one: a fix.
    let mut steps = vec![
        step(&["check", "--dev", "eq.lsc"]),
        step(&["check", "--dev", "main.lsc"]),
        step(&["check", "--dev", "main.lsc"]),
        step(&["check", "--dev", "warn.lsc"]),
        caps("$DIR/main.lsc"),
        step(&["check", "--dev", "fixed.lsc"]),
        step(&["check", "print.lsc"]),
        step(&["check", "--dev", "print.lsc"]),
    ];
    for args in [
        &["diagnostics", "summary"][..],
        &["diagnostics", "summary", "--top", "1"],
        &["diagnostics", "summary", "--top", "0"],
        &["diagnostics", "summary", "--top", "+2"],
        &["diagnostics", "summary", "--top", "18446744073709551615"],
        &["diagnostics", "summary", "--top", "18446744073709551616"],
        &["diagnostics", "summary", "--top", "x"],
        &["diagnostics", "summary", "--top"],
        &["diagnostics", "summary", "--top", "1", "2"],
        &["diagnostics", "summary", "x"],
        &["diagnostics", "path"],
        &["diagnostics", "path", "x"],
        &["diagnostics"],
        &["diagnostics", "nope"],
    ] {
        steps.push(step(args));
    }
    steps.push(step_env(&["diagnostics", "path"], &[("LSC_DIAGNOSTICS_LOG", Some("off"))]));
    steps.push(step_env(&["diagnostics", "summary"], &[("LSC_DIAGNOSTICS_LOG", Some("off"))]));
    steps.push(step_env(
        &["diagnostics", "path"],
        &[("LSC_DIAGNOSTICS_LOG", Some("")), ("XDG_STATE_HOME", Some("relative")), ("HOME", Some("/h/"))],
    ));
    steps.push(step_env(
        &["diagnostics", "path"],
        &[("LSC_DIAGNOSTICS_LOG", None), ("XDG_STATE_HOME", Some("/x/")), ("HOME", Some("/h"))],
    ));
    steps.push(step_env(
        &["diagnostics", "path"],
        &[("LSC_DIAGNOSTICS_LOG", None), ("XDG_STATE_HOME", None), ("HOME", Some(""))],
    ));
    let ran = lsc2_case("summary", &setup, &steps, LOG);
    assert!(ran.files[0].2.contains("\"fixed\":{"), "no fix in the summary's log: {}", ran.files[0].2);
    assert!(ran.steps.iter().any(|s| s.1.contains("fixes:\n  ")), "no fix in the summary");
}

#[test]
fn token_like_text_is_redacted_from_excerpts_and_fixes() {
    let token = "sk-proj-4f9aQ2bX7cLm0pR8sT3vW6yZ";
    let source = format!("fn main[log]():\n  s = \"{token}\"\n  print(s.toUpperCase()) // {token}\n");
    let fixed = source.replace("s.toUpperCase()", "s");
    let setup = move |dir: &Path| {
        write(dir, "main.lsc", &source);
        write(dir, "fixed.lsc", &fixed);
    };
    let log = redact_case(lsc2(), &setup);
    assert!(!log.contains(token), "{log}");
}

fn redact_case(program: &Path, setup: &dyn Fn(&Path)) -> String {
    let dir = workspace("redact");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    setup(&dir);
    assert!(
        !command(program, &dir, &step(&["check", "--dev", "main.lsc"])).checked_output().status.success()
    );
    std::fs::copy(dir.join("fixed.lsc"), dir.join("main.lsc")).unwrap();
    assert!(command(program, &dir, &step(&["check", "--dev", "main.lsc"])).checked_output().status.success());
    let log = timeless(&text(&std::fs::read(dir.join("log/d.jsonl")).unwrap()));
    let _ = std::fs::remove_dir_all(&dir);
    log
}

/// An override that is not UTF-8: lsc2, which reads the value with U+FFFD,
/// logs nothing and makes no directory (☑️), rather than write to a name
/// with U+FFFD in it.
#[test]
fn a_path_that_is_no_utf8_logs_nothing_in_lsc2() {
    use std::os::unix::ffi::OsStrExt;
    let dir = workspace("no-utf8");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write(&dir, "main.lsc", UNKNOWN_METHOD);
    let mut cmd = command(lsc2(), &dir, &step(&["check", "--dev", "main.lsc"]));
    cmd.env("LSC_DIAGNOSTICS_LOG", dir.join(std::ffi::OsStr::from_bytes(b"\xff/d.jsonl")));
    assert!(!cmd.checked_output().status.success());
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from("main.lsc")]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `diagnostics summary` at a log path that is not UTF-8: lsc2, whose path
/// has U+FFFD there, stands aside (☑️) rather than count another file's.
#[test]
fn a_summary_at_a_path_that_is_no_utf8_stands_aside_in_lsc2() {
    use std::os::unix::ffi::OsStrExt;
    let dir = workspace("no-utf8-summary");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    private_dir(&dir, "log");
    std::fs::write(
        dir.join(std::ffi::OsStr::from_bytes(b"log/\xff.jsonl")),
        "{\"outcome\":\"error\",\"kind\":\"k\"}\n",
    )
    .unwrap();
    let mut cmd = command(lsc2(), &dir, &step(&["diagnostics", "summary"]));
    cmd.env("LSC_DIAGNOSTICS_LOG", dir.join(std::ffi::OsStr::from_bytes(b"log/\xff.jsonl")));
    let output = cmd.checked_output();
    let _ = std::fs::remove_dir_all(&dir);
    let path = format!("{}/log/\u{fffd}.jsonl", dir.display());
    assert_eq!(
        (output.status.code(), text(&output.stdout), text(&output.stderr)),
        (
            Some(2),
            format!(
                "{path}: stands aside: the log path has U+FFFD, which may stand for bytes that are not UTF-8\n"
            ),
            String::new()
        ),
    );
}

/// Each log file is read as text on its own, so a character split between
/// the two is two U+FFFD in the summary.
#[test]
fn the_summary_reads_each_file_on_its_own() {
    let setup = |dir: &Path| {
        private_dir(dir, "log");
        std::fs::write(dir.join("log/d.jsonl.1"), b"{\"outcome\":\"error\",\"kind\":\"k\",\"caller\":\"\xc3")
            .unwrap();
        std::fs::write(dir.join("log/d.jsonl"), b"\xa9\"}\n").unwrap();
    };
    let ran = lsc2_case("split", &setup, &[step(&["diagnostics", "summary"])], LOG);
    assert!(ran.steps[0].1.contains("\u{fffd}\u{fffd} 1"), "{}", ran.steps[0].1);
}

/// Each leading-dot mistake's record carries `code: leading-dot` in lsc2's
/// log (docs/a2-diagnostics-log.md, "Codes"), from a check and from a
/// build, and no other error's does; the summary counts them.
#[test]
fn leading_dot_mistakes_log_their_code() {
    let coded = leading_dot::coded();
    for (name, source, _) in coded.iter().chain(&leading_dot::uncoded()) {
        let setup = |dir: &Path| write(dir, "main.lsc", source);
        let steps = [
            step(&["check", "--dev", "main.lsc"]),
            step(&["check", "--dev", "main.lsc"]),
            step(&["diagnostics", "summary"]),
        ];
        let ran = lsc2_case(&format!("code-{name}"), &setup, &steps, LOG);
        let is_coded = coded.iter().any(|(n, ..)| n == name);
        let log = &ran.files[0].2;
        assert_eq!(log.contains("\"code\":\"leading-dot\""), is_coded, "{name}: {log}");
        let summary = &ran.steps[2].1;
        assert_eq!(summary.contains("leading-dot  "), is_coded, "{name}: {summary}");
    }
    // A build's record carries it too.
    let source = &coded[0].1;
    let setup = |dir: &Path| write(dir, "main.lsc", source);
    let ran = lsc2_case("code-build", &setup, &[step(&["build", "--dev", "main.lsc", "-o", "program"])], LOG);
    assert!(ran.files[0].2.contains("\"command\":\"build\""), "{}", ran.files[0].2);
    assert!(ran.files[0].2.contains("\"code\":\"leading-dot\""), "{}", ran.files[0].2);
}
