//! `log.into(out, err)`, a `log` whose
//! writes go to two `Channel<str>`, passed to the code under test in a
//! call's capability list, as `env.with(...)` and `fs.under(dir)` are
//! (docs/reference.md, "Capabilities").
//!
//! 1. Natively: `log.out` and `log.outBytes` go to `out`; `log.err`,
//!    `log.errBytes` and `log.debug` to `err`; a function the callee
//!    calls with `log`, and a task it starts, write to the same channels;
//!    nothing reaches the real descriptors.
//! 2. A write never waits: a full channel, a closed one, bytes that are
//!    not UTF-8 and a secret's write each give the write's `IoError`, and
//!    send nothing.
//! 3. The checker: arguments that are not `Channel<str>` and the wrong
//!    count are compile errors.
//! 4. On node (`--target node`) the same programs print the same text:
//!    the captures, the refusals, a nested narrowing, a leaf callee, and
//!    writes through an interface, a generator and a block call.
//! 5. A program with no `log.into` passing `log` as no value, as before,
//!    is compiler/lsc2/log_into.test.lsc's (the hidden parameters' counts).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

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
        .join("log_into")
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

/// `source` built natively and run: its stdout and stderr.
fn ran(name: &str, source: &str) -> (String, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
    assert!(out.status.success(), "native build: {}", text(&out.stderr));
    let run = Command::new(dir.join("main")).output().unwrap();
    assert!(run.status.success(), "run: {}{}", text(&run.stdout), text(&run.stderr));
    (text(&run.stdout), text(&run.stderr))
}

/// `source` run on node (`lsc run --target node`): its stdout and stderr.
fn ran_node(name: &str, source: &str) -> (String, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let run = lsc(&dir, &["run", "--target", "node", "main.lsc"]);
    assert!(run.status.success(), "node run: {}{}", text(&run.stdout), text(&run.stderr));
    (text(&run.stdout), text(&run.stderr))
}

/// `source` must fail `lsc check` (with `extra` arguments) with `message`.
fn refused(name: &str, source: &str, extra: &[&str], message: &str) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let mut args = vec!["check"];
    args.extend_from_slice(extra);
    args.push("main.lsc");
    let out = lsc(&dir, &args);
    let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(!out.status.success(), "{name}: check passed:\n{all}");
    assert!(all.contains(message), "{name}: wanted {message:?} in:\n{all}");
}

const DRAIN: &str = r#"
fn drain[log](label: str, ch: Channel<str>):
  while true:
    v <= ch.tryReceive()
    if v is str:
      _ <= log.out(f'${label}: ${v}')
    else:
      return
"#;

const CAPTURES: &str = r#"
fn inner[log](who: str) -> null | IoError:
  await log.out(f'inner ${who}')!
  null

fn note[log, task](who: str) -> null | IoError:
  await log.out(f'out ${who}')!
  await log.err(f'err ${who}')!
  await log.debug(42)!
  await log.outBytes("raw".bytes())!
  await log.errBytes("rawerr".bytes())!
  await log.out("")!
  r <= inner(who)
  r!
  h = task inner("task")
  t <= h
  t!
  null

fn main[log, task]() -> null | IoError:
  out = Channel<str>(capacity: 16)
  err = Channel<str>(capacity: 16)
  r <= note[log.into(out, err), task]("eve")
  r!
  _ <= log.out("-- real")
  await drain("out", out)
  await drain("err", err)
  both = Channel<str>(capacity: 16)
  m <= note[log.into(both, both), task]("ada")
  m!
  _ <= log.out("-- merged")
  await drain("both", both)
  null
"#;

const CAPTURES_OUT: &str = "-- real\n\
     out: out eve\nout: raw\nout: \nout: inner eve\nout: inner task\n\
     err: err eve\nerr: 42\nerr: rawerr\n\
     -- merged\n\
     both: out ada\nboth: err ada\nboth: 42\nboth: raw\nboth: rawerr\nboth: \nboth: inner ada\nboth: inner task\n";

#[test]
fn the_writes_go_to_the_channels() {
    let (out, err) = ran("captures", &format!("{CAPTURES}{DRAIN}"));
    assert_eq!(out, CAPTURES_OUT);
    assert_eq!(err, "", "nothing reaches the real stderr");
}

