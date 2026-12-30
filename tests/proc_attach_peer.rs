//! `proc.attach(s)`: the process at the other end of a Unix socket
//! `Stream`, held by the pidfd the kernel gives of it (SO_PEERPIDFD,
//! Linux 6.5), never by its pid (docs/reference.md, "A process held by
//! its identity", item 3).
//!
//! 1. A live peer: a client this test starts connects to the program's
//!    `listen.unix` socket; the accepted stream's attach is that client,
//!    its pid `s.peer()`'s, its `proc.info`, `proc.args` and `proc.cwd`
//!    the client's own. `h.identity` is `linux:<boot id>:<pidfs inode>`
//!    on 6.9 and later and null on 6.5 to 6.8 (no pidfs). The held pidfd
//!    is above the standard descriptors and close-on-exec, as this test
//!    reads it in /proc. `h.wait(timeout_ms: 0)` is `TimedOutError` while
//!    the client lives. A handle whose `identity` a program set to null,
//!    or to another identity, is `InvalidError` where it is not the
//!    pidfd's own (null matches only on 6.5 to 6.8). A group send to the
//!    client, which leads its group, goes on 6.9 and is `UnsupportedError`
//!    on 6.5 to 6.8 (no PIDFD_SIGNAL_PROCESS_GROUP).
//! 2. The same handle once this test has killed the client: while it is a
//!    zombie, not yet reaped, `h.wait(timeout_ms: 0)` is `null` (ended:
//!    the pidfd polls readable at the exit) and `proc.info` through it
//!    reads state `zombie`, matching `proc.info(pid)`; once this test has
//!    reaped it, `h.wait` is still `null`, and `proc.info`, `proc.args`
//!    and `proc.sendSignal` through it are `NotFoundError`, never another
//!    process's, though a later process may hold the pid.
//! 3. A peer reaped before the attach (its connection still waiting in
//!    the listener's queue) is `NotFoundError`, never whatever holds the
//!    pid now. The test checks the error, not which kernel answer gave
//!    it: by the kernel sources, EINVAL before about 6.16, and from then
//!    either that or a pidfd whose fdinfo `Pid:` is -1.
//! 4. Streams that are no connected Unix stream socket give `s.peer()`'s
//!    error kinds: a TCP stream and a child's pipe `UnsupportedError` naming
//!    `proc.attach(s)`, a closed stream `ClosedError`, a stream given to a
//!    child its `ClosedError`, a handle's own held stream (a pidfd)
//!    `UnsupportedError`; a Unix datagram socket as standard input
//!    `UnsupportedError`. A stream from `net.unix` holds the listener's
//!    process (here the program itself), and standard input that is one
//!    end of a Unix stream pair holds the pair's other end's holder (this
//!    test).
//! 5. `--target node` refuses `proc.attach(s)` at compile time;
//!    `s.osAttachPeer()` is the hidden `grants` module's alone; the
//!    programs cross-build for macOS (where the attach is
//!    `UnsupportedError`, which no test runs).
//! 6. The branches no build host's kernel takes, through the runtime's
//!    test hook in a `--test-clock-hook` build: a kernel before 6.5
//!    (ENOPROTOOPT) and a peer with no pid in this PID namespace (fdinfo
//!    `Pid:` 0) are each `UnsupportedError`, with no handle.
//!
//! On a Linux before 6.5 an attach of a connected Unix stream is
//! `UnsupportedError` ("6.5 or later"): the live tests check that and
//! stop; the others skip.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;
#[path = "support/waitid.rs"]
#[allow(clippy::duplicate_mod)]
mod waitid;

#[path = "support/kernel_release.rs"]
mod kernel_release;
use kernel_release::kernel_release;

