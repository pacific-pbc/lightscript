//! `listen.inherited(name)`, a
//! listening socket that systemd's socket activation hands over
//! (sd_listen_fds(3)): LISTEN_FDS sockets from fd 3, LISTEN_FDNAMES their
//! names and LISTEN_PID the pid they are for (docs/reference.md,
//! "Inherited sockets").
//!
//! Each test starts the built program as systemd would: the sockets the
//! test opened are dup2'd to fds 3 onward before the exec, and
//! `sh -c 'LISTEN_PID=$$ exec ...'` gives LISTEN_PID the pid the program
//! keeps, since exec keeps the shell's pid.
//!
//! 1. A TCP and a Unix listener, each taken by name, accept a connection.
//!    A socket taken is close-on-exec, and one not taken is not touched.
//! 2. LISTEN_PID missing or another pid, LISTEN_FDS missing, not a number
//!    or past 1024, LISTEN_FDNAMES missing or not one name per socket, an
//!    unknown name (never fd 3), a name two sockets share, an fd that is
//!    no listening stream socket (a connected socket, a UDP socket, a
//!    listening Unix SOCK_SEQPACKET socket, a file), and a second take of
//!    the same socket are each an `IoError` that names the problem; a
//!    listener whose getsockopt fails under a seccomp filter is that
//!    error, never "not a listening stream socket"; and one whose SO_DOMAIN
//!    reads as a family other than AF_UNIX, AF_INET or AF_INET6 (under a
//!    seccomp filter, as no build host can make one) is refused.
//! 3. Under `listen.onlyPath`, `net.only` or `net.onlyPath`, in a call's
//!    list or as a launch grant (`--grant`), it is a
//!    `SandboxError`; a function without `net` is a compile error, as is
//!    a call without `<=`.
//! 4. Node: a compile error with help. macOS: it builds (cross-built here)
//!    and is an `UnsupportedError` there.
//! 5. A socket whose open file description another holder made blocking
//!    again never wedges the program: each accept makes it nonblocking
//!    before it tries, so no accept blocks under the runtime's I/O lock;
//!    where a seccomp filter refuses F_SETFL, that accept fails with EPERM
//!    at once.
//! 6. Where the host has `systemd-socket-activate`, systemd's own tool
//!    hands the socket over for real: a Unix one, and a TCP one on
//!    127.0.0.2, beyond the 127.0.0.1 `listen.tcp` binds.

#![cfg(unix)]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory for one test, never reused, so no test removes
/// anything.
fn fresh(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    // Short: a Unix socket's path must fit in 107 bytes.
    let dir =
        std::env::temp_dir().join(format!("li-{name}-{}-{}-{n}", std::process::id(), stamp % 1_000_000_000));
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

/// The program: its arguments are pairs of an action and a name.
/// `take NAME` takes the socket and says so; `serve NAME` takes it,
/// accepts one connection and writes `hello NAME`; `narrowpath NAME`,
/// `narrownet NAME` and `narrownetpath NAME` take it under
/// `listen.onlyPath`, `net.only` and `net.onlyPath`. Each take prints `<label> ok` or `<label> error <kind>
/// <message>`.
const PROGRAM: &str = r#"fn kindOf(e: IoError) -> str:
  if e:
    | is NotFoundError: "notFound"
    | is InvalidError: "invalid"
    | is SandboxError: "sandbox"
    | is UnsupportedError: "unsupported"
    | else: "other"

fn take[listen, net](name: str) -> Listener | IoError:
  r <= listen.inherited(name)
  r

fn shown[log](label: str, r: Listener | IoError) -> Listener | null:
  if r is IoError:
    log(f'${label} error ${kindOf(r)} ${r.message}')
    return null
  log(f'${label} ok')
  r

fn serve(name: str, l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  await conn.write(f'hello ${name}\n'.bytes())!
  now conn.close()
  null

fn main[listen, net, log, args]():
  let action = ""
  for word in args.list():
    if action == "":
      now action = word
      continue
    name = word
    if action == "take":
      r <= take[listen, net](name)
      shown[log](f'take ${name}', r)
    elif action == "serve":
      r <= take[listen, net](name)
      got = shown[log](f'take ${name}', r)
      if l := got:
        s <= serve(name, l)
        if s is IoError:
          log(f'serve ${name} error ${s.message}')
        else:
          log(f'served ${name}')
    elif action == "narrowpath":
      r <= take[listen.onlyPath("/nowhere.sock"), net](name)
      shown[log](f'narrowpath ${name}', r)
    elif action == "narrownet":
      r <= take[listen, net.only("localhost", Port(1))](name)
      shown[log](f'narrownet ${name}', r)
    elif action == "narrownetpath":
      r <= take[listen, net.onlyPath("/nowhere.sock")](name)
      shown[log](f'narrownetpath ${name}', r)
    now action = ""
"#;

/// The program, built once for the whole file.
fn program() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| built("build", &[]))
}

/// The program built in a fresh directory named for `name`, with the
/// `--grant` of each of `grants`.
fn built(name: &str, grants: &[&str]) -> PathBuf {
    built_source(name, PROGRAM, grants)
}

