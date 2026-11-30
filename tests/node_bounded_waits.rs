//! S1-12 on node: `ch.receive(timeout_ms:)`, `ch.trySend(v)`,
//! `ch.tryReceive()`, `p.tryWait()`, `l.accept(timeout_ms:)` and
//! `net.connect(host, port, timeout_ms:)` give native's output, on node and
//! on node under `tests/golden_node.rs`'s poisoned prelude plus its
//! `PROC_GATES`, and so does `w.next(timeout_ms:)` since stdlib S2-02 gave
//! node a watch (compiler/lsc2/carried/jsgen-runtime-watch.js). `fs.lock` is native's: node
//! has no lock backend, and refuses it at build time. `signals.next` runs
//! on node since Nov 5 2026 (tests/node_signals.rs), but not as a task's
//! call, `task signals.next()`, which node refuses at build time.
//! check_first.lsc runs on node alone: it holds node to answers that
//! depend on scheduling natively.
//!
//! A deadline that a wait meets early stops its timer: each program runs
//! with 60-second deadlines met at once, and must end well within them.

#[path = "bounded_waits/support.rs"]
mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use support::*;

/// How `support::build` builds a program natively: with the Rust lsc.
fn native_build(source: &Path, exe: &Path) -> Output {
    lsc_build(source, exe)
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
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

/// Builds tests/bounded_waits/`name`.lsc natively, for node, and for node
/// poisoned.
fn build_all(name: &str) -> (PathBuf, PathBuf, PathBuf, String) {
    let (native, expected) = build(name);
    let (node, poisoned, _) = build_node(name);
    (native, node, poisoned, expected)
}

/// Builds tests/bounded_waits/`name`.lsc for node, and for node poisoned.
fn build_node(name: &str) -> (PathBuf, PathBuf, String) {
    let (source, expected) = program(name);
    let dir = fresh(&format!("{name}-node"));
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let node = dir.join(format!("{name}.mjs"));
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        node.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{name}: node build: {}", text(&out.stderr));
    let poisoned = poisoned(&node);
    (node, poisoned, expected)
}

fn node_command(script: &Path, args: &[&str]) -> Command {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let node = std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into());
    let mut cmd = Command::new(node);
    cmd.arg(script).args(args);
    cmd
}

/// Runs the program natively, on node and on node poisoned, with `args`:
/// each gives `expected`, and node's runs match native's byte for byte.
fn same(name: &str, args: &[&str]) {
    same_on(name, args, true);
}

/// `same`, poisoned too only when `poison` holds.
fn same_on(name: &str, args: &[&str], poison: bool) {
    let (native, node, poisoned, expected) = build_all(name);
    let mut cmd = Command::new(&native);
    cmd.args(args);
    let native_out = run(cmd, Duration::from_secs(30));
    assert_eq!(text(&native_out.stdout), expected, "native (stderr: {})", text(&native_out.stderr));
    let runs: &[(&str, &PathBuf)] =
        if poison { &[("node", &node), ("poisoned", &poisoned)] } else { &[("node", &node)] };
    for &(label, script) in runs {
        let out: Output = run(node_command(script, args), Duration::from_secs(30));
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(out.stderr, native_out.stderr, "{label}: standard error");
        assert_eq!(out.status.code(), native_out.status.code(), "{label}: exit status");
    }
}

/// tests/bounded_waits.rs's `channel_waits_are_bounded`, on node.
#[test]
fn channel_waits_are_bounded_on_node() {
    if !node_available() {
        return;
    }
    same("channels", &[]);
}

/// On node, `ch.receive(timeout_ms:)` with a deadline of 0 or less, `ch.tryReceive()` and `ch.trySend(v)`
/// answer before any other task runs: one task started just before, or three, have not run yet
/// (docs/m7-tasks.md, Channels, 2.3). Native has no such test: a task started earlier may already run on
/// another thread there, so its answers depend on scheduling.
#[test]
fn a_zero_deadline_answers_before_other_tasks_run_on_node() {
    if !node_available() {
        return;
    }
    let (node, poisoned, expected) = build_node("check_first");
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let out: Output = run(node_command(script, &[]), Duration::from_secs(30));
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert!(out.stderr.is_empty(), "{label}: standard error: {}", text(&out.stderr));
        assert_eq!(out.status.code(), Some(0), "{label}: exit status");
    }
}

