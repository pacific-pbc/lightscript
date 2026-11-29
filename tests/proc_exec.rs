//! `proc.exec(path, args: [...], env:, inherit:, unset:, default_signals:)`: this
//! process runs another program in its own place, execve(2)
//! (docs/reference.md, "Processes", item 11). Asked for by a LightScript
//! port of a gate tool, whose admission execs its command so the
//! command keeps the pid its records name.
//!
//! 1. The program keeps its pid and process group, and gets descriptors 0
//!    to 2 only: one the program inherited above 2, and the runtime's own,
//!    are closed.
//! 2. It starts as a child of `proc.start` would: no signal blocked or
//!    ignored that the program did not start with ignored, even where the
//!    program held `signals`, and its standard descriptors blocking again,
//!    though the program wrote both through `stdio` Streams first, which
//!    made them nonblocking.
//! 3. `env:`, `inherit:` (true and a list) and `unset:` work as
//!    for `proc.start`.
//! 4. A failed exec is an `IoError` that names `proc.exec "<path>"`, and
//!    the program carries on as it was: its signals still captured,
//!    SIGPIPE still ignored, and its `stdio` Streams still working, in
//!    the modes they had, though stdout and stderr share one pipe. A
//!    bare name is searched on the new environment's PATH, and its errors
//!    name no child.
//! 5. A narrowed `proc` refuses another program; an armed cleanup refuses
//!    the exec.
//! 6. It needs `proc`, `stdio` (the new program gets this program's
//!    standard streams, as `terminal: true` gives them) and `env` for
//!    `inherit:`, and a wait; node refuses it at compile time; macOS
//!    arm64 builds it (cross-built only here).

#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::raw::c_int;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

