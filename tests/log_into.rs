//! `log.into(out, err)`, a `log` whose
//! writes go to two `Channel<str>`, passed to the code under test in a
//! call's capability list, as `env.with(...)` and `fs.under(dir)` are
//! (docs/reference.md, "Capabilities").
//!
//! 1. Natively: `log(x)` and `log.info(x)` go to `out`; `log.warn`,
//!    `log.error` and `log.debug` to `err`; a function the callee calls
//!    with `log`, and a task it starts, write to the same channels;
//!    nothing reaches the real descriptors. A byte write is a Stream's
//!    (`stdio.output.write`), which `log.into` does not capture.
//! 2. A log line never waits: at a full channel or a closed one the line
//!    is lost and the run's exit status says so (tests/log_plain_writes.rs).
//! 3. The checker: arguments that are not `Channel<str>` and the wrong
//!    count are compile errors.
//! 4. On node (`--target node`) the same programs print the same text:
//!    the captures, a nested narrowing, a leaf callee, and writes through
//!    an interface, a generator and a block call.
//! 5. A program with no `log.into` passing `log` as no value, as before,
//!    is compiler/lsc/log_into.test.lsc's (the hidden parameters' counts).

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
      log(f'${label}: ${v}')
    else:
      return
"#;

const CAPTURES: &str = r#"
fn inner[log](who: str):
  log(f'inner ${who}')

fn note[log, task](who: str):
  log(f'out ${who}')
  log.error(f'err ${who}')
  log.debug(42)
  log("")
  inner(who)
  h = task inner("task")
  await h

fn main[log, task]():
  out = Channel<str>(capacity: 16)
  err = Channel<str>(capacity: 16)
  await note[log.into(out, err), task]("eve")
  log("-- real")
  await drain("out", out)
  await drain("err", err)
  both = Channel<str>(capacity: 16)
  await note[log.into(both, both), task]("ada")
  log("-- merged")
  await drain("both", both)
"#;

const CAPTURES_OUT: &str = "-- real\n\
     out: out eve\nout: \nout: inner eve\nout: inner task\n\
     err: err eve\nerr: 42\n\
     -- merged\n\
     both: out ada\nboth: err ada\nboth: 42\nboth: \nboth: inner ada\nboth: inner task\n";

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

const NESTED: &str = r#"
fn leaf[log]():
  log("leaf")

fn middle[log](inner: Channel<str>):
  log("middle")
  leaf[log.into(inner, inner)]()

fn main[log]():
  outer = Channel<str>(capacity: 4)
  inner = Channel<str>(capacity: 4)
  middle[log.into(outer, outer)](inner)
  leaf[log]()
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
  fn speak[log](self, x: str)

struct Loud impl Speaker:
  prefix: str

  fn speak[log](self, x: str):
    log(f'${self.prefix} ${x}')

fn viaInterface[log](s: Speaker):
  s.speak("hi")

fn counted[log](n: int in 0..10) -> Seq<int>:
  let i = 0
  while i < n:
    log(f'gen ${i}')
    yield i
    now i = i + 1

fn gen[log]():
  for n in counted(2):
    log(f'got ${n}')

fn say[log](x: str):
  log(f'block ${x}')

fn eachLine[log](xs: List<str>, body: (str) -> unit):
  for x in xs:
    log.error(f'each ${x}')
    body(x)

fn blocked[log]():
  eachLine(["a", "b"]): x => say(x)

fn main[log]():
  out = Channel<str>(capacity: 16)
  err = Channel<str>(capacity: 16)
  viaInterface[log.into(out, err)](Loud(prefix: "iface") as Speaker)
  gen[log.into(out, err)]()
  blocked[log.into(out, err)]()
  log("-- real")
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
  log.error(f'only err ${who}')

fn loud[log.stdout](who: str):
  log(f'only out ${who}')

fn main[log]():
  out = Channel<str>(capacity: 8)
  err = Channel<str>(capacity: 8)
  quiet[log.into(out, err)]("a")
  loud[log.into(out, err)]("b")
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
        "fn say[log](x: str):\n  log(x)\n  log.error(x)\n\nfn main[log]():\n  say[log](\"hi\")\n",
    );
    assert_eq!((out.as_str(), err.as_str()), ("hi\n", "hi\n"));
}

const SPLIT_CLOSURE: &str = r#"
fn shout[log](x: str):
  log(f'[${x}]')

fn each[log](xs: List<str>):
  say = x => shout(x)
  for x in xs:
    say(x)

fn split[log, mem](xs: List<str>):
  each[log](xs)

fn main[log, mem]():
  out = Channel<str>(capacity: 8)
  split[log.into(out, out), mem.split(1000000)](["x", "y"])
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
  log.error(f'note ${who}')

fn main[stdio, log]() -> int in 0..255:
  err = Channel<str>(capacity: 4)
  note[log.into(err, err)]("eve")
  v <= err.tryReceive()
  if v is str: log.error(f'captured: ${v}')
  s = stdio.output
  w = s.writer()
  _ <= w.writeLine("lost")
  now s.close()
  0
"#;

/// A program that makes a `log.into` and holds a Writer whose stream is
/// closed before exit: the exit flush (the hidden `flushAtExit`, which
/// holds `log`) writes its note on the real standard error, with status 1,
/// as a program without `log.into` does (tests/stdio_log.rs). lsc's "no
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
  log.error(f'note ${who}')

fn main[stdio, log]() -> null | IoError:
  w = stdio.output.writer()
  await w.writeLine("held until exit")!
  err = Channel<str>(capacity: 4)
  note[log.into(err, err)]("eve")
  await drain("err", err)
  null
"#;

/// A program that makes a `log.into` and holds a Writer at exit: the exit
/// flush (the hidden `flushAtExit`, which holds `log`) takes the whole
/// `log`, so it builds and the held line is written at exit (lsc's "no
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