/// `source` built in a fresh directory named for `name`, with the
/// `--grant` of each of `grants`.
fn built_source(name: &str, source: &str, grants: &[&str]) -> PathBuf {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let mut args = vec!["build"];
    for grant in grants {
        args.push("--grant");
        args.push(grant);
    }
    args.extend(["main.lsc", "-o", "main"]);
    let out = lsc(&dir, &args);
    assert!(out.status.success(), "build: {}{}", text(&out.stdout), text(&out.stderr));
    dir.join("main")
}

/// Whose pid LISTEN_PID names.
#[derive(Clone, Copy)]
enum Pid {
    /// The program's own, as systemd sets it.
    Own,
    /// Another process's.
    Other(u32),
    /// None: LISTEN_PID is not set.
    Unset,
}

/// How the program is started: LISTEN_FDS (`None` for unset; else the
/// count of `fds` unless `count` says otherwise), LISTEN_FDNAMES and
/// LISTEN_PID.
struct Launch<'a> {
    fds: Vec<RawFd>,
    count: Option<Option<&'a str>>,
    names: Option<&'a str>,
    pid: Pid,
}

impl<'a> Launch<'a> {
    fn new(fds: Vec<RawFd>, names: &'a str) -> Self {
        Launch { fds, count: None, names: Some(names), pid: Pid::Own }
    }
}

unsafe extern "C" {
    fn fcntl(fd: i32, command: i32, ...) -> i32;
    fn dup2(from: i32, to: i32) -> i32;
}

/// F_DUPFD_CLOEXEC: 1030 on Linux, 67 on macOS.
fn dup_cloexec() -> i32 {
    if cfg!(target_os = "macos") { 67 } else { 1030 }
}

/// The program started with `launch`'s sockets at fds 3 onward and
/// `args`, as a `Command` whose output the caller takes.
fn command(launch: &Launch, args: &[&str]) -> Command {
    command_of(program(), launch, args)
}

