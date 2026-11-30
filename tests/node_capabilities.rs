//! J2 slice C1: `clock`, `random`, `env`, `args` and `stdio` on `--target
//! node` (docs/j1-js-backend.md, "J2 slice C1"). Each program runs natively
//! and on node with the same arguments, environment and standard input;
//! standard output, standard error and the exit status must match byte for
//! byte, plain and under `tests/golden_node.rs`'s poisoned prelude.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// node's full path: each run clears the environment, `PATH` included.
fn node() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "node".into())
}

fn lsc(args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_capabilities").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// both tests poison exactly the same built-ins.
fn poison_prelude() -> String {
    let source = include_str!("golden_node.rs");
    let start = "const POISON_PRELUDE: &str = r#\"";
    let from = source.find(start).expect("golden_node.rs defines POISON_PRELUDE") + start.len();
    let len = source[from..].find("\"#;").expect("POISON_PRELUDE ends");
    source[from..from + len].to_string()
}

fn poisoned(script: &Path) -> PathBuf {
    const MARKER: &str = "// --- runtime ready ---";
    let js = std::fs::read_to_string(script).unwrap();
    let (before, after) = js.split_once(MARKER).expect("runtime-ready marker");
    let out = script.with_extension("poisoned.mjs");
    std::fs::write(&out, format!("{before}{MARKER}\n{}\n{after}", poison_prelude())).unwrap();
    out
}

/// A program built three ways: native, node, and node under the poisoned
/// prelude.
struct Built {
    native: PathBuf,
    node: PathBuf,
    poisoned: PathBuf,
}

fn build(name: &str, source: &str) -> Built {
    let dir = dir(name);
    let src = dir.join(format!("{name}.lsc"));
    std::fs::write(&src, source).unwrap();
    let native = dir.join(name);
    let out = lsc(&["build", "--dev", src.to_str().unwrap(), "-o", native.to_str().unwrap()]);
    assert!(out.status.success(), "{name}: native build: {}", text(&out.stderr));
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
    Built { native, node, poisoned }
}

/// Runs `cmd` with exactly `env`, feeds it `stdin` from a thread, and
/// fails after 20 seconds.
fn run(mut cmd: Command, env: &[(&str, &str)], stdin: &[u8]) -> Output {
    cmd.env_clear().envs(env.iter().copied());
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let input = stdin.to_vec();
    // A program may end without reading all of its input.
    let writer = std::thread::spawn(move || {
        let _ = pipe.write_all(&input);
    });
    // Standard output is read while the program runs, so a large copy never
    // fills the pipe.
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    let out = match receive.recv_timeout(Duration::from_secs(20)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 20 seconds");
        }
    };
    writer.join().unwrap();
    out
}

