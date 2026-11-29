//! The proc/stream design, S1 (its addendum puts SCM_CREDENTIALS
//! and getuid here): `s.peer()` on a Unix stream and `proc.selfIds()`
//! (docs/reference.md, "Handles" and the capability table).
//!
//! 1. A program listens on a Unix socket in a temp dir and connects to
//!    itself: each end's `peer()` is this process, its pid
//!    (`proc.selfPid()`), its uid and its gid, the effective ones, as
//!    `proc.selfIds()` gives them, and as this test reads them with
//!    geteuid(2), getegid(2) and getgroups(2) for the child it starts.
//! 2. A child process connecting: the server's `peer()` gives the child's
//!    pid, `p.pid`, never the server's own.
//! 3. A TCP stream, standard input that is no socket, a child's pipe, a
//!    Unix datagram socket (one end of a pair, or an unconnected one with
//!    no peer address) and a closed stream give an error, never zeros:
//!    `UnsupportedError` with a message, and `ClosedError("I/O failed")`
//!    for the last, never the given-to-a-child message.
//!    Standard input that is a Unix stream socket answers with its peer.
//!    A TCP socket with no peer, unconnected or listening, is
//!    `UnsupportedError` too. A failed read of the socket's type is the
//!    system's error, never `UnsupportedError` (Linux, under a seccomp
//!    filter that fails it), but for ENOTSOCK, which is a pipe's or a
//!    file's answer and so `UnsupportedError`.
//! 4. The checker: `peer()` takes no argument and does not wait, its error
//!    cannot be dropped, and `proc.selfIds()` needs `proc`.
//! 5. `--target node` refuses both at compile time, with help.
//! 6. Under an outside seccomp filter that refuses getuid(2) with errno
//!    E, `proc.selfIds().uid` reads 4294967296 - E, as the reference
//!    says; one that refuses getgroups(2), or fails its every fill with
//!    EINVAL, gives empty `groups` and ends (Linux).
//!
//! This is the use case of a `ps` peer check (the design's
//! appendix): a server that serves only a client of its own uid.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "support/seccomp_filter.rs"]
mod seccomp_filter;
#[path = "support/syscall_numbers.rs"]
mod syscall_numbers;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

unsafe extern "C" {
    safe fn getuid() -> u32;
    safe fn geteuid() -> u32;
    safe fn getegid() -> u32;
    safe fn getgroups(size: i32, list: *mut u32) -> i32;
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
        .join("stream_peer")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// `source` built with `lsc build --dev` into `dir` as `name`.
fn built(dir: &Path, name: &str, source: &str) -> PathBuf {
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let exe = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "native build of {name}: {}", text(&out.stderr));
    exe
}

/// Runs `exe` with `args`, standard input from /dev/null, and gives its
/// standard output's lines; a failed run fails the test.
fn ran(exe: &Path, args: &[&str]) -> Vec<String> {
    let out = Command::new(exe).args(args).stdin(Stdio::null()).output().unwrap();
    assert!(
        out.status.success(),
        "{} failed ({}):\n{}\n{}",
        exe.display(),
        out.status,
        text(&out.stdout),
        text(&out.stderr)
    );
    text(&out.stdout).lines().map(str::to_owned).collect()
}

/// Part 1's program: a Unix socket in a temp dir, connected to itself.
/// It prints its own ids, then each end's peer, then whether each equals
/// what `proc.selfPid()` and `proc.selfIds()` give.
const SELF: &str = r#"
fn shown(p: StreamPeer) -> str:
  f'${p.pid} ${p.uid} ${p.gid}'

fn main[fs, listen, net, proc, log]() -> null | IoError:
  made <= fs.makeTempDir("lsc-peer-")
  dir = made!
  path = dir + "/s.sock"
  server <= listen.unix(path)!
  client <= net.unix(path)!
  conn <= server.accept()!
  ids = proc.selfIds()
  let groups = ""
  for g in ids.groups:
    now groups = groups + f' ${g}'
  _ <= log.out(f'self ${proc.selfPid()} ${ids.uid} ${ids.euid} ${ids.gid} ${ids.egid}${groups}')
  accepted = conn.peer()!
  connected = client.peer()!
  _ <= log.out("accepted " + shown(accepted))
  _ <= log.out("connected " + shown(connected))
  ours = accepted.pid == proc.selfPid() and connected.pid == proc.selfPid()
  same = accepted.uid == ids.euid and accepted.gid == ids.egid and connected.uid == ids.euid
  _ <= log.out(f'ours ${ours} ${same}')
  now conn.close()
  now client.close()
  now server.close()
  _ <= fs.removeTree(dir)
  null
