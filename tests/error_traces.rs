//! L3.3: error traces, natively (docs/reference.md, "Error traces";
//! docs/m12-exit-status.md). Each program is `main.lsc` in a folder of its
//! own, built there with `lsc build --dev`, so each place in it is
//! `main.lsc:N`. Until the Rust lsc was deleted, its library
//! compiled them from strings, whose places were `line N`.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::PathBuf;
use std::process::{Command, Output};

/// An empty folder named `name` for one program. The root is not
/// `error_traces`: until the Rust lsc was deleted that folder held each program's
/// executable as a file at `error_traces/<name>`, and a CI host keeps its
/// target folder between runs, so a folder made at the same path failed
/// with "File exists" (and a run of the old test would have failed on our
/// folders).
fn program_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("error-traces-programs").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `source`, built as `main.lsc` in a folder named `name` with `lsc build
/// --dev` and `flags`, run with no environment.
fn run_with(name: &str, source: &str, flags: &[&str]) -> Output {
    let dir = program_dir(name);
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    let built = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["build", "--dev"])
        .args(flags)
        .args(["main.lsc", "-o", "main"])
        .output()
        .unwrap();
    assert!(built.status.success(), "{name}: {}\n{source}", text(&built.stderr));
    Command::new(dir.join("main")).env_clear().output().unwrap()
}