#[path = "support/key_value.rs"]
mod key_value;
use key_value::field;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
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
        .join("proc_attach_peer")
        .join(format!("{name}-{}-{stamp}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A socket path short enough for sun_path (108 bytes on Linux, 104 on
/// macOS), which the test's own temp dir may not be.
fn socket_path(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("lap-{name}-{}-{stamp}.sock", std::process::id()))
}

/// `source` built into `dir` as `name`.
fn built(dir: &Path, name: &str, source: &str) -> PathBuf {
    let src = format!("{name}.lsc");
    std::fs::write(dir.join(&src), source).unwrap();
    let exe = dir.join(name);
    let out = lsc(dir, &["build", &src, "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "build of {name}: {}", text(&out.stderr));
    exe
}

/// Whether this Linux has no SO_PEERPIDFD (before 6.5).
fn no_peer_pidfd() -> bool {
    kernel_release() < (6, 5)
}

/// Whether this Linux's pidfds are on pidfs (6.9 or later), so a held
/// process has an identity.
fn pidfs() -> bool {
    kernel_release() >= (6, 9)
}

const PEER_REFUSED: &str = "this Linux gives no peer pidfd (SO_PEERPIDFD): 6.5 or later";

/// `shown(e)` names an error's member.
const SHOWN: &str = r#"
fn shown(e: IoError) -> str:
  if e is NotFoundError: return "notFound"
  if e is ClosedError: return "closed"
  if e is InvalidError: return "invalid"
  if e is UnsupportedError: return "unsupported"
  if e is TimedOutError: return "timedOut"
  if e is SandboxError: return "sandbox"
  "error: " + e.message
"#;

/// Parts 1 to 3: a program that listens on the socket its first argument
/// names and attaches to the peer of the one stream it accepts. In mode
/// `live` it prints what it reads through the handle, `ready`, then waits
/// for a line on its standard input (the test kills and reaps the client
/// meanwhile) and reads through the handle again. In mode `reaped` it
/// waits for a line before it accepts, so the client is gone first.
fn server_source() -> String {
    format!(
        r#"{SHOWN}
fn tampered[proc.read](h: proc.Handle, identity: str | null) -> str:
  got <= proc.info(proc.Handle(...h, identity: identity))
  if got is IoError: return shown(got)
  "ok"

fn main[listen, proc.read, proc.inspect, proc.signal, stdio, log, args]() -> null | IoError:
  words = args.list()
  path = words.get(0) ?: return OtherIoError(message: "no path")
  mode = words.get(1) ?: "live"
  server <= listen.unix(path)!
  log("listening")
  if mode == "reaped":
    _ <= stdio.input.read(max: 64)
  conn <= server.accept(timeout_ms: 20000)!
  peer = conn.peer()!
  log(f'peerPid=${{peer.pid}}')
  got <= proc.attach(conn)
  if got is IoError:
    log("attach=" + shown(got))
    log("message=" + got.message)
    return null
  let mut h = got
  log("attach=ok")
  log(f'pid=${{h.pid}}')
  log("identity=" + (h.identity ?: "null"))
  info <= proc.info(h)
  log("info=" + (if info is IoError: shown(info) else: info.name))
  words_read <= proc.args(h)
  log("args=" + (if words_read is IoError: shown(words_read) else: words_read.join(" ")))
  folder <= proc.cwd(h)
  log("cwd=" + (if folder is IoError: shown(folder) else: folder))
  alive <= h.wait(timeout_ms: 0)
  log("alive=" + (if alive is IoError: shown(alive) else: "ended"))
  tamper_null <= tampered(h, null)
  log("tamperNull=" + tamper_null)
  tamper_other <= tampered(h, "linux:00000000-0000-0000-0000-000000000000:1")
  log("tamperOther=" + tamper_other)
  tamper_same <= tampered(h, h.identity)
  log("tamperSame=" + tamper_same)
  grouped = proc.sendSignal(h, "cont", group: true)
  log("group=" + (if grouped is IoError: shown(grouped) else: "ok"))
  if grouped is IoError: log("groupMessage=" + grouped.message)
  log("ready")
  _ <= stdio.input.read(max: 64)
  zombie <= h.wait(timeout_ms: 0)
  log("zombieWait=" + (if zombie is IoError: shown(zombie) else: "ended"))
  undead <= proc.info(h)
  log("zombieInfo=" + (if undead is IoError: shown(undead) else: undead.state))
  by_pid <= proc.info(h.pid)
  log("zombieByPid=" + (if by_pid is IoError: shown(by_pid) else: by_pid.state))
  log("zombie")
  _ <= stdio.input.read(max: 64)
  ended <= h.wait(timeout_ms: 0)
  log("ended=" + (if ended is IoError: shown(ended) else: "ended"))
  after <= proc.info(h)
  log("infoAfter=" + (if after is IoError: shown(after) else: after.name))
  args_after <= proc.args(h)
  log("argsAfter=" + (if args_after is IoError: shown(args_after) else: "ok"))
  sent = proc.sendSignal(h, "term")
  log("signalAfter=" + (if sent is IoError: shown(sent) else: "ok"))
  now h.close()
  now conn.close()
  now server.close()
  null
"#
    )
}

/// The client: it connects to the socket its first argument names and,
/// unless its second is `exit`, waits until the server closes or this
/// test kills it.
const CLIENT: &str = r#"
fn main[net, args]() -> null | IoError:
  words = args.list()
  path = words.get(0) ?: return OtherIoError(message: "no path given")
  connected <= net.unix(path)
  conn = connected!
  if (words.get(1) ?: "") == "exit": return null
  _ <= conn.read(max: 1)
  null
"#;

/// A started server, its output read line by line.
struct Server {
    child: Child,
    out: std::io::BufReader<std::process::ChildStdout>,
    lines: Vec<String>,
}

impl Server {
    fn start(exe: &Path, path: &Path, mode: &str) -> Server {
        let mut child = Command::new(exe)
            .args([path.to_str().unwrap(), mode])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut server = Server { child, out, lines: Vec::new() };
        server.until("listening");
        server
    }

    /// Reads lines until one equal to `marker`, or the end.
    fn until(&mut self, marker: &str) {
        loop {
            let mut line = String::new();
            if self.out.read_line(&mut line).unwrap() == 0 {
                return;
            }
            let line = line.trim().to_string();
            let done = line == marker;
            self.lines.push(line);
            if done {
                return;
            }
        }
    }

    fn go(&mut self) {
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(b"go\n").unwrap();
        stdin.flush().unwrap();
    }

    fn finish(mut self) -> Vec<String> {
        drop(self.child.stdin.take());
        for line in (&mut self.out).lines() {
            self.lines.push(line.unwrap());
        }
        let status = self.child.wait().unwrap();
        assert!(status.success(), "{status:?}: {:?}", self.lines);
        self.lines
    }
}

/// The descriptors of process `pid` whose fdinfo names a pidfd of
/// process `of` (`Pid:\t<of>`), each with its fdinfo `flags:` (octal).
fn pidfds_of(pid: u32, of: u32) -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let Ok(fd) = name.parse::<u32>() else { continue };
        let Ok(info) = std::fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")) else { continue };
        let names_it =
            info.lines().any(|l| l.strip_prefix("Pid:").is_some_and(|rest| rest.trim() == of.to_string()));
        if !names_it {
            continue;
        }
        let flags = info
            .lines()
            .find_map(|l| l.strip_prefix("flags:"))
            .and_then(|f| u32::from_str_radix(f.trim(), 8).ok())
            .unwrap_or_else(|| panic!("no flags: in fd {fd}'s fdinfo: {info}"));
        found.push((fd, flags));
    }
    found
}

/// Parts 1 and 2.
#[test]
fn attach_holds_the_peer_of_an_accepted_stream() {
    use std::os::unix::process::CommandExt;
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("live");
    let server_exe = built(&dir, "server", &server_source());
    let client_exe = built(&dir, "client", CLIENT);
    let path = socket_path("live");
    let mut server = Server::start(&server_exe, &path, "live");
    let client_dir = fresh("live-client-cwd");
    // The client leads its own group, so a group send through the handle
    // has a group to reach.
    let mut client = Command::new(&client_exe)
        .args([path.to_str().unwrap(), "marker-peer"])
        .current_dir(&client_dir)
        .process_group(0)
        .spawn()
        .unwrap();
    let client_pid = client.id();
    server.until("ready");
    if no_peer_pidfd() {
        let _ = client.kill();
        let _ = client.wait();
        let lines = server.finish();
        assert_eq!(field(&lines, "attach"), "unsupported", "{lines:?}");
        assert_eq!(field(&lines, "message"), PEER_REFUSED, "{lines:?}");
        eprintln!("this kernel has no SO_PEERPIDFD (6.5 or later): checked its refusal only");
        return;
    }
    // Read while the server waits: the held pidfd is the one descriptor
    // that names the client, above the standard ones, close-on-exec.
    let held = pidfds_of(server.child.id(), client_pid);
    let lines_so_far = server.lines.clone();
    assert_eq!(held.len(), 1, "pidfds of the client in the server: {held:?}: {lines_so_far:?}");
    let (fd, flags) = held[0];
    assert!(fd >= 3, "the held pidfd is descriptor {fd}");
    assert_ne!(flags & 0o2000000, 0, "the held pidfd {fd} is not close-on-exec: flags {flags:o}");
    // The client ends, and is a waitable zombie until this test reaps it:
    // not alive to `h.wait(timeout_ms: 0)`, which polls the pidfd.
    client.kill().unwrap();
    waitid::wait_until_zombie(client_pid);
    server.go();
    server.until("zombie");
    let zombie_stat = std::fs::read_to_string(format!("/proc/{client_pid}/stat")).unwrap_or_default();
    // Then this test reaps it, before the reads after.
    client.wait().unwrap();
    server.go();
    let lines = server.finish();
    let _ = std::fs::remove_file(&path);
    let pid = client_pid.to_string();
    assert_eq!(field(&lines, "attach"), "ok", "{lines:?}");
    assert_eq!(field(&lines, "peerPid"), pid, "{lines:?}");
    assert_eq!(field(&lines, "pid"), pid, "{lines:?}");
    let identity = field(&lines, "identity");
    if pidfs() {
        let parts: Vec<&str> = identity.split(':').collect();
        assert_eq!(parts.len(), 3, "{identity}");
        assert_eq!(parts[0], "linux", "{identity}");
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        assert_eq!(parts[1], boot.trim(), "{identity}");
        assert!(parts[2].parse::<u64>().is_ok_and(|n| n > 0), "{identity}");
    } else {
        // 6.5 to 6.8: the pidfd is an anonymous inode, one for every
        // pidfd, so there is no identity, and none is made up.
        assert_eq!(identity, "null", "{lines:?}");
    }
    assert_eq!(field(&lines, "info"), "client", "{lines:?}");
    assert_eq!(
        field(&lines, "args"),
        format!("{} {} marker-peer", client_exe.display(), path.display()),
        "{lines:?}"
    );
    assert_eq!(field(&lines, "cwd"), client_dir.to_str().unwrap(), "{lines:?}");
    assert_eq!(field(&lines, "alive"), "timedOut", "{lines:?}");
    assert_eq!(field(&lines, "tamperOther"), "invalid", "{lines:?}");
    assert_eq!(field(&lines, "tamperSame"), "ok", "{lines:?}");
    if pidfs() {
        assert_eq!(field(&lines, "tamperNull"), "invalid", "{lines:?}");
        assert_eq!(field(&lines, "group"), "ok", "{lines:?}");
    } else {
        assert_eq!(field(&lines, "tamperNull"), "ok", "{lines:?}");
        assert_eq!(field(&lines, "group"), "unsupported", "{lines:?}");
        assert_eq!(
            field(&lines, "groupMessage"),
            "this Linux sends no signal to a process group through a pidfd: 6.9 or later",
            "{lines:?}"
        );
    }
    assert_eq!(field(&lines, "zombieWait"), "ended", "{lines:?}");
    assert_eq!(field(&lines, "zombieInfo"), "zombie", "{lines:?} {zombie_stat}");
    assert_eq!(field(&lines, "zombieByPid"), "zombie", "{lines:?} {zombie_stat}");
    assert_eq!(field(&lines, "ended"), "ended", "{lines:?}");
    assert_eq!(field(&lines, "infoAfter"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "argsAfter"), "notFound", "{lines:?}");
    assert_eq!(field(&lines, "signalAfter"), "notFound", "{lines:?}");
}

/// Part 3.
#[test]
fn a_peer_reaped_before_the_attach_is_not_found() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("reaped");
    let server_exe = built(&dir, "server", &server_source());
    let client_exe = built(&dir, "client", CLIENT);
    let path = socket_path("reaped");
    let mut server = Server::start(&server_exe, &path, "reaped");
    let status = Command::new(&client_exe).args([path.to_str().unwrap(), "exit"]).status().unwrap();
    assert!(status.success(), "the client: {status:?}");
    // The client has ended and been reaped; its connection waits in the
    // listener's queue.
    server.go();
    let lines = server.finish();
    let _ = std::fs::remove_file(&path);
    if no_peer_pidfd() {
        assert_eq!(field(&lines, "attach"), "unsupported", "{lines:?}");
        return;
    }
    assert_eq!(field(&lines, "attach"), "notFound", "{lines:?}");
    assert!(!lines.iter().any(|l| l.starts_with("pid=")), "{lines:?}");
}