"#;

#[test]
fn peer_of_a_stream_to_this_process_is_this_process() {
    let dir = fresh("self");
    let exe = built(&dir, "main", SELF);
    let lines = ran(&exe, &[]);
    let (uid, gid) = (geteuid(), getegid());
    assert_eq!(lines.len(), 4, "{lines:?}");
    let own: Vec<&str> = lines[0].split(' ').collect();
    assert_eq!(own[0], "self", "{lines:?}");
    let pid = own[1];
    assert_eq!(own[3], uid.to_string(), "euid: {lines:?}");
    assert_eq!(own[5], gid.to_string(), "egid: {lines:?}");
    // `groups` is getgroups(2)'s list, in its order, as this test reads it.
    let count = getgroups(0, std::ptr::null_mut());
    assert!(count >= 0);
    let mut groups = vec![0u32; count as usize];
    let filled = getgroups(count, groups.as_mut_ptr());
    assert_eq!(filled, count);
    let listed: Vec<String> = groups.iter().map(u32::to_string).collect();
    assert_eq!(own[6..].to_vec(), listed, "groups: {lines:?}");
    assert_eq!(lines[1], format!("accepted {pid} {uid} {gid}"), "{lines:?}");
    assert_eq!(lines[2], format!("connected {pid} {uid} {gid}"), "{lines:?}");
    assert_eq!(lines[3], "ours true true", "{lines:?}");
}

/// Part 2's server: it starts the client it is given, which connects to
/// its socket, and prints the peer's pid beside the child's `p.pid`, and
/// whether the peer's uid is its own: the check a server makes before it
/// serves a client.
const SERVER: &str = r#"
fn main[fs, listen, proc, args, log]() -> null | IoError:
  given = args.list()
  client = given.get(0) ?: return OtherIoError(message: "no client given")
  made <= fs.makeTempDir("lsc-peer-child-")
  dir = made!
  path = dir + "/s.sock"
  server <= listen.unix(path)!
  started <= proc.start(client, args: [path])
  child = started!
  accepted <= server.accept(timeout_ms: 20000)
  conn = accepted!
  peer = conn.peer()
  if peer is IoError:
    now child.kill()
    return peer
  _ <= log.out(f'peer ${peer.pid} child ${child.pid} self ${proc.selfPid()}')
  _ <= log.out(f'same user ${peer.uid == proc.selfIds().euid}')
  now conn.close()
  code <= child.wait()
  _ <= log.out(f'client ${code!}')
  now server.close()
  _ <= fs.removeTree(dir)
  null
"#;

/// Part 2's client: it connects and waits for the server to close.
const CLIENT: &str = r#"
fn main[net, args]() -> null | IoError:
  path = args.list().get(0) ?: return OtherIoError(message: "no path given")
  connected <= net.unix(path)
  conn = connected!
  _ <= conn.read(max: 1)
  null
"#;

#[test]
fn peer_of_a_child_is_the_child() {
    let dir = fresh("child");
    let client = built(&dir, "client", CLIENT);
    let server = built(&dir, "server", SERVER);
    let lines = ran(&server, &[client.to_str().unwrap()]);
    assert_eq!(lines.len(), 3, "{lines:?}");
    let words: Vec<&str> = lines[0].split(' ').collect();
    assert_eq!(words[0], "peer", "{lines:?}");
    assert_eq!(words[1], words[3], "the peer is the child: {lines:?}");
    assert_ne!(words[1], words[5], "the peer is not the server: {lines:?}");
    assert_eq!(lines[1], "same user true", "{lines:?}");
    assert_eq!(lines[2], "client 0", "{lines:?}");
}