/// `command`, of the program at `binary`.
fn command_of(binary: &Path, launch: &Launch, args: &[&str]) -> Command {
    let script = match launch.pid {
        Pid::Own => "LISTEN_PID=$$ exec \"$0\" \"$@\"",
        _ => "exec \"$0\" \"$@\"",
    };
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg(script).arg(binary).args(args);
    command.env_remove("LISTEN_FDS").env_remove("LISTEN_PID").env_remove("LISTEN_FDNAMES");
    match launch.count {
        None => {
            command.env("LISTEN_FDS", launch.fds.len().to_string());
        }
        Some(Some(count)) => {
            command.env("LISTEN_FDS", count);
        }
        Some(None) => {}
    }
    if let Some(names) = launch.names {
        command.env("LISTEN_FDNAMES", names);
    }
    if let Pid::Other(pid) = launch.pid {
        command.env("LISTEN_PID", pid.to_string());
    }
    let fds = launch.fds.clone();
    // The copies' slots, made here: the closure allocates nothing, since
    // it runs after a fork of a multithreaded process.
    let mut high = vec![0i32; fds.len()];
    // SAFETY: the closure runs in the forked child before `exec` and makes
    // only fcntl and dup2 calls on descriptors this process holds, into
    // memory made before the fork. Each socket is first copied above 100
    // (close-on-exec), so moving one to its fd never overwrites another
    // not yet moved; dup2 leaves the copy at 3 onward without
    // close-on-exec, as systemd hands them over.
    unsafe {
        command.pre_exec(move || {
            for (i, fd) in fds.iter().enumerate() {
                let copy = fcntl(*fd, dup_cloexec(), 100);
                if copy < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                high[i] = copy;
            }
            for (i, copy) in high.iter().enumerate() {
                if dup2(*copy, 3 + i as i32) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    command
}

/// The program's run with `launch` and `args`: its standard output, after
/// a check that it exited 0.
fn run(launch: &Launch, args: &[&str]) -> String {
    run_of(program(), launch, args)
}

/// `run`, of the program at `binary`.
fn run_of(binary: &Path, launch: &Launch, args: &[&str]) -> String {
    let out = command_of(binary, launch, args).stdin(Stdio::null()).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    stdout
}

/// The line that starts `label `.
fn line<'a>(stdout: &'a str, label: &str) -> &'a str {
    stdout
        .lines()
        .find(|l| l.starts_with(&format!("{label} ")))
        .unwrap_or_else(|| panic!("no `{label}` line in:\n{stdout}"))
}

/// A Unix listener at `dir`/`name`.
fn unix_listener(dir: &Path, name: &str) -> UnixListener {
    UnixListener::bind(dir.join(name)).unwrap()
}

/// A listening Unix SOCK_SEQPACKET socket at `dir`/`name`: a listener,
/// but no stream socket. Linux only (std has no seqpacket listener).
#[cfg(target_os = "linux")]
fn seqpacket_listener(dir: &Path, name: &str) -> std::os::fd::OwnedFd {
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
        fn bind(fd: i32, address: *const u8, length: u32) -> i32;
        fn listen(fd: i32, backlog: i32) -> i32;
    }
    // AF_UNIX (1), SOCK_SEQPACKET (5).
    let fd = unsafe { socket(1, 5, 0) };
    assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
    // SAFETY: `fd` is a new descriptor this test owns alone.
    let owned = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
    // struct sockaddr_un: sa_family_t (16 bits), then the path, NUL-ended.
    let path = dir.join(name);
    let bytes = path.as_os_str().as_bytes();
    assert!(bytes.len() < 108, "{} is too long for a Unix socket", path.display());
    let mut address = [0u8; 110];
    address[..2].copy_from_slice(&1u16.to_ne_bytes());
    address[2..2 + bytes.len()].copy_from_slice(bytes);
    // SAFETY: `address` is a sockaddr_un of 110 bytes that outlives the call.
    let bound = unsafe { bind(fd, address.as_ptr(), address.len() as u32) };
    assert_eq!(bound, 0, "bind: {}", std::io::Error::last_os_error());
    assert_eq!(unsafe { listen(fd, 8) }, 0, "listen: {}", std::io::Error::last_os_error());
    owned
}

/// What a client reads from the socket until the program closes it.
fn read_all(mut stream: impl Read) -> String {
    let mut got = String::new();
    stream.read_to_string(&mut got).unwrap();
    got
}

#[cfg(target_os = "linux")]
#[test]
fn a_tcp_and_a_unix_listener_each_accept_by_name() {
    let dir = fresh("accept");
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let unix = unix_listener(&dir, "ctl.sock");
    // Each connection waits in its listener's queue until the program
    // accepts it.
    let web_client = std::net::TcpStream::connect(tcp.local_addr().unwrap()).unwrap();
    web_client.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let ctl_client = UnixStream::connect(dir.join("ctl.sock")).unwrap();
    ctl_client.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    // The names in the other order from the fds, so a name, not a
    // position, picks each.
    let launch = Launch::new(vec![unix.as_raw_fd(), tcp.as_raw_fd()], "ctl:web");
    let stdout = run(&launch, &["serve", "web", "serve", "ctl"]);
    assert_eq!(line(&stdout, "take web"), "take web ok", "{stdout}");
    assert!(stdout.contains("served web\n"), "{stdout}");
    assert_eq!(line(&stdout, "take ctl"), "take ctl ok", "{stdout}");
    assert!(stdout.contains("served ctl\n"), "{stdout}");
    assert_eq!(read_all(&web_client), "hello web\n");
    assert_eq!(read_all(&ctl_client), "hello ctl\n");
}

/// The `flags:` of fd `fd` of process `pid`, from /proc/<pid>/fdinfo.
#[cfg(target_os = "linux")]
fn fd_flags(pid: u32, fd: i32) -> u32 {
    let info = std::fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")).unwrap();
    let line = info.lines().find(|l| l.starts_with("flags:")).unwrap();
    u32::from_str_radix(line["flags:".len()..].trim(), 8).unwrap()
}

/// A socket taken is close-on-exec (O_CLOEXEC, 0o2000000, as fdinfo shows
/// FD_CLOEXEC) and non-blocking (O_NONBLOCK, 0o4000); one not taken is
/// left as it came, with neither. Read from /proc while the program waits
/// in its accept.
#[cfg(target_os = "linux")]
#[test]
fn a_taken_socket_is_close_on_exec_and_others_are_left_alone() {
    use std::io::BufRead;
    let dir = fresh("flags");
    let a = unix_listener(&dir, "a.sock");
    let b = unix_listener(&dir, "b.sock");
    let launch = Launch::new(vec![a.as_raw_fd(), b.as_raw_fd()], "a:b");
    let mut child =
        command(&launch, &["serve", "a"]).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    stdout.read_line(&mut first).unwrap();
    assert_eq!(first, "take a ok\n");
    // The shell exec'd the program, so the child's pid is the program's.
    let pid = child.id();
    let taken = fd_flags(pid, 3);
    let untaken = fd_flags(pid, 4);
    let client = UnixStream::connect(dir.join("a.sock")).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    assert_eq!(read_all(&client), "hello a\n");
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert!(child.wait().unwrap().success(), "{rest}");
    assert_eq!(taken & 0o2004000, 0o2004000, "fd 3's flags {taken:o}");
    assert_eq!(untaken & 0o2004000, 0, "fd 4's flags {untaken:o}");
}

/// A program that takes `web`, says `ready`, serves one client, says
/// `first served`, and, once a line comes on its standard input, sleeps
/// 100 ms in one task (`tick`) while another waits in an untimed accept
/// that `within` stops after 300 ms, then in an accept timed at 200 ms,
/// then serves one more client within 20 s.
const BLOCKED_PROGRAM: &str = r#"fn tick[clock, log]():
  await clock.sleepMs(100)
  log("tick")

fn waitAccept(l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  now conn.close()
  null

fn serveOne(l: Listener) -> null | IoError:
  c <= l.accept(timeout_ms: 20000)
  conn = c!
  now conn.close()
  null

fn main[listen, net, clock, task, log, stdio]() -> int in 0..255:
  r <= listen.inherited("web")
  if r is IoError:
    log(f'take error ${r.message}')
    return 1
  l = r
  log("ready")
  first <= serveOne(l)
  if first is IoError:
    log(f'first error ${first.message}')
    return 1
  log("first served")
  go <= stdio.input.reader().readLine()
  if go is str:
    pass
  else:
    return 1
  t = task tick()
  late <= within(ms: 300, waitAccept(l))
  if late is TimedOutError:
    log("within timed out")
  else:
    log("within ended otherwise")
  timed <= l.accept(timeout_ms: 200)
  if timed is TimedOutError:
    log("accept timed out")
  else:
    log("accept ended otherwise")
  await t
  served <= serveOne(l)
  if served is IoError:
    log(f'serve error ${served.message}')
    return 1
  log("served")
  0
"#;

/// The child, killed when the test ends early, so a wedged program never
/// outlives a failed test.
struct Killed(std::process::Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The program's standard output, a line at a time, on a channel.
fn output_lines(stdout: std::process::ChildStdout) -> std::sync::mpsc::Receiver<String> {
    use std::io::BufRead;
    let (send, lines) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

/// Lines from `lines` into `seen` until one is `want`; a panic that says
/// the program is wedged when none comes within 20 s.
fn until(lines: &std::sync::mpsc::Receiver<String>, want: &str, seen: &mut Vec<String>) {
    let limit = Duration::from_secs(20);
    while !seen.iter().any(|l| l == want) {
        match lines.recv_timeout(limit) {
            Ok(line) => seen.push(line),
            Err(_) => panic!("no `{want}` within {limit:?}: the program is wedged; it wrote {seen:?}"),
        }
    }
}

/// O_NONBLOCK on Linux.
const NONBLOCK: i32 = 0o4000;

/// O_NONBLOCK lives on the open file description, which every copy of a
/// listener shares: here the test keeps its own copy, as systemd and a
/// hand-over's other instance do, and clears it once the program has taken
/// the socket (which set it) and served a client with it, as the
/// production stall's flag was cleared after many good accepts. Each
/// accept still never blocks the program:
/// a sleep in another task ends, `within` stops an untimed accept, a timed
/// accept times out, the description is nonblocking again, and the
/// listener still serves. Before the fix, accept4 blocked under the I/O
/// lock, and every wait in the program stalled behind it (a production
/// stall of a proxy, Dec 2026), so this test failed after 20 s with no
/// `within timed out` line.
#[cfg(target_os = "linux")]
#[test]
fn a_listener_another_holder_made_blocking_never_wedges_the_program() {
    use std::io::Write;
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = tcp.local_addr().unwrap();
    let fd = tcp.as_raw_fd();
    let binary = built_source("blocked", BLOCKED_PROGRAM, &[]);
    let launch = Launch::new(vec![fd], "web");
    let mut child = Killed(
        command_of(&binary, &launch, &[])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut stdin = child.0.stdin.take().unwrap();
    let lines = output_lines(child.0.stdout.take().unwrap());
    let mut seen = Vec::new();
    until(&lines, "ready", &mut seen);
    let first = std::net::TcpStream::connect(address).unwrap();
    until(&lines, "first served", &mut seen);
    drop(first);
    // SAFETY: fcntl on the test's own copy of the listener, which it holds.
    let flags = unsafe { fcntl(fd, 3) };
    assert!(flags >= 0, "F_GETFL: {}", std::io::Error::last_os_error());
    assert_eq!(flags & NONBLOCK, NONBLOCK, "the take made the description nonblocking: {flags:o}");
    // SAFETY: as above.
    assert_eq!(unsafe { fcntl(fd, 4, flags & !NONBLOCK) }, 0, "F_SETFL: {}", std::io::Error::last_os_error());
    stdin.write_all(b"go\n").unwrap();
    until(&lines, "tick", &mut seen);
    until(&lines, "within timed out", &mut seen);
    until(&lines, "accept timed out", &mut seen);
    // SAFETY: as above.
    let again = unsafe { fcntl(fd, 3) };
    assert_eq!(again & NONBLOCK, NONBLOCK, "the accept made the description nonblocking again: {again:o}");
    let client = std::net::TcpStream::connect(address).unwrap();
    until(&lines, "served", &mut seen);
    drop(client);
    let status = child.0.wait().unwrap();
    let mut stderr = String::new();
    child.0.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    seen.extend(lines.try_iter());
    assert!(status.success(), "{status}: {seen:?} {stderr}");
    // `tick` comes 100 ms into a 300 ms `within`, so its place is not
    // asserted; the others come in the order the test waited for them.
    seen.sort();
    assert_eq!(
        seen,
        ["accept timed out", "first served", "ready", "served", "tick", "within timed out"],
        "{stderr}"
    );
}

/// A program that takes `web`, says `ready`, serves one client, says
/// `first served`, waits until the file its argument names exists, then
/// sleeps 100 ms in one task (`tick`) while another tries one untimed
/// accept inside a 5 s `within`, and says how that accept ended and
/// whether it ended within 2 s. It never reads standard input: a standard
/// stream's first read or write sets O_NONBLOCK with F_SETFL
/// (`stdioNonblocking`), which this test's filter refuses.
const REFUSED_PROGRAM: &str = r#"fn tick[clock, log]():
  await clock.sleepMs(100)
  log("tick")

fn acceptOnce(l: Listener) -> null | IoError:
  c <= l.accept()
  conn = c!
  now conn.close()
  null

fn main[listen, net, clock, task, log, fs, args]() -> int in 0..255:
  go = args.list().get(0) ?: ""
  r <= listen.inherited("web")
  if r is IoError:
    log(f'take error ${r.message}')
    return 1
  l = r
  log("ready")
  first <= acceptOnce(l)
  if first is IoError:
    log(f'first error ${first.message}')
    return 1
  log("first served")
  let waited = 0
  while waited < 2000:
    there <= fs.exists(go)
    found = there catch false
    if found: break
    await clock.sleepMs(10)
    now waited = waited + 1
  t = task tick()
  t0 = clock.monoMs()
  refused <= within(ms: 5000, acceptOnce(l))
  elapsed = clock.monoMs() - t0
  await t
  if refused is TimedOutError:
    log("accept timed out")
  elif refused is IoError:
    log(f'accept error ${refused.message}')
  else:
    log("accept served")
  log(f'ended within 2 s: ${elapsed < 2000}')
  0
"#;

/// An inherited listener whose O_NONBLOCK another holder cleared, under a
/// seccomp filter that refuses every fcntl(2) F_SETFL with EPERM: the next
/// accept can't set the flag again, so it fails at once with that error,
/// never a wait under the I/O lock, and a sleep in another task still
/// ends. The test sets O_NONBLOCK on its own copy before the launch, so
/// the take needs no F_SETFL (`nonblocking` sets it only where it is
/// clear). The standard-stream form of this failure (`standardNonblocking`)
/// can't be reached this way: a standard stream's first read or write
/// always sets the flag with F_SETFL (`stdioNonblocking`), so under this
/// filter that first call fails before any later clear could matter.
#[cfg(target_os = "linux")]
#[test]
fn a_listener_whose_flag_cannot_be_set_again_fails_its_accept() {
    let dir = fresh("refused");
    let go = dir.join("go");
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = tcp.local_addr().unwrap();
    let fd = tcp.as_raw_fd();
    // SAFETY: fcntl on the test's own copy of the listener, which it holds.
    let flags = unsafe { fcntl(fd, 3) };
    assert!(flags >= 0, "F_GETFL: {}", std::io::Error::last_os_error());
    // SAFETY: as above.
    assert_eq!(unsafe { fcntl(fd, 4, flags | NONBLOCK) }, 0, "F_SETFL: {}", std::io::Error::last_os_error());
    let binary = built_source("refused", REFUSED_PROGRAM, &[]);
    let launch = Launch::new(vec![fd], "web");
    let mut filtered = seccomp_filter::under_filter(
        command_of(&binary, &launch, &[go.to_str().unwrap()]),
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, syscall_numbers::fcntl()),
            // fcntl's command, its second argument's low word: F_SETFL (4).
            (0x20, 0, 0, 24),
            (0x15, 0, 1, 4),
            (0x06, 0, 0, 0x0005_0000 | 1),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    );
    let mut child =
        Killed(filtered.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    let lines = output_lines(child.0.stdout.take().unwrap());
    let mut seen = Vec::new();
    until(&lines, "ready", &mut seen);
    let first = std::net::TcpStream::connect(address).unwrap();
    until(&lines, "first served", &mut seen);
    drop(first);
    // SAFETY: as above.
    assert_eq!(unsafe { fcntl(fd, 4, flags & !NONBLOCK) }, 0, "F_SETFL: {}", std::io::Error::last_os_error());
    std::fs::write(&go, "").unwrap();
    until(&lines, "ended within 2 s: true", &mut seen);
    let status = child.0.wait().unwrap();
    let mut stderr = String::new();
    child.0.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    seen.extend(lines.try_iter());
    assert!(status.success(), "{status}: {seen:?} {stderr}");
    assert!(seen.iter().any(|l| l == "tick"), "{seen:?} {stderr}");
    let ended = seen.iter().find(|l| l.starts_with("accept ")).unwrap_or_else(|| panic!("{seen:?} {stderr}"));
    assert!(ended.starts_with("accept error ") && ended.contains("EPERM"), "{ended}: {seen:?} {stderr}");
}

#[cfg(target_os = "linux")]
#[test]
fn listen_pid_must_be_this_process() {
    let dir = fresh("pid");
    let a = unix_listener(&dir, "a.sock");
    let mut launch = Launch::new(vec![a.as_raw_fd()], "a");
    launch.pid = Pid::Other(1);
    let stdout = run(&launch, &["take", "a"]);
    assert_eq!(
        line(&stdout, "take a"),
        "take a error invalid listen.inherited: LISTEN_PID is not this process's pid, so the sockets are another process's",
    );
    launch.pid = Pid::Unset;
    let stdout = run(&launch, &["take", "a"]);
    assert_eq!(
        line(&stdout, "take a"),
        "take a error invalid listen.inherited: LISTEN_PID is not set, so the sockets may be another process's",
    );
}

#[cfg(target_os = "linux")]
#[test]
fn missing_or_wrong_variables_are_errors() {
    let dir = fresh("env");
    let a = unix_listener(&dir, "a.sock");
    let b = unix_listener(&dir, "b.sock");
    let fds = vec![a.as_raw_fd(), b.as_raw_fd()];
    // No LISTEN_FDS at all, with the sockets there anyway: never fd 3.
    let mut launch = Launch::new(fds.clone(), "a:b");
    launch.count = Some(None);
    assert_eq!(
        line(&run(&launch, &["take", "a"]), "take a"),
        "take a error notFound listen.inherited: LISTEN_FDS is not set, so no socket was handed to this process",
    );
    for count in ["", "two", "-1", "2x", "1025", "99999999999999999999999"] {
        launch.count = Some(Some(count));
        assert_eq!(
            line(&run(&launch, &["take", "a"]), "take a"),
            "take a error invalid listen.inherited: LISTEN_FDS is not a count from 0 to 1024",
            "LISTEN_FDS={count}",
        );
    }
    launch.count = Some(Some("0"));
    assert_eq!(
        line(&run(&launch, &["take", "a"]), "take a"),
        "take a error notFound listen.inherited: no inherited socket is named \"a\"",
    );
    // Two sockets, but one name, or three.
    for names in ["a", "a:b:c"] {
        let mut launch = Launch::new(fds.clone(), names);
        launch.count = Some(Some("2"));
        assert_eq!(
            line(&run(&launch, &["take", "a"]), "take a"),
            "take a error invalid listen.inherited: LISTEN_FDNAMES does not name each of LISTEN_FDS's sockets",
            "LISTEN_FDNAMES={names}",
        );
    }
    let mut launch = Launch::new(fds.clone(), "a:b");
    launch.names = None;
    assert_eq!(
        line(&run(&launch, &["take", "a"]), "take a"),
        "take a error notFound listen.inherited: LISTEN_FDNAMES is not set, so no socket has a name",
    );
}

#[cfg(target_os = "linux")]
#[test]
fn names_must_match_one_socket() {
    let dir = fresh("names");
    let a = unix_listener(&dir, "a.sock");
    let b = unix_listener(&dir, "b.sock");
    let fds = vec![a.as_raw_fd(), b.as_raw_fd()];
    // An unknown name is an error, never fd 3; a name that is a prefix of
    // one is no match.
    let stdout = run(&Launch::new(fds.clone(), "web:ctl"), &["take", "nope", "take", "we", "take", ""]);
    assert_eq!(
        line(&stdout, "take nope"),
        "take nope error notFound listen.inherited: no inherited socket is named \"nope\"",
    );
    assert_eq!(
        line(&stdout, "take we"),
        "take we error notFound listen.inherited: no inherited socket is named \"we\"",
    );
    assert!(
        stdout.contains("\ntake  error invalid listen.inherited: the name must be 1 to 255 bytes\n"),
        "{stdout}"
    );
    // 255 bytes is the longest name taken; 256 is refused before any
    // lookup.
    let longest = "x".repeat(255);
    let past = "x".repeat(256);
    let stdout = run(
        &Launch::new(fds.clone(), &format!("web:{longest}")),
        &["take", past.as_str(), "take", longest.as_str()],
    );
    assert_eq!(
        line(&stdout, &format!("take {past}")),
        format!("take {past} error invalid listen.inherited: the name must be 1 to 255 bytes"),
    );
    assert_eq!(line(&stdout, &format!("take {longest}")), format!("take {longest} ok"));
    // Two sockets of one name (IPv4 and IPv6 under one systemd name, say)
    // are refused, not one picked.
    let stdout = run(&Launch::new(fds.clone(), "web:web"), &["take", "web"]);
    assert_eq!(
        line(&stdout, "take web"),
        "take web error invalid listen.inherited: more than one inherited socket is named \"web\"",
    );
}

#[cfg(target_os = "linux")]
#[test]
fn only_a_listening_stream_socket_is_taken() {
    let dir = fresh("kinds");
    let (connected, _peer) = UnixStream::pair().unwrap();
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let datagram = UnixDatagram::unbound().unwrap();
    let file = std::fs::File::create(dir.join("plain")).unwrap();
    // A connected TCP socket, which is no listener.
    let tcp_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp_connection = std::net::TcpStream::connect(tcp_listener.local_addr().unwrap()).unwrap();
    // A listening Unix SOCK_SEQPACKET socket: SO_ACCEPTCONN is 1, so only
    // the SO_TYPE check refuses it.
    let seqpacket = seqpacket_listener(&dir, "seq.sock");
    let launch = Launch::new(
        vec![
            connected.as_raw_fd(),
            udp.as_raw_fd(),
            datagram.as_raw_fd(),
            file.as_raw_fd(),
            tcp_connection.as_raw_fd(),
            seqpacket.as_raw_fd(),
        ],
        "conn:udp:dgram:file:tcpconn:seq",
    );
    let stdout = run(
        &launch,
        &["take", "conn", "take", "udp", "take", "dgram", "take", "file", "take", "tcpconn", "take", "seq"],
    );
    for name in ["conn", "udp", "dgram", "file", "tcpconn", "seq"] {
        assert_eq!(
            line(&stdout, &format!("take {name}")),
            format!(
                "take {name} error invalid listen.inherited: not a listening stream socket: the inherited fd named \"{name}\""
            ),
        );
    }
}

/// LISTEN_FDS counts an fd that is not open.
#[cfg(target_os = "linux")]
#[test]
fn a_closed_fd_is_no_listener() {
    let dir = fresh("closed");
    let a = unix_listener(&dir, "a.sock");
    // 64 sockets counted, one handed over: "gone" is the last, fd 66. The
    // kernel gives each new descriptor the lowest free number, so fds 4
    // and up may hold the runtime's own (its epoll set, its wake pipe),
    // which are no listening sockets either; fd 66 is far above the few
    // it opens, so this reaches a closed fd.
    let mut names = vec!["a".to_string()];
    for i in 1..63 {
        names.push(format!("n{i}"));
    }
    names.push("gone".to_string());
    let names = names.join(":");
    let mut launch = Launch::new(vec![a.as_raw_fd()], &names);
    launch.count = Some(Some("64"));
    let stdout = run(&launch, &["take", "gone"]);
    assert_eq!(
        line(&stdout, "take gone"),
        "take gone error invalid listen.inherited: not a listening stream socket: the inherited fd named \"gone\"",
    );
}

/// A listener whose inspection fails is the system's error, never "not a
/// listening stream socket": a seccomp filter
/// fails getsockopt(2) of one option, SO_ACCEPTCONN (30), SO_TYPE (3) or
/// SO_DOMAIN (39), with EACCES (13) and runs every other call, so the
/// Unix listener is otherwise one that is taken.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_inspection_is_the_systems_error() {
    let dir = fresh("inspect");
    let getsockopt = syscall_numbers::getsockopt();
    for option in [30u32, 3, 39] {
        let listener = unix_listener(&dir, &format!("i{option}.sock"));
        let launch = Launch::new(vec![listener.as_raw_fd()], "a");
        let mut filtered = seccomp_filter::under_filter(
            command(&launch, &["take", "a"]),
            vec![
                (0x20, 0, 0, 0),
                (0x15, 0, 3, getsockopt),
                // optname, getsockopt's third argument: its low word.
                (0x20, 0, 0, 32),
                (0x15, 0, 1, option),
                (0x06, 0, 0, 0x0005_0000 | 13),
                (0x06, 0, 0, 0x7fff_0000),
            ],
        );
        let out = filtered.stdin(Stdio::null()).output().unwrap();
        let stdout = text(&out.stdout);
        assert!(out.status.success(), "option {option}: {stdout}{}", text(&out.stderr));
        let got = line(&stdout, "take a");
        assert!(got.starts_with("take a error "), "option {option}: {got}");
        assert!(!got.contains("not a listening stream socket"), "option {option}: {got}");
        assert!(got.contains("EACCES"), "option {option}: {got}");
    }
}

/// A listening stream socket of a family other than AF_UNIX, AF_INET or
/// AF_INET6 is no listener here: a seccomp filter answers
/// getsockopt(2) of SO_DOMAIN (39) with success without running it
/// (SECCOMP_RET_ERRNO with errno 0), so the runtime reads the 0 it put
/// there first, AF_UNSPEC, as a Unix listener's family. No build host can
/// make a listening stream socket of another family for real.
#[cfg(target_os = "linux")]
#[test]
fn an_unsupported_family_is_no_listener() {
    let dir = fresh("family");
    let getsockopt = syscall_numbers::getsockopt();
    let listener = unix_listener(&dir, "f.sock");
    let launch = Launch::new(vec![listener.as_raw_fd()], "a");
    let mut filtered = seccomp_filter::under_filter(
        command(&launch, &["take", "a"]),
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, getsockopt),
            // optname, getsockopt's third argument: its low word.
            (0x20, 0, 0, 32),
            (0x15, 0, 1, 39),
            (0x06, 0, 0, 0x0005_0000),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    );
    let out = filtered.stdin(Stdio::null()).output().unwrap();
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}{}", text(&out.stderr));
    assert_eq!(
        line(&stdout, "take a"),
        "take a error invalid listen.inherited: not a listening stream socket: the inherited fd named \"a\"",
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_socket_is_taken_once() {
    let dir = fresh("twice");
    let a = unix_listener(&dir, "a.sock");
    let client = UnixStream::connect(dir.join("a.sock")).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    // The first take serves and closes it; the second is refused, never a
    // handle on whatever fd 3 is now.
    let stdout = run(&Launch::new(vec![a.as_raw_fd()], "a"), &["serve", "a", "take", "a"]);
    let takes: Vec<&str> = stdout.lines().filter(|l| l.starts_with("take a ")).collect();
    assert_eq!(
        takes,
        [
            "take a ok",
            "take a error invalid listen.inherited: already taken: the inherited socket named \"a\""
        ],
        "{stdout}"
    );
    assert_eq!(read_all(&client), "hello a\n");
}

#[cfg(target_os = "linux")]
#[test]
fn any_narrowing_is_refused() {
    let dir = fresh("narrow");
    let a = unix_listener(&dir, "a.sock");
    let client = UnixStream::connect(dir.join("a.sock")).unwrap();
    client.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    // Refused under each narrowing, without taking the socket, which the
    // whole capabilities then take.
    let stdout = run(
        &Launch::new(vec![a.as_raw_fd()], "a"),
        &["narrowpath", "a", "narrownet", "a", "narrownetpath", "a", "serve", "a"],
    );
    assert_eq!(line(&stdout, "narrowpath a"), "narrowpath a error sandbox permission denied");
    assert_eq!(line(&stdout, "narrownet a"), "narrownet a error sandbox permission denied");
    assert_eq!(line(&stdout, "narrownetpath a"), "narrownetpath a error sandbox permission denied");
    assert_eq!(line(&stdout, "take a"), "take a ok");
    assert_eq!(read_all(&client), "hello a\n");
}

/// A launch grant that narrows `listen` or `net` reaches `main` as a
/// narrowing too (a link `grantLinks` makes, not a call's list), so the
/// take is refused there as well, and the socket stays untaken.
#[cfg(target_os = "linux")]
#[test]
fn a_narrowing_launch_grant_is_refused() {
    for (name, grants) in [
        ("grant-listen", ["listen.onlyPath=/nowhere.sock", "net", "log", "args"]),
        ("grant-net", ["listen", "net.only=localhost:1", "log", "args"]),
        ("grant-netpath", ["listen", "net.onlyPath=/nowhere.sock", "log", "args"]),
    ] {
        let binary = built(name, &grants);
        let dir = fresh(name);
        let a = unix_listener(&dir, "a.sock");
        let stdout = run_of(&binary, &Launch::new(vec![a.as_raw_fd()], "a"), &["take", "a"]);
        assert_eq!(line(&stdout, "take a"), "take a error sandbox permission denied", "{name}");
    }
    // With every grant whole, it is taken.
    let binary = built("grant-whole", &["listen", "net", "log", "args"]);
    let dir = fresh("grant-whole");
    let a = unix_listener(&dir, "a.sock");
    let stdout = run_of(&binary, &Launch::new(vec![a.as_raw_fd()], "a"), &["take", "a"]);
    assert_eq!(line(&stdout, "take a"), "take a ok");
}

#[test]
fn it_needs_net_and_waits() {
    let dir = fresh("check");
    std::fs::write(
        dir.join("listen_only.lsc"),
        "fn main[listen]():\n  l <= listen.inherited(\"a\")\n  if l is Listener: now l.close()\n",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "listen_only.lsc"]);
    assert!(!out.status.success(), "{}", text(&out.stdout));
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(said.contains("net"), "{said}");
    std::fs::write(
        dir.join("unwaited.lsc"),
        "fn main[listen, net]():\n  l = listen.inherited(\"a\")\n  if l is Listener: now l.close()\n",
    )
    .unwrap();
    let out = lsc(&dir, &["check", "unwaited.lsc"]);
    assert!(!out.status.success(), "{}", text(&out.stdout));
}

#[test]
fn node_is_a_compile_error() {
    let dir = fresh("node");
    std::fs::write(dir.join("main.lsc"), PROGRAM).unwrap();
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", "main.mjs"]);
    assert!(!out.status.success(), "{}", text(&out.stdout));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("`listen.inherited` is native only for now"), "{stderr}");
    assert!(stderr.contains("help: build for native Linux"), "{stderr}");
}

/// macOS's route, an `UnsupportedError`, builds; it runs only on a Mac.
#[test]
fn macos_builds() {
    let dir = fresh("macos");
    std::fs::write(dir.join("main.lsc"), PROGRAM).unwrap();
    let exe = dir.join("main-macos");
    let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_says_unsupported() {
    let dir = fresh("mac");
    let a = unix_listener(&dir, "a.sock");
    let stdout = run(&Launch::new(vec![a.as_raw_fd()], "a"), &["take", "a"]);
    assert_eq!(
        line(&stdout, "take a"),
        "take a error unsupported listen.inherited: not supported on macOS, where launchd hands a socket over by a check-in that is not built",
    );
}

/// systemd's own tool, if the host has it.
#[cfg(target_os = "linux")]
fn socket_activate() -> Option<PathBuf> {
    let found = ["/usr/bin/systemd-socket-activate", "/bin/systemd-socket-activate"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists());
    if found.is_none() {
        eprintln!("listen_inherited: no systemd-socket-activate here; skipped");
    }
    found
}

/// `systemd-socket-activate --listen <address> --fdname=web` running the
/// program's `serve web`; `connect` reaches the address once it listens.
/// The client reads `hello web`, and the program says it took the socket.
#[cfg(target_os = "linux")]
fn activated<S: Read>(tool: &Path, address: &str, connect: impl Fn() -> std::io::Result<S>) {
    let mut activator = Command::new(tool)
        .arg("--listen")
        .arg(address)
        .arg("--fdname=web")
        .arg(program())
        .args(["serve", "web"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut client = None;
    for _ in 0..400 {
        match connect() {
            Ok(c) => {
                client = Some(c);
                break;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let got = client.map(read_all);
    let status = activator.wait().unwrap();
    let mut stdout = String::new();
    activator.stdout.take().unwrap().read_to_string(&mut stdout).unwrap();
    let mut stderr = String::new();
    activator.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    assert!(status.success(), "{stdout}{stderr}");
    assert_eq!(got.as_deref(), Some("hello web\n"), "{stdout}{stderr}");
    assert_eq!(line(&stdout, "take web"), "take web ok", "{stderr}");
}

/// systemd's own tool hands over a Unix socket: it listens, execs the
/// program with the socket at fd 3 and LISTEN_FDS, LISTEN_PID and
/// LISTEN_FDNAMES set, and the program serves a connection.
#[cfg(target_os = "linux")]
#[test]
fn systemd_socket_activate_hands_it_over() {
    let Some(tool) = socket_activate() else { return };
    let dir = fresh("systemd");
    let path = dir.join("web.sock");
    activated(&tool, path.to_str().unwrap(), || {
        let c = UnixStream::connect(&path)?;
        c.set_read_timeout(Some(Duration::from_secs(60)))?;
        Ok(c)
    });
    eprintln!("listen_inherited: systemd-socket-activate ran (Unix)");
}

/// An inherited TCP socket may be bound beyond 127.0.0.1, where
/// `listen.tcp` never is: here 127.0.0.2, which leaves the host's network
/// alone.
#[cfg(target_os = "linux")]
#[test]
fn systemd_socket_activate_hands_over_tcp_beyond_127_0_0_1() {
    let Some(tool) = socket_activate() else { return };
    let port = std::net::TcpListener::bind("127.0.0.2:0").unwrap().local_addr().unwrap().port();
    let address = format!("127.0.0.2:{port}");
    activated(&tool, &address, || {
        let c = std::net::TcpStream::connect(address.as_str())?;
        c.set_read_timeout(Some(Duration::from_secs(60)))?;
        Ok(c)
    });
    eprintln!("listen_inherited: systemd-socket-activate ran (TCP on 127.0.0.2)");
}
