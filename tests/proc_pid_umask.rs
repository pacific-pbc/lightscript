//! Task 1973 part C: `proc.selfPid()` and `proc.umask(mask)`
//! (docs/m8-processes-sockets.md, "Redirects, process groups and background
//! children", item 4). Each program runs natively, on node, and on node
//! under `tests/golden_node.rs`'s poisoned prelude plus its `PROC_GATES`.
//! The harness starts each run through `/bin/sh -c 'umask 027; exec ...'`,
//! so the old mask is known and the pid that `Child::id()` gives is the
//! program's own.
//!
//! The same section's item 7, `proc.disableCoreDumps()`, runs natively
//! only: a fresh program, started with its soft core file size limit
//! raised to its hard one, reads both through a child before and after
//! the call. The node target refuses the call at compile time. So does
//! item 8, `proc.sessionOf(pid)`: natively, a fresh program reads its own
//! session, missing pids, pid 1, and a grandchild that left its group
//! and outlived its session's leader. Its check-level rules, and the help
//! lines that list it among `proc`'s operations, run through
//! `lsc check --dev`, as `proc.disableCoreDumps`' do. Last,
//! `proc.start(session: true)`'s own `lsc test`, tests/proc_session.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, under this test binary's temporary
/// directory. It is never reused, so no test removes anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_pid_umask")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A raw string constant from `tests/golden_node.rs`, so that this test
/// poisons exactly the same built-ins.
fn golden_const(name: &str) -> String {
    let source = include_str!("golden_node.rs");
    let start = format!("const {name}: &str = r#\"");
    let from = source.find(&start).unwrap_or_else(|| panic!("golden_node.rs defines {name}")) + start.len();
    let len = source[from..].find("\"#;").expect("the constant ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    let prelude = golden_const("POISON_PRELUDE");
    let gates = golden_const("PROC_GATES");
    std::fs::write(&out, format!("{before}{MARKER}\n{prelude}\n{gates}\n{after}")).unwrap();
    out
}

/// Runs `program` (and `args`) under `umask 027`, through `exec`, so the
/// returned pid is the program's. Fails after 30 seconds.
fn run(program: &Path, args: &[&Path]) -> (u32, Output) {
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c").arg("umask 027; exec \"$@\"").arg("sh").arg(program).args(args);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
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

fn program(dir: &Path) -> String {
    format!(
        r#"
fn widen[proc]() -> int: proc.umask(0)
fn nested[proc]() -> int: widen[proc.only("/bin/true")]()
fn pidOf[proc]() -> int: proc.selfPid()

fn main[proc, fs, log]():
  print(proc.selfPid())
  print(proc.umask(0o077))
  print(proc.umask(0o077))
  print(widen[proc.only("/bin/sh")]())
  print(nested())
  print(pidOf[proc.only("/bin/sh")]())
  print(proc.umask(0o077))
  w <= fs.writeText("{file}", "x")
  if w:
    | is IoError: print(w.message)
    | else: print("written")
  p <= proc.start("/bin/sh", args: ["-c", "umask > {child}"])
  if p:
    | is IoError: print(p.message)
    | else:
      status <= p.wait()
      if status:
        | is IoError: print(status.message)
        | else: print(status)
"#,
        file = dir.join("made.txt").display(),
        child = dir.join("child.txt").display(),
    )
}

/// Checks one run of `program`: the pid, the old masks, -1 for each
/// `proc.umask` under `proc.only` (directly and one call deeper) with the
/// mask still 0o077 after them, the pid under `proc.only`, the new file's
/// mode and the child's mask.
fn check_run(label: &str, dir: &Path, pid: u32, out: &Output) {
    assert!(out.status.success(), "{label}: {:?}: {}", out.status, text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!("{pid}\n23\n63\n-1\n-1\n{pid}\n63\nwritten\n0\n"),
        "{label}: {}",
        text(&out.stderr)
    );
    let mode = std::fs::metadata(dir.join("made.txt")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "{label}: the new file's mode");
    let child = std::fs::read_to_string(dir.join("child.txt")).unwrap();
    assert_eq!(child.trim(), "0077", "{label}: the child's umask");
}

#[test]
fn pid_and_umask_run_natively() {
    let dir = fresh("native");
    let src = dir.join("pid.lsc");
    std::fs::write(&src, program(&dir)).unwrap();
    let exe = dir.join("pid");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let (pid, out) = run(&exe, &[]);
    check_run("native", &dir, pid, &out);
}

#[test]
fn pid_and_umask_run_on_node() {
    if !node_available() {
        eprintln!("node is not installed; skipping");
        return;
    }
    let node = Command::new("/bin/sh").arg("-c").arg("command -v node").output().unwrap();
    let node = PathBuf::from(text(&node.stdout).trim());
    for poison in [false, true] {
        let label = if poison { "node, poisoned" } else { "node" };
        let dir = fresh(if poison { "poisoned" } else { "node" });
        let src = dir.join("pid.lsc");
        std::fs::write(&src, program(&dir)).unwrap();
        let script = dir.join("pid.mjs");
        let out = lsc(&[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            src.to_str().unwrap(),
            "-o",
            script.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "node build: {}", text(&out.stderr));
        let script = if poison { poisoned(&script) } else { script };
        let (pid, out) = run(&node, &[&script]);
        check_run(label, &dir, pid, &out);
    }
}

/// `lsc check --dev` of one program: whether it passed, and its standard
/// error.
fn check(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

/// `proc.disableCoreDumps()`'s program. `limits` reads the soft and hard
/// core file size limits a new child inherits, as `ulimit -S -c` and
/// `ulimit -H -c` print them. The call under `proc.only` (directly, then
/// one call deeper) changes nothing and is a `SandboxError`; at the root
/// it is `null`, both limits are 0, and a second call is `null` too.
const CORE_PROGRAM: &str = r#"
fn limits[proc]() -> str:
  script = "printf '%s %s' \"$(ulimit -S -c)\" \"$(ulimit -H -c)\""
  out <= proc.output("/bin/sh", args: ["-c", script], timeout_ms: 20000)
  if out is ProcessOutput: return out.stdout.textLossy()
  "no child"

fn shown(r: null | IoError) -> str:
  if r is SandboxError: return "sandbox: " + r.message
  if r is IoError: return "error: " + r.message
  "null"

fn off[proc]() -> null | IoError: proc.disableCoreDumps()
fn nested[proc]() -> null | IoError: off[proc.only("/bin/true")]()

fn main[proc, log]():
  first <= limits()
  print(first)
  print(shown(off[proc.only("/bin/sh")]()))
  print(shown(nested()))
  narrowed <= limits()
  print(narrowed)
  print(shown(proc.disableCoreDumps()))
  after <= limits()
  print(after)
  print(shown(proc.disableCoreDumps()))
  again <= limits()
  print(again)
"#;

/// The hard core file size limit a child of this test process gets, as
/// `ulimit -H -c` prints it: "unlimited" on the build hosts and macOS.
fn hard_core_limit() -> String {
    let out = Command::new("/bin/sh").arg("-c").arg("ulimit -H -c").output().unwrap();
    assert!(out.status.success(), "ulimit -H -c: {}", text(&out.stderr));
    text(&out.stdout).trim().to_string()
}

/// Natively: the program starts with both limits at the hard one; a
/// narrowed `proc` changes nothing; the root's call takes a child's soft
/// and hard limits to 0, for good.
#[test]
fn disable_core_dumps_takes_a_child_s_soft_and_hard_limits_to_zero() {
    let dir = fresh("core-native");
    let src = dir.join("core.lsc");
    std::fs::write(&src, CORE_PROGRAM).unwrap();
    let exe = dir.join("core");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let hard = hard_core_limit();
    if hard == "0" {
        eprintln!("the hard core file size limit is already 0 here, so the run cannot show a change");
    }
    // The soft limit starts at the hard one, so neither is 0 before the
    // call wherever the hard one is not.
    let out = Command::new("/bin/sh")
        .arg("-c")
        .arg("ulimit -S -c \"$(ulimit -H -c)\" && exec \"$0\"")
        .arg(&exe)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let denied = "sandbox: permission denied";
    assert_eq!(
        text(&out.stdout),
        format!("{hard} {hard}\n{denied}\n{denied}\n{hard} {hard}\nnull\n0 0\nnull\n0 0\n"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn disable_core_dumps_needs_proc_takes_nothing_and_does_not_wait() {
    let refused = [
        (
            "fn main[log]():\n  print(proc.disableCoreDumps())\n",
            "`proc.disableCoreDumps` needs `proc`; `main` does not hold it",
        ),
        ("fn main[proc, log]():\n  print(proc.disableCoreDumps(0))\n", "takes 0 arguments"),
        ("fn main[proc, log]():\n  r <= proc.disableCoreDumps()\n", "nothing to wait for"),
        ("fn main[proc]():\n  proc.disableCoreDumps()\n", "is dropped"),
    ];
    for (source, expected) in refused {
        let (passed, stderr) = check("core-refused", source);
        assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected}\n{stderr}");
    }
    let accepted = [
        "fn main[proc]() -> null | IoError:\n  proc.disableCoreDumps()!\n  null\n",
        "fn main[proc]() -> int in 0..255:\n  if proc.disableCoreDumps() is IoError: return 1\n  0\n",
    ];
    for source in accepted {
        let (passed, stderr) = check("core-accepted", source);
        assert!(passed, "{source}\n{stderr}");
    }
}

/// Node has no setrlimit: the node target refuses the call when it
/// builds, never a program that reports success with core dumps on.
#[test]
fn disable_core_dumps_is_native_only() {
    let dir = fresh("core-node");
    let src = dir.join("core.lsc");
    let body = "fn main[proc]() -> int in 0..255:\n  if proc.disableCoreDumps() is IoError: return 1\n  0\n";
    std::fs::write(&src, body).unwrap();
    let script = dir.join("core.mjs");
    let out =
        lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", script.to_str().unwrap()]);
    assert!(!out.status.success(), "the node build succeeded");
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("`proc.disableCoreDumps` is native only: node has no setrlimit call"),
        "{stderr}"
    );
    assert!(!script.exists(), "the node build wrote {}", script.display());
}

/// The crash test's program: it turns core dumps off, then holds a fake
/// secret made at run time (so it is in the heap, not the binary), and
/// prints it, its pid and a child's /proc/self/limits, which the child
/// inherited, then "ready", and sleeps until the test crashes it.
#[cfg(target_os = "linux")]
const CRASH_PROGRAM: &str = r#"
fn main[proc, clock, random, log]():
  if proc.disableCoreDumps() is IoError:
    print("disableCoreDumps failed")
    return
  tail <= random.hex(bytes: 16)
  if tail is IoError: return
  secret = "LSC-FAKE-SECRET-" + tail
  print(secret)
  print(proc.selfPid())
  child <= proc.output("/bin/cat", args: ["/proc/self/limits"], timeout_ms: 20000)
  if child is ProcessOutput:
    print(child.stdout.textLossy())
  else:
    print("no child")
  print("ready")
  await clock.sleepMs(60000)
  print(secret.length())
"#;

/// The soft and hard values of a /proc/<pid>/limits core file size line.
#[cfg(target_os = "linux")]
fn core_line(limits: &str) -> Option<(String, String)> {
    let line = limits.lines().find_map(|l| l.strip_prefix("Max core file size"))?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    Some((fields.first()?.to_string(), fields.get(1)?.to_string()))
}

/// The files where the kernel's core_pattern (`pattern`) would have put a
/// core or a crash report of the program `exe`, pid `pid`, run in `dir`:
/// a file pattern's folder; apport's /var/crash report and its
/// /var/lib/apport/coredump core (apport keeps a core of a program no
/// package owns there); systemd-coredump's /var/lib/systemd/coredump. For
/// any other pipe helper there is no place to look, so it says so, and the
/// wait status's core-dumped bit is the test's only check of the dump.
#[cfg(target_os = "linux")]
fn dumps_of(pattern: &str, dir: &Path, exe: &Path, pid: u32) -> Vec<PathBuf> {
    let pid_part = format!(".{pid}.");
    let pid_end = format!(".{pid}");
    let entries = |folder: &Path| -> Vec<PathBuf> {
        match std::fs::read_dir(folder) {
            Ok(read) => read.map(|e| e.unwrap().path()).collect(),
            Err(e) => {
                eprintln!("{}: {e}, so no core there can be seen", folder.display());
                Vec::new()
            }
        }
    };
    let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    let Some(helper) = pattern.strip_prefix('|') else {
        let path = if pattern.starts_with('/') { PathBuf::from(pattern) } else { dir.join(pattern) };
        let folder = path.parent().unwrap().to_path_buf();
        let own = folder == dir;
        return entries(&folder)
            .into_iter()
            .filter(|p| {
                let n = name(p);
                (own && n.starts_with("core")) || n.contains(&pid_part) || n.ends_with(&pid_end)
            })
            .collect();
    };
    if helper.contains("apport") {
        let uid = Command::new("id").arg("-u").output().unwrap();
        let uid = text(&uid.stdout).trim().to_string();
        let mangled = exe.to_str().unwrap().replace('/', "_");
        let mut found: Vec<PathBuf> = Vec::new();
        let report = PathBuf::from(format!("/var/crash/{mangled}.{uid}.crash"));
        if report.exists() {
            found.push(report);
        }
        let core = format!("core.{mangled}.{uid}.");
        found.extend(
            entries(Path::new("/var/lib/apport/coredump"))
                .into_iter()
                .filter(|p| name(p).starts_with(&core) && name(p).contains(&pid_part)),
        );
        return found;
    }
    if helper.contains("systemd-coredump") {
        return entries(Path::new("/var/lib/systemd/coredump"))
            .into_iter()
            .filter(|p| name(p).contains(&pid_part))
            .collect();
    }
    eprintln!(
        "core_pattern pipes to {helper}, whose files this test can't find: only the core-dumped bit checks the dump"
    );
    Vec::new()
}

/// On Linux, a program that called `proc.disableCoreDumps()` and then
/// crashes with SIGSEGV leaves no core and no crash report, wherever
/// core_pattern sends them: a file pattern's folder, or a pipe helper
/// such as apport, which gets the whole memory even with a core limit of
/// 0. The kernel sets the wait status's core-dumped bit only when it wrote
/// a core to a file or a pipe (fs/coredump.c, `coredump_finish`), so that
/// bit is the check that holds on every host; the files are the second.
/// The program starts with its soft limit raised to the hard one, so a
/// call that did nothing would leave a dump wherever the host allows one.
/// It also checks, from outside, that the process is not dumpable (another
/// process of the same user may not read its /proc/<pid>/environ) and that
/// its core limit, and a child's, is 1 byte (0 where the hard limit
/// already was). The secret is a fake marker; if a dump is found, the
/// failure says whether it holds it.
#[cfg(target_os = "linux")]
#[test]
fn disable_core_dumps_leaves_no_core_or_crash_report_when_the_program_crashes() {
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::ExitStatusExt;
    let dir = fresh("core-crash");
    let src = dir.join("crash.lsc");
    std::fs::write(&src, CRASH_PROGRAM).unwrap();
    let exe = dir.join("crash");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    // The hard limit in bytes, as the program inherits it: `ulimit` counts
    // in blocks, so a 1-byte hard limit would print 0.
    let mine = std::fs::read_to_string("/proc/self/limits").unwrap();
    let hard = core_line(&mine).unwrap_or_else(|| panic!("no core line in:\n{mine}")).1;
    let wanted = if hard == "0" { "0" } else { "1" };
    let pattern = std::fs::read_to_string("/proc/sys/kernel/core_pattern").unwrap().trim().to_string();
    eprintln!("core_pattern: {pattern}; hard core limit: {hard}");
    let root = text(&Command::new("id").arg("-u").output().unwrap().stdout).trim() == "0";
    if root && hard == "0" && !pattern.starts_with('|') {
        eprintln!(
            "as root, with a hard core limit of 0 and a file core_pattern, no check here can tell a program that \
             is not dumpable from one that is: this run shows no regression of the call"
        );
    }
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg("ulimit -S -c \"$(ulimit -H -c)\" && exec \"$0\"")
        .arg(&exe)
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Its lines until "ready", read on a thread so that a program that
    // stalls fails the test after 60 seconds rather than hang it.
    let stdout = child.stdout.take().unwrap();
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let ready = line == "ready";
            if send.send(line).is_err() || ready {
                break;
            }
        }
    });
    let mut seen: Vec<String> = Vec::new();
    let mut got_ready = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match lines.recv_timeout(left) {
            Ok(line) if line == "ready" => {
                got_ready = true;
                break;
            }
            Ok(line) => seen.push(line),
            Err(_) => break,
        }
    }
    let pid = child.id();
    // Read the state from outside while it runs, then crash it, and only
    // then assert, so a failure never leaves the program running.
    let ready = got_ready && seen.len() >= 2 && seen[1] == pid.to_string();
    let own = std::fs::read_to_string(format!("/proc/{pid}/limits"));
    let environ = std::fs::read(format!("/proc/{pid}/environ"));
    // Under /proc's hidepid=invisible (the build hosts), a process that
    // is not dumpable is hidden from other processes of its user, since
    // that check is the ptrace one. A dumpable process of the same user,
    // `sleep`, is the control that shows the hiding is the program's own.
    // Nothing between the spawn and the wait below may panic, so the
    // program is always crashed and reaped.
    let control_seen = match Command::new("/bin/sleep").arg("30").spawn() {
        Ok(mut control) => {
            let seen = std::fs::read_to_string(format!("/proc/{}/limits", control.id()));
            let _ = control.kill();
            let _ = control.wait();
            seen
        }
        Err(e) => Err(e),
    };
    let killed = Command::new("kill").args(["-SEGV", &pid.to_string()]).status().map(|s| s.success());
    // A bounded wait: SIGKILL after 30 seconds if SIGSEGV did not end it.
    let waited = std::time::Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() > waited {
            let _ = child.kill();
            break child.wait().unwrap();
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut stderr).unwrap();
    assert!(ready, "the program did not get ready: {seen:?}\nstderr: {stderr}");
    assert!(matches!(killed, Ok(true)), "kill -SEGV {pid}: {killed:?}");
    let marker = seen[0].clone();
    assert!(marker.starts_with("LSC-FAKE-SECRET-"), "{seen:?}");
    assert_eq!(status.signal(), Some(11), "{status:?}\nstderr: {stderr}");
    let dumps = dumps_of(&pattern, &dir, &exe, pid);
    let described: Vec<String> = dumps
        .iter()
        .map(|p| {
            let holds = std::fs::read(p)
                .map(|bytes| bytes.windows(marker.len()).any(|w| w == marker.as_bytes()))
                .map(|h| if h { "holds the fake secret" } else { "does not hold the fake secret" })
                .unwrap_or("unreadable");
            format!("{} ({holds})", p.display())
        })
        .collect();
    assert!(
        !status.core_dumped(),
        "the kernel dumped the crashed program's core (core_pattern {pattern}); found: {described:?}"
    );
    assert!(described.is_empty(), "a core or crash report of the program: {described:?}");
    let wanted = Some((wanted.to_string(), wanted.to_string()));
    assert_eq!(core_line(&seen[2..].join("\n")), wanted, "the child's limits: {seen:?}");
    assert!(control_seen.is_ok(), "a dumpable process of this user can't be read in /proc: {control_seen:?}");
    // hidepid=invisible hides it (not found); hidepid=noaccess refuses it.
    let hidden = matches!(&own, Err(e) if e.kind() == std::io::ErrorKind::NotFound
        || e.kind() == std::io::ErrorKind::PermissionDenied);
    if hidden {
        // Hidden or refused by hidepid while the control was seen: not
        // dumpable. Its child read its own limits above.
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
        assert!(mounts.contains("hidepid="), "/proc/{pid} was missing while the program ran:\n{mounts}");
        eprintln!("/proc/{pid} is hidden from other processes of its user (hidepid): it is not dumpable");
    } else {
        let own = own.unwrap();
        assert_eq!(core_line(&own), wanted, "/proc/{pid}/limits:\n{own}");
    }
    if root {
        eprintln!("as root, /proc/{pid}/environ is readable whether or not the program is dumpable");
    } else if !hidden {
        match environ {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {}
            other => panic!(
                "/proc/{pid}/environ was readable by another process of its user, so it is still dumpable: {:?}",
                other.map(|b| b.len())
            ),
        }
    }
}