/// Part 6's program: it connects to its own `listen.unix` socket and
/// attaches to the accepted stream's peer, itself.
const HOOK: &str = r#"
fn main[listen, net, proc, log, args]():
  path = args.list().get(0) ?: return
  server <= listen.unix(path)
  if server is IoError: return
  client <= net.unix(path)
  if client is IoError: return
  conn <= server.accept()
  if conn is IoError: return
  got <= proc.attach(conn)
  if got is IoError:
    log((if got is UnsupportedError: "unsupported: " else: "other: ") + got.message)
  else:
    let mut h = got
    log((if h.pid == proc.selfPid(): "self" else: "other"))
    now h.close()
  now client.close()
  now conn.close()
  now server.close()
"#;

/// Part 6: the branches no build host's kernel takes, through the
/// runtime's test hook (io.lsc `heldTestReapHolds`, only in a
/// `--test-clock-hook` build): LSC_TEST_ATTACH_REAP=5 makes the kernel's
/// answer ENOPROTOOPT, as before 6.5, and 6 makes the pidfd's fdinfo
/// `Pid:` 0, as for a peer in a sibling PID namespace. Both are
/// `UnsupportedError`, with no handle; a plain build ignores the
/// variable.
#[test]
fn an_old_kernel_or_a_peer_in_another_namespace_is_unsupported() {
    if !cfg!(target_os = "linux") || no_peer_pidfd() {
        return;
    }
    let dir = fresh("hook");
    std::fs::write(dir.join("main.lsc"), HOOK).unwrap();
    let hooked = dir.join("hooked");
    let plain = dir.join("plain");
    for (exe, extra) in [(&hooked, Some("--test-clock-hook")), (&plain, None)] {
        let mut args = vec!["build", "--dev"];
        args.extend(extra);
        args.extend(["main.lsc", "-o", exe.to_str().unwrap()]);
        let built = lsc(&dir, &args);
        assert!(built.status.success(), "build: {}", text(&built.stderr));
    }
    let run = |exe: &Path, when: &str| -> String {
        let path = socket_path(&format!("hook{when}"));
        let out = Command::new(exe).arg(&path).env("LSC_TEST_ATTACH_REAP", when).output().unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(out.status.success(), "{when}: {}{}", text(&out.stdout), text(&out.stderr));
        text(&out.stdout).trim().to_owned()
    };
    assert_eq!(run(&hooked, "5"), format!("unsupported: {PEER_REFUSED}"));
    assert_eq!(run(&hooked, "6"), "unsupported: the peer process has no pid in this PID namespace");
    assert_eq!(run(&plain, "5"), "self");
    assert_eq!(run(&plain, "6"), "self");
}