/// Part 3's program: a TCP stream to itself, on the first port from a
/// base that it can listen on; standard input, /dev/null here; and a Unix
/// stream once closed. Each gives an error, never a peer.
const NOT_UNIX: &str = r#"
fn shown(p: StreamPeer | IoError) -> str:
  if p:
    | is UnsupportedError: "unsupported: " + p.message
    | is ClosedError: "closed: " + p.message
    | is IoError: "other: " + p.message
    | else: f'peer ${p.pid} ${p.uid} ${p.gid}'

fn tcp[listen, net, proc, log]() -> null | IoError:
  let port = 41000 + proc.selfPid() % 9000
  let tries = 0
  while tries < 50:
    l <= listen.tcp(Port(port))
    if l is Listener:
      client <= net.connect("127.0.0.1", Port(port))!
      conn <= l.accept()!
      _ <= log.out("tcp accepted " + shown(conn.peer()))
      _ <= log.out("tcp connected " + shown(client.peer()))
      now conn.close()
      now client.close()
      now l.close()
      return null
    now port = port + 1
    now tries = tries + 1
  OtherIoError(message: "no port to listen on")

fn main[fs, listen, net, proc, stdio, log]() -> null | IoError:
  await tcp()!
  _ <= log.out("stdin " + shown(stdio.input.peer()))
  started <= proc.start("/bin/sleep", args: ["0"])
  child = started!
  _ <= log.out("pipe " + shown(child.stdout.peer()))
  _ <= child.wait()
  made <= fs.makeTempDir("lsc-peer-closed-")
  dir = made!
  server <= listen.unix(dir + "/s.sock")!
  client <= net.unix(dir + "/s.sock")!
  now client.close()
  _ <= log.out("closed " + shown(client.peer()))
  now server.close()
  _ <= fs.removeTree(dir)
  null
"#;

#[test]
fn peer_of_a_stream_that_is_no_unix_socket_is_an_error() {
    let dir = fresh("not-unix");
    let exe = built(&dir, "main", NOT_UNIX);
    let lines = ran(&exe, &[]);
    let unsupported = "unsupported: `s.peer()` needs a Unix socket stream, from `net.unix` or a `listen.unix` listener's `accept`";
    assert_eq!(
        lines,
        vec![
            format!("tcp accepted {unsupported}"),
            format!("tcp connected {unsupported}"),
            format!("stdin {unsupported}"),
            format!("pipe {unsupported}"),
            // A closed stream's own message, not the one a stream given
            // to a child gives (tests/proc_start_stdin_stream.rs).
            "closed closed: I/O failed".to_owned(),
        ]
    );
    // A browser tool's requirement: a failed read is an `IoError`, never a
    // `StreamPeer` with a default uid (0 is root's).
    assert!(lines.iter().all(|l| !l.contains(" peer ")), "an error path gave a peer: {lines:?}");
}

/// Standard input as a socket a parent handed down: one end of a Unix
/// stream pair answers with the process at its other end (this test's),
/// and one end of a Unix datagram pair, which Linux's SO_PEERCRED
/// answers with the pair's maker as a stream pair does, is no stream and
/// gives `UnsupportedError` at the socket-type check. (A datagram socket
/// joined by connect(2) would answer pid 0 and uid 4294967295, the
/// kernel's "no credential"; the same check refuses it.)
const STDIN: &str = r#"
fn shown(p: StreamPeer | IoError) -> str:
  if p:
    | is UnsupportedError: "unsupported"
    | is IoError: "other: " + p.message
    | else: f'peer ${p.pid} ${p.uid} ${p.gid}'

fn main[stdio, log]():
  _ <= log.out(shown(stdio.input.peer()))
"#;