/// `proc.sessionOf(pid)`'s program.
/// It prints its own session's ID's sign, then the same answer through a
/// narrowed `proc`, then `NotFoundError` for 0, -1, 2^31 (no call) and
/// 2147483647 (ESRCH), then whether pid 1, another user's process, has a
/// session. Last, a child that leads a session of its own (`session:
/// true`) starts a grandchild, which moves to a new process group and only
/// then writes its own pid to `{pid_file}`; the child waits up to 10 s for
/// that file and exits. The grandchild, now reparented and in a group of
/// its own, is still in the child's session, whose ID is the child's pid.
/// The test kills the grandchild afterwards; it sleeps 60 s, so a host
/// stalled that long fails the run rather than hiding it.
fn session_program(pid_file: &Path) -> String {
    format!(
        r#"
fn shown(r: int | IoError) -> str:
  if r is NotFoundError: return "notFound: " + r.message
  if r is IoError: return "error: " + r.message
  r.text()

fn under[proc](pid: int) -> int | IoError: proc.sessionOf(pid)

fn main[proc, fs.read, log]():
  mine = proc.sessionOf(proc.selfPid())
  if mine is IoError:
    print("own: " + mine.message)
    return
  print(mine > 0)
  print(shown(under[proc.only("/bin/true")](proc.selfPid())) == mine.text())
  print(shown(proc.sessionOf(0)))
  print(shown(proc.sessionOf(-1)))
  print(shown(proc.sessionOf(2147483648)))
  print(shown(proc.sessionOf(2147483647)))
  print(proc.sessionOf(1) is int)
  script = "/usr/bin/perl -MPOSIX -e 'POSIX::setpgid(0, 0) or exit 9; open(my $f, \">\", $ARGV[0]) or exit 8; print $f $$; close($f); sleep 60' '{file}' </dev/null >/dev/null 2>&1 & n=0; until [ -s '{file}' ] || [ $n -ge 200 ]; do sleep 0.05; n=$((n+1)); done"
  p <= proc.start("/bin/sh", args: ["-c", script], session: true)
  if p is IoError:
    print("start: " + p.message)
    return
  leader = p.pid
  status <= p.wait()
  if status is IoError:
    print("wait: " + status.message)
    return
  print(status)
  text <= fs.readTextStrict("{file}")
  if text is IoError:
    print("read: " + text.message)
    return
  grandchild = int.parse(text.trim())
  if grandchild is ParseError:
    print("parse: " + text)
    return
  print(grandchild != leader)
  print(shown(proc.sessionOf(grandchild)) == leader.text())
  print(shown(proc.sessionOf(leader)) == leader.text() or proc.sessionOf(leader) is IoError)
"#,
        file = pid_file.display(),
    )
}