/// Part 4's program: each stream that is no connected Unix stream
/// socket, and a stream from `net.unix`, whose peer is the listener's
/// process, this one.
fn kinds_source() -> String {
    format!(
        r#"{SHOWN}
fn attached[proc, log](label: str, s: Stream) -> null:
  got <= proc.attach(s)
  if got is IoError:
    log(label + "=" + shown(got))
    log(label + "Message=" + got.message)
    return null
  let mut h = got
  log(label + "=" + (if h.pid == proc.selfPid(): "self" else: f'pid ${{h.pid}}'))
  now h.close()
  null

fn tcp[listen, net, proc, log]() -> null | IoError:
  let port = 42000 + proc.selfPid() % 9000
  let tries = 0
  while tries < 50:
    l <= listen.tcp(Port(port))
    if l is Listener:
      client <= net.connect("127.0.0.1", Port(port))!
      conn <= l.accept()!
      await attached("tcp", conn)
      now conn.close()
      now client.close()
      now l.close()
      return null
    now port = port + 1
    now tries = tries + 1
  OtherIoError(message: "no port to listen on")

fn main[fs, listen, net, proc, log, args]() -> null | IoError:
  path = args.list().get(0) ?: return OtherIoError(message: "no path")
  await tcp()!
  started <= proc.start("/bin/sleep", args: ["5"])
  child = started!
  await attached("pipe", child.stdout)
  _ <= proc.start("/bin/cat", args: [], stdin: child.stdout)
  await attached("given", child.stdout)
  now child.kill()
  _ <= child.wait()
  server <= listen.unix(path)!
  client <= net.unix(path)!
  conn <= server.accept()!
  await attached("connected", client)
  got <= proc.attach(conn)
  if got is proc.Handle:
    let mut h = got
    await attached("held", h.held)
    now h.close()
  now client.close()
  await attached("closed", client)
  now conn.close()
  now server.close()
  null
"#
    )
}