/// tests/bounded_waits.rs's `try_wait_never_waits`, on node: a child that
/// `p.tryWait()` polls between sleeps is reaped, so node's event loop runs
/// while the program sleeps.
#[test]
fn try_wait_never_waits_on_node() {
    if !node_available() {
        return;
    }
    same("process", &[]);
}

/// tests/bounded_waits.rs's `accept_and_connect_take_a_deadline`, on node.
#[test]
fn accept_and_connect_take_a_deadline_on_node() {
    if !node_available() {
        return;
    }
    let port = free_port().to_string();
    same("sockets", &[&port]);
}

/// tests/bounded_waits.rs's `a_connect_that_never_completes_ends_at_its_deadline`,
/// on node: the socket in progress is destroyed at the deadline.
#[test]
fn a_connect_that_never_completes_ends_at_its_deadline_on_node() {
    if !node_available() {
        return;
    }
    let peer = silent_peer();
    let port = peer.port.to_string();
    same("connect", &[&peer.host, &port]);
}

/// `same`'s node half, for a lookup that only node makes slow: node and
/// node poisoned each give `expected`, with the same standard error and
/// status. Natively a host name is runtime/resolver.lsc's, which asks DNS
/// and has no mDNS, on macOS as on Linux, so a `.local`
/// name that no one answers is not found at once there; node's resolver
/// (libSystem's) asks mDNS, which gives up after about 5 s.
fn same_on_node(name: &str, args: &[&str]) {
    let (node, poisoned, expected) = build_node(name);
    let out = run(node_command(&node, args), Duration::from_secs(30));
    assert_eq!(text(&out.stdout), expected, "node: standard output (stderr: {})", text(&out.stderr));
    let again = run(node_command(&poisoned, args), Duration::from_secs(30));
    assert_eq!(text(&again.stdout), expected, "poisoned: standard output (stderr: {})", text(&again.stderr));
    assert_eq!(again.stderr, out.stderr, "poisoned: standard error");
    assert_eq!(again.status.code(), out.status.code(), "poisoned: exit status");
}

/// A timed connect on node drops a lookup that answers after its deadline.
/// macOS only, where node's lookup of a `.local` name that no one answers
/// takes seconds (`same_on_node`). Native's deadline on a slow lookup is
/// runtime_units' `the_resolver_stops_at_its_limit`, against a silent
/// server.
#[test]
fn a_timed_connect_bounds_its_name_lookup_on_node() {
    if !cfg!(target_os = "macos") || !node_available() {
        return;
    }
    let host = format!("bw-no-one-answers-{}.local", std::process::id());
    same_on_node("lookup", &[&host]);
}

/// The maintainers' ruling 3: a lookup that a timed connect gave up on does not
/// keep node's process alive. `main` fails at about 300 ms with a Unix
/// listener open, while its lookup, a `.local` name that no one answers,
/// runs about 5 s more on a thread of libuv's pool, which node's own exit
/// would join. Each run, native, node and node poisoned, ends well before
/// the lookup, with native's output, error report and status, and removes
/// the listener's path. macOS only, as `a_timed_connect_bounds_its_name_lookup_on_node`,
/// and node only: natively the lookup is not found at once (`same_on_node`).
#[test]
fn a_given_up_lookup_does_not_hold_the_process_on_node() {
    if !cfg!(target_os = "macos") || !node_available() {
        return;
    }
    let (node, poisoned, expected) = build_node("abandoned");
    let dir = fresh("abandoned-run");
    let mut node_err = None;
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let host = format!("bw-abandoned-{label}-{}.local", unique());
        // Relative to the run's folder: a socket path must be short.
        let name = format!("{label}.sock");
        let args = [host.as_str(), name.as_str()];
        let mut cmd = node_command(script, &args);
        cmd.current_dir(&dir);
        let path = dir.join(&name);
        let start = std::time::Instant::now();
        let out = run(cmd, Duration::from_secs(30));
        let took = start.elapsed();
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        // L3.3: the error's trace starts at its literal, line 15, in the
        // file as the build was given it.
        let err = text(&out.stderr);
        assert!(
            err.starts_with("OtherIoError: the lookup was too slow\n  path: null\n  at main (")
                && err.ends_with("/abandoned.lsc:15)\n")
                && err.lines().count() == 3,
            "{label}: standard error: {err}"
        );
        assert_eq!(out.status.code(), Some(1), "{label}: exit status");
        assert!(took < Duration::from_secs(3), "{label}: the process ran {took:?}, past its given-up lookup");
        assert!(!path.exists(), "{label}: the listener's path is still there");
        if let Some(err) = &node_err {
            assert_eq!(&out.stderr, err, "{label}: standard error");
        } else {
            node_err = Some(out.stderr.clone());
        }
    }
}

