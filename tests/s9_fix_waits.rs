//! Rule S9 (docs/upgrading/next/a-call-of-your-own-function-that-waits.md): a call of the program's own
//! function that waits, by what its body does, takes `<=` or `await`, and
//! `lsc fix` adds the wait that runs the same (src/fix.rs,
//! `add_missing_waits`):
//! 1. `x = f()` becomes `x <= f()`, and `if x := f():` becomes
//!    `if x <:= f():`;
//! 2. a statement `f()` or `f()!` becomes `await f()` or `await f()!`, and
//!    `return f()` becomes `return await f()`;
//! 3. a call inside a line takes `.await`, so the line's calls run in the
//!    order they did;
//! 4. `now c.bump()` becomes `await now c.bump()`.
//!
//! It adds no `!`, and a function whose body it sets aside for another
//! error still waits, so its calls keep their waits. Each fixed program
//! runs natively and, where node is on PATH, on node.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

fn workspace(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("s9_fix_waits").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// `lsc run <args>` natively and, where node is on PATH, on node: each
/// prints `want` and exits 0.
fn runs_on_both(dir: &Path, args: &[&str], want: &str) {
    let native = lsc(dir, &[&["run"], args].concat());
    assert!(native.status.success(), "native:\n{}", text(&native.stderr));
    assert_eq!(text(&native.stdout), want, "native");
    if node_available() {
        let node = lsc(dir, &[&["run", "--target", "node"], args].concat());
        assert!(node.status.success(), "node:\n{}", text(&node.stderr));
        assert_eq!(text(&node.stdout), want, "node");
    }
}

const MAIN: &str = "import util

struct Counter:
  n: int in 0..10

  fn bump[clock](mut self):
    await clock.sleepMs(1)
    now self.n = 5

struct Box:
  n: int in 0..10

  fn slow[clock](self) -> int in 0..10:
    await clock.sleepMs(1)
    self.n

fn slow[clock](n: int in 0..10) -> int in 0..10:
  await clock.sleepMs(1)
  n

fn quiet[clock, log](n: int in 0..10):
  await clock.sleepMs(1)
  _ <= log.out(n)

fn maybe[clock](n: int in 0..10) -> int in 0..10 | IoError:
  await clock.sleepMs(1)
  if n == 9: return OtherIoError(message: \"nine\")
  n

fn found[clock](n: int in 0..10) -> int in 0..10 | null:
  await clock.sleepMs(1)
  if n == 0: return null
  n

fn add[clock](a: int in 0..5,
    b: int in 0..5) -> int in 0..10:
  await clock.sleepMs(1)
  a + b

fn twice(n: int in 0..10) -> int in 0..20: n + n

fn tail[clock](n: int in 0..10) -> int in 0..10:
  slow(n)

fn back[clock](n: int in 0..10) -> int in 0..10:
  return slow(n)

fn main[log, clock]() -> null | IoError:
  a = slow(1)
  _ <= log.out(a)
  quiet(2)
  b = maybe(3)!
  _ <= log.out(b)
  maybe(4)!
  _ <= log.out(twice(slow(5)))
  ok = a > 0 and slow(6) > 0
  _ <= log.out(ok)
  if f := found(7):
    _ <= log.out(f)
  _ <= log.out(f'${slow(8)}')
  _ <= log.out(Box(n: 3).slow())
  c = util.later(4)
  _ <= log.out(c)
  _ <= log.out(tail(5))
  _ <= log.out(back(6))
  typed: int in 0..10 = slow(7)
  _ <= log.out(typed)
  y = add(1,
    2)
  _ <= log.out(y)
  mut counter = Counter(n: 1)
  now counter.bump()
  _ <= log.out(counter.n)
  ns: List<int in 0..10> = [1, 2]
  _ <= log.out(ns.map(x => slow(x)).length())
  _ <= log.out(viaMethod(Client(n: 9)))
  mut m = Map<str, int>()
  now m[\"a\"] = 4
  _ <= log.out(lookup(m))
  null

struct Client:
  n: int in 0..10

  fn get[clock](self, key: str) -> int in 0..10:
    await clock.sleepMs(1)
    self.n

fn viaMethod[clock](c: Client) -> int in 0..10:
  c.get(\"a\")

fn lookup(m: Map<str, int>) -> int:
  m.get(\"a\") ?: 0
";

const UTIL: &str = "pub fn later[clock](n: int in 0..10) -> int in 0..10:
  await clock.sleepMs(1)
  n
";

#[test]
fn lsc_fix_adds_the_wait_that_runs_the_same() {
    let dir = workspace("forms", &[("main.lsc", MAIN), ("util/util.lsc", UTIL)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let err = text(&check.stderr);
    for want in [
        "main.lsc:43:3: error: `slow` waits for I/O; write `x <= slow(...)`",
        "main.lsc:49:7: error: `slow` waits for I/O; write `x <= slow(...)`",
        "main.lsc:51:3: error: `quiet` waits for I/O; write `await quiet(...)`",
        "main.lsc:62:11: error: `util.later` waits for I/O; write `x <= util.later(...)`",
        "main.lsc:72:14: error: `Counter.bump` waits for I/O",
        "main.lsc:75:28: error: `slow` waits for I/O",
        // `viaMethod` waits only through its method call, and `lookup`'s
        // `Map` `get` does not wait.
        "main.lsc:76:16: error: `viaMethod` waits for I/O",
        "main.lsc:90:4: error: `Client.get` waits for I/O",
    ] {
        assert!(err.contains(want), "{want}:\n{err}");
    }
    assert!(!err.contains("`lookup`"), "{err}");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let after = read(&dir, "main.lsc");
    assert_eq!(
        after,
        MAIN.replace("  slow(n)\n", "  await slow(n)\n")
            .replace("  return slow(n)\n", "  return await slow(n)\n")
            .replace("  a = slow(1)", "  a <= slow(1)")
            .replace("  quiet(2)", "  await quiet(2)")
            .replace("  b = maybe(3)!", "  b <= maybe(3)!")
            .replace("  maybe(4)!", "  await maybe(4)!")
            .replace("twice(slow(5))", "twice(slow(5).await)")
            .replace("slow(6) > 0", "slow(6).await > 0")
            .replace("if f := found(7):", "if f <:= found(7):")
            .replace("${slow(8)}", "${slow(8).await}")
            .replace("Box(n: 3).slow())", "Box(n: 3).slow().await)")
            .replace("c = util.later(4)", "c <= util.later(4)")
            .replace("tail(5))", "tail(5).await)")
            .replace("back(6))", "back(6).await)")
            .replace("typed: int in 0..10 = slow(7)", "typed: int in 0..10 <= slow(7)")
            .replace("  y = add(1,", "  y <= add(1,")
            .replace("  now counter.bump()", "  await now counter.bump()")
            .replace("x => slow(x))", "x => slow(x).await)")
            .replace("viaMethod(Client(n: 9)))", "viaMethod(Client(n: 9)).await)")
            .replace("  c.get(\"a\")\n", "  await c.get(\"a\")\n")
    );
    assert_eq!(after.matches('!').count(), MAIN.matches('!').count(), "lsc fix adds no `!`");
    assert_eq!(read(&dir, "util/util.lsc"), UTIL);
    let again = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(again.status.success(), "a second run finds nothing:\n{}", text(&again.stderr));
    runs_on_both(&dir, &["main.lsc"], "1\n2\n3\n10\ntrue\n7\n8\n3\n4\n5\n6\n7\n3\n5\n2\n9\n4\n");
}

/// A function of the builtin package keeps the lines of its own source
/// (src/modules.rs, `hidden_module`), so `lsc fix` took a call of `hash`'s
/// at the same line and column as the program's call for it, and wrote the
/// wait where that call's `now` starts: `await return finish(r)` (found by
/// io-unions in one of our tools). Here `return finish(r)`,
/// whose argument widens to `finish`'s parameter, stands where a
/// `now x.push...(...)` of compiler/lsc2/carried/hash.lsc does, in a program that reaches
/// `hash`. `lsc fix` writes `return await finish(r)` there; a second `lsc
/// fix` changes nothing; and the program checks and runs.
#[test]
fn a_return_at_a_built_in_calls_place_takes_its_wait_after_return() {
    // A `now x.f(...)` line of compiler/lsc2/carried/hash.lsc whose `.` the call of `return
    // finish(r)` can stand at, inside one or more `if` blocks; best, one
    // whose `now` stands where that `return` does, as in that tool.
    let places: Vec<(usize, usize)> = include_str!("../compiler/lsc2/carried/hash.lsc")
        .lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let code = l.trim_start();
            let dot = l.len() - code.len() + code.strip_prefix("now ")?.find('.')? + 5;
            let indent = dot.checked_sub(8)?;
            (indent >= 4 && indent % 2 == 0 && i > 40).then_some((i + 1, indent))
        })
        .collect();
    let (line, indent) = *places
        .iter()
        .find(|(_, indent)| *indent == 4)
        .or(places.first())
        .expect("compiler/lsc2/carried/hash.lsc has a `now x.f(...)` line for the fixture");
    let mut head = String::from(
        "error struct Fail:
  message: str

fn narrow[clock]() -> str | Fail:
  await clock.sleepMs(1)
  \"narrow\"

fn finish[log](result: str | Fail | IoError) -> int in 0..255:
  if result is Fail:
    _ <= log.err(result.message)
    return 2
  if result is IoError:
    return 2
  _ <= log.out(result)
  0

fn run[clock, log](c: int) -> int in 0..255:
",
    );
    for depth in 1..indent / 2 {
        head.push_str(&format!("{}if c == 1:\n", "  ".repeat(depth)));
    }
    head.push_str(&format!("{}r <= narrow()\n", " ".repeat(indent)));
    let padding = (line - 1).checked_sub(head.lines().count()).expect("the fixture fits above the line");
    let plain = format!("{}return finish(r)\n", " ".repeat(indent));
    let waited = format!("{}return await finish(r)\n", " ".repeat(indent));
    let tail = "  0

fn main[clock, log]():
  n <= run(1)
  _ <= log.out(n)
  _ <= log.out(hash.sha256(\"abc\".bytes()).finish().hex())
";
    let main = format!("{}{head}{plain}{tail}", "// padding\n".repeat(padding));
    assert_eq!(main.lines().nth(line - 1).map(|l| l.len() + 1), Some(indent + 17), "{main}");
    let dir = workspace("return-at-builtin-place", &[("main.lsc", &main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let want = main.replace(&plain, &waited);
    assert_eq!(read(&dir, "main.lsc"), want);
    let again = lsc(&dir, &["fix", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(read(&dir, "main.lsc"), want, "a second `lsc fix` changes nothing");
    let checked = lsc(&dir, &["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let ran = lsc(&dir, &["run", "main.lsc"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    assert_eq!(
        text(&ran.stdout),
        "narrow\n0\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n"
    );
}

/// A function whose body `lsc fix` sets aside for an error it does not
/// repair still waits: a call of it that waits keeps its wait, and a plain
/// one takes it (`Program::bodiless_waits`).
#[test]
fn a_function_set_aside_for_another_error_still_waits() {
    let main = "fn broken[clock](n: int in 0..10) -> int in 0..10:
  await clock.sleepMs(1)
  m: int in 0..5 = n
  m

fn main[log, clock]():
  v <= broken(1)
  _ <= log.out(v)
  w = broken(2)
  _ <= log.out(w)
";
    let dir = workspace("set-aside", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(err.contains("main.lsc:3:20: error: cannot prove that the value fits in `int in 0..5`"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main.replace("  w = broken(2)", "  w <= broken(2)"));
}

/// A built-in waits as its operation says, not by its body: `s.writer()`
/// takes no wait though lsc's own code for it waits inside, so a function
/// of the program's own that only calls it takes none either.
#[test]
fn a_wrapper_of_a_built_in_that_takes_no_wait_takes_none() {
    let main = "fn outWriter[stdio]() -> Writer:
  stdio.output.writer()

fn main[stdio]() -> null | IoError:
  w = outWriter()
  await w.writeLine(\"hi\")!
  r <= w.flush()
  r!
  null
";
    let dir = workspace("writer", &[("main.lsc", main)]);
    runs_on_both(&dir, &["main.lsc"], "hi\n");
    let fixed = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
}

/// A body set aside for an error before its method call is not typed, so
/// the check cannot tell whether that call waits. A wait on a call of it
/// stays, and a plain call of it is not reported (`Program::set_aside`).
#[test]
fn a_wait_on_a_function_set_aside_before_its_method_call_stays() {
    let main = "struct Disk:
  n: int in 0..10

  fn load[clock](self) -> int in 0..10:
    await clock.sleepMs(1)
    self.n

fn broken[clock](d: Disk) -> int in 0..10:
  x = nowhere(1)
  d.load()

fn main[log, clock]():
  d = Disk(n: 1)
  v <= broken(d)
  _ <= log.out(v)
  w = broken(d)
  _ <= log.out(w)
";
    let dir = workspace("set-aside-method", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(err.contains("nowhere"), "{err}");
    assert!(!err.contains("broken"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
}

/// A changing method's call inside a line takes its wait around the
/// `now`, `(now counter.take()).await`, and one that is a block's last
/// line, a function's or an `if` branch's, takes `await now counter.take()`.
#[test]
fn lsc_fix_waits_a_changing_method_inside_a_line_around_its_now() {
    let main = "struct Counter:
  n: int in 0..10

  fn take[clock](mut self) -> int in 0..10:
    await clock.sleepMs(1)
    now self.n = 2
    self.n

fn last[clock](mut counter: Counter) -> int in 0..10:
  if counter.n > 5: return 0
  now counter.take()

fn pick[clock](mut counter: Counter, flag: bool) -> int in 0..10:
  v = if flag:
    now counter.take()
  else:
    3
  v

fn main[log, clock]():
  mut counter = Counter(n: 1)
  _ <= log.out(now counter.take())
  taken = (
    now counter.take()
  )
  _ <= log.out(taken)
  _ <= log.out(last(mut counter).await)
  _ <= log.out(pick(mut counter, true).await)
";
    let dir = workspace("now-in-line", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("_ <= log.out(now counter.take())", "_ <= log.out((now counter.take()).await)")
            .replace("(\n    now counter.take()\n", "(\n    (now counter.take()).await\n")
            .replace("  now counter.take()\n\nfn pick", "  await now counter.take()\n\nfn pick")
            .replace("flag:\n    now counter.take()\n", "flag:\n    await now counter.take()\n")
    );
    runs_on_both(&dir, &["main.lsc"], "2\n2\n2\n2\n");
}

/// A needless `.await` inside a line, in a waited call's arguments too, is
/// reported and dropped; beside a comparing `<=`, only the `.await` goes.
#[test]
fn a_needless_wait_inside_a_line_is_dropped() {
    let main = "fn pure() -> int in 0..10: 3

fn give[clock](n: int in 0..10) -> int in 0..10:
  await clock.sleepMs(1)
  n

fn main[log, clock]():
  x <= give(pure().await)
  _ <= log.out(x)
  ok = 1 <= pure().await
  _ <= log.out(ok)
";
    let dir = workspace("needless-in-line", &[("main.lsc", main)]);
    let checked = lsc(&dir, &["check", "main.lsc"]);
    let err = text(&checked.stderr);
    for (at, line) in [("8:13", "x <= give(pure())"), ("10:13", "ok = 1 <= pure()")] {
        assert!(
            err.contains(&format!("main.lsc:{at}: error: nothing to wait for: `pure` does not do I/O")),
            "{err}"
        );
        assert!(
            err.contains(&format!("`pure` waits on no path: call it without waiting, as in `{line}`")),
            "{err}"
        );
    }
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main.replace("pure().await", "pure()"));
    runs_on_both(&dir, &["main.lsc"], "3\ntrue\n");
}

/// A call in a `.then` continuation runs in the task, and the wait on the
/// task waits for it: a function of the program's own that waits takes no
/// wait there, through `.then!` and down a chain too, and `lsc fix` leaves
/// it (codex review 4: it once appended `.await` to the task for ever).
#[test]
fn a_then_continuation_takes_no_wait() {
    let main = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs/s9-then-continuation.lsc"),
    )
    .unwrap();
    let dir = workspace("then-continuation", &[("main.lsc", &main)]);
    let fixed = lsc(&dir, &["fix", "--check", "main.lsc"]);
    assert!(fixed.status.success(), "{}{}", text(&fixed.stdout), text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
    runs_on_both(&dir, &["--dev", "main.lsc"], "2\n3\nbad\n3\n");
}

/// A call in a `.then` continuation that must wait by its capabilities, as
/// one of a function that holds `fs`, has no wait to write there, and is an
/// error as before rule S9: `lsc fix` leaves it, and stops (codex review 5).
/// `take` uses its `fs`, or `lsc fix` would remove it as unused.
#[test]
fn lsc_fix_leaves_a_continuation_that_must_wait() {
    let main = "fn one() -> int: 1
fn take[fs](x: int, h: Task<int>) -> int:
  got <= h
  found <= fs.exists(\"/\")
  if found is IoError: return x
  got
fn main[task, fs]():
  h = task one()
  result = (task one()).then.take(h)
  <= result
";
    let dir = workspace("then-must-wait", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success());
    assert!(text(&fixed.stderr).contains("`take` waits for I/O"), "{}", text(&fixed.stderr));
    // So its help does not say `lsc fix` adds the wait (typer_infer.lsc,
    // `fix_writes` from `closure_task_captures`).
    let checked = lsc(&dir, &["check", "main.lsc"]);
    assert!(!text(&checked.stderr).contains("adds the wait"), "{}", text(&checked.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
}

/// A closure inside a `.then` continuation (here `x => take(x)` in
/// `.then.first(...)`'s arguments, which run in its `$then` closure) is
/// skipped as the continuation is (fix_waits.lsc, `continued`), so a call there that must wait is left
/// too, and its help does not say `lsc fix` adds the wait: the typer reads
/// any `$then` closure around the call, not only the innermost
/// (typer_infer.lsc, `closure_task_captures.contains(true)`).
#[test]
fn lsc_fix_leaves_a_closure_inside_a_continuation_that_must_wait() {
    let main = "fn one() -> int: 1
fn first(a: int, xs: List<int>) -> int: xs.get(0) ?: a
fn take[fs](x: int) -> int:
  found <= fs.exists(\"/\")
  if found is IoError: return x
  x
fn main[task, fs]():
  result = (task one()).then.first([1].map(x => take(x)))
  <= result
";
    let dir = workspace("then-inner-must-wait", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success());
    assert!(text(&fixed.stderr).contains("`take` waits for I/O"), "{}", text(&fixed.stderr));
    let checked = lsc(&dir, &["check", "main.lsc"]);
    assert!(text(&checked.stderr).contains("`take` waits for I/O"), "{}", text(&checked.stderr));
    assert!(!text(&checked.stderr).contains("adds the wait"), "{}", text(&checked.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
}

/// An `it` block's function is called only by the `main` a test build
/// writes, which waits on it by the block's capabilities, as before S9: a
/// block that holds only `clock` and waits checks, and runs natively and
/// on node, where a failure after its wait is still reported (review 21,
/// review 37).
#[test]
fn a_test_block_that_waits_only_in_its_body_checks_and_runs() {
    let test = "it \"sleeps\" [clock]:
  await clock.sleepMs(1)

it \"fails after a wait\" [clock]:
  await clock.sleepMs(1)
  holds(false, \"late\")!

it \"waits on a task\" [task]:
  t = task one()
  v <= t
  holds(v == 1, \"one\")!

fn one() -> int: 1

fn holds(ok: bool, message: str) -> null | Failed:
  if ok: return null
  Failed(message: message)

error struct Failed:
  message: str
";
    let dir = workspace("test-block", &[("waits.test.lsc", test)]);
    let checked = lsc(&dir, &["check", "--dev", "waits.test.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    let mut runs = vec![vec!["test", "waits.test.lsc"]];
    if node_available() {
        runs.push(vec!["test", "--target", "node", "waits.test.lsc"]);
    }
    for args in runs {
        let tested = lsc(&dir, &args);
        let stdout = text(&tested.stdout);
        assert_eq!(tested.status.code(), Some(1), "{args:?}\n{stdout}{}", text(&tested.stderr));
        assert!(
            stdout.contains("FAIL waits.test.lsc:") && stdout.contains("fails after a wait"),
            "{args:?}\n{stdout}"
        );
        assert!(
            stdout.trim_end().lines().last().unwrap_or("").starts_with("2 passed, 1 failed ("),
            "{args:?}\n{stdout}"
        );
    }
}

/// What `lsc fix` writes is what `lsc fmt` keeps: on a formatted
/// program, `lsc fmt --check` passes on the fixed text too. lsc fmt writes
/// a statement's `f().await` as `await f()`, a block's last statement's
/// too, also inside a one-line `if`, so the fix writes `await` first
/// there, `await now counter.take()` for a changing call. A call inside a
/// line keeps `.await`.
#[test]
fn lsc_fix_writes_the_waits_lsc_fmt_keeps() {
    let main = "struct Counter:
  n: int in 0..10

  fn take[clock](mut self) -> int in 0..10:
    await clock.sleepMs(1)
    self.n

fn slow[clock](n: int in 0..10) -> int in 0..10:
  await clock.sleepMs(1)
  n

fn maybe[clock](n: int in 0..10) -> int in 0..10 | IoError:
  await clock.sleepMs(1)
  n

fn found[clock](n: int in 0..10) -> int in 0..10 | null:
  await clock.sleepMs(1)
  n

fn tail[clock]() -> int in 0..10:
  slow(1)

fn bubbled[clock]() -> int in 0..10 | IoError:
  maybe(2)!

fn branches[clock](flag: bool) -> int in 0..10:
  if flag: slow(3) else: slow(4)

fn last[clock](mut counter: Counter) -> int in 0..10:
  now counter.take()

fn pick[clock](mut counter: Counter, flag: bool) -> int in 0..10:
  if flag: now counter.take() else: 0

fn back[clock]() -> int in 0..10:
  return slow(5)

fn main[log, clock]() -> null | IoError:
  a = tail()
  b = bubbled()!
  c = branches(true)
  mut counter = Counter(n: 6)
  d = last(mut counter)
  e = back()
  if f := found(7): _ <= log.out(f)
  p = pick(mut counter, true)
  _ <= log.out(a + b + c + d + e + p + slow(8))
";
    let dir = workspace("fmt-keeps", &[("main.lsc", main)]);
    let before = lsc(&dir, &["fmt", "--check", "main.lsc"]);
    assert!(
        before.status.success(),
        "the program is formatted:\n{}{}",
        text(&before.stdout),
        text(&before.stderr)
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let after = read(&dir, "main.lsc");
    assert_eq!(
        after,
        main.replace("  slow(1)\n", "  await slow(1)\n")
            .replace("  maybe(2)!\n", "  await maybe(2)!\n")
            .replace("if flag: slow(3) else: slow(4)", "if flag: await slow(3) else: await slow(4)")
            .replace("  now counter.take()\n", "  await now counter.take()\n")
            .replace("if flag: now counter.take() else: 0", "if flag: await now counter.take() else: 0")
            .replace("  return slow(5)", "  return await slow(5)")
            .replace("  a = tail()", "  a <= tail()")
            .replace("  b = bubbled()!", "  b <= bubbled()!")
            .replace("  c = branches(true)", "  c <= branches(true)")
            .replace("  d = last(mut counter)", "  d <= last(mut counter)")
            .replace("  e = back()", "  e <= back()")
            .replace("if f := found(7):", "if f <:= found(7):")
            .replace("  p = pick(mut counter, true)", "  p <= pick(mut counter, true)")
            .replace("+ slow(8))", "+ slow(8).await)")
    );
    let kept = lsc(&dir, &["fmt", "--check", "main.lsc"]);
    assert!(
        kept.status.success(),
        "lsc fmt would change what lsc fix wrote:\n{after}\n{}{}",
        text(&kept.stdout),
        text(&kept.stderr)
    );
    runs_on_both(&dir, &["main.lsc"], "7\n31\n");
}

/// Inside brackets, `await` cannot start a call: `(await f()!)` does not
/// parse. A call that its brackets hold with more, a `!` or a `now`, takes
/// its wait after it, as a call inside a line does. A call alone in its
/// brackets spans them, so `await` goes before them.
#[test]
fn a_bracketed_call_takes_a_wait_that_parses() {
    let main = "struct Counter:
  n: int in 0..10

  fn take[clock](mut self) -> int in 0..10:
    await clock.sleepMs(1)
    self.n

fn slow[clock](n: int in 0..10) -> int in 0..10:
  await clock.sleepMs(1)
  n

fn maybe[clock](n: int in 0..10) -> int in 0..10 | IoError:
  await clock.sleepMs(1)
  n

fn note[clock](n: int in 0..10):
  await clock.sleepMs(n)

fn bracketed[clock]() -> int in 0..10 | IoError:
  (maybe(2)!)

fn marked[clock](mut counter: Counter) -> int in 0..10:
  (now counter.take())

fn noted[clock]() -> int in 0..10:
  (note(1))
  4

fn back[clock]() -> int in 0..10:
  return (slow(5))

fn main[log, clock]() -> null | IoError:
  mut counter = Counter(n: 6)
  a = bracketed()!
  b = marked(mut counter)
  c = noted()
  d = back()
  _ <= log.out(a + b + c + d)
";
    let dir = workspace("bracketed", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("  (maybe(2)!)\n", "  (maybe(2).await!)\n")
            .replace("  (now counter.take())\n", "  ((now counter.take()).await)\n")
            .replace("  (note(1))\n", "  await (note(1))\n")
            .replace("  return (slow(5))", "  return await (slow(5))")
            .replace("  a = bracketed()!", "  a <= bracketed()!")
            .replace("  b = marked(mut counter)", "  b <= marked(mut counter)")
            .replace("  c = noted()", "  c <= noted()")
            .replace("  d = back()", "  d <= back()")
    );
    runs_on_both(&dir, &["main.lsc"], "17\n");
}