/// Part 4.
#[test]
fn a_stream_that_is_no_unix_stream_socket_gives_peers_errors() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("kinds");
    let exe = built(&dir, "kinds", &kinds_source());
    let path = socket_path("kinds");
    let out = Command::new(&exe).arg(&path).stdin(Stdio::null()).output().unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(out.status.success(), "{:?}: {}{}", out.status, text(&out.stdout), text(&out.stderr));
    let lines: Vec<String> = text(&out.stdout).lines().map(str::to_string).collect();
    let not_unix =
        "`proc.attach(s)` needs a Unix socket stream, from `net.unix` or a `listen.unix` listener's `accept`";
    assert_eq!(field(&lines, "tcp"), "unsupported", "{lines:?}");
    assert_eq!(field(&lines, "tcpMessage"), not_unix, "{lines:?}");
    assert_eq!(field(&lines, "pipe"), "unsupported", "{lines:?}");
    assert_eq!(field(&lines, "pipeMessage"), not_unix, "{lines:?}");
    assert_eq!(field(&lines, "given"), "closed", "{lines:?}");
    assert_eq!(field(&lines, "givenMessage"), "the stream was given to a child process", "{lines:?}");
    assert_eq!(field(&lines, "closed"), "closed", "{lines:?}");
    assert_eq!(field(&lines, "closedMessage"), "I/O failed", "{lines:?}");
    if no_peer_pidfd() {
        assert_eq!(field(&lines, "connected"), "unsupported", "{lines:?}");
        assert_eq!(field(&lines, "connectedMessage"), PEER_REFUSED, "{lines:?}");
        return;
    }
    assert_eq!(field(&lines, "connected"), "self", "{lines:?}");
    assert_eq!(field(&lines, "held"), "unsupported", "{lines:?}");
    assert_eq!(field(&lines, "heldMessage"), not_unix, "{lines:?}");
}