/// The quick exit of `a_given_up_lookup_does_not_hold_the_process_on_node`
/// replaces node by `execve`, which skips node's `ResetStdio`: on a pipe,
/// libuv made standard output's open file non-blocking, and the runtime
/// must make it blocking again itself. The test keeps its own copy of the
/// pipe's write end, as a shell keeps it for the next command of
/// `(prog; cat big) | slow`, and after the program ends writes 1 MiB through
/// it while the reader drains the pipe slowly: a pipe left non-blocking
/// fails that write with `WouldBlock` once 64 KiB are queued. Both ways the
/// quick exit is reached: from the Unix listener's `exit` hook
/// (abandoned.lsc) and without one (lookup.lsc, which gives up two
/// lookups). macOS only, as the other given-up lookups.
#[test]
fn a_quick_exit_leaves_standard_output_blocking_on_node() {
    use std::io::{Read, Write};
    if !cfg!(target_os = "macos") || !node_available() {
        return;
    }
    let (_, abandoned, _, abandoned_out) = build_all("abandoned");
    let (_, lookup, _, lookup_out) = build_all("lookup");
    let dir = fresh("blocking-run");
    for (label, script, expected) in [("listener", &abandoned, abandoned_out), ("plain", &lookup, lookup_out)]
    {
        let host = format!("bw-blocking-{label}-{}.local", unique());
        let (reader, writer) = std::io::pipe().unwrap();
        let mut cmd = node_command(script, &[host.as_str(), "blocking.sock"]);
        cmd.current_dir(&dir).stdin(Stdio::null()).stdout(writer.try_clone().unwrap()).stderr(Stdio::null());
        let start = std::time::Instant::now();
        let mut child = cmd.spawn().unwrap();
        // `cmd` holds a copy of the write end too.
        drop(cmd);
        let pid = child.id();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(child.wait().unwrap());
        });
        let status = receive.recv_timeout(Duration::from_secs(30)).unwrap_or_else(|_| {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("{label}: the program did not end");
        });
        let took = start.elapsed();
        assert!(took < Duration::from_secs(3), "{label}: the process ran {took:?}, past its given-up lookup");
        let drain = std::thread::spawn(move || {
            let mut reader = reader;
            std::thread::sleep(Duration::from_millis(300));
            let mut all = Vec::new();
            reader.read_to_end(&mut all).map(|_| all)
        });
        let mut writer = writer;
        let big = vec![b'x'; 1 << 20];
        let wrote = writer.write_all(&big);
        drop(writer);
        let all = drain.join().unwrap().unwrap();
        assert!(wrote.is_ok(), "{label}: a later write to the program's standard output pipe: {wrote:?}");
        assert!(
            all.starts_with(expected.as_bytes()),
            "{label}: standard output ({status:?}): {:?}",
            text(&all[..all.len().min(200)])
        );
        assert_eq!(all.len(), expected.len() + big.len(), "{label}: every byte arrives");
    }
}

