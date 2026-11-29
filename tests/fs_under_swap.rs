//! Every call a program can make under `fs.under`,
//! raced against a thread that swaps a directory on the checked path
//! between a directory and a link to a directory outside the narrowing.
//! Each call runs thousands of times in a native program while the swap
//! goes on; each attempt reads the file inside or is refused, and nothing
//! outside is read, written, listed, renamed or removed. The deterministic
//! form of this test, which landed the swap exactly between a call's check
//! and its first open, was the Rust lsc's
//! `every_narrowed_call_refuses_a_directory_swapped_after_its_check` in
//! src/capability_runtime_tests.rs, which went with its sources
//! (14f0e75ac9); none has replaced it. Linux only: it was
//! written while the C runtime served these calls on macOS; that runtime
//! went on Oct 13 and macOS uses runtime/io.lsc now, but this test is not
//! yet enabled there.
#![cfg(target_os = "linux")]

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Its first argument names the call, its second the run's root. The call
/// runs `n` times under `fs.under(root/jail)` on a path through `jail/d`,
/// one line per attempt: the inside result, or the refusal's message.
const PROGRAM: &str = "\
fn done(r: null | IoError) -> str:
  if r:
    | is IoError: r.message
    | else: \"ok\"

fn joined(names: List<str>) -> str:
  let text = \"names\"
  for n in names: now text = text + \" \" + n
  text