#[test]
fn the_writes_go_to_the_channels_on_node() {
    let (out, err) = ran_node("captures-node", &format!("{CAPTURES}{DRAIN}"));
    assert_eq!(out, CAPTURES_OUT);
    assert_eq!(err, "", "nothing reaches the real stderr");
}

const REFUSALS: &str = r#"
fn said(r: null | IoError) -> str:
  if r is IoError: return r.message
  "sent"

fn two[log]() -> str:
  a <= log.out("one")
  b <= log.out("two")
  f'${said(a)} / ${said(b)}'

fn bad[log]() -> str:
  mut b = Bytes.withCapacity(1)
  now b.push(255)
  r <= log.outBytes(b)
  said(r)

fn secret[log]() -> str:
  r <= log.outSecret(Secret("hunter2"))
  said(r)

fn main[log]():
  small = Channel<str>(capacity: 1)
  big = Channel<str>(capacity: 4)
  _ <= log.out(f'full: ${two[log.into(small, big)]().await}')
  let closed = Channel<str>(capacity: 4)
  now closed.close()
  _ <= log.out(f'closed: ${two[log.into(closed, big)]().await}')
  _ <= log.out(f'bytes: ${bad[log.into(big, big)]().await}')
  _ <= log.out(f'secret: ${secret[log.into(big, big)]().await}')
  await drain("small", small)
  await drain("big", big)
"#;

const REFUSALS_OUT: &str = "full: sent / log.into: channel full\n\
     closed: log.into: channel closed / log.into: channel closed\n\
     bytes: log.into: bytes are not UTF-8\n\
     secret: log.into: a secret's write is not captured\n\
     small: one\n";

#[test]
fn a_write_that_cannot_send_gives_its_error() {
    let (out, err) = ran("refusals", &format!("{REFUSALS}{DRAIN}"));
    assert_eq!(out, REFUSALS_OUT);
    assert!(!out.contains("hunter2") && !err.contains("hunter2"));
    assert_eq!(err, "");
}

#[test]
fn a_write_that_cannot_send_gives_its_error_on_node() {
    let (out, err) = ran_node("refusals-node", &format!("{REFUSALS}{DRAIN}"));
    assert_eq!(out, REFUSALS_OUT);
    assert!(!out.contains("hunter2") && !err.contains("hunter2"));
    assert_eq!(err, "");
}

const NESTED: &str = r#"
fn leaf[log]():
  _ <= log.out("leaf")

fn middle[log](inner: Channel<str>):
  _ <= log.out("middle")
  await leaf[log.into(inner, inner)]()

fn main[log]():
  outer = Channel<str>(capacity: 4)
  inner = Channel<str>(capacity: 4)
  await middle[log.into(outer, outer)](inner)
  await leaf[log]()
  await drain("outer", outer)
  await drain("inner", inner)
"#;

#[test]
fn an_inner_narrowing_wins_for_its_callee() {
    let (out, _) = ran("nested", &format!("{NESTED}{DRAIN}"));
    assert_eq!(out, "leaf\nouter: middle\ninner: leaf\n");
}

#[test]
fn an_inner_narrowing_wins_for_its_callee_on_node() {
    let (out, _) = ran_node("nested-node", &format!("{NESTED}{DRAIN}"));
    assert_eq!(out, "leaf\nouter: middle\ninner: leaf\n");
}

#[test]
fn the_checker_refuses_a_wrong_narrowing() {
    refused(
        "not-channels",
        "fn f[log]():\n  pass\n\nfn main[log]():\n  f[log.into(1, 2)]()\n",
        &[],
        "Channel<",
    );
    refused(
        "int-channel",
        "fn f[log]():\n  pass\n\nfn main[log]():\n  c = Channel<int>(capacity: 1)\n  f[log.into(c, c)]()\n",
        &[],
        "Channel<",
    );
    refused(
        "one-argument",
        "fn f[log]():\n  pass\n\nfn main[log]():\n  c = Channel<str>(capacity: 1)\n  f[log.into(c)]()\n",
        &[],
        "`log.into` takes 2 arguments",
    );
}