unsafe extern "C" {
    fn signal(signal: c_int, handler: usize) -> usize;
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_exec")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `lsc` in `dir`, with a cache of its own.
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .args(args)
        .current_dir(dir)
        .env("XDG_CACHE_HOME", dir.join(".cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// `source` as `dir/main`, a dev build (`print` works only there), for
/// `target` when one is given.
fn build(dir: &Path, source: &str, target: Option<&str>) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let mut args = vec!["build", "--dev"];
    if let Some(target) = target {
        args.extend(["--target", target]);
    }
    args.extend(["main.lsc", "-o", "main"]);
    let out = lsc(dir, &args);
    assert!(out.status.success(), "lsc build: {}\n{source}", text(&out.stderr));
    dir.join("main")
}

/// Runs `exe` in `dir` with `env` alone, SIGHUP, SIGINT, SIGQUIT, SIGPIPE
/// and SIGTERM at their defaults (the mask as the test runner's), in a
/// process group of its own, and the file `extra` open
/// on descriptor 5 (not close-on-exec) when one is given. Returns its pid
/// and its output; fails after 30 seconds.
fn run(dir: &Path, exe: &Path, env: &[(&str, &str)], extra: Option<&Path>) -> (u32, Output) {
    let mut command = Command::new(exe);
    command.env_clear().envs(env.iter().copied());
    run_command(dir, command, extra)
}

/// `run`'s start of `command`, as built.
fn run_command(dir: &Path, mut command: Command, extra: Option<&Path>) -> (u32, Output) {
    command.current_dir(dir);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.process_group(0);
    let held = extra.map(|path| std::fs::File::open(path).unwrap());
    let raw = held.as_ref().map(std::os::fd::AsRawFd::as_raw_fd);
    unsafe {
        command.pre_exec(move || {
            for number in [1, 2, 3, 13, 15] {
                signal(number, 0);
            }
            if let Some(fd) = raw
                && libc_dup2(fd, 5) < 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = command.spawn().unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(30)) {
        Ok(out) => (pid, out),
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 30 seconds");
        }
    }
}

unsafe extern "C" {
    #[link_name = "dup2"]
    fn libc_dup2(from: c_int, to: c_int) -> c_int;
}

/// Holds `signals` (so the runtime blocks and captures SIGHUP, SIGINT and
/// SIGTERM) and writes standard output and error first through `stdio`
/// Streams, which turns their descriptors nonblocking, then execs the
/// probe its argument names, directly, so the probe's own /proc/self is
/// the program's: `stat` (its pid and process group), `fds` (its open
/// descriptors: `ls` opens /proc/self/fd as the lowest free one), `masks`
/// (its blocked and ignored signals) or `flags` (its standard
/// descriptors' file status flags).
const KEEPS: &str = r#"
fn main[proc, signals, args, stdio, log]():
  _ <= stdio.output.write(f'before ${proc.selfPid()}\n'.bytes())
  _ <= stdio.error.write("to stderr\n".bytes())
  probe = args.list().get(0) ?: ""
  let path = "/bin/cat"
  let probe_args = ["/proc/self/stat"]
  if probe == "fds":
    now path = "/bin/ls"
    now probe_args = ["/proc/self/fd"]
  elif probe == "masks":
    now path = "/bin/grep"
    now probe_args = ["-E", "^Sig(Blk|Ign):", "/proc/self/status"]
  elif probe == "flags":
    now path = "/bin/grep"
    now probe_args = ["^flags", "/proc/self/fdinfo/0", "/proc/self/fdinfo/1", "/proc/self/fdinfo/2"]
  failed <= proc.exec(path, args: probe_args)
  print(f'exec failed: ${failed.message}')
"#;

/// The probe's output, after the program's own `before` line.
fn probe(dir: &Path, exe: &Path, which: &str, extra: Option<&Path>) -> (u32, String) {
    let mut command = Command::new(exe);
    command.arg(which);
    let (pid, out) = run_command(dir, command, extra);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{which}: {:?}\n{stdout}{}", out.status, text(&out.stderr));
    assert!(text(&out.stderr).contains("to stderr"), "{}", text(&out.stderr));
    let rest = stdout
        .strip_prefix(&format!("before {pid}\n"))
        .unwrap_or_else(|| panic!("{which}: no `before {pid}` line first:\n{stdout}"));
    assert!(!rest.contains("exec failed"), "{which}: {rest}");
    (pid, rest.to_string())
}

#[cfg(target_os = "linux")]
#[test]
fn exec_keeps_the_pid_and_group_and_resets_signals_and_descriptors() {
    let dir = fresh("keeps");
    let exe = build(&dir, KEEPS, None);
    let extra = dir.join("extra.txt");
    std::fs::write(&extra, "x").unwrap();

    // /proc/self/stat: "pid (comm) state ppid pgrp ..."; comm is "cat".
    let (pid, stat) = probe(&dir, &exe, "stat", None);
    let fields: Vec<&str> = stat.split(' ').collect();
    assert_eq!(fields.first().copied(), Some(pid.to_string().as_str()), "the exec kept the pid: {stat}");
    assert_eq!(fields.get(1).copied(), Some("(cat)"), "{stat}");
    assert_eq!(fields.get(4).copied(), Some(pid.to_string().as_str()), "the exec kept the group: {stat}");

    // Descriptor 5, inherited, and the runtime's own are closed: `ls`
    // opens its directory as 3, the lowest free descriptor.
    let (_, fds) = probe(&dir, &exe, "fds", Some(&extra));
    assert_eq!(fds, "0\n1\n2\n3\n", "only 0 to 2 crossed the exec");

    // The masks are those of the same probe started directly, as a
    // child the harness starts the same way.
    let (_, masks) = probe(&dir, &exe, "masks", None);
    let mut direct = Command::new("/bin/grep");
    direct.args(["-E", "^Sig(Blk|Ign):", "/proc/self/status"]);
    let (_, baseline) = run_command(&dir, direct, None);
    assert_eq!(masks, text(&baseline.stdout), "no signal blocked or ignored that the start did not give");

    let (_, flags) = probe(&dir, &exe, "flags", None);
    let lines: Vec<&str> = flags.lines().collect();
    assert_eq!(lines.len(), 3, "{flags}");
    for line in lines {
        let octal = line.rsplit(['\t', ' ', ':']).next().unwrap_or("");
        let value = u32::from_str_radix(octal.trim(), 8).unwrap_or_else(|_| panic!("{line}"));
        assert_eq!(value & 0o4000, 0, "a standard descriptor is blocking again: {line}");
    }
}

/// A signal sent to the new program takes its default action: the exec
/// left no capture behind, though the program held `signals`.
#[test]
fn a_signal_after_the_exec_takes_its_default() {
    let dir = fresh("term");
    let exe = build(
        &dir,
        r#"
fn main[proc, signals, stdio, log]():
  failed <= proc.exec("/bin/sh", args: ["-c", "kill -TERM $$; sleep 5; echo survived"])
  print(f'exec failed: ${failed.message}')
"#,
        None,
    );
    let (_, out) = run(&dir, &exe, &[], None);
    assert_eq!(out.status.signal(), Some(15), "{:?}: {}", out.status, text(&out.stdout));
    assert_eq!(text(&out.stdout), "");
}

/// `env:` alone is the whole environment; `inherit: true` starts from the
/// program's, less `unset:`, plus `env:`; an `inherit:` list passes only
/// the names it holds.
const ENVIRONMENT: &str = r#"
fn main[proc, env, args, stdio, log]():
  mode = args.list().get(0) ?: ""
  if mode == "alone":
    failed <= proc.exec("/usr/bin/env", args: [], env: ["A=1", "B=2"])
    print(failed.message)
  elif mode == "inherit":
    failed <= proc.exec("/usr/bin/env", args: [], inherit: true, unset: ["DROP"], env: ["B=2"])
    print(failed.message)
  elif mode == "with":
    failed <= withExec[proc, env.with(["KEEP=changed"]), stdio]()
    print(failed.message)
  elif mode == "with-list":
    failed <= withListExec[proc, env.with(["KEEP=changed"]), stdio]()
    print(failed.message)
  else:
    failed <= proc.exec("/usr/bin/env", args: [], inherit: ["KEEP"], env: ["B=2"])
    print(failed.message)

// Under an `env.with` link, `inherit:` gives the new program
// the link's entries, never the real ones, as for a start.
fn withExec[proc, env, stdio]() -> IoError:
  failed <= proc.exec("/usr/bin/env", args: [], inherit: true, unset: ["DROP"])
  failed

fn withListExec[proc, env, stdio]() -> IoError:
  failed <= proc.exec("/usr/bin/env", args: [], inherit: ["KEEP"])
  failed
"#;

fn lines_sorted(out: &Output) -> Vec<String> {
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let mut lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    lines.sort();
    lines
}

#[test]
fn env_inherit_and_unset_work_as_for_a_start() {
    let dir = fresh("environment");
    let exe = build(&dir, ENVIRONMENT, None);
    let env = [("KEEP", "k"), ("DROP", "d"), ("B", "old")];
    let with = |mode: &str| {
        let mut command = Command::new(&exe);
        command.arg(mode).current_dir(&dir).env_clear().envs(env.iter().copied());
        command.stdin(Stdio::null()).output().unwrap()
    };
    assert_eq!(lines_sorted(&with("alone")), ["A=1", "B=2"]);
    assert_eq!(lines_sorted(&with("inherit")), ["B=2", "KEEP=k"]);
    assert_eq!(lines_sorted(&with("list")), ["B=2", "KEEP=k"]);
    // On main's `env.with`: the exec passes the link,
    // so the new program gets its entry, not the real one.
    assert_eq!(lines_sorted(&with("with")), ["B=old", "KEEP=changed"]);
    assert_eq!(lines_sorted(&with("with-list")), ["KEEP=changed"]);
}

/// A failed exec is an `IoError` naming `proc.exec "<path>"`, and the
/// program goes on as it was: a write to a child's closed pipe is an
/// `IoError` (SIGPIPE still ignored); its `stdio.output` Stream still
/// writes; and it still captures the SIGTERM a child then sends it.
const FAILS: &str = r#"
fn main[proc, signals, stdio, log]():
  _ <= stdio.output.write("streams\n".bytes())
  missing <= proc.exec("/no/such/program", args: [])
  print(missing.message)
  print(missing is NotFoundError)
  narrowed <= other[proc.only("/bin/true"), stdio]()
  print(narrowed.message)
  print(narrowed is SandboxError)
  p <= proc.start("/bin/true", args: [])
  if p is Process:
    _ <= p.wait()
    late <= p.stdin.write("x".bytes())
    print(late is IoError)
  wrote <= stdio.output.write("still mine\n".bytes())
  print(wrote is IoError)
  _ <= proc.output("/bin/sh", args: ["-c", "kill -TERM $PPID"], timeout_ms: 10000)
  event <= signals.next()
  print(event ?: "stopped")

fn other[proc, stdio]() -> IoError:
  failed <= proc.exec("/bin/sh", args: [])
  failed
"#;

#[test]
fn a_failed_exec_is_an_io_error_and_the_program_goes_on() {
    let dir = fresh("fails");
    let exe = build(&dir, FAILS, None);
    let (_, out) = run(&dir, &exe, &[], None);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}{}", out.status, text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "streams",
            "proc.exec \"/no/such/program\": not found",
            "true",
            lines.get(3).copied().unwrap_or("<missing>"),
            "true",
            "true",
            "still mine",
            "false",
            "term",
        ],
        "{stdout}"
    );
}

