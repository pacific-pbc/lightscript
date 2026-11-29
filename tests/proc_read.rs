//! `proc.list()`, `proc.info(pid)` and
//! `proc.children(pid)` under the `proc.read` leaf
//! (compiler/lsc2/carried/proc_read.lsc; runtime/io.lsc, `procOsRead`).
//!
//! 1. A program lists the processes and finds itself, with this test as
//!    its parent; `proc.info` of a child it started gives the right
//!    parent, a sleeping state and a start time close to now;
//!    `proc.children` of itself lists that child; each listed process
//!    is found again by `proc.info` with the same `startNs`; and pid 0 is
//!    no process on Linux.
//! 2. `proc.read.user(name)` keeps that user's processes alone: on Linux,
//!    root's pid 1 drops out of the list for this account, and
//!    `proc.info(1)` is a `SandboxError`; a `proc.only(path)` passed where
//!    a `proc` is wanted reads no table (`SandboxError`).
//! 3. The checker: `proc.only(path)` holds no `proc.read`, `proc.read`
//!    starts no program, and `--target node` refuses the three calls.
//! 4. Launch grants: `--grant proc.read.user=<name>` narrows
//!    `main`'s `proc.read` as a call's list does.
//! 5. `lsc run --os-sandbox` gives `proc.read` no Landlock rule
//!    yet, so the read fails closed (`PermissionError`) where the kernel
//!    has Landlock (a working sandboxed route is unit U1d's).
//! 6. An optional `proc.read?` is passed as a value like a required one,
//!    in a plain call, a block call and a forwarded `proc.read?`, so the
//!    capabilities after it keep their own values (a `fs.read.under`
//!    stays narrowed).
//! 7. Through a generic bound `proc.read` passes as any value does; a
//!    thread id that leads no process is `NotFoundError`; a call of a
//!    `proc.read` function may wait.
//! 8. The overflow user ID matches no `.user(name)` narrowing,
//!    even where /etc/passwd calls it `nobody`: in a user namespace,
//!    where /proc shows that ID for every unmapped user, the narrowed
//!    list, info and children keep nothing; on any Linux host a narrowed
//!    read opens /proc/sys/kernel/overflowuid for that ID rather than
//!    guessing 65534 (under strace); a narrowing to this account's exact
//!    name keeps its processes when their UID differs from the configured
//!    overflow UID (`runs_as_overflow`); where strace fails that
//!    open, the narrowed list, info and children fail with an error that
//!    names the file (`PermissionError` for EACCES, `OtherIoError` for
//!    ENOENT, never `NotFoundError`) while the read with no narrowing
//!    answers. On macOS a narrowing to a name this read cannot place is
//!    an `UnsupportedError`, never a silent empty answer.
//!
//! The asserts about pid 1 hold only where this user sees it: a /proc
//! mounted with hidepid=invisible, as on the build hosts and our CI's
//! PR hosts, hides it, and hidepid=noaccess refuses to read it
//! (`init_seen`).
//!
//! macOS: `macos_builds` cross-builds the macOS route (sysctl kern.proc)
//! on the build hosts; the rest of this file runs on a Mac too (a macOS
//! CI host, with `LSC_TEST_COMPILER` set to a stage-1 lsc2).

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
        .join("proc_read")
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

/// The lines `exe` prints, which must succeed.
fn lines(exe: &Path) -> Vec<String> {
    let out = Command::new(exe).output().unwrap();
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

/// How this user sees pid 1 in /proc (Linux only).
#[derive(Debug, PartialEq)]
enum Init {
    /// No hidepid, or root: pid 1 is read like any other process.
    Visible,
    /// hidepid=invisible (2): /proc shows no pid 1 at all.
    Hidden,
    /// hidepid=noaccess (1): /proc lists pid 1 but refuses to read it.
    Denied,
    /// Not Linux.
    Other,
}

/// pid 1 as this user sees it, told apart by reading its stat file:
/// `Path::exists` gives false for a refused read as for a missing file.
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

/// Whether this user sees pid 1 in /proc: Linux without hidepid, or as
/// root.
fn init_visible() -> bool {
    init_seen() == Init::Visible
}

/// `lsc check` of `source` fails and says `want`.
fn refused(dir: &Path, args: &[&str], source: &str, want: &str) {
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(dir, args);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "lsc {args:?} passed:\n{}{stderr}", text(&out.stdout));
    assert!(stderr.contains(want), "lsc {args:?}:\n{stderr}\nwanted: {want}");
}

fn shown_error() -> &'static str {
    "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  if e is SandboxError: return \"sandbox\"
  if e is PermissionError: return \"permission\"
  \"error: \" + e.message
"
}