/// An interface call, a generator and a block call each write through a
/// `log.into` callee's `log` (js_gen.lsc: the interface table's remapped
/// capabilities, a generator's hidden parameters, an inlined block
/// call's region).
const PATHS: &str = r#"
interface Speaker:
  fn speak[log](self, x: str) -> null | IoError

struct Loud impl Speaker:
  prefix: str

  fn speak[log](self, x: str) -> null | IoError:
    await log.out(f'${self.prefix} ${x}')!
    null

fn viaInterface[log](s: Speaker) -> null | IoError:
  r = s.speak("hi")
  r!
  null

fn counted[log](n: int in 0..10) -> Seq<int>:
  let i = 0
  while i < n:
    _ <= log.out(f'gen ${i}')
    yield i
    now i = i + 1

fn gen[log]():
  for n in counted(2):
    _ <= log.out(f'got ${n}')

fn say[log](x: str):
  _ <= log.out(f'block ${x}')

fn eachLine[log](xs: List<str>, body: (str) -> unit):
  for x in xs:
    _ <= log.err(f'each ${x}')
    body(x)

fn blocked[log]():
  await eachLine(["a", "b"]): x => say(x).await

fn main[log]():
  out = Channel<str>(capacity: 16)
  err = Channel<str>(capacity: 16)
  _ = viaInterface[log.into(out, err)](Loud(prefix: "iface") as Speaker)
  await gen[log.into(out, err)]()
  await blocked[log.into(out, err)]()
  _ <= log.out("-- real")
  await drain("out", out)
  await drain("err", err)
"#;

const PATHS_OUT: &str = "-- real\n\
     out: iface hi\nout: gen 0\nout: got 0\nout: gen 1\nout: got 1\n\
     out: block a\nout: block b\n\
     err: each a\nerr: each b\n";

#[test]
fn an_interface_a_generator_and_a_block_call_write_to_the_channels() {
    let (out, err) = ran("paths", &format!("{PATHS}{DRAIN}"));
    assert_eq!(out, PATHS_OUT);
    assert_eq!(err, "");
}

#[test]
fn an_interface_a_generator_and_a_block_call_write_to_the_channels_on_node() {
    let (out, err) = ran_node("paths-node", &format!("{PATHS}{DRAIN}"));
    assert_eq!(out, PATHS_OUT);
    assert_eq!(err, "");
}

const LEAVES: &str = r#"
fn quiet[log.stderr](who: str):
  _ <= log.err(f'only err ${who}')

fn loud[log.stdout](who: str):
  _ <= log.out(f'only out ${who}')

fn main[log]():
  out = Channel<str>(capacity: 8)
  err = Channel<str>(capacity: 8)
  await quiet[log.into(out, err)]("a")
  await loud[log.into(out, err)]("b")
  await drain("out", out)
  await drain("err", err)
"#;

/// A review follow-up: a callee that holds only `log.stdout` or
/// `log.stderr` takes the narrowed `log`'s value for its leaf.
#[test]
fn a_leaf_callee_writes_to_its_channel() {
    let (out, err) = ran("leaves", &format!("{LEAVES}{DRAIN}"));
    assert_eq!(out, "out: only out b\nerr: only err a\n");
    assert_eq!(err, "");
}

#[test]
fn a_leaf_callee_writes_to_its_channel_on_node() {
    let (out, err) = ran_node("leaves-node", &format!("{LEAVES}{DRAIN}"));
    assert_eq!(out, "out: only out b\nerr: only err a\n");
    assert_eq!(err, "");
}

/// A program with no `log.into` on node: `log` is no value, so its
/// functions take no hidden parameter for it and write as before.
#[test]
fn a_program_without_log_into_writes_as_before_on_node() {
    let (out, err) = ran_node(
        "plain-node",
        "fn say[log](x: str):\n  _ <= log.out(x)\n  _ <= log.err(x)\n\nfn main[log]():\n  await say[log](\"hi\")\n",
    );
    assert_eq!((out.as_str(), err.as_str()), ("hi\n", "hi\n"));
}

const SPLIT_CLOSURE: &str = r#"
fn shout[log](x: str):
  _ <= log.out(f'[${x}]')

fn each[log](xs: List<str>):
  say = x => shout(x).await
  for x in xs:
    say(x)

fn split[log, mem](xs: List<str>):
  await each[log](xs)