/// Started with SIGINT and SIGQUIT ignored, as a shell's background job
/// is, the program execs a probe of its ignored signals: without
/// `default_signals:` they stay ignored, as they would for a child; with
/// `default_signals: ["int", "quit"]` the probe gets them at their default.
const DEFAULTS: &str = r#"
fn main[proc, args, stdio, log]():
  probe = ["^SigIgn:", "/proc/self/status"]
  if (args.list().get(0) ?: "") == "reset":
    failed <= proc.exec("/bin/grep", args: probe, default_signals: ["int", "quit"])
    print(failed.message)
  else:
    failed <= proc.exec("/bin/grep", args: probe)
    print(failed.message)
"#;

#[cfg(target_os = "linux")]
#[test]
fn default_signals_resets_signals_the_program_started_with_ignored() {
    let dir = fresh("defaults");
    let exe = build(&dir, DEFAULTS, None);
    let ignored = |mode: &str| -> u64 {
        let mut command = Command::new(&exe);
        command.arg(mode).stdin(Stdio::null());
        unsafe {
            command.pre_exec(|| {
                for number in [1, 13, 15] {
                    signal(number, 0);
                }
                signal(2, 1);
                signal(3, 1);
                Ok(())
            });
        }
        let out = command.output().unwrap();
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "{mode}: {:?}: {stdout}{}", out.status, text(&out.stderr));
        let hex = stdout.trim().rsplit(['\t', ' ']).next().unwrap_or("");
        u64::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("{mode}: {stdout}"))
    };
    // Bit n - 1 for signal n: SIGINT 0x2, SIGQUIT 0x4.
    assert_eq!(ignored("keep") & 0x6, 0x6, "kept as a child would keep them");
    assert_eq!(ignored("reset") & 0x6, 0, "default_signals: gave both their default");
}

