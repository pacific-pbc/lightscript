//! `proc.args(pid)`, `proc.cwd(pid)`
//! and `proc.files(pid)` under the `proc.inspect` leaf
//! (compiler/lsc2/carried/proc_read.lsc; runtime/io.lsc, `procOsInspect`).
//!
//! 1. A program starts a shell with odd arguments (a space, an empty one,
//!    a tab, a newline, a quote, non-ASCII), a working folder of its own
//!    and a file open as fd 7, and reads each back exactly: the
//!    arguments, the folder, and fd 7 as that file's path, beside fd 0, a
//!    pipe. A pid that names no process is `NotFoundError` for all three.
//! 2. Another user's process (pid 1, where this user sees it and is not
//!    root): on Linux its working folder and files are `PermissionError`
//!    (the kernel's ptrace check) while its arguments read, as `ps` shows
//!    them; on macOS all three are `PermissionError`, never an empty list.
//! 3. Bytes that are not UTF-8 in an argument, the folder's path or an
//!    open file's path are an `InvalidDataError`, never replaced.
//! 4. `proc.inspect.user(name)` gives that user's processes alone,
//!    nested narrowings intersect, and a `proc.only(path)` passed where
//!    `proc` is wanted inspects nothing (`SandboxError`). Account names
//!    are matched exactly: one that is not UTF-8 or holds U+FFFD matches
//!    no narrowing (a synthetic /etc/passwd).
//! 5. The checker: `proc.read` holds no `proc.inspect` (argv can hold
//!    secrets: thought experiment 7), `proc.inspect` holds no `proc.read`,
//!    `proc.only(path)` holds neither, `proc.osInspect` is the hidden
//!    module's alone, `proc.inspect` has only the `user(name)` narrowing,
//!    and `--target node` refuses the three calls.
//! 6. Launch grants: `--grant proc.inspect.user=<name>` narrows
//!    `main`'s `proc.inspect` as a call's list does.
//! 7. `lsc run --os-sandbox` gives `proc.inspect` no Landlock
//!    rule, as `proc.read` has none, so the calls fail closed
//!    (`PermissionError`) where the kernel has Landlock.
//!
//! macOS: the route (sysctl KERN_PROCARGS2, proc_info) is cross-built by
//! `macos_builds`; the rest of this file runs on a Mac too.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/strace_tool.rs"]
mod strace_tool;

#[path = "support/overflow_user.rs"]
mod overflow_user;
use overflow_user::runs_as_overflow;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

/// A fresh directory for one test, never reused.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("proc_inspect")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built into `dir`, with `grants` as `--grant`s.
fn built(dir: &Path, source: &str, grants: &[&str]) -> PathBuf {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let exe = dir.join("main");
    let mut args = vec!["build".to_string()];
    for grant in grants {
        args.push("--grant".to_string());
        args.push(grant.to_string());
    }
    args.extend(["main.lsc".to_string(), "-o".to_string(), exe.to_str().unwrap().to_string()]);
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = lsc(dir, &words);
    assert!(out.status.success(), "build: {}", text(&out.stderr));
    exe
}

/// The lines `exe`, run with `arguments`, prints, which must succeed.
fn lines_with(exe: &Path, arguments: &[&str]) -> Vec<String> {
    let out = Command::new(exe).args(arguments).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    text(&out.stdout).lines().map(str::to_string).collect()
}

/// The value after `key=` on `lines`' line that starts with `key=`.
fn field<'a>(lines: &'a [String], key: &str) -> &'a str {
    let prefix = format!("{key}=");
    lines
        .iter()
        .find_map(|line| line.strip_prefix(prefix.as_str()))
        .unwrap_or_else(|| panic!("no {key}= in {lines:?}"))
}

/// Each value after `key=`, in order.
fn fields<'a>(lines: &'a [String], key: &str) -> Vec<&'a str> {
    let prefix = format!("{key}=");
    lines.iter().filter_map(|line| line.strip_prefix(prefix.as_str())).collect()
}

/// How this user sees pid 1 (Linux's /proc; on macOS, always `Other`).
#[derive(Debug, PartialEq)]
enum Init {
    /// No hidepid: pid 1 is read like any other process.
    Visible,
    /// hidepid=invisible (2): /proc shows no pid 1 at all.
    Hidden,
    /// hidepid=noaccess (1): /proc lists pid 1 but refuses to read it.
    Denied,
    /// Not Linux.
    Other,
}

fn init_seen() -> Init {
    if !cfg!(target_os = "linux") {
        return Init::Other;
    }
    match std::fs::read("/proc/1/stat") {
        Ok(_) => Init::Visible,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Init::Hidden,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Init::Denied,
        Err(e) => panic!("/proc/1/stat: {e}"),
    }
}

/// Whether this test runs as root, who may inspect any process.
fn root() -> bool {
    text(&Command::new("id").arg("-u").output().unwrap().stdout).trim() == "0"
}

/// `lsc` with `args` on `source` fails and says `want`.
fn refused(dir: &Path, args: &[&str], source: &str, want: &str) {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(dir, args);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "lsc {args:?} passed:\n{}{stderr}", text(&out.stdout));
    assert!(stderr.contains(want), "lsc {args:?}:\n{stderr}\nwanted: {want}");
}

/// `shown(e)` names an error's member; `escaped(s)` shows a text on one
/// line.
const HELPERS: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  if e is SandboxError: return \"sandbox\"
  if e is PermissionError: return \"permission\"
  if e is InvalidDataError: return \"invalidData\"
  if e is UnsupportedError: return \"unsupported\"
  \"error: \" + e.message

fn escaped(s: str) -> str:
  s.replace(\"\\\\\", \"\\\\\\\\\").replace(\"\\n\", \"\\\\n\").replace(\"\\t\", \"\\\\t\")

// Each of pid's arguments, folder and files as one line.
fn inspect[proc.inspect, log](label: str, pid: int):
  a <= proc.args(pid)
  c <= proc.cwd(pid)
  f <= proc.files(pid)
  shownArgs = if a is IoError: shown(a) else: \"ok\"
  shownCwd = if c is IoError: shown(c) else: \"ok\"
  shownFiles = if f is IoError: shown(f) else: \"ok\"
  _ <= log.out(f'${label}=${shownArgs} ${shownCwd} ${shownFiles}')
";

/// The odd arguments part 1's shell gets after its script and `$0`, and
/// the file it opens as fd 7 before them.
fn odd_arguments() -> Vec<&'static str> {
    vec!["a b", "", "tab\there", "line\nbreak", "ünï 🙂", "--x=\"q\"", "back\\slash"]
}