/// Natively, on Linux and macOS: each answer `session_program` prints.
#[test]
fn session_of_reads_a_process_s_session() {
    let dir = fresh("session-native");
    let src = dir.join("session.lsc");
    let pid_file = dir.join("grandchild.pid");
    std::fs::write(&src, session_program(&pid_file)).unwrap();
    let exe = dir.join("session");
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let (_, out) = run(&exe, &[]);
    // The grandchild is this test's to stop, whatever the run printed.
    if let Ok(pid) = std::fs::read_to_string(&pid_file) {
        let _ = Command::new("kill").arg(pid.trim()).status();
    }
    assert!(out.status.success(), "{:?}: {}", out.status, text(&out.stderr));
    let missing = "notFound: not found";
    assert_eq!(
        text(&out.stdout),
        format!("true\ntrue\n{missing}\n{missing}\n{missing}\n{missing}\ntrue\n0\ntrue\ntrue\ntrue\n"),
        "{}",
        text(&out.stderr)
    );
}

/// `proc.start(session: true)`, natively on Linux and macOS:
/// tests/proc_session/test_session.lsc checks that the child's session ID
/// and process group ID are both its pid, and both differ from the
/// program's own.
#[test]
fn session_true_child_leads_its_session_and_group() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("proc_session");
    let out = lsc(&["test", "--verbose", folder.to_str().unwrap()]);
    assert!(out.status.success(), "lsc test tests/proc_session:\n{}{}", text(&out.stdout), text(&out.stderr));
}