/// A failed exec puts each standard descriptor's mode back as it was read,
/// though stdout and stderr share one pipe (one open file): the program
/// wrote both as Streams, which made them nonblocking, and a child it
/// starts after the failed exec sees its stdout still nonblocking.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_exec_puts_a_shared_stdout_and_stderr_mode_back() {
    let dir = fresh("shared-modes");
    let exe = build(
        &dir,
        r#"
fn main[proc, stdio, log]():
  _ <= stdio.output.write("a\n".bytes())
  _ <= stdio.error.write("b\n".bytes())
  failed <= proc.exec("/no/such/program", args: [])
  _ <= stdio.output.write(f'${failed.message}\n'.bytes())
  out <= proc.output("/bin/sh", args: ["-c", "grep '^flags' /proc/$PPID/fdinfo/1"], timeout_ms: 10000)
  if out is ProcessOutput: _ <= stdio.output.write(out.stdout)
"#,
        None,
    );
    let (mut reader, writer) = std::io::pipe().unwrap();
    let mut command = Command::new(&exe);
    command.stdin(Stdio::null()).stdout(writer.try_clone().unwrap()).stderr(writer);
    let status = command.status().unwrap();
    drop(command);
    let mut all = String::new();
    std::io::Read::read_to_string(&mut reader, &mut all).unwrap();
    assert!(status.success(), "{status:?}: {all}");
    assert!(all.contains("proc.exec \"/no/such/program\": not found"), "{all}");
    let line = all.lines().find(|l| l.starts_with("flags")).unwrap_or_else(|| panic!("{all}"));
    let octal = line.rsplit(['\t', ' ', ':']).next().unwrap_or("");
    let flags = u32::from_str_radix(octal.trim(), 8).unwrap_or_else(|_| panic!("{line}"));
    assert_ne!(flags & 0o4000, 0, "stdout is blocking after the failed exec: {line}");
}

/// A bare name is found on the new environment's PATH, as for a start,
/// never this program's; its two errors name no child.
const BARE: &str = r#"
fn main[proc, args, stdio, log]():
  mode = args.list().get(0) ?: ""
  if mode == "found":
    failed <= proc.exec("env", args: [], env: ["PATH=/usr/bin:/bin"])
    print(failed.message)
  elif mode == "missing":
    failed <= proc.exec("no-such-program-here", args: [], env: ["PATH=/usr/bin:/bin"])
    print(failed.message)
  else:
    failed <= proc.exec("env", args: [])
    print(failed.message)
"#;