/// Part 1's program: a shell with `odd_arguments()`, a folder and fd 7.
fn started_source() -> String {
    HELPERS.to_string()
        + "
fn main[proc, log, clock, args]() -> int in 0..255:
  file = args.list().get(0) ?: \"\"
  dir = args.list().get(1) ?: \"\"
  script = \"exec 7< \\\"$1\\\"; read line; :\"
  child <= proc.start(
    \"/bin/sh\"
    args: [\"-c\", script, \"name\", file, \"a b\", \"\", \"tab\\there\", \"line\\nbreak\", \"ünï 🙂\", \"--x=\\\"q\\\"\", \"back\\\\slash\"]
    cwd: dir
  )
  if child is IoError:
    _ <= log.out(\"start=\" + shown(child))
    return 2
  // The shell opens fd 7 once it runs: wait for it, up to 10 s.
  let open = false
  let tries = 0
  let listed: List<ProcFile> = []
  while not open and tries < 200:
    await clock.sleepMs(50)
    now tries = tries.add(1, saturate)
    got <= proc.files(child.pid)
    if got is IoError:
      _ <= log.out(\"files=\" + shown(got))
      break
    now listed = got
    for f in listed:
      if f.fd == 7: now open = true
  for f in listed:
    if f.fd == 7 or f.fd == 0:
      _ <= log.out(f'fd${f.fd}=${f.kind} ${f.path ?: \"null\"}')
  a <= proc.args(child.pid)
  if a is IoError:
    _ <= log.out(\"args=\" + shown(a))
  else:
    _ <= log.out(f'argc=${a.length()}')
    for arg in a:
      _ <= log.out(\"arg=\" + escaped(arg) + \"|\")
  c <= proc.cwd(child.pid)
  _ <= log.out(\"cwd=\" + (if c is IoError: shown(c) else: c))
  own <= proc.cwd(proc.selfPid())
  _ <= log.out(\"own=\" + (if own is IoError: shown(own) else: own))
  await inspect(\"missing\", 2147483000)
  await inspect(\"init\", 1)
  now child.kill(force: true)
  _ <= child.wait()
  0
"
}

#[test]
fn args_cwd_and_files_of_a_started_child_read_back_exactly() {
    let dir = fresh("started");
    let exe = built(&dir, &started_source(), &[]);
    let work = dir.join("work dir");
    std::fs::create_dir_all(&work).unwrap();
    let open = dir.join("open file.txt");
    std::fs::write(&open, "held").unwrap();
    let out = Command::new(&exe).current_dir(&dir).arg(&open).arg(&work).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let out: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    // argv[0] is the path `proc.start` ran; the rest exactly as given.
    let mut want = vec!["-c", "exec 7< \"$1\"; read line; :", "name", open.to_str().unwrap()];
    want.extend(odd_arguments());
    assert_eq!(field(&out, "argc"), (want.len() + 1).to_string(), "{out:?}");
    let got = fields(&out, "arg");
    assert!(got[0].ends_with("sh|"), "{out:?}");
    let shown: Vec<String> = want
        .iter()
        .map(|a| format!("{}|", a.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")))
        .collect();
    // An argument holding a newline is one `arg=` line, as `escaped`
    // writes it.
    assert_eq!(&got[1..], shown.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), "{out:?}");
    assert_eq!(field(&out, "cwd"), work.to_str().unwrap(), "{out:?}");
    assert_eq!(field(&out, "own"), dir.to_str().unwrap(), "{out:?}");
    assert_eq!(field(&out, "fd7"), format!("path {}", open.to_str().unwrap()), "{out:?}");
    // Standard input is a pipe unless `stdin:` names a file.
    assert_eq!(field(&out, "fd0"), "pipe null", "{out:?}");
    assert_eq!(field(&out, "missing"), "notFound notFound notFound", "{out:?}");
    // pid 1 is root's: another user's process.
    if root() {
        eprintln!("skipped the pid 1 asserts: this test runs as root");
        return;
    }
    match init_seen() {
        // Linux shows anyone's arguments, as `ps` does; the folder and the
        // files need the kernel's ptrace check.
        Init::Visible => assert_eq!(field(&out, "init"), "ok permission permission", "{out:?}"),
        Init::Hidden => assert_eq!(field(&out, "init"), "notFound notFound notFound", "{out:?}"),
        Init::Denied => assert_eq!(field(&out, "init"), "permission permission permission", "{out:?}"),
        // macOS hides another user's arguments too: an error, never an
        // empty list.
        Init::Other => assert_eq!(field(&out, "init"), "permission permission permission", "{out:?}"),
    }
}

/// Part 3's program: the process its first argument names.
const NOT_UTF8: &str = "fn shown(e: IoError) -> str:
  if e is InvalidDataError: return \"invalidData\"
  if e is NotFoundError: return \"notFound\"
  \"error: \" + e.message

fn main[proc, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 0
  a <= proc.args(pid)
  _ <= log.out(\"args=\" + (if a is IoError: shown(a) else: f'${a.length()}'))
  c <= proc.cwd(pid)
  _ <= log.out(\"cwd=\" + (if c is IoError: shown(c) else: c))
  f <= proc.files(pid)
  _ <= log.out(\"files=\" + (if f is IoError: shown(f) else: f'${f.length()}'))
";

/// Part 3: bytes that are not UTF-8 fail the read with
/// `InvalidDataError`, never U+FFFD.
#[test]
fn bytes_that_are_not_utf8_are_an_error() {
    use std::os::unix::ffi::OsStrExt;
    let dir = fresh("utf8");
    let exe = built(&dir, NOT_UTF8, &[]);
    // macOS's file systems refuse such names, so the folder and the file
    // are tried on Linux alone.
    let linux = cfg!(target_os = "linux");
    let odd = dir.join(std::ffi::OsStr::from_bytes(b"odd-\xff"));
    let mut child = Command::new("/bin/sh");
    if linux {
        std::fs::create_dir_all(&odd).unwrap();
        std::fs::write(odd.join("f"), "x").unwrap();
        child.current_dir(&odd).arg("-c").arg("exec 7< f; read line; :");
    } else {
        child.arg("-c").arg("read line; :");
    }
    // The shell waits on its standard input, a pipe this test holds, so
    // killing it leaves no child of its own behind.
    child.arg("name").arg(std::ffi::OsStr::from_bytes(b"bad-\xfe")).stdin(std::process::Stdio::piped());
    let mut child = child.spawn().unwrap();
    let pid = child.id();
    if linux {
        let fd = PathBuf::from(format!("/proc/{pid}/fd/7"));
        let started = std::time::Instant::now();
        while std::fs::read_link(&fd).is_err() && started.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    } else {
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let out = Command::new(&exe).arg(pid.to_string()).output().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let out: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&out, "args"), "invalidData", "{out:?}");
    if linux {
        assert_eq!(field(&out, "cwd"), "invalidData", "{out:?}");
        assert_eq!(field(&out, "files"), "invalidData", "{out:?}");
    }
}

/// Part 3, again: an empty first argument (argv[0] = "") and an empty
/// last one read back as empty strings, and nothing of the environment
/// after argv comes with them. On macOS kern.procargs2 holds the
/// environment right after argv, and an empty first argument looks like
/// the path's padding.
const ARGS_ONLY: &str = "fn main[proc, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 0
  a <= proc.args(pid)
  if a is IoError:
    _ <= log.out(\"args=\" + a.message)
    return
  _ <= log.out(f'argc=${a.length()}')
  for arg in a:
    _ <= log.out(\"arg=\" + arg + \"|\")
";

#[test]
fn an_empty_first_argument_reads_back_and_no_environment_with_it() {
    use std::os::unix::process::CommandExt;
    let dir = fresh("argv0");
    let exe = built(&dir, ARGS_ONLY, &[]);
    let mut child = Command::new("/bin/sh")
        .arg0("")
        .arg("-c")
        .arg("read line; :")
        .arg("")
        .stdin(std::process::Stdio::piped())
        .env_clear()
        .env("LSC_PROC_INSPECT_SENTINEL", "environment-sentinel")
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let out = Command::new(&exe).arg(child.id().to_string()).output().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(!stdout.contains("sentinel"), "{stdout}");
    let lines: Vec<String> = stdout.lines().map(str::to_string).collect();
    assert_eq!(field(&lines, "argc"), "4", "{lines:?}");
    assert_eq!(fields(&lines, "arg"), vec!["|", "-c|", "read line; :|", "|"], "{lines:?}");
}

/// Part 1, again: every kind. The program prints each open descriptor
/// of the process its argument names as `fd=<n> <kind> <path>`.
const KINDS: &str = "fn main[proc, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 0
  f <= proc.files(pid)
  if f is IoError:
    _ <= log.out(\"files=\" + f.message)
    return
  for one in f:
    _ <= log.out(f'fd=${one.fd} ${one.kind} ${one.path ?: \"null\"}')
";

/// A Python child holding a Unix socket pair and, on Linux, a memfd and
/// an eventfd: "socket" for the first two and "other" for the rest, a
/// memfd's "/memfd:..." link included, never a "path".
#[test]
fn files_tells_sockets_and_other_kinds_from_paths() {
    let python = ["/usr/bin/python3", "/usr/local/bin/python3", "/opt/homebrew/bin/python3"]
        .into_iter()
        .find(|p| Path::new(p).exists());
    let Some(python) = python else {
        // Linux hosts here all have python3: a missing one must not let
        // this test pass with nothing asserted.
        if cfg!(target_os = "linux") {
            panic!("no python3 to hold the descriptors");
        }
        eprintln!("skipped: no python3 to hold the descriptors");
        return;
    };
    let script = "import os, socket, sys, time
a, b = socket.socketpair()
fds = [a.fileno(), b.fileno()]
if sys.platform.startswith('linux'):
    fds.append(os.memfd_create('lsc-inspect'))
    fds.append(os.eventfd(0))
print(' '.join(str(f) for f in fds), flush=True)
time.sleep(30)
";
    let dir = fresh("kinds");
    let exe = built(&dir, KINDS, &[]);
    let mut child =
        Command::new(python).arg("-c").arg(script).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(child.stdout.take().unwrap()), &mut line)
        .unwrap();
    let out = Command::new(&exe).arg(child.id().to_string()).output().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    let fds: Vec<&str> = line.split_whitespace().collect();
    assert!(fds.len() >= 2, "{line}");
    let kind_of = |fd: &str| -> String {
        let prefix = format!("{fd} ");
        fields(&lines, "fd")
            .into_iter()
            .find_map(|l| l.strip_prefix(prefix.as_str()).map(str::to_string))
            .unwrap_or_else(|| panic!("no fd {fd} in {lines:?}"))
    };
    assert_eq!(kind_of(fds[0]), "socket null", "{lines:?}");
    assert_eq!(kind_of(fds[1]), "socket null", "{lines:?}");
    for fd in &fds[2..] {
        assert_eq!(kind_of(fd), "other null", "{lines:?}");
    }
    if cfg!(target_os = "linux") {
        assert_eq!(fds.len(), 4, "{line}");
    }
}

/// Part 1, again: a thread that leads no process is no process, and a
/// kernel thread's and a zombie's arguments are an empty list (Linux).
const LEADERS: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  if e is PermissionError: return \"permission\"
  \"error: \" + e.message

fn main[proc, log, args]():
  for word in args.list():
    pid = int.parse(word) catch 0
    a <= proc.args(pid)
    _ <= log.out(f'args${pid}=' + (if a is IoError: shown(a) else: f'${a.length()}'))
";

#[test]
fn a_thread_is_no_process_and_kernel_threads_and_zombies_have_no_arguments() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let (told, tell) = std::sync::mpsc::channel::<u32>();
    let held = std::thread::spawn(move || {
        let link = std::fs::read_link("/proc/thread-self").unwrap();
        let tid = link.file_name().unwrap().to_str().unwrap().parse::<u32>().unwrap();
        told.send(tid).unwrap();
        let _ = stopped.recv();
    });
    let tid = tell.recv().unwrap();
    // A child that has exited and that nobody has waited for: a zombie.
    let mut zombie = Command::new("/bin/sh").arg("-c").arg("exit 0").spawn().unwrap();
    let pid = zombie.id();
    let started = std::time::Instant::now();
    while !std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z ")
        && started.elapsed().as_secs() < 10
    {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // pid 2, kthreadd, where this user sees it.
    let kthreadd = std::fs::read_to_string("/proc/2/status").map(|s| s.contains("kthreadd")).unwrap_or(false);
    let dir = fresh("leaders");
    let exe = built(&dir, LEADERS, &[]);
    let mut words = vec![tid.to_string(), pid.to_string()];
    if kthreadd {
        words.push("2".to_string());
    }
    let out = Command::new(&exe).args(&words).output().unwrap();
    stop.send(()).unwrap();
    held.join().unwrap();
    let _ = zombie.wait();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&lines, &format!("args{tid}")), "notFound", "{lines:?}");
    assert_eq!(field(&lines, &format!("args{pid}")), "0", "{lines:?}");
    if kthreadd {
        assert_eq!(field(&lines, "args2"), "0", "{lines:?}");
    }
}

/// Part 4, again: inside a user namespace, /proc shows every user ID the
/// namespace does not map as the overflow ID (65534, `nobody` in
/// /etc/passwd), so root's pid 1 shows as `nobody`'s. A narrowing to that
/// account must still refuse it.
const OVERFLOW: &str = "fn peek[proc.inspect, log](pid: int):
  a <= proc.args(pid)
  _ <= log.out(\"args=\" + (if a is SandboxError: \"sandbox\" elif a is IoError: a.message else: \"read\"))

fn main[proc, log, args]():
  name = args.list().get(0) ?: \"\"
  await peek[proc.inspect.user(name), log](1)
";

#[test]
fn an_unmapped_user_id_is_no_account_under_a_narrowing() {
    if !cfg!(target_os = "linux") || init_seen() != Init::Visible {
        return;
    }
    let overflow = std::fs::read_to_string("/proc/sys/kernel/overflowuid").unwrap_or_default();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let Some(name) = passwd.lines().find_map(|l| {
        let parts: Vec<&str> = l.split(':').collect();
        (parts.len() > 2 && parts[2] == overflow.trim()).then(|| parts[0].to_string())
    }) else {
        eprintln!("skipped: /etc/passwd names no account for the overflow ID");
        return;
    };
    let probe = Command::new("unshare").args(["--user", "--map-root-user", "true"]).output();
    if !probe.map(|o| o.status.success()).unwrap_or(false) {
        eprintln!("skipped: this host refuses unprivileged user namespaces");
        return;
    }
    let dir = fresh("overflow");
    let exe = built(&dir, OVERFLOW, &[]);
    let out =
        Command::new("unshare").args(["--user", "--map-root-user"]).arg(&exe).arg(&name).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "args=sandbox\n", "{}", text(&out.stderr));
}

/// Part 3, again: arguments near ARG_MAX. On macOS kern.procargs2's
/// record then may not fit KERN_ARGMAX's buffer, and a record that fills
/// it is a `TooLargeError`, never parsed (it could be the record's tail,
/// with environment strings where arguments were). Either way no
/// environment string comes back as an argument.
const BIG: &str = "fn main[proc, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 0
  a <= proc.args(pid)
  if a is TooLargeError:
    _ <= log.out(\"args=tooLarge\")
    return
  if a is IoError:
    _ <= log.out(\"args=\" + a.message)
    return
  let leaked = false
  for arg in a:
    if arg.contains(\"sentinel\"): now leaked = true
  _ <= log.out(f'args=${a.length()} leaked=${leaked}')
";

#[test]
fn arguments_near_arg_max_are_whole_or_too_large() {
    let arg_max: usize =
        text(&Command::new("getconf").arg("ARG_MAX").output().unwrap().stdout).trim().parse().unwrap();
    // Linux takes far more than one record's room; keep the test quick.
    let budget = arg_max.min(1 << 20).saturating_sub(64 * 1024);
    let piece = "x".repeat(999);
    let count = budget / 1000;
    let dir = fresh("big");
    let exe = built(&dir, BIG, &[]);
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg("read line; :").arg("name");
    for _ in 0..count {
        command.arg(&piece);
    }
    let mut child = command
        .stdin(std::process::Stdio::piped())
        .env_clear()
        .env("LSC_PROC_INSPECT_SENTINEL", "environment-sentinel")
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let out = Command::new(&exe).arg(child.id().to_string()).output().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let stdout = text(&out.stdout);
    let whole = format!("args={} leaked=false\n", count + 4);
    if cfg!(target_os = "macos") {
        assert!(stdout == whole || stdout == "args=tooLarge\n", "{stdout}");
    } else {
        assert_eq!(stdout, whole);
    }
}

/// Part 4, again: a narrowed read on Linux reads the configured overflow
/// ID from /proc/sys/kernel/overflowuid (not a guess of 65534), and a
/// read with no narrowing never needs it (the read was
/// refused every time, so a configured other value was never seen).
#[test]
fn a_narrowed_read_reads_the_configured_overflow_id() {
    let Some(strace) = strace_tool::usable(
        &["-f", "-qq", "-o", "/dev/null", "-e", "trace=openat"],
        "to trace the overflow read",
    ) else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let dir = fresh("overflow-read");
    // Its own pid, which every host shows it (pid 1 is hidden under
    // hidepid, and the read stops before the overflow ID is needed).
    let exe = built(&dir, &OVERFLOW.replace("(1)", "(proc.selfPid())"), &[]);
    let name = text(&Command::new("id").arg("-un").output().unwrap().stdout).trim().to_string();
    let trace = dir.join("trace");
    let out = Command::new(&strace)
        .args(["-f", "-qq", "-e", "trace=openat", "-o"])
        .arg(&trace)
        .arg(&exe)
        .arg(&name)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let traced = std::fs::read_to_string(&trace).unwrap();
    let opened =
        traced.lines().filter(|l| l.contains("\"/proc/sys/kernel/overflowuid\"")).collect::<Vec<_>>();
    assert!(!opened.is_empty(), "no read of overflowuid:\n{traced}");
    assert!(opened.iter().all(|l| !l.contains("= -")), "{opened:?}");
    let want = if runs_as_overflow() { "args=sandbox\n" } else { "args=read\n" };
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
}

/// Part 4, again: where the overflow ID
/// can't be read, a narrowed read fails rather than guess, with an error
/// that names /proc/sys/kernel/overflowuid. strace fails only the open of
/// that file with `errno` (`-P` keeps every other open untouched); the
/// same read with no narrowing still answers. Returns the program's
/// standard output, using permission, notFound, sandbox, other for
/// OtherIoError, and unexpected for the remaining IoError members; only
/// permission, other and unexpected include the message. Returns None
/// without a usable strace.
fn overflow_refused(errno: &str) -> Option<String> {
    let inject = format!("inject=openat:error={errno}");
    let probe = ["-f", "-qq", "-o", "/dev/null", "-e", "trace=openat", "-e", &inject, "-P", "/nonexistent"];
    let Some(strace) = strace_tool::usable(&probe, "to refuse the overflow read") else {
        eprintln!("skipped: no usable strace");
        return None;
    };
    let dir = fresh(&format!("overflow-{errno}"));
    let source = OVERFLOW
        .replace(
            "  await peek[proc.inspect.user(name), log](1)",
            "  await peek[proc.inspect, log](proc.selfPid())\n  await peek[proc.inspect.user(name), log](proc.selfPid())",
        )
        .replace(
            "elif a is IoError: a.message",
            "elif a is PermissionError: \"permission: \" + a.message elif a is NotFoundError: \"notFound\" elif a is OtherIoError: \"other: \" + a.message elif a is IoError: \"unexpected: \" + a.message",
        );
    assert_eq!(source.matches("permission: ").count(), 1, "{source}");
    let exe = built(&dir, &source, &[]);
    let name = text(&Command::new("id").arg("-un").output().unwrap().stdout).trim().to_string();
    let trace = dir.join("trace");
    let out = Command::new(&strace)
        .args(["-f", "-qq", "-e", "trace=openat", "-e", &inject])
        .args(["-P", "/proc/sys/kernel/overflowuid", "-o"])
        .arg(&trace)
        .arg(&exe)
        .arg(&name)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let traced = std::fs::read_to_string(&trace).unwrap();
    assert!(traced.contains("(INJECTED)"), "no refused read of overflowuid:\n{traced}");
    Some(text(&out.stdout))
}

/// A refused open (EACCES) is a `PermissionError` naming the file.
#[test]
fn a_narrowed_read_fails_where_the_overflow_id_cannot_be_read() {
    let Some(out) = overflow_refused("EACCES") else { return };
    assert_eq!(out, "args=read\nargs=permission: /proc/sys/kernel/overflowuid: permission denied\n");
}

/// A missing file (ENOENT, as /proc mounted with `subset=pid` gives) is
/// an `OtherIoError` naming the file, never a `NotFoundError`.
#[test]
fn a_narrowed_read_names_a_missing_overflow_file() {
    let Some(out) = overflow_refused("ENOENT") else { return };
    assert_eq!(out, "args=read\nargs=other: /proc/sys/kernel/overflowuid: cannot be read (not found)\n");
}

/// The top-level items `names` (functions and structs) of the hidden
/// module compiler/lsc2/carried/proc_read.lsc, each from its first line
/// to the next line that starts in column 0, so a test program can call
/// them as they are, with no OS read.
fn carried_items(names: &[&str]) -> String {
    let source = include_str!("../compiler/lsc2/carried/proc_read.lsc");
    let lines: Vec<&str> = source.lines().collect();
    let mut out = String::new();
    for name in names {
        let start = lines
            .iter()
            .position(|l| {
                l.starts_with(&format!("fn {name}("))
                    || l.starts_with(&format!("fn {name}["))
                    || *l == format!("struct {name}:")
            })
            .unwrap_or_else(|| panic!("no {name} in proc_read.lsc"));
        out.push_str(lines[start]);
        out.push('\n');
        for line in &lines[start + 1..] {
            if !line.is_empty() && !line.starts_with(' ') {
                break;
            }
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

/// Kind 0's facts as runtime/io.lsc's `osFacts` writes them, the words
/// little-endian: the OS (1, Linux), this account's user ID `uid` and
/// name `name` (a length, then its bytes), and each narrowing's user.
fn kind0_hex(uid: i64, name: &[u8], users: &[&str]) -> String {
    let mut raw: Vec<u8> = Vec::new();
    raw.extend_from_slice(&1i64.to_le_bytes());
    raw.extend_from_slice(&uid.to_le_bytes());
    raw.extend_from_slice(&(name.len() as i64).to_le_bytes());
    raw.extend_from_slice(name);
    raw.extend_from_slice(&(users.len() as i64).to_le_bytes());
    for user in users {
        raw.extend_from_slice(&(user.len() as i64).to_le_bytes());
        raw.extend_from_slice(user.as_bytes());
    }
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

/// Part 4, again: account names are compared as exact names. /etc/passwd
/// can hold names whose bytes are not UTF-8; shown with U+FFFD, `acct\xFF`
/// (1002) and a real `acct\u{fffd}` (1001) would pass as one account, so
/// `proc.inspect.user("acct\u{fffd}")` (and `proc.read.user`) could see
/// both. A name that is not UTF-8 or holds U+FFFD matches no narrowing
/// and places no account; an /etc/passwd entry with such a name still
/// decides its ID (a later valid line for 1005 does not name it, and this
/// account's own name never stands in for it); this account's own name,
/// which kind 0 gives as bytes, is held to the same rule where
/// /etc/passwd has no line for it (`acct\xFF` at 1006), and an exact one
/// there still places and matches (`solo` at 1007). The names `user`
/// shows are unchanged. Every user ID given is checked, not the first
/// alone (`builder`'s four, with another account's in each place), and
/// the overflow ID matches no narrowing even where /etc/passwd names it
/// (`nobody` at 65534) or names the narrowing's own user, while the same
/// IDs with no overflow ID (-1) or another one match: no root or user
/// namespace is needed, for `proc.read.user`'s
/// `readAllowed` as for `inspectAllowed`. A synthetic /etc/passwd
/// and kind 0, through the module's own `factsOf` and the functions after
/// it.
#[test]
fn account_names_that_are_not_exact_match_no_narrowing() {
    let mut passwd: Vec<u8> = Vec::new();
    passwd.extend_from_slice("acct\u{fffd}:x:1001:1001::/h:/bin/sh\n".as_bytes());
    passwd.extend_from_slice(b"acct\xff:x:1002:1002::/h:/bin/sh\n");
    passwd.extend_from_slice(b"builder:x:1004:1004::/h:/bin/sh\n");
    passwd.extend_from_slice(b"bad\xfe:x:1005:1005::/h:/bin/sh\n");
    passwd.extend_from_slice(b"builder2:x:1005:1005::/h:/bin/sh\n");
    passwd.extend_from_slice(b"own:x:1005:1005::/h:/bin/sh\n");
    passwd.extend_from_slice(b"nobody:x:65534:65534::/:/bin/false\n");
    let hex: String = passwd.iter().map(|b| format!("{b:02x}")).collect();
    let fffd = "acct\u{fffd}";
    let a = kind0_hex(1006, b"acct\xff", &[fffd]);
    let b = kind0_hex(1005, b"own", &["builder"]);
    let c = kind0_hex(1005, b"own", &["builder2"]);
    let d = kind0_hex(1005, b"own", &["own"]);
    let e = kind0_hex(1007, b"solo", &["solo"]);
    let g = kind0_hex(1005, b"own", &["nobody"]);
    let items = carried_items(&[
        "ReadFacts",
        "factsOf",
        "Accounts",
        "readAccounts",
        "accountExact",
        "readUserName",
        "readExactName",
        "readAllowed",
        "readWord",
        "ReadText",
        "readText",
        "inspectAllowed",
        "inspectKnown",
    ]);
    let source = format!(
        "{items}
fn facts[log](kind0: str) -> ReadFacts:
  got = factsOf(Bytes.fromHex(kind0) ?: Bytes(), 0, Bytes.fromHex(\"{hex}\") ?: Bytes())
  if got is ReadFacts: return got
  _ <= log.out(\"facts: \" + got.message)
  ReadFacts(os: 0, boot_ns: 0, own_uid: -1, own_name: null, own_exact: null, users: [\"!\"], names: Map<int, str>(), exact: Map<int, str>())

fn info(uid: int in 0..4294967295, user: str | null) -> ProcInfo:
  ProcInfo(pid: 2, parent: 1, group: 2, session: null, uid: uid, user: user, name: \"x\", state: \"S\", startNs: 0, cpuNs: null, residentBytes: null, cgroup: null)

fn main[log]():
  fffd = \"acct\\u{{fffd}}\"
  a <= facts(\"{a}\")
  _ <= log.out(f'show 1001=${{readUserName(a, 1001) ?: \"null\"}} 1002=${{readUserName(a, 1002) ?: \"null\"}} 1006=${{readUserName(a, 1006) ?: \"null\"}}')
  _ <= log.out(f'inspect fffd: 1001=${{inspectAllowed(a, [1001], -1)}} 1002=${{inspectAllowed(a, [1002], -1)}} 1006=${{inspectAllowed(a, [1006], -1)}} known=${{inspectKnown(a, fffd)}}')
  _ <= log.out(f'read fffd: 1001=${{readAllowed(a, info(1001, readUserName(a, 1001)), -1)}} 1002=${{readAllowed(a, info(1002, readUserName(a, 1002)), -1)}} 1006=${{readAllowed(a, info(1006, readUserName(a, 1006)), -1)}}')
  b <= facts(\"{b}\")
  _ <= log.out(f'inspect builder: 1004=${{inspectAllowed(b, [1004], -1)}} 1005=${{inspectAllowed(b, [1005], -1)}} known=${{inspectKnown(b, \"builder\")}} read=${{readAllowed(b, info(1004, \"builder\"), -1)}}')
  c <= facts(\"{c}\")
  d <= facts(\"{d}\")
  _ <= log.out(f'first line decides: builder2=${{inspectAllowed(c, [1005], -1)}} own=${{inspectAllowed(d, [1005], -1)}} known=${{inspectKnown(c, \"builder2\")}}')
  e <= facts(\"{e}\")
  _ <= log.out(f'own exact: inspect=${{inspectAllowed(e, [1007], -1)}} known=${{inspectKnown(e, \"solo\")}} read=${{readAllowed(e, info(1007, readUserName(e, 1007)), -1)}}')
  _ <= log.out(f'every id: all=${{inspectAllowed(b, [1004, 1004, 1004, 1004], -1)}} first=${{inspectAllowed(b, [1002, 1004, 1004, 1004], -1)}} second=${{inspectAllowed(b, [1004, 1002, 1004, 1004], -1)}} third=${{inspectAllowed(b, [1004, 1004, 1001, 1004], -1)}} last=${{inspectAllowed(b, [1004, 1004, 1004, 1005], -1)}}')
  h <= facts(\"{g}\")
  _ <= log.out(f'overflow: plain=${{inspectAllowed(h, [65534, 65534, 65534, 65534], -1)}} nobody=${{inspectAllowed(h, [65534, 65534, 65534, 65534], 65534)}} one=${{inspectAllowed(b, [1004, 1004, 1004, 1004], 1004)}} other=${{inspectAllowed(b, [1004, 1004, 1004, 1004], 65534)}}')
  _ <= log.out(f'read overflow: plain=${{readAllowed(h, info(65534, \"nobody\"), -1)}} nobody=${{readAllowed(h, info(65534, \"nobody\"), 65534)}} one=${{readAllowed(b, info(1004, \"builder\"), 1004)}} other=${{readAllowed(b, info(1004, \"builder\"), 65534)}}')
"
    );
    let dir = fresh("exact-names");
    let exe = built(&dir, &source, &[]);
    assert_eq!(
        lines_with(&exe, &[]),
        [
            "show 1001=acct\u{fffd} 1002=acct\u{fffd} 1006=acct\u{fffd}",
            "inspect fffd: 1001=false 1002=false 1006=false known=false",
            "read fffd: 1001=false 1002=false 1006=false",
            "inspect builder: 1004=true 1005=false known=true read=true",
            "first line decides: builder2=false own=false known=false",
            "own exact: inspect=true known=true read=true",
            "every id: all=true first=false second=false third=false last=false",
            "overflow: plain=true nobody=false one=false other=true",
            "read overflow: plain=true nobody=false one=false other=true",
        ]
    );
}

/// `proc.read` and `proc.inspect` read the
/// overflow user ID through one parse, `overflowOf`, and a value that is
/// not a whole number from 0 fails the narrowed call rather than guess
/// 65534, which could let a configured other value name an account.
/// Through the module's own function.
#[test]
fn an_overflow_id_that_is_no_number_fails_the_call() {
    let items = carried_items(&["overflowOf", "readBad"]);
    let source = format!(
        "{items}
fn shown(raw: str) -> str:
  got = overflowOf(raw.bytes())
  if got is InvalidDataError: return \"invalid \" + got.message
  f'${{got}}'

fn main[log]():
  for raw in [\"\", \"x\", \"-1\", \"65534\\n\", \" 42 \"]:
    _ <= log.out(shown(raw))
"
    );
    let dir = fresh("overflow-parse");
    let exe = built(&dir, &source, &[]);
    let bad = "invalid /proc/sys/kernel/overflowuid: no user ID in the form expected";
    assert_eq!(lines_with(&exe, &[]), [bad, bad, bad, "65534", "42"]);
}

/// Part 1, again: a working folder and an open file whose paths are
/// longer than macOS's MAXPATHLEN (1,024). Linux gives them whole; macOS's
/// proc_info may cut such a path short without saying so, and a path that
/// does not name the file is never given: the folder is an
/// `InvalidDataError` and the file's path null.
const LONG: &str = "fn main[proc, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 0
  c <= proc.cwd(pid)
  _ <= log.out(\"cwd=\" + (if c is InvalidDataError: \"unconfirmed\" elif c is IoError: \"error: \" + c.message else: c))
  f <= proc.files(pid)
  if f is IoError:
    _ <= log.out(\"files=error: \" + f.message)
  else:
    for one in f:
      if one.fd == 7: _ <= log.out(f'fd7=${one.kind} ${one.path ?: \"null\"}')
";

#[test]
fn long_paths_read_back_whole_or_unconfirmed_never_cut() {
    // Six ASCII names of 200 bytes, and two of 200 three-byte characters
    // (600 bytes each, under macOS's 255-character limit): a cut suffix
    // of the second is shorter than 768 bytes, so only a check that the
    // path still names the file catches it.
    long_case("ascii", &"d".repeat(200), 6);
    // Linux's names are at most 255 bytes, so the wide case is macOS's;
    // a file system there that caps names in bytes refuses it.
    if cfg!(target_os = "macos") {
        long_case("wide", &"界".repeat(200), 2);
    }
    // Three 200-byte folders: a path between 258 and 1,023 bytes, which
    // must read back whole on both systems (the check confirms it).
    long_case("mid", &"m".repeat(200), 3);
}

/// A folder `levels` deep of `name`, made by relative steps, and a shell
/// there holding its file `f` open as fd 7: whole on Linux; on macOS a
/// path past MAXPATHLEN is never confirmed, and the mid case (under it)
/// must be confirmed and read back whole.
fn long_case(label: &str, name: &str, levels: usize) {
    let dir = fresh(&format!("long-{label}"));
    let exe = built(&dir, LONG, &[]);
    let mut deep = dir.clone();
    let mut make = String::new();
    let mut chain = String::new();
    for _ in 0..levels {
        deep = deep.join(name);
        make.push_str(&format!("mkdir -p '{name}' && cd '{name}' && "));
        chain.push_str(&format!("cd '{name}' && "));
    }
    make.push_str("touch f");
    // macOS refuses one call with a path past 1,024 bytes: one level at a
    // time, by relative paths, from a shell.
    let made = Command::new("/bin/sh").arg("-c").arg(&make).current_dir(&dir).status().unwrap();
    if !made.success() && label == "wide" {
        eprintln!("skipped the wide case: this file system refuses a 600-byte name");
        return;
    }
    assert!(made.success(), "{label}: mkdir");
    let long = deep.as_os_str().len() > 1100;
    assert!(long || label == "mid", "{label}: {} bytes", deep.as_os_str().len());
    assert!(
        label != "mid" || (deep.as_os_str().len() > 258 && deep.as_os_str().len() < 1000),
        "{label}: {} bytes",
        deep.as_os_str().len()
    );
    chain.push_str("exec 7< f; read line; :");
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg(&chain)
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let out = Command::new(&exe).arg(child.id().to_string()).output().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(out.status.success(), "{label}: {:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    if cfg!(target_os = "macos") && long {
        assert_eq!(field(&lines, "cwd"), "unconfirmed", "{label}: {lines:?}");
        assert_eq!(field(&lines, "fd7"), "path null", "{label}: {lines:?}");
    } else {
        assert_eq!(field(&lines, "cwd"), deep.to_str().unwrap(), "{label}: {lines:?}");
        assert_eq!(
            field(&lines, "fd7"),
            format!("path {}", deep.join("f").to_str().unwrap()),
            "{label}: {lines:?}"
        );
    }
}

/// Part 1, again: a file open by a hard link that was then removed while
/// another link remains. macOS may then rebuild a path from a stale name;
/// a path that does not name the file is never given, so its path is the
/// other link's or null. Linux names the removed link, " (deleted)".
#[test]
fn a_removed_hard_link_is_never_given_as_the_path() {
    let dir = fresh("hardlink");
    let exe = built(&dir, LONG, &[]);
    std::fs::write(dir.join("a"), "x").unwrap();
    let mut child = Command::new("/bin/sh")
        .arg("-c")
        .arg("exec 7< a; ln a b && rm a && echo ready; read line; :")
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(child.stdout.take().unwrap()), &mut line)
        .unwrap();
    assert_eq!(line.trim(), "ready");
    let out = Command::new(&exe).arg(child.id().to_string()).output().unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    let got = field(&lines, "fd7");
    if cfg!(target_os = "macos") {
        let b = dir.join("b");
        assert!(got == "path null" || got == format!("path {}", b.to_str().unwrap()), "{lines:?}");
    } else {
        assert_eq!(got, format!("path {} (deleted)", dir.join("a").to_str().unwrap()), "{lines:?}");
    }
}

/// Part 4's program.
fn narrowed_source() -> String {
    HELPERS.to_string()
        + "
fn nested[proc.inspect, log](pid: int):
  await inspect[proc.inspect.user(\"lsc-no-such-user\"), log](\"nested\", pid)

fn starter[proc, log](pid: int):
  await inspect(\"only\", pid)

fn main[proc, env, log, clock, args]() -> int in 0..255:
  // The name to narrow to: the first argument where one is given (a Mac
  // run passes `id -un`), else this account's as `env.userName()` finds
  // it.
  name = args.list().get(0) ?: (env.userName() ?: \"\")
  _ <= log.out(\"user=\" + name)
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError: return 2
  await clock.sleepMs(200)
  await inspect[proc.inspect.user(name), log](\"mine\", child.pid)
  await inspect[proc.inspect.user(name), log](\"init\", 1)
  // root's pid 1 under a narrowing to root: the narrowing passes it (its
  // IDs are all root's, read on macOS at kinfo_proc's offsets 392, 396
  // and 420), and only the kernel may refuse.
  await inspect[proc.inspect.user(\"root\"), log](\"rootInit\", 1)
  await inspect[proc.inspect.user(\"lsc-no-such-user\"), log](\"nobody\", child.pid)
  await nested[proc.inspect.user(name), log](child.pid)
  await starter[proc.only(\"/bin/true\"), log](child.pid)
  await inspect(\"whole\", child.pid)
  now child.kill(force: true)
  _ <= child.wait()
  0
"
}

#[test]
fn a_user_narrowing_keeps_that_users_processes_alone() {
    let dir = fresh("narrowed");
    let exe = built(&dir, &narrowed_source(), &[]);
    let out = lines_with(&exe, &[]);
    assert_eq!(field(&out, "only"), "sandbox sandbox sandbox", "{out:?}");
    assert_eq!(field(&out, "whole"), "ok ok ok", "{out:?}");
    // On macOS, a name absent from /etc/passwd and not resolved as this
    // program's own session user cannot be placed, so a narrowing to it
    // returns UnsupportedError.
    let unknown = if cfg!(target_os = "macos") {
        "unsupported unsupported unsupported"
    } else {
        "sandbox sandbox sandbox"
    };
    assert_eq!(field(&out, "nobody"), unknown, "{out:?}");
    assert_eq!(field(&out, "nested"), unknown, "{out:?}");
    if !root() {
        // A narrowing to root passes root's pid 1, so the kernel answers:
        // Linux gives its arguments but not its folder or files; macOS none.
        match init_seen() {
            Init::Visible => assert_eq!(field(&out, "rootInit"), "ok permission permission", "{out:?}"),
            Init::Other => assert_eq!(field(&out, "rootInit"), "permission permission permission", "{out:?}"),
            Init::Hidden => assert_eq!(field(&out, "rootInit"), "notFound notFound notFound", "{out:?}"),
            Init::Denied => {
                assert_eq!(field(&out, "rootInit"), "permission permission permission", "{out:?}")
            }
        }
    }
    if field(&out, "user").is_empty() {
        eprintln!("skipped the named-user asserts: this account has no name");
        return;
    }
    // The overflow ID's account passes no narrowing, its own name's included.
    let mine = if runs_as_overflow() { "sandbox sandbox sandbox" } else { "ok ok ok" };
    assert_eq!(field(&out, "mine"), mine, "{out:?}");
    if root() {
        return;
    }
    match init_seen() {
        Init::Visible | Init::Other => assert_eq!(field(&out, "init"), "sandbox sandbox sandbox", "{out:?}"),
        Init::Hidden => assert_eq!(field(&out, "init"), "notFound notFound notFound", "{out:?}"),
        // hidepid=noaccess: the kernel refuses /proc/1 before the
        // narrowing sees whose process it is.
        Init::Denied => assert_eq!(field(&out, "init"), "permission permission permission", "{out:?}"),
    }
}

#[test]
fn proc_read_holds_no_proc_inspect_and_the_leaf_is_checked() {
    let dir = fresh("checker");
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.read]() -> int:
  a <= proc.args(1)
  if a is IoError: return 0
  a.length()

fn main[proc]():
  n <= peek()
",
        "needs `proc.inspect`",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn count[proc.inspect]() -> int:
  all <= proc.list()
  if all is IoError: return 0
  all.length()

fn main[proc]():
  n <= count()
",
        "needs `proc.read`",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.inspect]() -> int:
  a <= proc.args(1)
  if a is IoError: return 0
  a.length()

fn main[proc]():
  n <= peek[proc.only(\"/bin/ps\")]()
",
        "which `proc.only(path)` does not hold",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn main[proc]():
  _ <= proc.osInspect(0, 0)
",
        "osInspect",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.inspect]():
  _ <= proc.cwd(1)

fn main[proc]():
  await peek[proc.inspect.users(\"x\")]()
",
        "`proc.inspect` has only the `user(name)` narrowing",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn peek[proc.inspect]():
  _ <= proc.cwd(1)

fn main[proc]():
  await peek[proc.read.user(\"x\")]()
",
        "proc.inspect",
    );
}

#[test]
fn node_refuses_inspecting_a_process() {
    let dir = fresh("node");
    let calls = [("proc.args(1)", "args"), ("proc.cwd(1)", "cwd"), ("proc.files(1)", "files")];
    for (call, name) in calls {
        let source = format!(
            "fn main[proc, log]():
  r <= {call}
  if r is IoError: _ <= log.out(r.message)
"
        );
        std::fs::write(dir.join("main.lsc"), &source).unwrap();
        let js = dir.join("main.js");
        let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "node build of {call} passed");
        assert!(stderr.contains(":2:"), "{stderr}");
        assert!(stderr.contains(&format!("`proc.{name}` is native only for now")), "{stderr}");
        assert!(stderr.contains("help: build for native Linux or macOS"), "{stderr}");
    }
    // A `main` that lists `proc.inspect` and calls none of them builds and
    // runs on node: its value is only passed along.
    let source = "fn peek[proc.inspect, log]():
  _ <= log.out(\"peek\")

fn main[proc.inspect, log]():
  await peek()
";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let js = dir.join("main.mjs");
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    if let Ok(ran) = Command::new("node").arg(&js).output() {
        assert_eq!(text(&ran.stdout), "peek\n", "{}", text(&ran.stderr));
    }
}

/// Part 6: `main[proc.inspect]` under launch grants. It inspects the pid
/// its argument names: this test's, which is this user's.
const GRANTED: &str = "fn main[proc.inspect, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  a <= proc.args(pid)
  _ <= log.out(\"args=\" + (if a is SandboxError: \"sandbox\" elif a is UnsupportedError: \"unsupported\" elif a is IoError: a.message else: \"found\"))
  c <= proc.cwd(pid)
  _ <= log.out(\"cwd=\" + (if c is SandboxError: \"sandbox\" elif c is UnsupportedError: \"unsupported\" elif c is IoError: c.message else: \"found\"))
";

#[test]
fn a_launch_grant_narrows_mains_proc_inspect() {
    let me = std::process::id().to_string();
    let dir = fresh("granted");
    let exe = built(&dir, GRANTED, &["proc.inspect.user=lsc-no-such-user", "log", "args"]);
    let out = lines_with(&exe, &[&me]);
    let denied = if cfg!(target_os = "macos") { "unsupported" } else { "sandbox" };
    assert_eq!(field(&out, "args"), denied, "{out:?}");
    assert_eq!(field(&out, "cwd"), denied, "{out:?}");
    let whole = built(&fresh("whole"), GRANTED, &["proc.inspect", "log", "args"]);
    let out = lines_with(&whole, &[&me]);
    assert_eq!(field(&out, "args"), "found", "{out:?}");
    assert_eq!(field(&out, "cwd"), "found", "{out:?}");
    let dir = fresh("grant-words");
    refused(
        &dir,
        &["check", "--grant", "proc.inspect.user=", "main.lsc"],
        GRANTED,
        "`proc.inspect.user` needs a value",
    );
}

/// Part 7's program.
const SANDBOXED: &str = "fn main[proc.inspect, log, args]():
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  a <= proc.args(pid)
  if a is PermissionError: _ <= log.out(\"args=refused\")
  elif a is NotFoundError: _ <= log.out(\"args=hidden\")
  elif a is IoError: _ <= log.out(\"args=error: \" + a.message)
  else: _ <= log.out(\"args=read\")
";

/// Part 7: under `lsc run --os-sandbox`, `proc.inspect` has no
/// Landlock rule, as `proc.read` has none: a rule that opened /proc to
/// read one process would open every process's files there. So the calls
/// fail closed where Landlock holds; without the flag they read.
#[test]
fn the_os_sandbox_keeps_proc_inspect_out_of_proc_for_now() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("sandbox");
    std::fs::write(dir.join("main.lsc"), SANDBOXED).unwrap();
    // This test's own pid, which this user may always inspect.
    let me = std::process::id().to_string();
    let free = lsc(&dir, &["run", "main.lsc", "--", &me]);
    assert!(free.status.success(), "{}", text(&free.stderr));
    assert_eq!(text(&free.stdout), "args=read\n");
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc", "--", &me]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    if text(&out.stderr).contains("no Landlock") {
        eprintln!("skipped: this kernel has no Landlock");
        return;
    }
    // Where /proc is mounted with hidepid, the kernel hides every other
    // process from one that may not trace it, and a Landlock domain may
    // trace nothing outside it, so /proc/<pid> is not even there
    // (`NotFoundError`): closed all the same.
    let stdout = text(&out.stdout);
    if init_seen() == Init::Visible {
        assert_eq!(stdout, "args=refused\n", "{}", text(&out.stderr));
    } else {
        assert!(stdout == "args=refused\n" || stdout == "args=hidden\n", "{stdout}{}", text(&out.stderr));
    }
}

/// macOS's route builds for macOS arm64: each program above, which a Mac
/// can then run as this file's tests do.
#[test]
fn macos_builds() {
    let programs = [
        ("started", started_source()),
        ("utf8", NOT_UTF8.to_string()),
        ("narrowed", narrowed_source()),
        ("granted", GRANTED.to_string()),
        ("argv0", ARGS_ONLY.to_string()),
        ("kinds", KINDS.to_string()),
        ("big", BIG.to_string()),
        ("long", LONG.to_string()),
    ];
    for (name, source) in programs {
        let dir = fresh(&format!("macos-{name}"));
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let exe = dir.join(format!("{name}-macos"));
        let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}