#[test]
fn peer_of_a_standard_input_socket_pair() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::{UnixDatagram, UnixStream};
    let dir = fresh("stdin");
    let exe = built(&dir, "main", STDIN);
    let run = |stdin: OwnedFd| {
        let out = Command::new(&exe).stdin(Stdio::from(stdin)).output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout).trim().to_owned()
    };
    let (ours, theirs) = UnixStream::pair().unwrap();
    let stream = run(OwnedFd::from(theirs));
    drop(ours);
    let expected = format!("peer {} {} {}", std::process::id(), geteuid(), getegid());
    if cfg!(target_os = "macos") {
        // The reference promises the pair's maker only on Linux: macOS's
        // LOCAL_PEERCRED may refuse a socketpair end. Either way, never
        // another peer.
        assert!(stream == expected || stream.starts_with("other: "), "a socket pair gave {stream:?}");
    } else {
        assert_eq!(stream, expected);
    }
    let (ours, theirs) = UnixDatagram::pair().unwrap();
    let datagram = run(OwnedFd::from(theirs));
    drop(ours);
    assert_eq!(datagram, "unsupported", "a datagram socket gave a peer");
    // An unconnected datagram socket has no peer address (getpeername is
    // ENOTCONN): it is still no stream, so `UnsupportedError` too.
    let unconnected = run(OwnedFd::from(UnixDatagram::unbound().unwrap()));
    assert_eq!(unconnected, "unsupported", "an unconnected datagram socket gave {unconnected:?}");
}

/// Standard input that is a TCP socket with no peer, a parent's
/// unconnected one or a listening one: its getpeername is ENOTCONN, but
/// it is still no Unix socket, so `UnsupportedError`, never the system's
/// error. The family comes from getsockname, which answers before a
/// connect.
#[test]
fn peer_of_a_tcp_standard_input_with_no_peer_is_unsupported() {
    use std::os::fd::{FromRawFd, OwnedFd};
    unsafe extern "C" {
        safe fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    }
    let dir = fresh("stdin-tcp");
    let exe = built(&dir, "main", STDIN);
    let run = |stdin: OwnedFd| {
        let out = Command::new(&exe).stdin(Stdio::from(stdin)).output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout).trim().to_owned()
    };
    // AF_INET (2), SOCK_STREAM (1) on Linux and macOS.
    let fd = socket(2, 1, 0);
    assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
    // SAFETY: `fd` is a new descriptor this test owns alone.
    let unconnected = run(unsafe { OwnedFd::from_raw_fd(fd) });
    assert_eq!(unconnected, "unsupported", "an unconnected TCP socket gave {unconnected:?}");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listening = run(OwnedFd::from(listener));
    assert_eq!(listening, "unsupported", "a listening TCP socket gave {listening:?}");
}

/// Standard input that is a Unix stream socket with no peer, a listening
/// one or an unconnected one, gives the system's error (ENOTCONN, from
/// getpeername), never a `StreamPeer`: Linux answers SO_PEERCRED on a
/// listening Unix socket with the listener's own ids, so getpeername is
/// what keeps a listener handed down as standard input from passing a
/// `p.uid == proc.selfIds().euid` check as its own peer.
#[test]
fn peer_of_a_unix_standard_input_with_no_peer_is_the_systems_error() {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::net::UnixListener;
    unsafe extern "C" {
        safe fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    }
    let dir = fresh("stdin-unix-no-peer");
    let exe = built(&dir, "main", STDIN);
    let run = |stdin: OwnedFd| {
        let out = Command::new(&exe).stdin(Stdio::from(stdin)).output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout).trim().to_owned()
    };
    // A short path: the test's own temp dir is past sun_path's 104 bytes.
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let path = std::env::temp_dir().join(format!("lsp-{}-{stamp}.sock", std::process::id()));
    let listener = UnixListener::bind(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let listening = run(OwnedFd::from(listener));
    assert!(
        listening.starts_with("other: ") && listening.contains("ENOTCONN"),
        "a listening Unix socket gave {listening:?}"
    );
    // AF_UNIX (1), SOCK_STREAM (1) on Linux and macOS.
    let fd = socket(1, 1, 0);
    assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
    // SAFETY: `fd` is a new descriptor this test owns alone.
    let unconnected = run(unsafe { OwnedFd::from_raw_fd(fd) });
    assert!(unconnected.starts_with("other: "), "an unconnected Unix stream socket gave {unconnected:?}");
}