#[test]
fn a_bare_name_is_searched_on_the_new_environment_s_path() {
    let dir = fresh("bare");
    let exe = build(&dir, BARE, None);
    let with = |mode: &str| {
        let mut command = Command::new(&exe);
        command.arg(mode).current_dir(&dir).env_clear().env("PATH", "/no/such/dir");
        let out = command.stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success(), "{mode}: {:?}: {}", out.status, text(&out.stderr));
        text(&out.stdout)
    };
    assert_eq!(with("found"), "PATH=/usr/bin:/bin\n");
    assert_eq!(with("missing"), "proc.exec \"no-such-program-here\": not found on its PATH\n");
    let no_path = with("none");
    assert!(no_path.starts_with("proc.exec \"env\": not found: its environment has no PATH"), "{no_path}");
    assert!(!no_path.contains("child"), "{no_path}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_armed_cleanup_refuses_the_exec() {
    let dir = fresh("cleanup");
    let exe = build(
        &dir,
        r#"
fn main[proc, fs, stdio, log]():
  c = fs.removeOnExit("/tmp/proc-exec-test-never-made")
  if c is IoError:
    print("no cleanup")
    return
  armed <= proc.exec("/bin/echo", args: ["ran"])
  print(armed.message)
  print(armed is InvalidError)
  now c.cancel()
  ran <= proc.exec("/bin/echo", args: ["ran"])
  print(ran.message)
"#,
        None,
    );
    let (_, out) = run(&dir, &exe, &[], None);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{:?}\n{stdout}{}", out.status, text(&out.stderr));
    assert_eq!(
        stdout,
        "proc.exec \"/bin/echo\": a cleanup is registered (fs.removeOnExit or p.stopOnExit) that exec would never run: cancel it first\ntrue\nran\n"
    );
}

/// `lsc check --dev` of `source`: whether it passed, and its standard
/// error.
fn check(name: &str, source: &str, target: Option<&str>) -> (bool, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = match target {
        Some(target) => lsc(&dir, &["build", "--dev", "--target", target, "main.lsc", "-o", "main.mjs"]),
        None => lsc(&dir, &["check", "--dev", "main.lsc"]),
    };
    (out.status.success(), text(&out.stderr))
}

#[test]
fn exec_needs_its_capabilities_a_wait_and_a_native_target() {
    let cases: [(&str, &str, Option<&str>, &str); 8] = [
        (
            "no-stdio",
            "fn main[proc, log]():\n  failed <= proc.exec(\"/bin/true\", args: [])\n  _ <= log.err(failed.message)\n",
            None,
            "`proc.exec` needs `stdio`",
        ),
        (
            "default-name",
            "fn main[proc, stdio, log]():\n  failed <= proc.exec(\"/bin/true\", args: [], default_signals: [\"usr1\"])\n  print(failed.message)\n",
            None,
            "`default_signals:` has no signal \"usr1\"",
        ),
        (
            "default-list",
            "fn main[proc, stdio, log]():\n  names = [\"int\"]\n  failed <= proc.exec(\"/bin/true\", args: [], default_signals: names)\n  print(failed.message)\n",
            None,
            "`default_signals:` takes a list literal of signal names",
        ),
        (
            "no-proc",
            "fn main[log]():\n  failed <= proc.exec(\"/bin/true\", args: [])\n  print(failed.message)\n",
            None,
            "`proc.exec` needs `proc`",
        ),
        (
            "no-env",
            "fn main[proc, stdio, log]():\n  failed <= proc.exec(\"/bin/true\", args: [], inherit: true)\n  print(failed.message)\n",
            None,
            "`proc.exec` with `inherit:` needs `env`",
        ),
        (
            "no-wait",
            "fn main[proc, stdio, log]():\n  failed = proc.exec(\"/bin/true\", args: [])\n  print(failed.message)\n",
            None,
            "`proc.exec` waits for I/O; write `x <= proc.exec(...)`",
        ),
        (
            "label",
            "fn main[proc, stdio, log]():\n  failed <= proc.exec(\"/bin/true\", args: [], detach: true)\n  print(failed.message)\n",
            None,
            "`proc.exec` has no label `detach:`",
        ),
        (
            "node",
            "fn main[proc, stdio, log]():\n  failed <= proc.exec(\"/bin/true\", args: [])\n  print(failed.message)\n",
            Some("node"),
            "`proc.exec` is native only",
        ),
    ];
    for (name, source, target, want) in cases {
        let (ok, stderr) = check(name, source, target);
        assert!(!ok, "{name} built:\n{stderr}");
        assert!(stderr.contains(want), "{name}: expected {want}\n{stderr}");
    }
}

#[test]
fn exec_builds_for_macos() {
    let dir = fresh("macos");
    build(&dir, FAILS, Some("arm64-macos"));
}