/// Checks that node, plain and poisoned, matches native for one run.
/// Returns native's output.
fn same(b: &Built, args: &[OsString], env: &[(&str, &str)], stdin: &[u8], poison: bool) -> Output {
    let mut native = Command::new(&b.native);
    native.args(args);
    let native = run(native, env, stdin);
    let mut scripts = vec![&b.node];
    if poison {
        scripts.push(&b.poisoned);
    }
    for script in scripts {
        let mut cmd = Command::new(node());
        cmd.arg(script).args(args);
        // node needs its own PATH-free start: it reads no variable here.
        let node = run(cmd, env, stdin);
        let label = script.display();
        assert_eq!(node.stdout, native.stdout, "{label}: standard output ({})", text(&node.stderr));
        assert_eq!(text(&node.stderr), text(&native.stderr), "{label}: standard error");
        assert_eq!(node.status.code(), native.status.code(), "{label}: exit status");
        assert_eq!(node.status.signal(), native.status.signal(), "{label}: signal");
    }
    native
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

const CAT: &str = "fn main[stdio]():
  while chunk <:= stdio.input.read(max: 4096):
    if chunk:
      | is IoError: return
      | else: _ <= stdio.output.write(chunk)
";

/// Standard input at its end, empty, and large (more than one read and
/// more than the pipe holds), copied byte for byte.
#[test]
fn stdin_copies_exactly_at_eof_empty_and_large() {
    if !node_available() {
        return;
    }
    let b = build("cat", CAT);
    let large: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    for input in [&b""[..], b"one line\n", b"no newline", &large[..]] {
        let out = same(&b, &[], &[], input, true);
        assert_eq!(out.stdout, input);
    }
}

/// `read(max: 0)`, a negative `max`, a read after the end, a read after
/// `close`, and a `Stream` write interleaved with `print`.
#[test]
fn stream_edges_match_native() {
    if !node_available() {
        return;
    }
    let b = build(
        "stream-edges",
        "fn show(r: Bytes | IoError | null) -> str:
  if r:
    | is IoError: \"error: \" + r.message
    | is null: \"end\"
    | else: \"bytes \" + r.length().text()

fn main[stdio, log]():
  zero <= stdio.input.read(max: 0)
  print(show(zero))
  negative <= stdio.input.read(max: -1)
  print(show(negative))
  first <= stdio.input.read(max: 3)
  print(show(first))
  rest <= stdio.input.read(max: 100000)
  print(show(rest))
  end <= stdio.input.read(max: 10)
  print(show(end))
  again <= stdio.input.read(max: 10)
  print(show(again))
  print(\"before\")
  w <= stdio.output.write(\"between\\n\".bytes())
  print(\"after\")
  now stdio.input.close()
  closed <= stdio.input.read(max: 10)
  print(show(closed))
",
    );
    let out = same(&b, &[], &[], b"abcdef", true);
    assert!(text(&out.stdout).contains("between\nafter"), "{}", text(&out.stdout));
}

/// `sleepMs(0)` and a negative sleep resume at once; concurrent sleeps
/// wake in deadline order; a sleep lasts at least its time.
#[test]
fn sleeps_zero_negative_and_concurrent() {
    if !node_available() {
        return;
    }
    let b = build(
        "sleeps",
        "fn nap[clock, log](label: str, ms: int in 0..1000) -> str:
  await clock.sleepMs(ms)
  print(label)
  label

fn main[clock, log, task]():
  await clock.sleepMs(0)
  print(\"zero\")
  await clock.sleepMs(-5)
  print(\"negative\")
  a = task nap(\"slow\", 150)
  b = task nap(\"fast\", 10)
  c = task nap(\"middle\", 80)
  results = [a, b, c].await
  print(results.length())
  s = task clock.sleepMs(1)
  s.await
  start = clock.nowMs()
  await clock.sleepMs(40)
  print(clock.nowMs().sub(start, saturate) >= 40)
",
    );
    let out = same(&b, &[], &[], b"", true);
    assert_eq!(text(&out.stdout), "zero\nnegative\nfast\nmiddle\nslow\n3\ntrue\n");
}

/// A pending sleep is not a deadlock: `main` waits on a channel that a
/// sleeping task sends to later.
#[test]
fn a_pending_sleep_is_not_a_deadlock() {
    if !node_available() {
        return;
    }
    let b = build(
        "sleep-then-send",
        "fn later[clock](ch: Channel<int in 0..99>, ms: int in 0..1000):
  await clock.sleepMs(ms)
  _ <= ch.send(7)

fn main[clock, log, task]():
  ch = Channel<int in 0..99>(capacity: 1)
  t = task later(ch, 50)
  v <= ch.receive()
  print(v ?: 0)
  t.await
  print(\"done\")
",
    );
    let out = same(&b, &[], &[], b"", true);
    assert_eq!(text(&out.stdout), "7\ndone\n");
}

/// A sleep and a standard-input read pending at once: the sleep's timer
/// and the read's callback each wake their task. Plain only: under the
/// poisoned prelude node runs no timer callback (its own
/// `pushAsyncContext` writes through `Array.prototype[1]`), and while a read
/// is pending the runtime cannot block in `Atomics.wait` instead
/// (docs/j1-js-backend.md, "J2 slice C1", deviation 1).
#[test]
fn a_sleep_and_a_read_pending_at_once() {
    if !node_available() {
        return;
    }
    let b = build(
        "sleep-and-read",
        "fn nap[clock](ms: int in 0..1000) -> int:
  await clock.sleepMs(ms)
  ms

fn main[clock, stdio, log, task]():
  t = task nap(40)
  let total = 0
  while chunk <:= stdio.input.read(max: 7):
    if chunk:
      | is IoError: break
      | else: now total = total.add(chunk.length(), saturate)
  n <= t
  print(total)
  print(n)
",
    );
    let out = same(&b, &[], &[], b"twenty-two bytes here\n", false);
    assert_eq!(text(&out.stdout), "22\n40\n");
}

/// Once the sleep ends and no task can wake, the program deadlocks, as on
/// native.
#[test]
fn a_deadlock_after_the_sleep_ends_matches_native() {
    if !node_available() {
        return;
    }
    let b = build(
        "sleep-then-deadlock",
        "fn later[clock, log](ms: int in 0..1000):
  await clock.sleepMs(ms)
  print(\"slept\")

fn main[clock, log, task]():
  ch = Channel<int in 0..99>(capacity: 1)
  t = task later(30)
  v <= ch.receive()
  print(v ?: 0)
  t.await
",
    );
    let out = same(&b, &[], &[], b"", true);
    assert_eq!(text(&out.stdout), "slept\n");
    assert!(!out.status.success());
}

/// `env.get` with unicode names and values, names with `=` or empty, and
/// a missing name. The poisoned prelude replaces `process.env` with a
/// throwing getter after load, so a match there proves `env.get` reads the
/// copy taken at load, never a live view.
#[test]
fn env_reads_unicode_and_refuses_bad_names() {
    if !node_available() {
        return;
    }
    let b = build(
        "env",
        "fn main[env, log]():
  print(env.get(\"GREETING\") catch null ?: \"none\")
  print(env.get(\"NAME_\u{e9}\") catch null ?: \"none\")
  print(env.get(\"EMPTY\") catch null ?: \"none\")
  print(env.get(\"\") catch null ?: \"none\")
  print(env.get(\"A=B\") catch null ?: \"none\")
  print(env.get(\"MISSING\") catch null ?: \"none\")
",
    );
    let env = [
        ("GREETING", "h\u{e9}llo \u{1F600} \u{4e16}\u{754c}"),
        ("NAME_\u{e9}", "accent"),
        ("EMPTY", ""),
        ("A", "B=C"),
    ];
    let out = same(&b, &[], &env, b"", true);
    assert_eq!(text(&out.stdout), "h\u{e9}llo \u{1F600} \u{4e16}\u{754c}\naccent\n\nnone\nnone\nnone\n");
}

/// Arguments with spaces, an empty one, unicode, and bytes that are not
/// UTF-8: each bad sequence reads as U+FFFD, as on native.
#[test]
fn args_with_odd_bytes_match_native() {
    if !node_available() {
        return;
    }
    let b = build(
        "args",
        "fn main[args, log]():
  for a in args.list():
    print(a.length().text() + \" \" + a)
",
    );
    let mut args = os(&["one", "two words", "", "\u{e9}\u{1F600}", "-x", "--"]);
    args.push(OsString::from_vec(vec![b'a', 0xff, b'b']));
    args.push(OsString::from_vec(vec![0xe2, 0x82, b'c']));
    args.push(OsString::from_vec(vec![0xc0, 0x80]));
    args.push(OsString::from_vec(vec![0xf0, 0x9f, 0x98]));
    same(&b, &args, &[], b"", true);
}

/// `random.int` stays in its bounds, including a one-value range and the
/// full 64-bit range.
#[test]
fn random_ints_stay_in_bounds() {
    if !node_available() {
        return;
    }
    let b = build(
        "random",
        "fn main[random, log]() -> null | IoError:
  let i = 0
  let ok = true
  while i < 2000:
    now i = i + 1
    v <= random.int(-3, 5)!
    if v < -3 or v > 5: now ok = false
  print(ok)
  seven <= random.int(7, 7)!
  print(seven)
  big <= random.int(-9223372036854775808, 9223372036854775807)!
  print(big == big)
  null
",
    );
    let out = same(&b, &[], &[], b"", true);
    assert_eq!(text(&out.stdout), "true\n7\ntrue\n");
}

/// A library export that takes a capability other than `clock`, `random`,
/// `log` and `task` is a compile error naming it (a J2 restriction for now;
/// tests/node_library_caps.rs runs the ones that
/// cross), and a library build still carries no other capability code and
/// no kill path. Its other capability operations are stand-ins that throw,
/// so the library loads without a ReferenceError.
#[test]
fn a_library_export_cannot_take_a_capability() {
    let d = dir("library");
    let src = d.join("lib.lsc");
    std::fs::write(&src, "pub fn home[env]() -> bool:\n  (env.get(\"HOME\") catch null) == null\n").unwrap();
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        src.to_str().unwrap(),
        "-o",
        d.join("lib.mjs").to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("exporting `home`, which takes the capability `env`"), "{err}");

    let src = d.join("ok.lsc");
    std::fs::write(
        &src,
        "pub fn plus(a: int32, b: int32) -> int32:\n  a.add(b, wrap)\n\nfn main[clock, log, stdio]():\n  print(clock.nowMs())\n",
    )
    .unwrap();
    let js = d.join("ok.mjs");
    let out = lsc(&["build", "--dev", "--target", "node", src.to_str().unwrap(), "-o", js.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let js = std::fs::read_to_string(&js).unwrap();
    for name in [
        "$grantRoots",
        "$fsRead",
        "$fsWrite",
        "$printFd1",
        "realpathSync",
        "node:crypto",
        "Atomics",
        "_kill",
        "process.kill",
        "$killSelf",
        "process.argv",
        "process.env",
    ] {
        assert!(!js.contains(name), "a library build contains {name}");
    }
    if node_available() {
        let out = Command::new(node()).arg(d.join("ok.mjs")).output().unwrap();
        assert!(out.status.success(), "the library does not load: {}", text(&out.stderr));
    }
}

/// `--memory` and `--stack` are native budgets: on node they are an error.
#[test]
fn budget_flags_are_an_error_on_node() {
    let d = dir("budgets");
    let src = d.join("hello.lsc");
    std::fs::write(&src, "fn main[log]():\n  print(1)\n").unwrap();
    for flag in ["--memory", "--stack"] {
        let out =
            lsc(&["build", "--dev", "--target", "node", "--main", src.to_str().unwrap(), flag, "4_mib"]);
        assert!(!out.status.success(), "{flag}");
        assert!(text(&out.stderr).contains(&format!("`{flag}` is a native budget")), "{}", text(&out.stderr));
    }
    // The word after `-o` is the output path, even when it looks like a flag.
    let out_path = d.join("--stack");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&d)
        .args(["build", "--dev", "--target", "node", "--main", "hello.lsc", "-o", "--stack"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(d.join("--stack.mjs").is_file());
}

/// Node runs `mem`, with V8's heap as its budget. `mem.request(n)` gives the same values as
/// native's for a request V8 has room for and for one past the address space, under the plain and
/// the poisoned prelude; the budgets differ by design (native's growable default reads 0, node's
/// V8's heap limit). `lsc caps` says node runs `mem`, and node still refuses `--memory`. The native
/// build reads the budgets it was built with.
#[test]
fn mem_runs_on_node() {
    let requests = "fn main[mem, log]():\n  print(mem.request(65536))\n  r = mem.request(1152921504606846976)\n  if r is OutOfMemory: print(r.message)\n  print(mem.budget() >= 0)\n  print(mem.taken() >= 0)\n  print(OutOfMemory())\n  print(Budget(bytes: 3))\n";
    if node_available() {
        let b = build("mem-requests", requests);
        let out = same(&b, &[], &[], b"", true);
        assert_eq!(
            text(&out.stdout),
            "Budget(bytes: 65536)\nout of memory: the system refused the request\ntrue\ntrue\nOutOfMemory(message: \"out of memory\")\nBudget(bytes: 3)\n"
        );
        // V8's numbers: a heap limit, a used heap that a program has
        // already grown, and no stack budget.
        let budgets = "fn main[mem, log]():\n  print(mem.budget() > 1048576)\n  print(mem.taken() > 0)\n  print(mem.stackBudget())\n";
        let built = build("mem-budgets", budgets);
        let mut cmd = Command::new(node());
        cmd.arg(&built.node);
        let ran = run(cmd, &[], b"");
        assert!(ran.status.success(), "{}", text(&ran.stderr));
        assert_eq!(text(&ran.stdout), "true\ntrue\n0\n");
    }
    let d = dir("mem");
    let src = d.join("prog.lsc");
    std::fs::write(
        &src,
        "fn main[mem, log]():\n  print(mem.budget())\n  print(mem.stackBudget())\n  block = Bytes.withCapacity(4096)\n  print(mem.taken() >= 4096)\n  print(block.length())\n",
    )
    .unwrap();
    let path = src.to_str().unwrap();
    let out = lsc(&["caps", "--target", "node", path]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("mem: runs on node\n"), "{}", text(&out.stdout));
    let js = d.join("prog.mjs");
    let refused = lsc(&["build", "--target", "node", "--memory", "2_mib", path, "-o", js.to_str().unwrap()]);
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("`--memory` is a native budget: `--target node` has none"),
        "{}",
        text(&refused.stderr)
    );
    let exe = d.join("prog");
    let built =
        lsc(&["build", "--dev", "--memory", "2_mib", "--stack", "1_mib", path, "-o", exe.to_str().unwrap()]);
    assert!(built.status.success(), "{}", text(&built.stderr));
    let ran = Command::new(&exe).output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "2097152\n1048576\ntrue\n0\n");
}

/// The line `lsc caps` prints for a program with `fs`: node's model
/// compares path strings, and the runtime opens real paths.
const REAL_PATH_RULE: &str = "node: a narrow grant must name the real path (on macOS, /private/var, not /var): node compares paths as spelled, and the runtime opens each path by its real path; a path the program is given through a symbolic link needs that spelling granted too\n";

/// `lsc caps --target node` prints `main`'s capabilities, which of them
/// node runs, and the node command. Native has no `lsc caps` yet.
#[test]
fn lsc_caps_prints_mains_request() {
    let d = dir("caps");
    let src = d.join("prog.lsc");
    std::fs::write(&src, "fn main[clock, fs, log]():\n  print(clock.nowMs())\n").unwrap();
    let out = lsc(&["caps", "--target", "node", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!(
            "clock: runs on node\nfs: runs on node\nlog: runs on node\nnode: node --permission --allow-fs-read=* --allow-fs-write=* <real path of program.mjs>\n\
node: to narrow node's model, replace each * with the real paths the program uses, one flag each: \
--allow-fs-read=<real path of program.mjs> --allow-fs-read=<dir> --allow-fs-write=<jail>\n{REAL_PATH_RULE}"
        )
    );
    // Each `fs.under` prefix that is a literal path to a directory is named
    // by its real path; a narrowing also needs the working directory.
    let jail = std::env::temp_dir().join(format!("lsc-caps-jail-{}", std::process::id()));
    std::fs::create_dir_all(&jail).unwrap();
    let real = jail.canonicalize().unwrap();
    std::fs::write(
        &src,
        format!(
            "fn read[fs.read, log](p: str):\n  r <= fs.readTextStrict(p)\n  if r is str: print(r)\n\n\
fn main[fs, log]():\n  <= read[fs.under({:?}), log]({:?})\n  <= read[fs.under(\"/no/such/lsc-dir\"), log](\"/no/such/lsc-dir/a\")\n",
            jail.display().to_string(),
            jail.join("a").display().to_string()
        ),
    )
    .unwrap();
    let out = lsc(&["caps", "--target", "node", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        format!(
            "fs: runs on node\nlog: runs on node\nnode: node --permission --allow-fs-read=* --allow-fs-write=* <real path of program.mjs>\n\
node: to narrow node's model, replace each * with the real paths the program uses, one flag each: \
--allow-fs-read=<real path of program.mjs> --allow-fs-read=<real path of the working directory> \
--allow-fs-read={r} --allow-fs-write={r} --allow-fs-read=<dir> --allow-fs-write=<jail>\n{REAL_PATH_RULE}\
node: fs.under also needs --allow-fs-read of the working directory's real path: each confined operation returns there, and without it each one is permission denied\n",
            r = real.display()
        )
    );
    // J2 slice C3 runs `net` and `listen`, under `--allow-net`.
    std::fs::write(&src, "fn main[clock, net, listen, log]():\n  print(clock.nowMs())\n").unwrap();
    let out = lsc(&["caps", "--target", "node", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "clock: runs on node\nnet: runs on node\nlisten: runs on node\nlog: runs on node\nnode: node --permission --allow-fs-read=<real path of program.mjs> --allow-net <real path of program.mjs>\n\
node: --allow-net needs node 25 or later; node 22.18 to 24 rejects the flag, and its --permission does not restrict the network, so omit --allow-net there\n\
node: for listen.unix, add --allow-fs-read=<real path of each socket's directory>; without it, close and exit leave the socket file in place\n"
    );
    // J2 slice C4 runs `proc`, under `--allow-child-process`.
    std::fs::write(&src, "fn main[clock, proc, log]():\n  print(clock.nowMs())\n").unwrap();
    let out = lsc(&["caps", "--target", "node", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "clock: runs on node\nproc: runs on node\nlog: runs on node\nnode: node --permission --allow-fs-read=<real path of program.mjs> --allow-fs-read=/proc/self/fdinfo --allow-child-process <real path of program.mjs>\nnode: --allow-child-process voids node's permission model for this program: a child such as /bin/sh can do anything, so proc.only is the real limit\n"
    );
    std::fs::write(&src, "fn main[clock, signals, log]():\n  print(clock.nowMs())\n").unwrap();
    let out = lsc(&["caps", "--target", "node", src.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "clock: runs on node\nsignals: runs on node\nlog: runs on node\nnode: node --permission --allow-fs-read=<real path of program.mjs> <real path of program.mjs>\n"
    );
    // A program that the checker accepts but jsgen still blocks is reported
    // (`fs` runs since J2 slice C2, `net` since C3, `proc` since C4,
    // `signals` since Nov 5 2026 and a watch since stdlib S2-02;
    // `task signals.next()` does not yet).
    let blocked = d.join("blocked.lsc");
    std::fs::write(
        &blocked,
        "fn main[signals, task, log]():\n  h = task signals.next()\n  sig <= h\n  _ <= log.out(sig ?: \"stopped\")\n",
    )
    .unwrap();
    let out = lsc(&["caps", "--target", "node", blocked.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("this program does not build for node yet"), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("not yet on the node target"), "{}", text(&out.stderr));
    let out = lsc(&["caps", src.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("`lsc caps` needs `--target node`"));
}

/// The command `lsc caps` prints runs a C1 program under node's permission
/// model.
#[test]
fn a_program_runs_under_nodes_permission_model() {
    if !node_available() {
        return;
    }
    let b = build(
        "permission",
        "fn main[args, clock, env, random, stdio, log]():
  print(args.list().length())
  print(clock.nowMs() > 0)
  print(env.get(\"GREETING\") catch null ?: \"none\")
  two <= random.int(2, 2)
  if two is int: print(two)
  print((args.executable() ?: \"\").length() > 1)
  print(args.executableIdentity() is null)
  while chunk <:= stdio.input.read(max: 4096):
    if chunk:
      | is IoError: return
      | else: _ <= stdio.output.write(chunk)
",
    );
    let script = std::fs::canonicalize(&b.node).unwrap().to_str().unwrap().to_string();
    let mut cmd = Command::new(node());
    cmd.arg("--permission").arg(format!("--allow-fs-read={script}")).arg(&script).arg("x");
    let out = run(cmd, &[("GREETING", "hi")], b"in\n");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "1\ntrue\nhi\n2\ntrue\ntrue\nin\n");
}

/// Runs `cmd`, reads the first `keep` bytes of its standard output, then
/// closes the pipe, as `| head -c <keep>` does. Returns those bytes, the
/// standard error and the exit status.
fn run_into_head(mut cmd: Command, keep: usize) -> (Vec<u8>, String, std::process::ExitStatus) {
    use std::io::Read;
    cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let err = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = stderr.read_to_end(&mut s);
        s
    });
    let mut head = vec![0u8; keep];
    stdout.read_exact(&mut head).unwrap();
    drop(stdout);
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait().unwrap());
    });
    let status = match receive.recv_timeout(Duration::from_secs(20)) {
        Ok(status) => status,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("took longer than 20 seconds after its reader closed");
        }
    };
    (head, text(&err.join().unwrap()), status)
}

/// Checks the `| head -c 100` probe on native and on node, plain and
/// poisoned: the same standard error and exit status. Returns native's.
fn same_into_head(b: &Built) -> (String, std::process::ExitStatus) {
    let (_, native_err, native_status) = run_into_head(Command::new(&b.native), 100);
    for script in [&b.node, &b.poisoned] {
        let mut cmd = Command::new(node());
        cmd.arg(script);
        let (_, err, status) = run_into_head(cmd, 100);
        let label = script.display();
        assert_eq!(err, native_err, "{label}: standard error");
        assert_eq!(status.code(), native_status.code(), "{label}: exit status");
        assert_eq!(status.signal(), native_status.signal(), "{label}: signal");
    }
    (native_err, native_status)
}

/// A `Stream` write to a pipe whose reader has gone is an `IoError` the
/// program handles, as on native (`EPIPE`, with `SIGPIPE` ignored); it
/// never ends the program, and the exit status is 141, as for any failed
/// write of standard output (for every write, tests/stdio_status.rs).
#[test]
fn a_stream_write_to_a_closed_pipe_is_an_io_error() {
    if !node_available() {
        return;
    }
    let b = build(
        "write-epipe",
        "fn main[stdio, log]():
  line = \"0123456789 0123456789 0123456789 0123456789\\n\".bytes()
  let i = 0
  while i < 200000:
    now i = i + 1
    r <= stdio.output.write(line)
    if r:
      | is IoError:
        _ <= log.err(\"write failed: \" + r.message)
        return
      | else: now i = i
  _ <= log.err(\"all written\")
",
    );
    let (err, status) = same_into_head(&b);
    assert_eq!(err, "write failed: I/O failed: broken pipe (EPIPE)\n");
    assert_eq!(status.code(), Some(141), "{status:?}");
}

/// `print` to a pipe whose reader has gone loses the line and goes on, as on native, and the exit
/// status is 141 (for every write). 50,000 lines are 2.2 MB, far past a pipe's 64 KiB, so tens of
/// thousands of them meet the closed pipe; 200,000, each a failed write on node, took past
/// `run_into_head`'s 20 s on a loaded host.
#[test]
fn print_to_a_closed_pipe_loses_the_line() {
    if !node_available() {
        return;
    }
    let b = build(
        "print-epipe",
        "fn main[log]():
  let i = 0
  while i < 50000:
    now i = i + 1
    print(\"0123456789 0123456789 0123456789 0123456789\")
  _ <= log.err(\"all printed\")
",
    );
    let (err, status) = same_into_head(&b);
    assert_eq!(err, "all printed\n");
    assert_eq!(status.code(), Some(141), "{status:?}");
}

/// After `stdio.output.close()`, `print` is lost and a `Stream` write
/// fails, as on native. Both targets close descriptor 1, so the reader sees
/// the end of output at once, well before the program ends.
#[test]
fn print_after_closing_stdout_is_lost() {
    if !node_available() {
        return;
    }
    let b = build(
        "close-stdout",
        "fn main[stdio, log, clock]():
  print(\"before\")
  now stdio.output.close()
  print(\"after close\")
  w <= stdio.output.write(\"written\\n\".bytes())
  if w:
    | is IoError: _ <= log.err(\"write: \" + w.message)
    | else: _ <= log.err(\"write ok\")
  await clock.sleepMs(1500)
  print(\"done\")
",
    );
    // When the reader sees the end of standard output, in seconds.
    let eof_after = |mut cmd: Command| -> (Vec<u8>, String, f64, Option<i32>) {
        use std::io::Read;
        cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let start = std::time::Instant::now();
        let mut child = cmd.spawn().unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).unwrap();
        let eof = start.elapsed().as_secs_f64();
        let rest = child.wait_with_output().unwrap();
        (out, text(&rest.stderr), eof, rest.status.code())
    };
    let (native_out, native_err, native_eof, native_code) = eof_after(Command::new(&b.native));
    assert!(native_eof < 1.0, "native: the end of output after {native_eof} s");
    for script in [&b.node, &b.poisoned] {
        let mut cmd = Command::new(node());
        cmd.arg(script);
        let (out, err, eof, code) = eof_after(cmd);
        let label = script.display();
        assert_eq!(text(&out), text(&native_out), "{label}: standard output");
        assert_eq!(err, native_err, "{label}: standard error");
        assert_eq!(code, native_code, "{label}: exit status");
        assert!(eof < 1.0, "{label}: the end of output after {eof} s");
    }
    assert_eq!(text(&native_out), "before\n");
    assert_eq!(native_err, "write: I/O failed\n");
}

/// Runs `cmd` with standard input open and silent until the program's
/// first line of output, then writes `late` and closes it. Fails after 20
/// seconds at either step.
fn run_late_stdin(mut cmd: Command, late: &[u8]) -> Output {
    use std::io::{BufRead, Read};
    cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (first_line, first_seen) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut stdout = std::io::BufReader::new(stdout);
        let mut all = Vec::new();
        let _ = stdout.read_until(b'\n', &mut all);
        let _ = first_line.send(());
        let _ = stdout.read_to_end(&mut all);
        all
    });
    let err = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = stderr.read_to_end(&mut s);
        s
    });
    let pid = child.id();
    let kill = || {
        let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
    };
    if first_seen.recv_timeout(Duration::from_secs(20)).is_err() {
        kill();
        panic!("no first line within 20 seconds");
    }
    let _ = input.write_all(late);
    drop(input);
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait().unwrap());
    });
    let status = match receive.recv_timeout(Duration::from_secs(20)) {
        Ok(status) => status,
        Err(_) => {
            kill();
            panic!("took longer than 20 seconds after its input came");
        }
    };
    Output { status, stdout: reader.join().unwrap(), stderr: err.join().unwrap() }
}

/// `stdio.input.read(max: n, timeout_ms: t)` while standard
/// input stays open and silent gives `IoError("timed out")`; input that
/// comes after it reaches the next reads, split by their `max`, then the
/// end. Plain node only: under the poisoned prelude node runs no timer
/// callback (docs/j1-js-backend.md, "J2 slice C1", deviation 1).
#[test]
fn a_read_of_silent_standard_input_times_out_and_reads_on() {
    if !node_available() {
        return;
    }
    let b = build(
        "stdin-timeout",
        "fn shown(r: Bytes | null | IoError) -> str:
  if r:
    | is IoError: \"error: \" + r.message
    | is null: \"end\"
    | else:
      t = r.text()
      if t:
        | is Utf8Error: \"bad\"
        | else: t

fn main[stdio, clock, log]():
  start = clock.nowMs()
  first <= stdio.input.read(max: 16, timeout_ms: 300)
  waited = clock.nowMs().sub(start, saturate)
  print(\"first: \" + shown(first))
  if waited >= 250 and waited < 20000:
    print(\"waited in bounds\")
  else:
    print(\"waited \" + waited.text())
  next <= stdio.input.read(max: 4, timeout_ms: 10000)
  print(\"next: \" + shown(next))
  rest <= stdio.input.read(max: 64, timeout_ms: 10000)
  print(\"rest: \" + shown(rest))
  last <= stdio.input.read(max: 64, timeout_ms: 10000)
  print(\"last: \" + shown(last))
",
    );
    let native = run_late_stdin(Command::new(&b.native), b"late input");
    let mut cmd = Command::new(node());
    cmd.arg(&b.node);
    let node = run_late_stdin(cmd, b"late input");
    assert_eq!(text(&node.stdout), text(&native.stdout), "node: standard output ({})", text(&node.stderr));
    assert_eq!(text(&node.stderr), text(&native.stderr), "node: standard error");
    assert_eq!(node.status.code(), native.status.code(), "node: exit status");
    assert_eq!(
        text(&native.stdout),
        "first: error: timed out\nwaited in bounds\nnext: late\nrest:  input\nlast: end\n"
    );
}

/// Runs `cmd` with standard output open but unread until the program
/// writes the line `ready` to standard error, then reads standard output
/// to its end. Fails after 20 seconds at either step.
fn run_unread_stdout(mut cmd: Command) -> Output {
    use std::io::{BufRead, Read};
    cmd.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (ready_line, ready_seen) = std::sync::mpsc::channel();
    let err = std::thread::spawn(move || {
        let mut stderr = std::io::BufReader::new(stderr);
        let mut all = Vec::new();
        loop {
            let mut line = Vec::new();
            match stderr.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if line == b"ready\n" {
                let _ = ready_line.send(());
            }
            all.extend_from_slice(&line);
        }
        all
    });
    let pid = child.id();
    let kill = || {
        let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
    };
    if ready_seen.recv_timeout(Duration::from_secs(20)).is_err() {
        kill();
        let said = err.join().unwrap();
        panic!("no `ready` line within 20 seconds; standard error: {}", text(&said));
    }
    let out = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = stdout.read_to_end(&mut all);
        all
    });
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait().unwrap());
    });
    let status = match receive.recv_timeout(Duration::from_secs(20)) {
        Ok(status) => status,
        Err(_) => {
            kill();
            panic!("took longer than 20 seconds after its output was read");
        }
    };
    Output { status, stdout: out.join().unwrap(), stderr: err.join().unwrap() }
}

/// `stdio.output.write(bytes, timeout_ms: t)` while nobody
/// reads standard output. A 4 MiB write fills the pipe and gives
/// `IoError("timed out")` after about 300 ms; then a 128 KiB write with 0
/// or a negative timeout gives it too. Once the reader reads, a write with
/// a 10-second timeout goes out after every byte that went before it.
/// What the timed-out writes wrote is not compared: native stops at the
/// deadline, while node's `fs.write` may still write the 4 MiB (docs/
/// j1-js-backend.md, J2 slice C1, deviation 7). At most 4 MiB come before
/// `end`, so on node the two writes that timed out while they waited
/// behind it wrote nothing. Plain node only: under the poisoned prelude
/// node runs no timer callback (deviation 1). The timed-out writes lost
/// bytes of standard output, so the program exits 1 after one note.
#[test]
fn a_write_to_unread_standard_output_times_out() {
    if !node_available() {
        return;
    }
    let b = build(
        "stdout-timeout",
        "fn shown(r: null | IoError) -> str:
  if r is IoError: return \"error: \" + r.message
  \"ok\"

fn main[stdio, clock, log]():
  let chunk = \"x\".bytes()
  let small = chunk
  let i = 0
  while i < 22:
    now chunk = chunk + chunk
    now i = i + 1
    if i == 17: now small = chunk
  start = clock.nowMs()
  full <= stdio.output.write(chunk, timeout_ms: 300)
  waited = clock.nowMs().sub(start, saturate)
  _ <= log.err(\"full: \" + shown(full))
  if waited >= 250 and waited < 10000:
    _ <= log.err(\"full: waited in bounds\")
  else:
    _ <= log.err(\"full: waited \" + waited.text())
  zero <= stdio.output.write(small, timeout_ms: 0)
  _ <= log.err(\"zero: \" + shown(zero))
  negative <= stdio.output.write(small, timeout_ms: -5)
  _ <= log.err(\"negative: \" + shown(negative))
  _ <= log.err(\"ready\")
  last <= stdio.output.write(\"end\\n\".bytes(), timeout_ms: 10000)
  _ <= log.err(\"last: \" + shown(last))
",
    );
    let native = run_unread_stdout(Command::new(&b.native));
    let mut cmd = Command::new(node());
    cmd.arg(&b.node);
    let node = run_unread_stdout(cmd);
    // A write of standard output that timed out lost bytes, so the exit
    // status is 1, after one note (for every write, tests/stdio_status.rs).
    assert_eq!(
        text(&native.stderr),
        "full: error: timed out\nfull: waited in bounds\nzero: error: timed out\n\
         negative: error: timed out\nready\nlast: ok\n\
         a write to standard output failed: IoError: timed out\n"
    );
    assert_eq!(text(&node.stderr), text(&native.stderr), "node: standard error");
    assert_eq!(native.status.code(), Some(1), "native: exit status");
    assert_eq!(node.status.code(), native.status.code(), "node: exit status");
    for (label, out) in [("native", &native), ("node", &node)] {
        let body = out.stdout.strip_suffix(b"end\n").unwrap_or_else(|| panic!("{label}: no `end` last"));
        assert!(!body.is_empty() && body.len() <= 1 << 22, "{label}: {} bytes before `end`", body.len());
        assert!(body.iter().all(|&c| c == b'x'), "{label}: a byte that is not `x` before `end`");
    }
}

/// Node takes no grants, so a `main` that lists optional capabilities holds each of them, and a call passes
/// each present, forwarded or absent as natively: the same lines on both, plain and under the poisoned
/// prelude.
const OPTIONAL_MAIN: &str = "fn probe[fs.read?, proc?, net?, listen?, mem?, env?, log](label: str):
  mut seen: List<str> = []
  if fs.read != null: now seen.push(\"fs.read\")
  if proc != null: now seen.push(\"proc\")
  if net != null: now seen.push(\"net\")
  if listen != null: now seen.push(\"listen\")
  if mem != null: now seen.push(\"mem\")
  if env != null: now seen.push(\"env\")
  _ <= log.out(label + \": \" + (if seen.length() == 0: \"none\" else: seen.join(\",\")))

fn room[mem?]() -> str:
  got = mem?.request(0)
  if got is Budget: return \"granted\"
  if got is OutOfMemory: return \"refused\"
  \"absent\"

fn main[fs?, proc?, net?, listen?, mem?, env?, log]() -> null | IoError | TreeError:
  await probe(\"main\")
  await probe[log](\"none passed\")
  if fs != null:
    await probe[fs.read, log](\"fs.read only\")
    made <= fs.makeTempDir(\"optional-node-\")
    dir = made!
    await fs.writeText(dir + \"/a.txt\", \"a\")!
    got <= fs.readTextStrict(dir + \"/a.txt\")
    text = got!
    _ <= log.out(\"read: \" + text)
    await fs.removeTree(dir)!
  _ <= log.out(\"room: \" + room())
  _ <= log.out(\"room, none passed: \" + room[]())
  null
";

#[test]
fn optional_capabilities_of_main_are_present_on_node() {
    if !node_available() {
        return;
    }
    let b = build("optional-main", OPTIONAL_MAIN);
    let out = same(&b, &[], &[], b"", true);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "main: fs.read,proc,net,listen,mem,env\nnone passed: none\nfs.read only: fs.read\nread: a\n\
         room: granted\nroom, none passed: absent\n"
    );
}

/// Each probe runs its operation only where its optional capability is
/// present; `main` passes none of them.
const OPTIONAL_DENIED: &str = "fn readIt[fs.read?, log](path: str) -> null | IoError:
  if fs.read != null:
    got <= fs.readTextStrict(path)
    text = got!
    _ <= log.out(\"read: \" + text)
  else:
    _ <= log.out(\"read: absent\")
  null

fn writeIt[fs.write?, log](path: str) -> null | IoError:
  if fs.write != null:
    await fs.writeText(path, \"x\")!
    _ <= log.out(\"wrote\")
  else:
    _ <= log.out(\"write: absent\")
  null

fn copyIt[fs.read, fs.write?, log](from: str, to: str) -> null | IoError:
  if fs.write != null:
    await fs.copyFile(from, to)!
    _ <= log.out(\"copied\")
  else:
    _ <= log.out(\"copy: absent\")
  null

fn startIt[proc?, log](marker: str) -> null | IoError:
  if proc != null:
    started <= proc.start(\"/bin/sh\", args: [\"-c\", \"touch \" + marker])
    if started is IoError: return started
    _ <= log.out(\"started\")
  else:
    _ <= log.out(\"start: absent\")
  null

fn connectIt[net?, log]() -> null | IoError:
  if net != null:
    s <= net.connect(\"127.0.0.1\", Port(9))
    if s is IoError: return s
    _ <= log.out(\"connected\")
  else:
    _ <= log.out(\"connect: absent\")
  null

fn listenIt[listen?, log]() -> null | IoError:
  if listen != null:
    l <= listen.tcp(Port(41234))
    if l is IoError: return l
    _ <= log.out(\"listening\")
  else:
    _ <= log.out(\"listen: absent\")
  null

fn memIt[mem?, log]():
  if mem != null:
    big = mem.request(4096)
    _ <= log.out(\"request 4096: \" + (if big is Budget: \"granted\" else: \"refused\"))
    zero = mem.request(0)
    _ <= log.out(\"request 0: \" + (if zero is Budget: \"granted\" else: \"refused\"))
    _ <= log.out(\"budget: \" + mem.budget().text())
    _ <= log.out(\"taken: \" + mem.taken().text())
  else:
    _ <= log.out(\"mem: absent\")

fn main[fs, proc, net, listen, args, log]() -> null | IoError:
  which = args.list().get(0) ?: \"\"
  path = args.list().get(1) ?: \"\"
  other = args.list().get(2) ?: \"\"
  if which == \"read\":
    r <= readIt[log](path)
    r!
  elif which == \"write\":
    r <= writeIt[log](path)
    r!
  elif which == \"copy\":
    r <= copyIt[fs.read, log](path, other)
    r!
  elif which == \"start\":
    r <= startIt[log](path)
    r!
  elif which == \"connect\":
    r <= connectIt[log]()
    r!
  elif which == \"listen\":
    r <= listenIt[log]()
    r!
  elif which == \"mem\":
    await memIt[log]()
  null
";

/// On node the mask decides every check, and an absent capability's own value is the second line.
/// Here each check of `OPTIONAL_DENIED` is forced true in its built JS, so each operation runs on
/// an absent capability's value, as a checker or mask bug would: null for `fs`, `proc`, `net` and
/// `listen`, which the runtime refuses before any host call (the program stops with an internal
/// error), and for `mem` a split of 0 bytes, which refuses a request of 1 byte or more and reads 0,
/// never all of `mem`, which `main` does not hold.
#[test]
fn an_absent_capability_is_refused_by_nodes_runtime() {
    if !node_available() {
        return;
    }
    let d = dir("optional-denied");
    let src = d.join("denied.lsc");
    std::fs::write(&src, OPTIONAL_DENIED).unwrap();
    let built = d.join("denied.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        built.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let js = std::fs::read_to_string(&built).unwrap();
    // js_optional.lsc's `jsCapabilityTest`: `(($mask & 1) === 1)`.
    assert_eq!(js.matches("(($mask & 1) === 1)").count(), 7, "one check in each probe");
    let forced = d.join("forced.mjs");
    std::fs::write(&forced, js.replace("(($mask & ", "((-1 & ")).unwrap();
    let secret = d.join("secret.txt");
    std::fs::write(&secret, "the secret").unwrap();
    let made = d.join("made.txt");
    let copied = d.join("copied.txt");
    let marker = d.join("marker");
    let arg = |p: &PathBuf| p.to_str().unwrap().to_string();
    let go = |script: &PathBuf, args: &[String]| {
        let mut cmd = Command::new(node());
        cmd.arg(script).args(args);
        run(cmd, &[], b"")
    };
    // As built, each probe takes its absent path.
    for (which, line) in [
        ("read", "read: absent"),
        ("write", "write: absent"),
        ("copy", "copy: absent"),
        ("start", "start: absent"),
        ("connect", "connect: absent"),
        ("listen", "listen: absent"),
        ("mem", "mem: absent"),
    ] {
        let out = go(&built, &[which.to_string(), arg(&made), arg(&copied)]);
        assert!(out.status.success(), "{which}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), format!("{line}\n"), "{which}");
    }
    // Forced, each operation on a null value stops the program before any
    // host call, with nothing read, written, copied, started or opened.
    // A copy from a missing source tells the two orders of `fs.copyFile`'s
    // walks apart: its write chain is walked before the source is looked
    // up, so the null `fs.write` stops it, where walking it after would
    // answer the missing source with an `IoError` (jsgen-runtime-fs.js,
    // `$fsCopyFileOp`).
    let missing = d.join("missing.txt");
    let cases: [(&str, Vec<String>, &str); 7] = [
        ("read", vec![arg(&secret)], "fs"),
        ("write", vec![arg(&made)], "fs"),
        ("copy", vec![arg(&secret), arg(&copied)], "fs"),
        ("copy", vec![arg(&missing), arg(&copied)], "fs"),
        ("start", vec![arg(&marker)], "proc"),
        ("connect", vec![], "net"),
        ("listen", vec![], "listen"),
    ];
    for (which, rest, root) in cases {
        let mut args = vec![which.to_string()];
        args.extend(rest);
        let out = go(&forced, &args);
        assert!(!out.status.success(), "{which}: ran: {}", text(&out.stdout));
        // The runtime's internal error stops the program with SIGKILL.
        assert_eq!(out.status.signal(), Some(9), "{which}: {}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "", "{which}: standard output");
        let err = text(&out.stderr);
        assert!(err.contains(&format!("internal error: `main` does not hold `{root}`")), "{which}: {err}");
    }
    assert!(!made.exists(), "the write made its file");
    assert!(!copied.exists(), "the copy made its file");
    assert!(!marker.exists(), "the child started");
    // Forced, `mem`'s split of 0 bytes answers, and the program goes on.
    let out = go(&forced, &["mem".to_string()]);
    assert!(out.status.success(), "mem: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "request 4096: refused\nrequest 0: granted\nbudget: 0\ntaken: 0\n");
}

/// On node: a call through a type parameter's bound passes the bound method's mask, and the
/// instance's method takes its own bits from it, in its own order. This test exercises node's
/// remapping of the bound's capability values and mask into the implementation's order.
#[test]
fn a_call_through_a_bound_passes_the_mask_on_node() {
    if !node_available() {
        return;
    }
    let d = dir("optional-bound");
    let src = d.join("bound.lsc");
    std::fs::write(
        &src,
        "interface Store:
  fn save[fs.write?, log?](self, text: str) -> str

struct Both impl Store:
  name: str

  fn save[log?, fs.write?](self, text: str) -> str:
    let said = \"log present\"
    if log is null: now said = \"log absent\"
    if fs.write != null: return said + \", fs present\"
    said + \", fs absent\"

fn viaBound<T fits Store>[fs.write?, log?](s: T) -> str:
  got <= s.save(\"x\")
  got

fn main[fs, log]():
  a <= viaBound(Both(name: \"b\"))
  _ <= log.out(\"all: \" + a)
  b <= viaBound[fs.write](Both(name: \"b\"))
  _ <= log.out(\"fs only: \" + b)
  c <= viaBound[](Both(name: \"b\"))
  _ <= log.out(\"none: \" + c)
",
    )
    .unwrap();
    let built = d.join("bound.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        built.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let mut cmd = Command::new(node());
    cmd.arg(&built);
    let out = run(cmd, &[], b"");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "all: log present, fs present\nfs only: log absent, fs present\nnone: log absent, fs absent\n"
    );
}

/// A call through a type parameter's bound passes the bound method's mask in the interface's order,
/// and the instance's method takes its own bits from it, in an ordinary generic instance and in an
/// inlined generic block call, for a method that lists fewer items and one that lists them in
/// another order. `via` holds `log` and not `env`, so no method may read `SENTINEL`, which is set.
#[test]
fn a_bound_call_reads_only_the_bits_it_was_passed_on_node() {
    if !node_available() {
        return;
    }
    let d = dir("optional-bound-order");
    let src = d.join("order.lsc");
    std::fs::write(
        &src,
        "interface Source:
  fn read[log?, env?](self) -> str

struct Reduced impl Source:
  name: str

  fn read[env?](self) -> str:
    raw = env?.getRaw(\"SENTINEL\")
    if raw is Bytes: return \"env read\"
    \"absent\"

struct Reordered impl Source:
  name: str

  fn read[env?, log?](self) -> str:
    raw = env?.getRaw(\"SENTINEL\")
    let out = if raw is Bytes: \"env read\" else: \"env absent\"
    if log != null: now out = out + \", log\"
    out

fn via<T fits Source>[log](r: T) -> str:
  r.read()

fn viaBlock<T fits Source>[log](r: T, body: (str) -> unit):
  body(r.read())

fn main[log]():
  _ <= log.out(\"instance, reduced: \" + via(Reduced(name: \"a\")))
  _ <= log.out(\"instance, reordered: \" + via(Reordered(name: \"b\")))
  viaBlock(Reduced(name: \"c\")): text => print(\"block, reduced: \" + text)
  viaBlock(Reordered(name: \"d\")): text => print(\"block, reordered: \" + text)
",
    )
    .unwrap();
    let built = d.join("order.mjs");
    let out = lsc(&[
        "build",
        "--dev",
        "--target",
        "node",
        "--main",
        src.to_str().unwrap(),
        "-o",
        built.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "node build: {}", text(&out.stderr));
    let mut cmd = Command::new(node());
    cmd.arg(&built);
    let out = run(cmd, &[("SENTINEL", "x")], b"");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "instance, reduced: absent\ninstance, reordered: env absent, log\n\
         block, reduced: absent\nblock, reordered: env absent, log\n"
    );
}