/// A failed read of the socket's type is the system's error, never
/// `UnsupportedError`, but for ENOTSOCK, which is a pipe's or a file's
/// answer and so `UnsupportedError`: here the stream is a Unix stream, and "use another
/// stream" would be wrong advice. The filter
/// fails getsockopt(2) of SO_TYPE (3) with EACCES and runs every other
/// call, SO_PEERCRED's included. Linux only, where seccomp can fail one
/// call.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_socket_type_read_is_the_systems_error() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    let dir = fresh("sotype");
    let exe = built(&dir, "main", STDIN);
    let getsockopt = syscall_numbers::getsockopt();
    let (ours, theirs) = UnixStream::pair().unwrap();
    let mut command = Command::new(&exe);
    command.stdin(Stdio::from(OwnedFd::from(theirs)));
    let out = seccomp_filter::under_filter(
        command,
        vec![
            (0x20, 0, 0, 0),
            (0x15, 0, 3, getsockopt),
            // optname, getsockopt's third argument: its low word.
            (0x20, 0, 0, 32),
            (0x15, 0, 1, 3),
            (0x06, 0, 0, 0x0005_0000 | 13),
            (0x06, 0, 0, 0x7fff_0000),
        ],
    )
    .output()
    .unwrap();
    drop(ours);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let line = text(&out.stdout).trim().to_owned();
    assert!(line.starts_with("other: "), "SO_TYPE's EACCES gave {line:?}");
}

/// The documented failure value of `proc.selfIds()` under an outside
/// seccomp filter: an id refused with errno E reads 4294967296 - E, so
/// 4294967283 for EACCES (13) and 4294967295 for EPERM (1). Linux only.
#[cfg(target_os = "linux")]
#[test]
fn a_refused_id_read_is_two_to_the_32_minus_its_errno() {
    let dir = fresh("ids-refused");
    let exe =
        built(&dir, "main", "fn main[proc, log]():\n  ids = proc.selfIds()\n  _ <= log.out(f'${ids.uid}')\n");
    let getuid = syscall_numbers::getuid();
    for (errno, expected) in [(13u32, "4294967283"), (1, "4294967295")] {
        let out = seccomp_filter::under_filter(
            Command::new(&exe),
            vec![
                (0x20, 0, 0, 0),
                (0x15, 0, 1, getuid),
                (0x06, 0, 0, 0x0005_0000 | errno),
                (0x06, 0, 0, 0x7fff_0000),
            ],
        )
        .output()
        .unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout).trim(), expected);
    }
}

/// `proc.selfIds()` under an outside seccomp filter on getgroups(2): one
/// that refuses it with EACCES gives empty `groups` and leaves the uid as
/// it is; one that lets its count through but fails every fill with
/// EINVAL ends (after 8 count-and-fill attempts, at most 16 getgroups
/// calls) with empty `groups` rather than spinning.
/// The run is stopped and failed if it takes 20 s. Linux only.
#[cfg(target_os = "linux")]
#[test]
fn a_refused_groups_read_gives_no_groups_and_ends() {
    let dir = fresh("groups-refused");
    let exe = built(
        &dir,
        "main",
        "fn main[proc, log]():\n  ids = proc.selfIds()\n  _ <= log.out(f'${ids.uid} ${ids.groups.length()}')\n",
    );
    // The EINVAL case proves the bound only if a fill happens, so only if
    // the count is positive: with no supplementary groups the count call
    // gives 0 and `proc.selfIds()` asks no fill, which an unbounded loop
    // would pass too. The program inherits
    // this test's groups, and unfiltered it lists them all.
    let count = getgroups(0, std::ptr::null_mut());
    assert!(count > 0, "this test needs a supplementary group (getgroups(0) gave {count})");
    let unfiltered = ran(&exe, &[]);
    assert_eq!(unfiltered, vec![format!("{} {count}", getuid())], "unfiltered");
    let getgroups = syscall_numbers::getgroups();
    let refused = vec![
        (0x20, 0, 0, 0),
        (0x15, 0, 1, getgroups),
        (0x06, 0, 0, 0x0005_0000 | 13),
        (0x06, 0, 0, 0x7fff_0000),
    ];
    let fills_fail = vec![
        (0x20, 0, 0, 0),
        (0x15, 0, 3, getgroups),
        // size, getgroups's first argument: its low word. 0 asks the count.
        (0x20, 0, 0, 16),
        (0x15, 1, 0, 0),
        (0x06, 0, 0, 0x0005_0000 | 22),
        (0x06, 0, 0, 0x7fff_0000),
    ];
    for (name, filter) in [("EACCES", refused), ("EINVAL fills", fills_fail)] {
        let mut command = Command::new(&exe);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = seccomp_filter::under_filter(command, filter).spawn().unwrap();
        let start = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > std::time::Duration::from_secs(20) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{name}: proc.selfIds() did not end in 20 s");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout).trim(), format!("{} 0", getuid()), "{name}");
    }
}