fn main[log, mem]():
  out = Channel<str>(capacity: 8)
  await split[log.into(out, out), mem.split(1000000)](["x", "y"])
  await drain("out", out)
"#;

/// A review follow-up: a closure that writes through `log`
/// in a program that splits `mem` carries the `log.into` narrowing, as a
/// copy of its own, so the channel gets both lines and the real stdout none.
#[test]
fn a_closure_in_a_program_that_splits_mem_carries_log_into() {
    let (stdout, stderr) = ran("split-closure", &format!("{SPLIT_CLOSURE}{DRAIN}"));
    assert_eq!(stdout, "out: [x]\nout: [y]\n", "stderr: {stderr}");
}

/// `source`'s run, natively or on node, as it ended: status, stdout, stderr.
fn ended(name: &str, source: &str, node: bool) -> (Option<i32>, String, String) {
    let dir = fresh(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let run = if node {
        lsc(&dir, &["run", "--target", "node", "main.lsc"])
    } else {
        let out = lsc(&dir, &["build", "main.lsc", "-o", "main"]);
        assert!(out.status.success(), "native build: {}", text(&out.stderr));
        Command::new(dir.join("main")).output().unwrap()
    };
    (run.status.code(), text(&run.stdout), text(&run.stderr))
}

const LOST_AT_EXIT: &str = r#"
fn note[log](who: str):
  _ <= log.err(f'note ${who}')

fn main[stdio, log]() -> int in 0..255:
  err = Channel<str>(capacity: 4)
  await note[log.into(err, err)]("eve")
  v <= err.tryReceive()
  if v is str: _ <= log.err(f'captured: ${v}')
  s = stdio.output
  w = s.writer()
  _ <= w.writeLine("lost")
  now s.close()
  0
"#;

/// A program that makes a `log.into` and holds a Writer whose stream is
/// closed before exit: the exit flush (the hidden `flushAtExit`, which
/// holds `log`) writes its note on the real standard error, with status 1,
/// as a program without `log.into` does (tests/stdio_log.rs). lsc2's "no
/// exit flush that passes capability values" refused it natively from
/// the exit-flush check on (found by the first log.into test); on node the
/// flush got no value for `log` and threw.
fn the_exit_flush_writes_its_note(node: bool) {
    let (status, out, err) = ended(if node { "lost-node" } else { "lost" }, LOST_AT_EXIT, node);
    assert_eq!(out, "", "node {node}");
    assert!(err.starts_with("captured: note eve\na Writer's held bytes at exit: "), "node {node}: {err}");
    assert_eq!(status, Some(1), "node {node}: {err}");
}

#[test]
fn the_exit_flush_of_a_log_into_program_writes_its_note() {
    the_exit_flush_writes_its_note(false);
}

#[test]
fn the_exit_flush_of_a_log_into_program_writes_its_note_on_node() {
    the_exit_flush_writes_its_note(true);
}

const WITH_A_WRITER: &str = r#"
fn note[log](who: str):
  _ <= log.err(f'note ${who}')

fn main[stdio, log]() -> null | IoError:
  w = stdio.output.writer()
  await w.writeLine("held until exit")!
  err = Channel<str>(capacity: 4)
  await note[log.into(err, err)]("eve")
  await drain("err", err)
  null
"#;

/// A program that makes a `log.into` and holds a Writer at exit: the exit
/// flush (the hidden `flushAtExit`, which holds `log`) takes the whole
/// `log`, so it builds and the held line is written at exit (lsc2's "no
/// exit flush that passes capability values" refused it, natively, from
/// the exit-flush check on; found by the first log.into test).
#[test]
fn a_program_with_a_writer_flushes_it_at_exit() {
    let (out, err) = ran("writer", &format!("{WITH_A_WRITER}{DRAIN}"));
    assert_eq!(out, "err: note eve\nheld until exit\n");
    assert_eq!(err, "");
}

#[test]
fn a_program_with_a_writer_flushes_it_at_exit_on_node() {
    let (out, err) = ran_node("writer-node", &format!("{WITH_A_WRITER}{DRAIN}"));
    assert_eq!(out, "err: note eve\nheld until exit\n");
    assert_eq!(err, "");
}