/// tests/bounded_waits.rs's `a_timed_connect_to_a_name_that_resolves`, on
/// node, where `dns.lookup` reads the hosts file too. Not poisoned: node's
/// C++ `AfterGetAddrInfo` fills the answer's array with `Set`, which
/// reaches `PROC_GATES`' `Array.prototype[0]` setter with no JS caller for
/// the gate to tell node's own from the program's, so under the poisoned
/// prelude every lookup that finds an address fails, timed or not.
#[test]
fn a_timed_connect_to_a_name_that_resolves_on_node() {
    if !node_available() || !localhost_resolves() {
        return;
    }
    let port = free_port().to_string();
    same_on("named", &[&port, "localhost"], false);
}

/// tests/bounded_waits.rs's `timed_out_socket_waits_hold_no_descriptor`, on
/// node.
#[test]
fn timed_out_socket_waits_hold_no_descriptor_on_node() {
    if !node_available() {
        return;
    }
    let peer = silent_peer();
    let port = free_port().to_string();
    let silent = peer.port.to_string();
    same("leaks", &[descriptor_dir(), &port, &peer.host, &silent]);
}

/// tests/bounded_waits.rs's `a_unix_connect_takes_a_deadline`, on node and
/// on node poisoned, each in a directory of its own.
#[test]
fn a_unix_connect_takes_a_deadline_on_node() {
    if !node_available() {
        return;
    }
    let (native, node, poisoned, expected) = build_all("unix");
    let native_out = run_in(&fresh("unix-native"), &native, None, &[]);
    assert_eq!(text(&native_out.stdout), expected, "native (stderr: {})", text(&native_out.stderr));
    let node_bin = node_command(&node, &[]).get_program().to_owned();
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let out = run_in(&fresh(&format!("unix-{label}")), Path::new(&node_bin), Some(script), &[]);
        assert_eq!(text(&out.stdout), expected, "{label}: standard output (stderr: {})", text(&out.stderr));
        assert_eq!(out.stderr, native_out.stderr, "{label}: standard error");
        assert_eq!(out.status.code(), native_out.status.code(), "{label}: exit status");
    }
}

/// tests/bounded_waits.rs's `a_timed_unix_connect_to_a_full_queue`, on node
/// and on node poisoned, each beside a full queue of its own: the deadline,
/// a stop with no later connect, and a wait that connects once there is
/// room. Linux only, as there.
#[test]
fn a_timed_unix_connect_to_a_full_queue_on_node() {
    if !node_available() || !cfg!(target_os = "linux") {
        return;
    }
    let (native, node, poisoned, expected) = build_all("unix_queue");
    let dir = fresh("unix-queue-native");
    let mut peer = full_unix_peer(&dir);
    assert_eq!(run_queue(&dir, &native, None, &mut peer), expected, "native");
    drop(peer);
    let node_bin = node_command(&node, &[]).get_program().to_owned();
    for (label, script) in [("node", &node), ("poisoned", &poisoned)] {
        let dir = fresh(&format!("unix-queue-{label}"));
        let mut peer = full_unix_peer(&dir);
        assert_eq!(run_queue(&dir, Path::new(&node_bin), Some(script), &mut peer), expected, "{label}");
    }
}

/// tests/bounded_waits.rs's `watch_next_takes_a_deadline`, on node.
#[test]
fn watch_next_takes_a_deadline_on_node() {
    if !node_available() {
        return;
    }
    let dir = fresh("watched-node");
    same("watch", &[dir.to_str().unwrap()]);
}

/// node refuses `task signals.next()` at build time. `w.next(timeout_ms:)`
/// runs on node since stdlib S2-02, and `signals.next(timeout_ms:)` since
/// Nov 5 2026 (tests/node_signals.rs).
#[test]
fn node_refuses_the_native_waits() {
    let source =
        "fn main[signals, task, log]():\n  h = task signals.next()\n  sig <= h\n  log(sig ?: \"stopped\")\n";
    let dir = fresh("node-refuses");
    let src = dir.join("main.lsc");
    std::fs::write(&src, source).unwrap();
    let out = lsc(&[
        "build",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        dir.join("m.mjs").to_str().unwrap(),
    ]);
    assert!(!out.status.success(), "{source}");
    assert!(text(&out.stderr).contains("not yet on the node target"), "{source}: {}", text(&out.stderr));
}