/// Part 4: standard input as one end of a socket pair this test made.
const STDIN: &str = r#"
fn main[proc.read, stdio, log]():
  got <= proc.attach(stdio.input)
  if got is IoError:
    log((if got is UnsupportedError: "unsupported: " else: "other: ") + got.message)
    return
  let mut h = got
  log(f'pid ${h.pid}')
  now h.close()
"#;

#[test]
fn a_standard_input_socket_pair_holds_its_other_end() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::{UnixDatagram, UnixStream};
    if !cfg!(target_os = "linux") {
        return;
    }
    let dir = fresh("stdin");
    let exe = built(&dir, "stdin", STDIN);
    let run = |stdin: OwnedFd| {
        let out = Command::new(&exe).stdin(Stdio::from(stdin)).output().unwrap();
        assert!(out.status.success(), "{}", text(&out.stderr));
        text(&out.stdout).trim().to_owned()
    };
    let (ours, theirs) = UnixDatagram::pair().unwrap();
    let datagram = run(OwnedFd::from(theirs));
    drop(ours);
    assert!(datagram.starts_with("unsupported: `proc.attach(s)` needs a Unix socket stream"), "{datagram}");
    let (ours, theirs) = UnixStream::pair().unwrap();
    let stream = run(OwnedFd::from(theirs));
    drop(ours);
    if no_peer_pidfd() {
        assert_eq!(stream, format!("unsupported: {PEER_REFUSED}"));
        return;
    }
    // A pair's peer is the process that made it: this test.
    assert_eq!(stream, format!("pid {}", std::process::id()));
}