fn shownReal(path: str) -> str:
  if path.endsWith(\"/jail/d/f\"): \"real\" else: \"real \" + path

fn tryReadText[fs.read](path: str) -> str:
  r <= fs.readTextStrict(path)
  if r:
    | is IoError: r.message
    | else: \"read \" + r

fn tryReadBytes[fs.read](path: str) -> str:
  r <= fs.readBytes(path)
  if r:
    | is IoError: r.message
    | else: \"read \" + r.hex()

fn tryWriteText[fs.write](path: str) -> str:
  r <= fs.writeText(path, \"written\")
  done(r)

fn tryWriteNew[fs.write](path: str) -> str:
  r <= fs.writeText(path, \"written\", createNew: true)
  done(r)

fn tryWriteBytes[fs.write](path: str) -> str:
  r <= fs.writeBytes(path, \"written\".bytes())
  done(r)

fn tryAppendText[fs.write](path: str) -> str:
  r <= fs.appendText(path, \"appended\")
  done(r)

fn tryAppendBytes[fs.write](path: str) -> str:
  r <= fs.appendBytes(path, \"appended\".bytes())
  done(r)

fn tryInfo[fs.read](path: str) -> str:
  r <= fs.info(path)
  if r:
    | is IoError: r.message
    | else: \"size \" + r.size.text()

fn tryList[fs.read](path: str) -> str:
  r <= fs.list(path)
  if r:
    | is IoError: r.message
    | else: joined(r)

fn tryMakeDir[fs.write](path: str) -> str:
  r <= fs.makeDir(path, mode: 0o700)
  done(r)

fn tryRemove[fs.write](path: str) -> str:
  r <= fs.remove(path)
  done(r)

fn tryRemoveDir[fs.write](path: str) -> str:
  r <= fs.removeDir(path)
  done(r)

fn tryRemoveTree[fs.write](path: str) -> str:
  r <= fs.removeTree(path)
  if r:
    | is TreeError: r.message
    | else: \"ok\"

fn tryRename[fs.write](from: str, to: str) -> str:
  r <= fs.rename(from, to)
  done(r)

fn tryChmod[fs.write](path: str) -> str:
  r <= fs.chmod(path, mode: 0o600)
  done(r)

fn tryRealPath[fs.read](path: str) -> str:
  r <= fs.realPath(path)
  if r:
    | is IoError: r.message
    | else: shownReal(r)

fn tryReadLink[fs.read](path: str) -> str:
  r <= fs.readLink(path)
  if r:
    | is IoError: r.message
    | else: \"link \" + r

fn trySymlink[fs.write](path: str) -> str:
  r <= fs.symlink(\"x\", path)
  done(r)

fn tryOpenRead[fs.read](path: str) -> str:
  f <= fs.open(path)
  if f is IoError: return f.message
  b <= f.readAt(0, 7)
  now f.close()
  if b:
    | is IoError: b.message
    | else: \"read \" + b.hex()

fn tryOpenWrite[fs.read, fs.write](path: str) -> str:
  f <= fs.open(path, write: true, create: true)
  if f is IoError: return f.message
  w <= f.writeAt(0, \"written\".bytes())
  now f.close()
  done(w)

fn trySyncDir[fs.write](path: str) -> str:
  r <= fs.syncDir(path)
  done(r)

fn tryWatch[fs.read](path: str) -> str:
  w <= fs.watch(path)
  if w is IoError: return w.message
  now w.close()
  \"ok\"

fn tryTryLock[fs.write](path: str) -> str:
  lock <= fs.tryLock(path)
  if lock is IoError: return lock.message
  if lock is null: return \"busy\"
  now lock.close()
  \"ok\"

fn tryTempDir[fs.write]() -> str:
  r <= fs.makeTempDir(\"t\")
  if r:
    | is IoError: r.message
    | else: \"made\"

fn tryTempFile[fs.write]() -> str:
  r <= fs.makeTempFile(\"t\")
  if r:
    | is IoError: r.message
    | else: \"made\"

fn tryStdin[proc, fs.read](path: str) -> str:
  p <= proc.start(\"/bin/cat\", args: [], stdin: path)
  if p is IoError: return p.message
  let text = \"read\"
  while chunk <:= p.stdout.read(max: 16):
    if chunk is IoError: break
    now text = text + \" \" + chunk.hex()
  _ <= p.wait()
  text

fn tryStdout[proc, fs.write](path: str) -> str:
  p <= proc.start(\"/bin/echo\", args: [\"written\"], stdout: path)
  if p is IoError: return p.message
  _ <= p.wait()
  \"started\"

fn attempt[fs, proc](op: str, jail: str) -> str:
  if op == \"readText\":
    r <= tryReadText[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"readBytes\":
    r <= tryReadBytes[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"writeText\":
    r <= tryWriteText[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"writeNew\":
    r <= tryWriteNew[fs.under(jail)](jail + \"/d/new\")
    return r
  if op == \"writeBytes\":
    r <= tryWriteBytes[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"appendText\":
    r <= tryAppendText[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"appendBytes\":
    r <= tryAppendBytes[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"info\":
    r <= tryInfo[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"list\":
    r <= tryList[fs.under(jail)](jail + \"/d/tree\")
    return r
  if op == \"makeDir\":
    r <= tryMakeDir[fs.under(jail)](jail + \"/d/new\")
    return r
  if op == \"remove\":
    r <= tryRemove[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"removeDir\":
    r <= tryRemoveDir[fs.under(jail)](jail + \"/d/sub\")
    return r
  if op == \"removeTree\":
    r <= tryRemoveTree[fs.under(jail)](jail + \"/d/tree\")
    return r
  if op == \"rename\":
    r <= tryRename[fs.under(jail)](jail + \"/d/f\", jail + \"/d/g\")
    return r
  if op == \"chmod\":
    r <= tryChmod[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"realPath\":
    r <= tryRealPath[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"readLink\":
    r <= tryReadLink[fs.under(jail)](jail + \"/d/lnk\")
    return r
  if op == \"symlink\":
    r <= trySymlink[fs.under(jail)](jail + \"/d/new\")
    return r
  if op == \"open\":
    r <= tryOpenRead[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"openWrite\":
    r <= tryOpenWrite[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"syncDir\":
    r <= trySyncDir[fs.under(jail)](jail + \"/d/sync\")
    return r
  if op == \"watch\":
    r <= tryWatch[fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"tryLock\":
    r <= tryTryLock[fs.under(jail)](jail + \"/d/lock\")
    return r
  if op == \"makeTempDir\":
    r <= tryTempDir[fs.under(jail)]()
    return r
  if op == \"makeTempFile\":
    r <= tryTempFile[fs.under(jail)]()
    return r
  if op == \"stdin\":
    r <= tryStdin[proc, fs.under(jail)](jail + \"/d/f\")
    return r
  if op == \"stdout\":
    r <= tryStdout[proc, fs.under(jail)](jail + \"/d/f\")
    return r
  \"unknown \" + op

fn main[fs, proc, args, log]():
  op = args.list().get(0) ?: \"\"
  root = args.list().get(1) ?: \"\"
  jail = root + \"/jail\"
  n = if op == \"stdin\" or op == \"stdout\": 300 else: 2000
  let i = 0
  while i < n:
    line <= attempt(op, jail)
    print(line)
    now i = i.add(1, saturate)
";

/// This process's own folder under the target directory, so parallel runs
/// do not collide (tests/fs_watch.rs's pattern).
fn scratch() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fs_under_swap-{}", std::process::id()))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The program, built once per process.
fn program() -> &'static Path {
    static PROGRAM_PATH: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM_PATH.get_or_init(|| {
        let dir = scratch().join("build");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("swap.lsc");
        std::fs::write(&source, PROGRAM).unwrap();
        let exe = dir.join("swap");
        let out = Command::new(lsc_test_compiler::path())
            .args(["build", "--dev", source.to_str().unwrap(), "-o", exe.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(out.status.success(), "build: {}", text(&out.stderr));
        exe
    })
}

/// A fresh tree for one call: `jail/d` and `outside` hold the same names,
/// with different contents, so an escape shows in a result or afterwards.
/// `jail/link` is the swapper's link to `../outside`.
fn fresh(name: &str) -> PathBuf {
    let root = scratch().join(name);
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    for side in ["jail/d", "outside"] {
        std::fs::create_dir_all(root.join(side).join("sub")).unwrap();
        std::fs::create_dir_all(root.join(side).join("tree")).unwrap();
    }
    std::fs::write(root.join("jail/d/f"), "in").unwrap();
    std::fs::write(root.join("outside/f"), "out").unwrap();
    std::fs::set_permissions(root.join("outside/f"), std::fs::Permissions::from_mode(0o644)).unwrap();
    std::os::unix::fs::symlink("in-target", root.join("jail/d/lnk")).unwrap();
    std::os::unix::fs::symlink("out-target", root.join("outside/lnk")).unwrap();
    std::fs::write(root.join("jail/d/tree/x"), "x").unwrap();
    std::fs::write(root.join("outside/tree/y"), "y").unwrap();
    // syncDir's target: a directory inside, a file outside, so an escaped
    // open with O_DIRECTORY would say `not a directory`.
    std::fs::create_dir(root.join("jail/d/sync")).unwrap();
    std::fs::write(root.join("outside/sync"), "s").unwrap();
    std::os::unix::fs::symlink("../outside", root.join("jail/link")).unwrap();
    root
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Nothing in `outside` changed.
fn outside_untouched(root: &Path, op: &str) {
    let outside = root.join("outside");
    assert_eq!(names(&outside), ["f", "lnk", "sub", "sync", "tree"], "{op}: outside's names");
    assert_eq!(std::fs::read(outside.join("f")).unwrap(), b"out", "{op}: outside/f");
    assert_eq!(
        std::fs::metadata(outside.join("f")).unwrap().permissions().mode() & 0o777,
        0o644,
        "{op}: mode"
    );
    assert_eq!(std::fs::read_link(outside.join("lnk")).unwrap(), PathBuf::from("out-target"), "{op}: lnk");
    assert!(outside.join("sub").is_dir(), "{op}: outside/sub");
    assert_eq!(names(&outside.join("tree")), ["y"], "{op}: outside/tree");
    assert!(outside.join("sync").is_file(), "{op}: outside/sync");
}

/// Runs the program's call `op` in `root` while a thread swaps `jail/d`
/// between the directory and the link, each state held about 50 µs: the
/// lines printed, and the number of swaps.
fn run(root: &Path, op: &str) -> (Vec<String>, u64) {
    let stop = Arc::new(AtomicBool::new(false));
    let swapper = {
        let (stop, jail) = (stop.clone(), root.join("jail"));
        std::thread::spawn(move || {
            let mut swaps = 0u64;
            while !stop.load(Ordering::SeqCst) {
                std::fs::rename(jail.join("d"), jail.join("parked")).unwrap();
                std::fs::rename(jail.join("link"), jail.join("d")).unwrap();
                std::thread::sleep(Duration::from_micros(50));
                std::fs::rename(jail.join("d"), jail.join("link")).unwrap();
                std::fs::rename(jail.join("parked"), jail.join("d")).unwrap();
                std::thread::sleep(Duration::from_micros(50));
                swaps += 1;
            }
            swaps
        })
    };
    let out = run_program(root, op);
    stop.store(true, Ordering::SeqCst);
    let swaps = swapper.join().unwrap();
    assert_eq!(out.status.code(), Some(0), "{op}: {}", text(&out.stderr));
    assert_eq!(text(&out.stderr), "", "{op}: standard error");
    (text(&out.stdout).lines().map(str::to_string).collect(), swaps)
}

/// The program with `op` and `root`, in `root`, with `TMPDIR` at `jail/d`
/// for the temporary names; killed after 60 seconds.
fn run_program(root: &Path, op: &str) -> Output {
    let child = Command::new(program())
        .arg(op)
        .arg(root)
        .env_clear()
        .env("TMPDIR", root.join("jail/d"))
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait_with_output().unwrap());
    });
    match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(out) => out,
        Err(_) => {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
            panic!("{op}: took longer than 60 seconds");
        }
    }
}

/// What a refused attempt says: the check met the link or a missing
/// directory (`permission denied`), the walk met it (`not found`, or
/// `file I/O failed` for the text calls and the watch, `I/O failed` for
/// `fs.tryLock`'s check, whose kind names the cause), or the attempt before
/// it already made the name.
///
/// `I/O failed` is also `proc.start`'s: the stdin redirect's resolve
/// (`resolve` in runtime/io.lsc) saw `jail/d` as the link, and readlinkat
/// found the directory swapped back (EINVAL), before any open; or the
/// start failed after the walk opened the inside file. Either way
/// `proc.start` returns the error, and no byte reaches the program
const REFUSALS: [&str; 5] =
    ["permission denied", "not found", "file I/O failed", "I/O failed", "already exists"];

/// One call: its name, the line of a result from inside, and the text an
/// escaped result would carry.
struct Case {
    op: &'static str,
    inside: &'static str,
    escaped: &'static str,
}

/// The runs a case may take for its race to be live. A fast call, such as
/// `fs.tryLock`, can finish its 2,000 attempts while tests beside it starve
/// the swapper: our CI saw "tryLock: no attempt met the swap over 9
/// swaps" on a CI host (main e7d7e3ba, Nov 13), every line inside or
/// refused. Such a run proves nothing either way, so the case runs again
/// in a fresh tree. Every run is checked for an escape in full.
const RUNS: usize = 5;

/// Each case, in its own tree: every line is the inside result or a
/// refusal, no line shows the outside, and `outside` is as it was, in
/// every run; and in one of at most `RUNS` runs the race was live.
fn check(cases: &[Case]) {
    let attempts = |op: &str| if op == "stdin" || op == "stdout" { 300 } else { 2000 };
    for case in cases {
        let mut starved: Vec<u64> = Vec::new();
        for run_index in 0..RUNS {
            let root = fresh(&format!("{}-{run_index}", case.op));
            let (lines, swaps) = run(&root, case.op);
            assert_eq!(lines.len(), attempts(case.op), "{}: one line per attempt", case.op);
            let mut inside = 0;
            let mut refused = 0;
            for line in &lines {
                assert!(!line.contains(case.escaped), "{}: {line} ({swaps} swaps)", case.op);
                if line == case.inside {
                    inside += 1;
                } else {
                    assert!(REFUSALS.contains(&line.as_str()), "{}: {line} ({swaps} swaps)", case.op);
                    refused += 1;
                }
            }
            outside_untouched(&root, case.op);
            eprintln!("{}: {inside} inside, {refused} refused, over {swaps} swaps", case.op);
            if swaps > 0 && refused > 0 {
                break;
            }
            starved.push(swaps);
        }
        assert!(
            starved.len() < RUNS,
            "{}: no attempt met the swap in {RUNS} runs, over {starved:?} swaps",
            case.op
        );
    }
}

/// The reads: each result is the inside file's, never the outside's.
#[test]
fn reads_never_see_the_outside_file() {
    check(&[
        Case { op: "readText", inside: "read in", escaped: "out" },
        Case { op: "readBytes", inside: "read 696e", escaped: "6f7574" },
        Case { op: "open", inside: "read 696e", escaped: "6f7574" },
        Case { op: "info", inside: "size 2", escaped: "size 3" },
        Case { op: "list", inside: "names x", escaped: "names y" },
        Case { op: "readLink", inside: "link in-target", escaped: "out-target" },
        Case { op: "realPath", inside: "real", escaped: "outside" },
        Case { op: "stdin", inside: "read 696e", escaped: "6f7574" },
    ]);
}

/// The writes to a file: the outside file keeps its bytes and its mode.
#[test]
fn writes_never_change_the_outside_file() {
    check(&[
        Case { op: "writeText", inside: "ok", escaped: "outside" },
        Case { op: "writeNew", inside: "ok", escaped: "outside" },
        Case { op: "writeBytes", inside: "ok", escaped: "outside" },
        Case { op: "appendText", inside: "ok", escaped: "outside" },
        Case { op: "appendBytes", inside: "ok", escaped: "outside" },
        Case { op: "openWrite", inside: "ok", escaped: "outside" },
        Case { op: "chmod", inside: "ok", escaped: "outside" },
        Case { op: "stdout", inside: "started", escaped: "outside" },
    ]);
}

/// The calls that make, remove, rename, sync and watch names: the outside
/// tree keeps every name, and gains none.
#[test]
fn directory_calls_never_reach_the_outside_tree() {
    check(&[
        Case { op: "makeDir", inside: "ok", escaped: "outside" },
        Case { op: "remove", inside: "ok", escaped: "outside" },
        Case { op: "removeDir", inside: "ok", escaped: "outside" },
        Case { op: "removeTree", inside: "ok", escaped: "outside" },
        Case { op: "rename", inside: "ok", escaped: "outside" },
        Case { op: "symlink", inside: "ok", escaped: "outside" },
        Case { op: "syncDir", inside: "ok", escaped: "not a directory" },
        Case { op: "watch", inside: "ok", escaped: "outside" },
        // A new name, so an escaped lock shows as `outside/lock`.
        Case { op: "tryLock", inside: "ok", escaped: "outside" },
        Case { op: "makeTempDir", inside: "made", escaped: "outside" },
        Case { op: "makeTempFile", inside: "made", escaped: "outside" },
    ]);
}