/// The error of a read under `proc.read.user(name)` on macOS when `name`
/// is no account this read can place: not in /etc/passwd and not this
/// program's own session's user. On Linux such a narrowing keeps
/// nothing, silently, as on main: this read places only /etc/passwd's
/// accounts and its own.
fn unplaced(name: &str) -> String {
    format!(
        "proc.read.user(\"{name}\"): no account of that name is known here: macOS keeps ordinary accounts \
         in Directory Services, which this program reaches only for its own session's user"
    )
}

/// Part 1's program: itself in the list, a child's info, and its children.
fn table_source() -> String {
    shown_error().to_string()
        + "
fn main[proc, log, clock]() -> int in 0..255:
  me = proc.selfPid()
  all <= proc.list()
  if all is IoError:
    _ <= log.out(\"list=\" + shown(all))
    return 1
  let mine = \"none\"
  let seen_init = false
  for p in all:
    if p.pid == me: now mine = f'${p.parent} ${p.state} ${p.name}'
    if p.pid == 1: now seen_init = true
  _ <= log.out(\"self=\" + mine)
  _ <= log.out(f'count=${all.length()}')
  _ <= log.out(f'init=${seen_init}')
  child <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if child is IoError: return 2
  await clock.sleepMs(300)
  one <= proc.info(child.pid)
  if one is IoError:
    _ <= log.out(\"info=\" + shown(one))
  else:
    age = clock.nowMs().mul(1000000, saturate).sub(one.startNs, saturate)
    _ <= log.out(f'info=${one.parent == me} ${one.state} ${one.name}')
    _ <= log.out(f'young=${age >= -2000000000 and age < 10000000000}')
    _ <= log.out(f'cpu=${one.cpuNs is int} rss=${one.residentBytes is int} uid=${one.uid}')
  kids <= proc.children(me)
  if kids is IoError:
    _ <= log.out(\"children=\" + shown(kids))
  else:
    let found = false
    for k in kids:
      if k.pid == child.pid: now found = true
    _ <= log.out(f'children=${found} ${kids.length()}')
  gone <= proc.info(2147483000)
  _ <= log.out(\"missing=\" + (if gone is IoError: shown(gone) else: \"found\"))
  zero <= proc.info(0)
  _ <= log.out(\"zero=\" + (if zero is IoError: shown(zero) else: f'found ${zero.pid}'))
  let checked = 0
  let moved = 0
  for p in all:
    if checked >= 50: break
    again <= proc.info(p.pid)
    if again is ProcInfo:
      now checked = checked.add(1, saturate)
      if again.startNs != p.startNs or again.pid != p.pid: now moved = moved.add(1, saturate)
    elif again is not NotFoundError:
      now moved = moved.add(1, saturate)
  _ <= log.out(f'stable=${moved} ${checked > 2}')
  now child.kill(force: true)
  _ <= child.wait()
  0
"
}

#[test]
fn list_info_and_children_see_this_program_and_its_child() {
    let dir = fresh("table");
    let exe = built(&dir, &table_source(), &[]);
    let out = lines(&exe);
    let me = std::process::id();
    let mine = field(&out, "self");
    // Its main thread runs, or sleeps while an I/O thread reads the table
    // for it: /proc's state is the main thread's.
    let running = mine.starts_with(&format!("{me} running "));
    assert!(running || mine.starts_with(&format!("{me} sleeping ")), "self: {mine} (this test is {me})");
    assert!(mine.ends_with(" main"), "self: {mine}");
    assert!(field(&out, "count").parse::<usize>().unwrap() > 2, "{out:?}");
    if init_visible() {
        assert_eq!(field(&out, "init"), "true", "{out:?}");
    }
    assert_eq!(field(&out, "info"), "true sleeping sleep", "{out:?}");
    assert_eq!(field(&out, "young"), "true", "{out:?}");
    let uid = text(&Command::new("id").arg("-u").output().unwrap().stdout).trim().to_string();
    assert_eq!(field(&out, "cpu"), format!("true rss=true uid={uid}"), "{out:?}");
    assert_eq!(field(&out, "children"), "true 1", "{out:?}");
    assert_eq!(field(&out, "missing"), "notFound", "{out:?}");
    // Linux has no pid 0; macOS's kernel_task is pid 0, which a list
    // gives, so `proc.info(0)` finds it there.
    if cfg!(target_os = "macos") {
        assert_eq!(field(&out, "zero"), "found 0", "{out:?}");
    } else {
        assert_eq!(field(&out, "zero"), "notFound", "{out:?}");
    }
    // Every listed process that is still there is found by `proc.info`
    // with the same pid and `startNs`: the boot time behind `startNs` does
    // not move between reads.
    assert_eq!(field(&out, "stable"), "0 true", "{out:?}");
}

/// Part 2's program: the same reads through `proc.read.user(name)` with
/// this account's name, and a `proc.only` where `proc` is wanted.
/// Its `shown` is `shown_error()`'s, `PermissionError` included, for
/// hidepid=noaccess hosts.
const NARROWED: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  if e is SandboxError: return \"sandbox\"
  if e is PermissionError: return \"permission\"
  \"error: \" + e.message

fn look[proc.read, log](name: str, me: int) -> null | IoError:
  all <= proc.list()
  listed = all!
  let mine = false
  let init = false
  let others = 0
  for p in listed:
    if p.pid == me: now mine = true
    if p.pid == 1: now init = true
    if p.user != name: now others = others.add(1, saturate)
  _ <= log.out(f'self=${mine}')
  _ <= log.out(f'init=${init}')
  _ <= log.out(f'others=${others}')
  one <= proc.info(1)
  _ <= log.out(\"info1=\" + (if one is IoError: shown(one) else: \"found\"))
  own <= proc.info(me)
  _ <= log.out(\"own=\" + (if own is IoError: shown(own) else: \"found\"))
  null

fn starter[proc, log]() -> null | IoError:
  all <= proc.list()
  _ <= log.out(\"only=\" + (if all is IoError: shown(all) else: \"listed\"))
  null

fn main[proc, env, log]() -> int in 0..255:
  name = env.userName() ?: \"\"
  _ <= log.out(\"user=\" + name)
  r <= look[proc.read.user(name), log](name, proc.selfPid())
  if r is IoError:
    _ <= log.out(\"look=\" + shown(r))
  s <= starter[proc.only(\"/bin/true\"), log]()
  if s is IoError: return 1
  0
";

#[test]
fn a_user_narrowing_keeps_that_users_processes_alone() {
    let dir = fresh("narrowed");
    let exe = built(&dir, NARROWED, &[]);
    let out = lines(&exe);
    assert_eq!(field(&out, "only"), "sandbox", "{out:?}");
    if field(&out, "user").is_empty() || field(&out, "user") == "root" {
        eprintln!("skipped the user narrowing: this account has no name, or is root");
        return;
    }
    if runs_as_overflow() {
        // The overflow ID's account passes no narrowing, its own included.
        assert_eq!(field(&out, "self"), "false", "{out:?}");
        assert_eq!(field(&out, "others"), "0", "{out:?}");
        assert_eq!(field(&out, "own"), "sandbox", "{out:?}");
        return;
    }
    assert_eq!(field(&out, "self"), "true", "{out:?}");
    assert_eq!(field(&out, "others"), "0", "{out:?}");
    assert_eq!(field(&out, "own"), "found", "{out:?}");
    assert_eq!(field(&out, "init"), "false", "{out:?}");
    match init_seen() {
        Init::Visible => assert_eq!(field(&out, "info1"), "sandbox", "{out:?}"),
        // hidepid=invisible: pid 1 is no process this user can see.
        Init::Hidden => assert_eq!(field(&out, "info1"), "notFound", "{out:?}"),
        // hidepid=noaccess: the kernel refuses the read before the
        // narrowing sees whose process it is.
        Init::Denied => assert_eq!(field(&out, "info1"), "permission", "{out:?}"),
        Init::Other => {}
    }
}

/// Part 1: inside a user namespace, /proc shows every user ID the
/// namespace does not map as the overflow ID (65534, `nobody` in
/// /etc/passwd), so root's processes show as `nobody`'s. A narrowing to
/// that account keeps none of them, as `proc.inspect.user` does. In a namespace with no mapping at all, every process, this one
/// included, shows as the overflow ID: the list is empty, and `proc.info`
/// of this program is a `SandboxError`, and its child, which the whole
/// `proc.read` finds, is not among its children. No mapping is written,
/// so the test runs where writing uid_map is refused, as under the PR sandbox.
const OVERFLOW: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  if e is SandboxError: return \"sandbox\"
  if e is PermissionError: return \"permission\"
  \"error: \" + e.message

fn kids[proc.read](me: int) -> str:
  got <= proc.children(me)
  if got is IoError: return shown(got)
  f'${got.length()}'

fn look[proc.read, log](me: int) -> null | IoError:
  all <= proc.list()
  _ <= log.out(\"listed=\" + (if all is IoError: shown(all) else: f'${all.length()}'))
  own <= proc.info(me)
  _ <= log.out(\"own=\" + (if own is IoError: shown(own) else: \"found\"))
  narrowed <= kids(me)
  _ <= log.out(\"children=\" + narrowed)
  null

fn main[proc, log, args]():
  name = args.list().get(0) ?: \"\"
  me = proc.selfPid()
  started <= proc.start(\"/bin/sleep\", args: [\"30\"])
  if started is IoError:
    _ <= log.out(\"start: \" + started.message)
    return
  child = started
  whole <= kids[proc.read](me)
  _ <= log.out(\"whole=\" + whole)
  _ <= look[proc.read.user(name), log](me)
  now child.kill(force: true)
  _ <= child.wait()
  now child.close()
";

#[test]
fn an_unmapped_user_id_is_no_account_under_a_narrowing() {
    if !cfg!(target_os = "linux") {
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
    let probe = Command::new("unshare").args(["--user", "true"]).output();
    if !probe.map(|o| o.status.success()).unwrap_or(false) {
        eprintln!("skipped: this host refuses unprivileged user namespaces");
        return;
    }
    let dir = fresh("overflow");
    let exe = built(&dir, OVERFLOW, &[]);
    let out = Command::new("unshare").arg("--user").arg(&exe).arg(&name).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    assert_eq!(text(&out.stdout), "whole=1\nlisted=0\nown=sandbox\nchildren=0\n", "{}", text(&out.stderr));
}

/// Again: a narrowed `proc.read` on Linux reads the configured
/// overflow ID from /proc/sys/kernel/overflowuid, through `proc.osRead`'s
/// kind 8, and does not guess 65534, as
/// tests/proc_inspect.rs `a_narrowed_read_reads_the_configured_overflow_id`
/// shows for `proc.inspect`. Under strace the open of that file succeeds.
/// A host's real nondefault setting is not tested: changing it needs root.
#[test]
fn a_narrowed_proc_read_reads_the_configured_overflow_id() {
    let Some(strace) = strace_tool::usable(
        &["-f", "-qq", "-o", "/dev/null", "-e", "trace=openat"],
        "to trace the overflow read",
    ) else {
        eprintln!("skipped: no usable strace");
        return;
    };
    let dir = fresh("overflow-read");
    let exe = built(&dir, OVERFLOW, &[]);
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
    // This program remains visible through proc.info narrowed to its own
    // name unless its UID is the configured overflow UID.
    let own = if runs_as_overflow() { "own=sandbox\n" } else { "own=found\n" };
    assert!(text(&out.stdout).contains(own), "{}{}", text(&out.stdout), text(&out.stderr));
}

/// Where the overflow ID can't be
/// read, a narrowed `proc.read` fails rather than guess, with an error
/// that names /proc/sys/kernel/overflowuid. strace fails only the open of
/// that file with `errno` (`-P` keeps every other open untouched); the
/// read with no narrowing still answers. Returns the program's standard
/// output, each error as its member (`permission`, `notFound`, `sandbox`,
/// `other` for `OtherIoError`, `unexpected` for any other `IoError`), the
/// message after `permission`, `other` and `unexpected`, or None without a
/// usable strace.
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
            "if e is PermissionError: return \"permission\"",
            "if e is PermissionError: return \"permission: \" + e.message\n  if e is OtherIoError: return \"other: \" + e.message",
        )
        .replace("  \"error: \" + e.message", "  \"unexpected: \" + e.message");
    assert!(source.contains("\"other: \"") && source.contains("\"unexpected: \""), "{source}");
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
fn a_narrowed_proc_read_fails_where_the_overflow_id_cannot_be_read() {
    let Some(out) = overflow_refused("EACCES") else { return };
    let refused = "permission: /proc/sys/kernel/overflowuid: permission denied";
    assert_eq!(out, format!("whole=1\nlisted={refused}\nown={refused}\nchildren={refused}\n"));
}

/// A missing file (ENOENT, as /proc mounted with `subset=pid` gives) is
/// an `OtherIoError` naming the file, never a `NotFoundError`, which a
/// caller of `proc.info` would take for a process that has ended.
#[test]
fn a_narrowed_proc_read_names_a_missing_overflow_file() {
    let Some(out) = overflow_refused("ENOENT") else { return };
    let missing = "other: /proc/sys/kernel/overflowuid: cannot be read (not found)";
    assert_eq!(out, format!("whole=1\nlisted={missing}\nown={missing}\nchildren={missing}\n"));
}

/// Part 2: a narrowing to a name this read cannot place. On macOS,
/// ordinary accounts live in Directory Services, not /etc/passwd, and a
/// program without libSystem reaches only its own session's name, so
/// such a narrowing would hide that user's processes silently: each of
/// the three calls is an `UnsupportedError` there instead, as
/// `proc.inspect.user`'s is. On Linux, a name this read cannot resolve
/// matches no process, as on main; /etc/passwd need not name every
/// visible UID.
const UNKNOWN: &str = "fn shown(e: IoError) -> str:
  if e is UnsupportedError: return \"unsupported \" + e.message
  if e is SandboxError: return \"sandbox\"
  \"error: \" + e.message

fn look[proc.read, log](me: int) -> null | IoError:
  all <= proc.list()
  _ <= log.out(\"list=\" + (if all is IoError: shown(all) else: f'${all.length()}'))
  one <= proc.info(me)
  _ <= log.out(\"info=\" + (if one is IoError: shown(one) else: \"found\"))
  kids <= proc.children(me)
  _ <= log.out(\"children=\" + (if kids is IoError: shown(kids) else: f'${kids.length()}'))
  null

fn main[proc, log]():
  _ <= look[proc.read.user(\"lsc-no-such-account-8429\"), log](proc.selfPid())
";

#[test]
fn a_narrowing_to_an_account_this_read_cannot_place_is_never_silent() {
    let dir = fresh("unknown");
    let exe = built(&dir, UNKNOWN, &[]);
    let out = lines(&exe);
    if cfg!(target_os = "macos") {
        let message = unplaced("lsc-no-such-account-8429");
        let want: Vec<String> =
            ["list", "info", "children"].iter().map(|call| format!("{call}=unsupported {message}")).collect();
        assert_eq!(out, want, "{out:?}");
    } else {
        assert_eq!(out, ["list=0", "info=sandbox", "children=0"], "{out:?}");
    }
}

/// Narrowings nest, as an intersection, and reach a task's reads.
const NESTED: &str = "fn count[proc.read]() -> int:
  all <= proc.list()
  if all is IoError: return -1
  all.length()

fn inner[proc.read](other: str) -> int:
  n <= count[proc.read.user(other)]()
  n

fn viaTask[proc.read, task]() -> int:
  h = task count()
  n <= h
  n

fn main[proc, env, log, task]():
  name = env.userName() ?: \"\"
  _ <= log.out(\"user=\" + name)
  mine <= count[proc.read.user(name)]()
  _ <= log.out(f'mine=${mine > 0}')
  same <= inner[proc.read.user(name)](name)
  _ <= log.out(f'same=${same == mine}')
  both <= inner[proc.read.user(name)](\"lsc-no-such-user\")
  _ <= log.out(f'both=${both}')
  outer <= inner[proc.read.user(\"lsc-no-such-user\")](name)
  _ <= log.out(f'outer=${outer}')
  tasked <= viaTask[proc.read.user(name), task]()
  _ <= log.out(f'tasked=${tasked > 0}')
  nobody <= viaTask[proc.read.user(\"lsc-no-such-user\"), task]()
  _ <= log.out(f'nobody=${nobody}')
";

#[test]
fn user_narrowings_nest_and_reach_tasks() {
    let dir = fresh("nested");
    let exe = built(&dir, NESTED, &[]);
    let out = lines(&exe);
    if field(&out, "user").is_empty() {
        eprintln!("skipped: this account has no name");
        return;
    }
    // A narrowing to a name this read cannot place matches nothing on
    // Linux and fails the read on macOS: `count` gives -1.
    let none = if cfg!(target_os = "macos") { "-1" } else { "0" };
    // The overflow ID's account passes no narrowing, its own name's included.
    let kept = if runs_as_overflow() { "false" } else { "true" };
    assert_eq!(field(&out, "mine"), kept, "{out:?}");
    assert_eq!(field(&out, "both"), none, "{out:?}");
    assert_eq!(field(&out, "outer"), none, "{out:?}");
    assert_eq!(field(&out, "tasked"), kept, "{out:?}");
    assert_eq!(field(&out, "nobody"), none, "{out:?}");
}

#[test]
fn proc_only_holds_no_proc_read_and_proc_read_starts_nothing() {
    let dir = fresh("checker");
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn count[proc.read]() -> int:
  all <= proc.list()
  if all is IoError: return 0
  all.length()

fn main[proc]():
  n <= count[proc.only(\"/bin/ps\")]()
",
        "which `proc.only(path)` does not hold",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn run[proc.read]():
  _ <= proc.start(\"/bin/true\")

fn main[proc]():
  run()
",
        "needs `proc`",
    );
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn main[proc]():
  _ <= proc.osRead(0, 0)
",
        "osRead",
    );
}

#[test]
fn node_refuses_the_process_table() {
    let dir = fresh("node");
    let calls = [("proc.list()", "list"), ("proc.info(1)", "info"), ("proc.children(1)", "children")];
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
    // A function that lists `proc.read` beside `fs.read` and reads no
    // table still builds for node: each capability gets its own value.
    let source = "fn read[proc.read, fs.read](path: str) -> str:
  r <= fs.readTextStrict(path)
  r catch \"\"

fn main[proc, fs, log]():
  text <= read(\"/dev/null\")
  _ <= log.out(f'read=${text.length()}')
";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let js = dir.join("main.mjs");
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    if let Ok(ran) = Command::new("node").arg(&js).output() {
        assert_eq!(text(&ran.stdout), "read=0\n", "{}", text(&ran.stderr));
    }
    // A `main` that lists `proc.read` and not `proc` builds and runs on node
    // too: its `proc.read` needs no `proc` root.
    let leaf = source.replace("fn main[proc, fs, log]():", "fn main[proc.read, fs, log]():");
    assert_ne!(leaf, source);
    std::fs::write(dir.join("main.lsc"), &leaf).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    if let Ok(ran) = Command::new("node").arg(&js).output() {
        assert_eq!(text(&ran.stdout), "read=0\n", "{}", text(&ran.stderr));
    }
}

/// Part 4: `main[proc.read]` under `--grant proc.read.user=<name>`.
/// It asks `proc.info` of the pid its argument names: this test's, which
/// this user always sees.
const GRANTED: &str = "fn main[proc.read, log, args]() -> int in 0..255:
  all <= proc.list()
  _ <= log.out(\"count=\" + (if all is IoError: \"error: \" + all.message else: f'${all.length()}'))
  pid = int.parse(args.list().get(0) ?: \"\") catch 1
  one <= proc.info(pid)
  _ <= log.out(\"one=\" + (if one is SandboxError: \"sandbox\" elif one is IoError: one.message else: \"found\"))
  0
";

/// The lines `exe`, run with `argument`, prints, which must succeed.
fn lines_with(exe: &Path, argument: &str) -> Vec<String> {
    let out = Command::new(exe).arg(argument).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    text(&out.stdout).lines().map(str::to_string).collect()
}

#[test]
fn a_launch_grant_narrows_mains_proc_read() {
    let me = std::process::id().to_string();
    let dir = fresh("granted");
    let exe = built(&dir, GRANTED, &["proc.read.user=lsc-no-such-user", "log", "args"]);
    let out = lines_with(&exe, &me);
    if cfg!(target_os = "macos") {
        // No account of that name is known here.
        assert_eq!(field(&out, "count"), format!("error: {}", unplaced("lsc-no-such-user")), "{out:?}");
        assert_eq!(field(&out, "one"), unplaced("lsc-no-such-user"), "{out:?}");
    } else {
        assert_eq!(field(&out, "count"), "0", "{out:?}");
        assert_eq!(field(&out, "one"), "sandbox", "{out:?}");
    }
    let whole = built(&fresh("whole"), GRANTED, &["proc.read", "log", "args"]);
    let out = lines_with(&whole, &me);
    let count: usize = field(&out, "count").parse().unwrap_or_else(|_| panic!("count: {out:?}"));
    assert!(count > 0, "{out:?}");
    assert_eq!(field(&out, "one"), "found", "{out:?}");
}

/// Part 5's program: whether `proc.list()` reads the table.
const SANDBOXED: &str = "fn main[proc.read, log]():
  all <= proc.list()
  if all is PermissionError: _ <= log.out(\"list=refused\")
  elif all is IoError: _ <= log.out(\"list=error: \" + all.message)
  else: _ <= log.out(\"list=read\")
";

/// Part 5: under `lsc run --os-sandbox`, `proc.read` has no
/// Landlock rule yet: one that opened /proc's stat files would open every
/// process's cmdline too, so the read fails closed,
/// where Landlock holds; without the flag it reads.
#[test]
fn the_os_sandbox_keeps_proc_read_out_of_proc_for_now() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("sandbox");
    std::fs::write(dir.join("main.lsc"), SANDBOXED).unwrap();
    let free = lsc(&dir, &["run", "main.lsc"]);
    assert!(free.status.success(), "{}", text(&free.stderr));
    assert_eq!(text(&free.stdout), "list=read\n");
    let out = lsc(&dir, &["run", "--os-sandbox", "main.lsc"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    if text(&out.stderr).contains("no Landlock") {
        eprintln!("skipped: this kernel has no Landlock");
        return;
    }
    assert_eq!(text(&out.stdout), "list=refused\n", "{}", text(&out.stderr));
}

/// Part 6's program: `proc.read?` before a narrowed `fs.read` in the
/// callee's list, in a block call, plain calls and a forwarded `?`.
const OPTIONAL: &str = "fn peek[proc.read?, fs.read, net?](path: str, body: () -> unit) -> str:
  body()
  text <= fs.readTextStrict(path)
  if text is SandboxError: return \"sandbox\"
  if text is IoError: return \"error: \" + text.message
  \"read\"

fn count[proc.read?, fs.read](path: str) -> str:
  let held = \"absent\"
  if proc.read != null:
    all <= proc.list()
    now held = if all is IoError: \"error: \" + all.message else: \"present\"
  text <= fs.readTextStrict(path)
  got = if text is SandboxError: \"sandbox\" elif text is IoError: \"error: \" + text.message else: \"read\"
  held + \" \" + got

fn relay[proc.read?, fs.read](dir: str, path: str) -> str:
  r <= count[proc.read?, fs.read.under(dir)](path)
  r

fn main[proc, fs, net, log, args]():
  dir = args.list().get(0) ?: \"\"
  outside = args.list().get(1) ?: \"\"
  block <= peek[fs.read.under(dir), net](outside):
    _ <= log.out(\"ran=true\")
  _ <= log.out(\"block=\" + block)
  blockWith <= peek[proc.read, fs.read.under(dir)](outside):
    pass
  _ <= log.out(\"blockWith=\" + blockWith)
  absent <= count[fs.read.under(dir)](outside)
  _ <= log.out(\"absent=\" + absent)
  present <= count[proc.read, fs.read.under(dir)](outside)
  _ <= log.out(\"present=\" + present)
  narrowed <= count[proc.read.user(\"lsc-no-such-user\"), fs.read.under(dir)](outside)
  _ <= log.out(\"narrowed=\" + narrowed)
  inside <= count[fs.read.under(dir)](dir + \"/inner.txt\")
  _ <= log.out(\"inside=\" + inside)
  forwarded <= relay[proc.read, fs.read](dir, outside)
  _ <= log.out(\"forwarded=\" + forwarded)
  forwardedAbsent <= relay[fs.read](dir, outside)
  _ <= log.out(\"forwardedAbsent=\" + forwardedAbsent)
";

/// Part 6: an optional `proc.read?` takes its own place among the values a
/// call passes, so a `fs.read.under(dir)` after it stays narrowed: a file
/// outside `dir` is a `SandboxError` whether `proc.read` is there or not
/// (a block call gave the narrowing's place to
/// `proc.read` and `fs.read` none, which reads everything).
#[test]
fn an_optional_proc_read_keeps_the_values_after_it_in_place() {
    let dir = fresh("optional");
    let allowed = dir.join("allowed");
    std::fs::create_dir_all(&allowed).unwrap();
    std::fs::write(allowed.join("inner.txt"), "in").unwrap();
    let outside = dir.join("outside.txt");
    std::fs::write(&outside, "out").unwrap();
    let exe = built(&dir, OPTIONAL, &[]);
    let out = Command::new(&exe).arg(&allowed).arg(&outside).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let out: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&out, "ran"), "true", "{out:?}");
    assert_eq!(field(&out, "block"), "sandbox", "{out:?}");
    assert_eq!(field(&out, "blockWith"), "sandbox", "{out:?}");
    assert_eq!(field(&out, "absent"), "absent sandbox", "{out:?}");
    assert_eq!(field(&out, "present"), "present sandbox", "{out:?}");
    // On macOS the narrowing to a name it cannot place fails the read
    // loudly; either way the file outside `dir` stays refused.
    let narrowed = if cfg!(target_os = "macos") {
        format!("error: {} sandbox", unplaced("lsc-no-such-user"))
    } else {
        "present sandbox".to_string()
    };
    assert_eq!(field(&out, "narrowed"), narrowed, "{out:?}");
    assert_eq!(field(&out, "inside"), "absent read", "{out:?}");
    assert_eq!(field(&out, "forwarded"), "present sandbox", "{out:?}");
    assert_eq!(field(&out, "forwardedAbsent"), "absent sandbox", "{out:?}");
}

/// Part 7's program: `proc.read` through a type parameter's bound, in a
/// program that narrows, with the struct's method listing its
/// capabilities in the other order (instances.lsc, `valueCapabilities`).
const BOUND: &str = "interface Counter:
  fn count[proc.read, fs.read](self, path: str) -> str

struct Table impl Counter:
  fn count[fs.read, proc.read](self, path: str) -> str:
    all <= proc.list()
    held = if all is IoError: \"error: \" + all.message else: f'${all.length() > 0}'
    text <= fs.readTextStrict(path)
    got = if text is SandboxError: \"sandbox\" elif text is IoError: \"error: \" + text.message else: \"read\"
    held + \" \" + got

fn viaBound<T: Counter>[proc.read, fs.read](x: T, path: str) -> str:
  r <= x.count(path)
  r

fn main[proc, fs, log, args]():
  dir = args.list().get(0) ?: \"\"
  outside = args.list().get(1) ?: \"\"
  whole <= viaBound[proc.read, fs.read.under(dir)](Table(), outside)
  _ <= log.out(\"whole=\" + whole)
  nobody <= viaBound[proc.read.user(\"lsc-no-such-user\"), fs.read.under(dir)](Table(), dir + \"/inner.txt\")
  _ <= log.out(\"nobody=\" + nobody)
";

/// Part 7: a call through a generic bound passes `proc.read` and a
/// narrowed `fs.read` each to its own place, in the struct method's order:
/// the table is read whole or narrowed to nobody, and the file outside
/// `dir` stays a `SandboxError` (this was
/// refused as a narrowed capability through a bound).
#[test]
fn proc_read_passes_through_a_type_parameters_bound() {
    let dir = fresh("bound");
    let allowed = dir.join("allowed");
    std::fs::create_dir_all(&allowed).unwrap();
    std::fs::write(allowed.join("inner.txt"), "in").unwrap();
    let outside = dir.join("outside.txt");
    std::fs::write(&outside, "out").unwrap();
    let exe = built(&dir, BOUND, &[]);
    let out = Command::new(&exe).arg(&allowed).arg(&outside).output().unwrap();
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let out: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&out, "whole"), "true sandbox", "{out:?}");
    let nobody = if cfg!(target_os = "macos") {
        format!("error: {} read", unplaced("lsc-no-such-user"))
    } else {
        "false read".to_string()
    };
    assert_eq!(field(&out, "nobody"), nobody, "{out:?}");
}

/// Part 7's second program: `proc.info` of a thread id and of its process.
const THREAD: &str = "fn shown(e: IoError) -> str:
  if e is NotFoundError: return \"notFound\"
  \"error: \" + e.message

fn main[proc, log, args]():
  tid = int.parse(args.list().get(0) ?: \"\") catch 0
  leader = int.parse(args.list().get(1) ?: \"\") catch 0
  t <= proc.info(tid)
  _ <= log.out(\"thread=\" + (if t is IoError: shown(t) else: f'found ${t.pid}'))
  l <= proc.info(leader)
  _ <= log.out(\"leader=\" + (if l is IoError: shown(l) else: f'found ${l.pid}'))
";

/// Part 7, again: on Linux /proc/<tid> opens for a thread that leads no
/// process, but `proc.info(tid)` is `NotFoundError`, as `proc.list()`
/// leaves it out, never a `ProcInfo` whose pid is the thread's (status's
/// Tgid).
#[test]
fn info_of_a_thread_that_leads_no_process_is_not_found() {
    if !cfg!(target_os = "linux") {
        return;
    }
    // The thread this test holds until the program has read it, by its own
    // id (/proc/thread-self names it), so the id names a live thread.
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let (told, tell) = std::sync::mpsc::channel::<u32>();
    let held = std::thread::spawn(move || {
        let link = std::fs::read_link("/proc/thread-self").unwrap();
        let tid = link.file_name().unwrap().to_str().unwrap().parse::<u32>().unwrap();
        told.send(tid).unwrap();
        let _ = stopped.recv();
    });
    let me = std::process::id();
    let tid = tell.recv().unwrap();
    assert_ne!(tid, me);
    let dir = fresh("thread");
    let exe = built(&dir, THREAD, &[]);
    let out = Command::new(&exe).arg(tid.to_string()).arg(me.to_string()).output().unwrap();
    let alive = Path::new(&format!("/proc/self/task/{tid}")).exists();
    stop.send(()).unwrap();
    held.join().unwrap();
    assert!(alive, "thread {tid} ended before the program read it");
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let out: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    assert_eq!(field(&out, "thread"), "notFound", "{out:?}");
    assert_eq!(field(&out, "leader"), format!("found {me}"), "{out:?}");
}

/// A call of a function that lists only `proc.read` may wait, so `if got
/// <= count():` whose body never reads `got` gets the help that names the
/// wait (typer_type_tests.lsc, `mayWait`). `count`'s body waits on nothing,
/// so only its list says it may.
#[test]
fn a_proc_read_call_counts_as_one_that_may_wait() {
    let dir = fresh("maywait");
    refused(
        &dir,
        &["check", "main.lsc"],
        "fn count[proc.read]() -> int:
  0

fn main[proc, log]():
  if got <= count():
    _ <= log.out(\"listed\")
",
        "waits and binds `got` only when the body reads `got`",
    );
}

/// macOS's route, sysctl kern.proc, builds for macOS arm64.
#[test]
fn macos_builds() {
    let dir = fresh("macos");
    std::fs::write(dir.join("main.lsc"), table_source()).unwrap();
    let exe = dir.join("main-macos");
    let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}