/// Part 5: node refuses the attach, as it refuses `proc.attach(p)`.
#[test]
fn node_refuses_attaching_a_streams_peer() {
    let dir = fresh("node");
    let source = "fn held[proc, log](c: Stream):
  h <= proc.attach(c)
  if h is IoError: log(h.message)

fn main[proc, log, stdio]():
  await held(stdio.input)
";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let js = dir.join("main.js");
    let out = lsc(&dir, &["build", "--target", "node", "--main", "main.lsc", "-o", js.to_str().unwrap()]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "node build of proc.attach(s) passed");
    assert!(stderr.contains("`proc.attach` is native only: node has no pidfd"), "{stderr}");
}

/// Part 5: `s.osAttachPeer()` is no method outside the hidden module.
#[test]
fn os_attach_peer_is_the_grants_modules_alone() {
    let dir = fresh("hidden");
    let source = "fn held(c: Stream):
  h <= c.osAttachPeer()

fn main():
  pass
";
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["check", "main.lsc"]);
    let stderr = text(&out.stderr);
    assert!(!out.status.success(), "a program's s.osAttachPeer() checked:\n{stderr}");
    assert!(stderr.contains("osAttachPeer"), "{stderr}");
}

/// Part 5: the programs cross-build for macOS.
#[test]
fn macos_builds() {
    for (name, source) in
        [("server", server_source()), ("kinds", kinds_source()), ("stdin", STDIN.to_string())]
    {
        let dir = fresh(&format!("macos-{name}"));
        std::fs::write(dir.join("main.lsc"), source).unwrap();
        let exe = dir.join(format!("{name}-macos"));
        let out = lsc(&dir, &["build", "--target", "arm64-macos", "main.lsc", "-o", exe.to_str().unwrap()]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
    }
}