fn checked(name: &str, source: &str) -> (bool, String) {
    let dir = fresh(name);
    let src = dir.join("check.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&["check", "--dev", src.to_str().unwrap()]);
    (out.status.success(), text(&out.stderr))
}

fn refused(name: &str, source: &str, expected: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(!passed && stderr.contains(expected), "{source}\nexpected {expected}, got:\n{stderr}");
}

fn passed(name: &str, source: &str) {
    let (passed, stderr) = checked(name, source);
    assert!(passed, "{source}\n{stderr}");
}

#[test]
fn the_checker_types_peer_and_self_ids() {
    passed(
        "peer",
        "fn f(s: Stream) -> int | IoError:\n  p = s.peer()!\n  p.pid + p.uid + p.gid\nfn main(): pass\n",
    );
    passed(
        "ids",
        "fn f[proc]() -> int:\n  ids = proc.selfIds()\n  ids.uid + ids.euid + ids.gid + ids.egid + ids.groups.length()\nfn main(): pass\n",
    );
    refused(
        "peer-arg",
        "fn f(s: Stream) -> StreamPeer | IoError: s.peer(1)\nfn main(): pass\n",
        "takes 0 arguments",
    );
    refused("peer-dropped", "fn f(s: Stream):\n  s.peer()\nfn main(): pass\n", "is dropped");
    refused(
        "peer-waited",
        "fn f(s: Stream) -> StreamPeer | IoError:\n  p <= s.peer()\n  p\nfn main(): pass\n",
        "nothing to wait for",
    );
    // A program's own `peer` that takes a Stream: the built-in method
    // wins at `s.peer()`, loudly, and `peer(s)` still calls the program's.
    refused(
        "own-peer",
        "fn peer(s: Stream) -> int: 1\nfn f(s: Stream) -> int: s.peer()\nfn main(): pass\n",
        "built-in method `peer`",
    );
    passed(
        "own-peer-plain",
        "fn peer(s: Stream) -> int: 1\nfn f(s: Stream) -> int: peer(s)\nfn main(): pass\n",
    );
    refused("ids-no-proc", "fn f() -> int: proc.selfIds().uid\nfn main(): pass\n", "proc");
}

/// Part 5: node has no SO_PEERCRED, and node's runtime has no call for
/// `proc.selfIds()` yet, so `--target node` refuses each with help.
#[test]
fn node_refuses_peer_and_self_ids() {
    for (name, source, expected) in [
        (
            "node-peer",
            "fn main[net]() -> null | IoError:\n  s <= net.unix(\"/tmp/x.sock\")\n  p = s!.peer()!\n  null\n",
            "`s.peer()` is native only",
        ),
        (
            "node-ids",
            "fn main[proc, log]():\n  _ <= log.out(proc.selfIds().uid)\n",
            "`proc.selfIds` is native only",
        ),
    ] {
        let dir = fresh(name);
        let src = dir.join("main.lsc");
        std::fs::write(&src, source).unwrap();
        let script = dir.join("main.mjs");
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
        let stderr = text(&out.stderr);
        assert!(!out.status.success(), "{name}: node build passed");
        assert!(stderr.contains(expected), "{name}: expected {expected}, got:\n{stderr}");
        assert!(stderr.contains("help: "), "{name}: no help line:\n{stderr}");
    }
}