fn run(name: &str, source: &str) -> Output {
    run_with(name, source, &[])
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

const BAD: &str = "error struct Bad:
  message: str
  code: int

fn inner(n: int in 0..100) -> int in 0..100 | Bad:
  if n > 2: return Bad(message: \"too big\", code: n)
  n

fn outer(n: int in 0..100) -> int in 0..200 | Bad:
  x = inner(n)!
  x + 1
";

/// The trace starts at the literal and gains each `!` on the way out of
/// `main`, which prints it after the field lines.
#[test]
fn main_prints_the_trace_after_the_fields() {
    let source = format!("{BAD}\nfn main() -> null | Bad:\n  v = outer(5)!\n  null\n");
    let out = run("main", &source);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "Bad: too big\n  code: 5\n  at inner (main.lsc:6)\n  at outer (main.lsc:10)\n  at main (main.lsc:14)\n"
    );
}

/// `e.trace()` gives the places as a List; `==`, `contains` and `print`
/// ignore the trace, and a copy's trace is its own.
#[test]
fn trace_gives_the_places_and_equality_ignores_them() {
    let source = format!(
        "{BAD}
fn again(e: Bad) -> int | Bad:
  r: int | Bad = e
  v = r!
  v

fn main[log]():
  r = outer(5)
  if r is Bad:
    for place in r.trace(): _ <= log.out(place)
    _ <= log.out(debugText(r))
    _ <= log.out((r == Bad(message: \"too big\", code: 5)).text())
    _ <= log.out([Bad(message: \"too big\", code: 5)].contains(r).text())
    a = again(r)
    if a is Bad: _ <= log.out(a.trace().length().text())
    _ <= log.out(r.trace().length().text())
"
    );
    let out = run("list", &source);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "inner (main.lsc:6)\nouter (main.lsc:10)\nBad(message: \"too big\", code: 5)\ntrue\ntrue\n3\n2\n"
    );
}

/// Past 32 places a trace keeps the first 16 and the last 16 and counts
/// the rest. The same place twice in a row is kept once, so `ping` and
/// `pong`, on two lines, alternate.
#[test]
fn a_long_trace_keeps_its_ends_and_counts_the_rest() {
    let source = "error struct Deep {}

fn ping(n: int in 0..100) -> int | Deep:
  if n == 0: return Deep()
  v = pong(n - 1)!
  v

fn pong(n: int in 0..100) -> int | Deep:
  v = ping(n)!
  v

fn main[log]() -> null | Deep:
  r = ping(20)
  if r is Deep:
    places = r.trace()
    _ <= log.out(places.length().text())
    _ <= log.out(places.get(0) ?: \"none\")
    _ <= log.out(places.get(16) ?: \"none\")
  w = ping(20)!
  null
";
    let out = run("deep", source);
    assert_eq!(out.status.code(), Some(1));
    // ping(20) to ping(0): 1 literal + 20 `!` in ping + 20 in pong = 41
    // places, 16 + 16 kept and 9 dropped.
    assert_eq!(text(&out.stdout), "33\nping (main.lsc:4)\n... 9 more\n");
    let stderr = text(&out.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 1 + 32 + 1, "{stderr}");
    assert_eq!(lines[0], "Deep");
    assert_eq!(lines[1], "  at ping (main.lsc:4)");
    assert_eq!(lines[2], "  at pong (main.lsc:9)");
    assert_eq!(lines[3], "  at ping (main.lsc:5)");
    assert_eq!(lines[17], "  ... 10 more");
    assert_eq!(lines[33], "  at main (main.lsc:19)");
    // Direct recursion on one line gives one place.
    let direct = "error struct Deep {}

fn dive(n: int in 0..100) -> int | Deep:
  if n == 0: return Deep()
  v = dive(n - 1)!
  v

fn main() -> null | Deep:
  w = dive(40)!
  null
";
    let out = run("direct", direct);
    assert_eq!(
        text(&out.stderr),
        "Deep\n  at dive (main.lsc:4)\n  at dive (main.lsc:5)\n  at main (main.lsc:9)\n"
    );
}

/// A built-in call that fails starts the trace at the call; a wait for a
/// task adds the wait's place.
#[test]
fn builtin_errors_and_task_waits_add_their_places() {
    let source = "error struct Bad:
  code: int

fn parsed(text: str) -> int | ParseError:
  n = int.parse(text)!
  n

fn worker(n: int in 0..10) -> int | Bad:
  if n > 2: return Bad(code: n)
  n

fn main[task, log]() -> null | Bad:
  p = parsed(\"x1\")
  if p is ParseError: _ <= log.out(debugText(p.trace()))
  h = task worker(5)
  v <= h
  w = v!
  null
";
    let out = run("waits", source);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "[\"parsed (main.lsc:5)\"]\n");
    assert_eq!(
        text(&out.stderr),
        "Bad\n  code: 5\n  at worker (main.lsc:9)\n  at main (main.lsc:16)\n  at main (main.lsc:17)\n"
    );
}

/// A `select` arm adds its place, as a wait does (S2-18): to a task's
/// error, and to the `ChannelClosed` that a send on a closed channel takes.
#[test]
fn a_select_arm_adds_its_place() {
    let source = "error struct Bad:
  code: int

fn worker(n: int in 0..10) -> int | Bad:
  if n > 2: return Bad(code: n)
  n

fn main[task, log]():
  h = task worker(5)
  select:
    r <= h:
      if r is Bad: _ <= log.out(debugText(r.trace()))
  ch = Channel<int>(capacity: 1)
  now ch.close()
  select:
    s <= ch.send(1):
      if s is ChannelClosed: _ <= log.out(debugText(s.trace()))
";
    let out = run("select", source);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "[\"worker (main.lsc:5)\", \"main (main.lsc:11)\"]\n[\"main (main.lsc:16)\"]\n"
    );
}

/// An error family holds its member, whose trace is the member's
/// own: a `!` adds its place to an error struct and to a family's member,
/// and `main` writes the member's trace after its fields.
#[test]
fn a_family_holds_its_members_trace() {
    let source = "error interface Failure:
  message: str

error struct Missing impl Failure:
  message: str
  path: str

error struct Bad:
  code: int

fn open(n: int) -> null | Failure:
  if n == 0: return Missing(message: \"not found\", path: \"/x\")
  null

fn both(n: int) -> null | Bad | Failure:
  if n == 1: return Bad(code: 1)
  open(n)!
  null

fn mixed(n: int) -> null | Bad | Failure:
  both(n)!
  null

fn main[log]() -> null | Failure:
  m = mixed(1)
  if m is Bad: _ <= log.out(debugText(m.trace()))
  f = mixed(0)
  _ <= log.out(debugText(f is Failure))
  open(0)!
  null
";
    let out = run("family", source);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "[\"both (main.lsc:16)\", \"mixed (main.lsc:21)\"]\ntrue\n");
    assert_eq!(
        text(&out.stderr),
        "Missing: not found\n  path: /x\n  at open (main.lsc:12)\n  at main (main.lsc:29)\n"
    );
}

/// An I/O error is an `IoError` member held as the family. It
/// starts its trace at the read, and each `!` adds its place, in a helper
/// and in `main`, whose report ends with them. `e.trace()` gives
/// the places on the family as on its member, `==` ignores them, and a
/// copy that gains a place leaves the value it came from as it was.
#[test]
fn an_io_error_takes_the_reads_place_and_each_bang() {
    let source = "fn load[fs](path: str) -> str | IoError:
  text <= fs.readTextStrict(path)
  t = text!
  t

fn again(r: str | IoError) -> str | IoError:
  t = r!
  t

fn main[fs, log]() -> null | IoError:
  a <= load(\"/nonexistent/lsc-traces\")
  b <= fs.readTextStrict(\"/nonexistent/lsc-traces\")
  c = again(b)
  if a is IoError: _ <= log.out(debugText(a.trace()))
  if b is NotFoundError: _ <= log.out(debugText(b.trace()))
  if c is IoError: _ <= log.out(debugText(c.trace()))
  _ <= log.out(debugText(a == b))
  v = a!
  null
";
    let out = run("io", source);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "[\"load (main.lsc:2)\", \"load (main.lsc:3)\"]\n[\"main (main.lsc:12)\"]\n[\"main (main.lsc:12)\", \"again (main.lsc:7)\"]\ntrue\n"
    );
    assert_eq!(
        text(&out.stderr),
        "NotFoundError: file I/O failed\n  path: /nonexistent/lsc-traces\n  at load (main.lsc:2)\n  at load (main.lsc:3)\n  \
         at main (main.lsc:18)\n"
    );
}

/// The error's own method `trace` wins over the built-in (N4).
#[test]
fn the_errors_own_trace_method_wins() {
    let source = "error struct Bad:
  code: int

  fn trace(self) -> str: \"mine\"

fn main[log]():
  _ <= log.out(Bad(code: 1).trace())
";
    let out = run("own", source);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "mine\n");
}

/// Traces are freed with their errors: 250,000 errors, each passed up
/// twice, fit in an 8 MiB heap.
#[test]
fn traces_are_freed_with_their_errors() {
    let source = format!(
        "{BAD}
fn main[log]():
  let i = 0
  let failed = 0
  while i < 250000:
    r = outer(5)
    if r is Bad: now failed = failed + 1
    now i = i + 1
  _ <= log.out(failed.text())
"
    );
    let out = run_with("freed", &source, &["--memory", "8_mib"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "250000\n");
}

/// A family's value adds its places to a box of its own: 250,000 boxed
/// members, each passed up once by a `!` while the caller still holds it,
/// so the `!` copies the box, fit in an 8 MiB heap with their traces.
#[test]
#[ignore = "lsc2 gap, tracked in the issue tracker"]
fn family_traces_are_freed_with_their_errors() {
    let source = "error interface Failure:
  message: str

error struct Missing impl Failure:
  message: str

fn open(n: int) -> int | Failure:
  if n >= 0: return Missing(message: \"gone\")
  n

fn relay(r: int | Failure) -> int | Failure:
  v = r!
  v

fn main[log]():
  let i = 0
  let failed = 0
  while i < 250000:
    r = open(i)
    s = relay(r)
    if s is Failure and r is Failure: now failed = failed + 1
    now i = i + 1
  _ <= log.out(failed.text())
  a = open(0)
  b = relay(a)
  if a is Failure: _ <= log.out(debugText(a.trace()))
  if b is Failure: _ <= log.out(debugText(b.trace()))
";
    let out = run_with("family-freed", source, &["--memory", "8_mib"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "250000\n[\"open (main.lsc:8)\"]\n[\"open (main.lsc:8)\", \"relay (main.lsc:12)\"]\n"
    );
}

/// A task asked to stop while it waits for another task's `int | Failure`
/// stops after that wait, before the wait adds its place: the wait gives a
/// zero value, whose family has no table to find a member's trace through.
/// With the place added first, `within` and `h.cancel()` of such a task
/// crashed with SIGSEGV, for a family of the program's own and for
/// `IoError` (`within` of an `fs.listInfo`).
#[test]
fn a_stopped_wait_adds_no_place_to_its_family() {
    let source = "error interface Failure:
  message: str

error struct Missing impl Failure:
  message: str

fn slow[clock](n: int) -> int | Failure:
  await clock.sleepMs(5000)
  if n == 0: return Missing(message: \"gone\")
  n

fn slowIo[clock](n: int) -> int | IoError:
  await clock.sleepMs(5000)
  n

fn waits[clock, task](n: int) -> int:
  h = task slow(n)
  r <= h
  if r is Failure: return -1
  r

fn waitsIo[clock, task](n: int) -> int:
  h = task slowIo(n)
  r <= h
  if r is IoError: return -1
  r

fn main[clock, task, log]():
  a <= within(ms: 20, waits(1))
  if a is int: _ <= log.out(f'within: ${a}')
  else: _ <= log.out(\"within: TimedOut\")
  b <= within(ms: 20, waitsIo(1))
  if b is int: _ <= log.out(f'within: ${b}')
  else: _ <= log.out(\"within: TimedOut\")
  h = task waits(2)
  await clock.sleepMs(20)
  c <= h.cancel()
  if c is int: _ <= log.out(f'cancel: ${c}')
  else: _ <= log.out(\"cancel: Cancelled\")
  k = task waitsIo(2)
  await clock.sleepMs(20)
  d <= k.cancel()
  if d is int: _ <= log.out(f'cancel: ${d}')
  else: _ <= log.out(\"cancel: Cancelled\")
";
    let out = run("stopped-family", source);
    assert_eq!(out.status.code(), Some(0), "{:?}\n{}", out.status, text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "within: TimedOut\nwithin: TimedOut\ncancel: Cancelled\ncancel: Cancelled\n"
    );
}

/// A bare built-in error name, `TimedOutError` for `TimedOutError()`, starts its
/// trace where it is written.
#[test]
fn a_bare_builtin_error_starts_its_trace() {
    let source = "fn slow(n: int in 0..10) -> int | TimedOutError:
  if n > 2: return TimedOutError
  n

fn main() -> null | TimedOutError:
  v = slow(5)!
  null
";
    let out = run("bare", source);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "TimedOutError: timed out\n  path: null\n  at slow (main.lsc:2)\n  at main (main.lsc:6)\n"
    );
}

/// In a module with a function `trace` of its own that does not take an
/// error, `e.trace()` is still the built-in. Places name the module's
/// file.
#[test]
fn a_modules_other_trace_function_leaves_the_builtin() {
    let dir = program_dir("module");
    std::fs::create_dir_all(dir.join("a")).unwrap();
    std::fs::write(
        dir.join("main.lsc"),
        "import a\n\nfn main[log]() -> null | a.Bad:\n  _ <= log.out(a.places().text())\n  _ <= log.out(a.trace(3).text())\n  v = a.fail()!\n  null\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("a/a.lsc"),
        "pub error struct Bad {}\n\npub fn trace(n: int) -> int: n\n\npub fn fail() -> int | Bad: Bad()\n\npub fn places() -> int:\n  r = fail()\n  if r is Bad: return r.trace().length()\n  0\n",
    )
    .unwrap();
    let out = Command::new(lsc_test_compiler::path())
        .current_dir(&dir)
        .args(["run", "--dev", "main.lsc"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "1\n3\n");
    assert_eq!(text(&out.stderr), "a::Bad\n  at a::fail (a/a.lsc:5)\n  at main (main.lsc:6)\n");
}