#[test]
fn session_of_needs_proc_takes_a_pid_and_does_not_wait() {
    let refused = [
        (
            "fn main[log]():\n  print(proc.sessionOf(1))\n",
            "`proc.sessionOf` needs `proc`; `main` does not hold it",
        ),
        ("fn main[proc, log]():\n  print(proc.sessionOf())\n", "takes 1 arguments"),
        ("fn main[proc, log]():\n  s <= proc.sessionOf(1)\n", "nothing to wait for"),
        ("fn main[proc]():\n  proc.sessionOf(1)\n", "is dropped"),
    ];
    for (source, expected) in refused {
        let (passed, stderr) = check("session-refused", source);
        assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected}\n{stderr}");
    }
    let accepted = [
        "fn main[proc]() -> int in 0..255:\n  if proc.sessionOf(1) is IoError: return 1\n  0\n",
        "fn of[proc](pid: int) -> int | IoError: proc.sessionOf(pid)\nfn main[proc](): pass\n",
    ];
    for source in accepted {
        let (passed, stderr) = check("session-accepted", source);
        assert!(passed, "{source}\n{stderr}");
    }
}

/// `proc.sessionOf` is among `proc`'s operations in lsc2's lists
/// (compiler/lsc2/operation_help.lsc, `capabilityOperations`): a misspelling of it is guessed, the help
/// lists it after `proc.alive`, as the reference does (and
/// `proc.sendSignal`, after `proc.disableCoreDumps`), and the name
/// written as a field is called an operation.
#[test]
fn session_of_is_among_proc_s_operations_in_the_help() {
    let listed = "help: `proc` has `proc.start`, `proc.output`, `proc.exec`, `proc.selfPid`, \
                  `proc.parentPid`, `proc.selfIds`, `proc.umask`, `proc.alive`, `proc.sessionOf`, \
                  `proc.disableCoreDumps`, `proc.sendSignal`, `proc.grantsOf`, `proc.sandboxWarnings`";
    let cases: [(&str, &[&str]); 2] = [
        (
            "fn main[proc, log]():\n  print(proc.sessionOff(1))\n",
            &[
                "error: unknown capability operation `proc.sessionOff`",
                "help: did you mean `proc.sessionOf`?",
                listed,
            ],
        ),
        (
            "fn main[proc, log]():\n  print(proc.sessionOf)\n",
            &["help: `proc.sessionOf` is an operation, not a field: call it with its arguments in `()`"],
        ),
    ];
    for (source, expected) in cases {
        let (passed, stderr) = check("session-listed", source);
        assert!(!passed, "{source}\npassed:\n{stderr}");
        for line in expected {
            assert!(stderr.contains(line), "{source}\nexpected {line}\n{stderr}");
        }
    }
}

/// Node has no getsid: the node target refuses the call when it builds,
/// never a program that answers a wrong session.
#[test]
fn session_of_is_native_only() {
    let dir = fresh("session-node");
    let src = dir.join("session.lsc");
    let body = "fn main[proc]() -> int in 0..255:\n  if proc.sessionOf(1) is IoError: return 1\n  0\n";
    std::fs::write(&src, body).unwrap();
    let script = dir.join("session.mjs");
    let out =
        lsc(&["build", "--target", "node", "--main", src.to_str().unwrap(), "-o", script.to_str().unwrap()]);
    assert!(!out.status.success(), "the node build succeeded");
    let stderr = text(&out.stderr);
    assert!(stderr.contains("`proc.sessionOf` is native only: node has no getsid call"), "{stderr}");
    assert!(!script.exists(), "the node build wrote {}", script.display());
}
