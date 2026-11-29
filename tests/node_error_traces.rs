//! L3.3: error traces on `--target node` (docs/reference.md, "Error
//! traces"; src/jsgen/traces.rs) give native's bytes. Each program runs
//! natively, then on node, plain and under tests/golden_node.rs's poisoned
//! prelude; standard output, standard error and the exit status must match
//! native's byte for byte, and native's must be the expected text.
//! tests/error_traces.rs checks the native rules themselves.
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(directory)
        .args(arguments)
        .env("LSC_RUN_CACHE", "off")
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn node_available() -> bool {
    let found =
        Command::new("node").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// `tests/golden_node.rs`'s poisoned prelude, read from that file so that
/// every node test poisons exactly the same built-ins.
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

/// Runs `source` as `file` (dev) in a directory of its own, natively and on
/// node, and checks that every run gives `stdout`, `stderr` and `status`.
fn same(file: &str, source: &str, stdout: &str, stderr: &str, status: i32) {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node_error_traces").join(format!(
        "{}-{}",
        file.replace(['.', '\t', '/'], "-"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::create_dir_all(directory.join(file).parent().unwrap()).unwrap();
    std::fs::write(directory.join(file), source).unwrap();
    let native = invoke(&directory, &["run", "--dev", file]);
    assert_eq!(text(&native.stdout), stdout, "{file}: native standard output");
    assert_eq!(text(&native.stderr), stderr, "{file}: native standard error");
    assert_eq!(native.status.code(), Some(status), "{file}: native status");
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let script = directory.join("program.mjs");
    let build = invoke(
        &directory,
        &["build", "--dev", "--target", "node", "--main", file, "-o", script.to_str().unwrap()],
    );
    assert!(build.status.success(), "{file}: {}", text(&build.stderr));
    for script in [script.clone(), poisoned(&script)] {
        let node = Command::new("node").arg(&script).current_dir(&directory).output().unwrap();
        let shown = script.display();
        assert_eq!(text(&node.stdout), stdout, "{shown}: standard output");
        assert_eq!(text(&node.stderr), stderr, "{shown}: standard error");
        assert_eq!(node.status.code(), Some(status), "{shown}: status");
    }
}

/// The reference's example: the trace starts at the literal and gains
/// each `!` on the way out of `main`, whose report ends with it.
#[test]
fn main_reports_the_trace_after_the_fields() {
    same(
        "b.lsc",
        "error struct Bad:
  message: str
  code: int

fn inner(n: int in 0..10) -> int in 0..10 | Bad:
  if n > 2: return Bad(message: \"too big\", code: n)
  n

fn outer(n: int in 0..10) -> int in 0..20 | Bad:
  x = inner(n)!
  x + 1

fn main() -> null | Bad:
  v = outer(5)!
  null
",
        "",
        "Bad: too big\n  code: 5\n  at inner (b.lsc:6)\n  at outer (b.lsc:10)\n  at main (b.lsc:14)\n",
        1,
    );
}

/// An I/O error the runtime made is an `IoError` member held as the
/// family. It starts its trace at the call, and each `!` adds its own line, on node as natively.
#[test]
fn a_runtime_error_starts_at_its_call() {
    same(
        "io.lsc",
        "fn load[fs](p: str) -> str | IoError:
  text <= fs.readTextStrict(p)
  t = text!
  t

fn config[fs](p: str) -> int | IoError:
  s <= load(p)
  x = s!
  x.length()

fn main[fs, log]() -> null | IoError:
  n <= config(\"/nonexistent/dir/file.txt\")
  m = n!
  print(m)
  null
",
        "",
        "NotFoundError: file I/O failed\n  path: /nonexistent/dir/file.txt\n  at load (io.lsc:2)\n  at load (io.lsc:3)\n  \
         at config (io.lsc:8)\n  at main (io.lsc:13)\n",
        1,
    );
}

/// `e.trace()` on an `IoError`, the family, gives its member's places, as
/// on the member itself, `==` ignores them, and a copy that gains a place
/// leaves the value it came from as it was, on node as natively.
/// `main`'s report has the read's place and each `!`'s.
#[test]
fn a_family_value_gives_its_members_trace() {
    same(
        "famio.lsc",
        "fn load[fs](path: str) -> str | IoError:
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
  if a is IoError: print(a.trace())
  if b is NotFoundError: print(b.trace())
  if c is IoError: print(c.trace())
  print(a == b)
  v = a!
  null
",
        "[\"load (famio.lsc:2)\", \"load (famio.lsc:3)\"]\n[\"main (famio.lsc:12)\"]\n\
         [\"main (famio.lsc:12)\", \"again (famio.lsc:7)\"]\ntrue\n",
        "NotFoundError: file I/O failed\n  path: /nonexistent/lsc-traces\n  at load (famio.lsc:2)\n  \
         at load (famio.lsc:3)\n  at main (famio.lsc:18)\n",
        1,
    );
}

/// `e.trace()` on a union of errors and on one error; a copy shares the
/// trace, and `==`, `print` and `debugText` never see it. A success adds
/// nothing.
#[test]
fn trace_gives_the_places_of_a_union_and_values_ignore_them() {
    same(
        "union.lsc",
        "error struct Bad:
  message: str
  code: int

error struct Worse:
  message: str

fn pick(n: int in 0..10) -> int | Bad | Worse:
  if n == 1: return Bad(message: \"bad\", code: 1)
  if n == 2:
    return Worse(message: \"worse\")
  n

fn lift(n: int in 0..10) -> int | Bad | Worse:
  v = pick(n)!
  v

fn main[log]():
  r = lift(1)
  if r is Bad or r is Worse:
    e = r
    for line in e.trace():
      print(line)
    print(e.trace().length())
  w = lift(2)
  if w is Worse:
    print(w.trace())
    copy = w
    print(copy == w)
    print(w)
  p = int.parse(\"x1\")
  if p is ParseError:
    print(p.trace())
  q = int.parse(\"12\")
  print(q)
  print(debugText(Bad(message: \"m\", code: 2)))
",
        "pick (union.lsc:9)\nlift (union.lsc:15)\n2\n[\"pick (union.lsc:11)\", \"lift (union.lsc:15)\"]\ntrue\n\
         Worse(message: \"worse\")\n[\"main (union.lsc:31)\"]\n12\nBad(message: \"m\", code: 2)\n",
        "",
        0,
    );
}

/// 41 places through 41 functions: the trace keeps the first 16 and the
/// last 16, `e.trace()` puts `... 9 more` 17th, and `main`'s `!` makes it
/// `... 10 more` in the report.
#[test]
fn a_long_trace_keeps_its_first_and_last_sixteen() {
    let mut source = String::from("error struct Deep:\n  message: str\n\nfn f40() -> int | Deep:\n");
    source.push_str("  return Deep(message: \"bottom\")\n\n");
    for k in (0..40).rev() {
        source.push_str(&format!("fn f{k}() -> int | Deep:\n  v = f{}()!\n  v\n\n", k + 1));
    }
    source.push_str(
        "fn main[log]() -> null | Deep:\n  e = f0()\n  if e is Deep:\n    for l in e.trace():\n      print(l)\n  \
         x = f0()!\n  null\n",
    );
    // f40's literal is on line 5, f39's `!` on line 8, and each next
    // function's `!` four lines further; `main`'s second call is on 172.
    let place = |k: usize| {
        if k == 40 { "f40 (deep.lsc:5)".to_string() } else { format!("f{k} (deep.lsc:{})", 164 - 4 * k) }
    };
    let mut stdout = String::new();
    for k in (25..=40).rev() {
        stdout.push_str(&format!("{}\n", place(k)));
    }
    stdout.push_str("... 9 more\n");
    for k in (0..=15).rev() {
        stdout.push_str(&format!("{}\n", place(k)));
    }
    let mut stderr = String::from("Deep: bottom\n");
    for k in (25..=40).rev() {
        stderr.push_str(&format!("  at {}\n", place(k)));
    }
    stderr.push_str("  ... 10 more\n");
    for k in (0..=14).rev() {
        stderr.push_str(&format!("  at {}\n", place(k)));
    }
    stderr.push_str("  at main (deep.lsc:172)\n");
    same("deep.lsc", &source, &stdout, &stderr, 1);
}

/// A task's result: `task` on a built-in call adds the call's place in the
/// task, a wait for a handle adds its own, and a channel's `receive` adds
/// its call's; a union that holds another struct leaves that one as it is.
#[test]
fn an_error_through_a_task_or_a_channel_takes_the_wait() {
    same(
        "task.lsc",
        "error struct Failed:
  message: str
  step: int

struct Point:
  x: int

fn work(n: int in 0..10) -> int | Failed:
  if n > 3: return Failed(message: \"work failed\", step: n)
  n

fn main[log, task, fs]() -> null | Failed | IoError:
  h = task fs.readTextStrict(\"/nonexistent/a.txt\")
  r <= h
  if r is NotFoundError:
    print(r.trace())
  w = task work(7)
  got <= w
  if got is Failed:
    print(got.trace())
  ch = Channel<Point | Failed>(capacity: 2)
  sent <= ch.send(Point(x: 1))
  more <= ch.send(Failed(message: \"sent\", step: 1))
  p <= ch.receive()
  print(p)
  rc <= ch.receive()
  if rc is Failed:
    print(rc.trace())
  xs = [Failed(message: \"kept\", step: 3)]
  f = xs.first()
  if f is Failed:
    print(f.trace())
  h2 = task work(9)
  x <= h2
  y = x!
  null
",
        "[\"main (task.lsc:13)\", \"main (task.lsc:14)\"]\n[\"work (task.lsc:9)\", \"main (task.lsc:18)\"]\n\
         Point(x: 1)\n[\"main (task.lsc:23)\", \"main (task.lsc:26)\"]\n[\"main (task.lsc:29)\"]\n",
        "Failed: work failed\n  step: 9\n  at work (task.lsc:9)\n  at main (task.lsc:34)\n  at main (task.lsc:35)\n",
        1,
    );
}

/// A `select` arm adds its place, as a wait does (S2-18): to a task's
/// error, to an error a receive takes, and to the `ChannelClosed` that a
/// send on a closed channel takes.
#[test]
fn a_select_arm_adds_its_place() {
    same(
        "sel.lsc",
        "error struct Bad:
  code: int

fn worker(n: int in 0..10) -> int | Bad:
  if n > 2: return Bad(code: n)
  n

fn main[task]():
  h = task worker(5)
  select:
    r <= h:
      if r is Bad: print(r.trace())
  ch = Channel<int | Bad>(capacity: 1)
  sent <= ch.send(Bad(code: 1))
  select:
    v <= ch.receive():
      if v is Bad: print(v.trace())
  now ch.close()
  select:
    s <= ch.send(2):
      if s is ChannelClosed: print(s.trace())
",
        "[\"worker (sel.lsc:5)\", \"main (sel.lsc:11)\"]\n[\"main (sel.lsc:14)\", \"main (sel.lsc:16)\"]\n\
         [\"main (sel.lsc:20)\"]\n",
        "",
        0,
    );
}

/// An error family holds its member, whose trace is the member's own, on node as natively: a `!`
/// adds its place to an error struct and to a family's member (`$traceIfIn` tests the kinds a value
/// of the union may be), and `main` writes the member's trace after its fields.
#[test]
fn a_family_holds_its_members_trace() {
    same(
        "fam.lsc",
        "error interface Failure:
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

fn main() -> null | Failure:
  m = mixed(1)
  if m is Bad: print(m.trace())
  f = mixed(0)
  print(f is Failure)
  open(0)!
  null
",
        "[\"both (fam.lsc:16)\", \"mixed (fam.lsc:21)\"]\ntrue\n",
        "Missing: not found\n  path: /x\n  at open (fam.lsc:12)\n  at main (fam.lsc:29)\n",
        1,
    );
}

/// A `!` that returns an error struct as a family adds its place before
/// the family boxes it, and each later `!` adds its own to the member the
/// family holds, on node as natively. A task's result holds the
/// member's kind itself and takes its wait's place.
#[test]
fn a_struct_takes_its_place_before_a_family_holds_it() {
    same(
        "rel.lsc",
        "error interface Failure:
  message: str

error struct Missing impl Failure:
  message: str
  path: str

error struct Bad:
  code: int

fn find(n: int) -> int | Missing:
  if n == 0: return Missing(message: \"not found\", path: \"/x\")
  n

fn relay(n: int) -> int | Failure:
  v = find(n)!
  v

fn either(n: int) -> int | Bad | Failure:
  if n == 1: return Bad(code: 1)
  v = relay(n)!
  v

fn main[task]() -> null | Bad | Failure:
  h = task find(0)
  w <= h
  if w is Missing: print(w.trace())
  v = either(0)!
  null
",
        "[\"find (rel.lsc:12)\", \"main (rel.lsc:26)\"]\n",
        "Missing: not found\n  path: /x\n  at find (rel.lsc:12)\n  at relay (rel.lsc:16)\n  at either (rel.lsc:21)\n  \
         at main (rel.lsc:28)\n",
        1,
    );
}

/// A grouped wait's `!`, `within` and `task within`, `.then!`, a
/// generator's `!`, a service's method, run or started as a task, and
/// `task f(x)!` in a `tasks.all:` block, whose `!` adds no place natively.
/// `slow` sleeps 20 s against `within`'s 1 ms, and `within` cancels it at
/// the deadline. With a 50 ms sleep, main's run at c07ea34f, on a loaded
/// host, found both past when it looked and took the result (native
/// `taskWithin` checks for the child's result before the deadline), and
/// printed no `within:` line. 20 s does not make that order impossible:
/// it widens the margin from 49 ms to about 20 s of scheduling delay.
#[test]
fn waits_continuations_generators_and_services_add_their_places() {
    same(
        "waits.lsc",
        "error struct Fail:
  message: str

fn work(n: int in 0..10) -> int in 0..10 | Fail:
  if n > 3: return Fail(message: \"fail\")
  n

fn slow[clock](n: int in 0..10) -> int | Fail:
  await clock.sleepMs(20000)
  n

fn show(label: str, xs: List<str>):
  print(label + \": \" + xs.join(\" | \"))

fn grouped[task]() -> int in 0..20 | Fail:
  [a, b] <= [work(1)!, work(9)!]
  a + b

fn timeout[clock, task]() -> int | Fail | TimedOutError:
  r <= within(ms: 1, slow(2))
  r

fn tasked[clock, task]() -> int | Fail | TimedOutError:
  h = task within(ms: 1, slow(2))
  r <= h
  r

fn awaited[task]() -> int | Fail:
  tasks.all:
    task work(8)!
  1

fn result(good: bool, value: str) -> str | Fail:
  if good: value else: Fail(message: value)

fn append(value: str, suffix: str) -> str:
  value + suffix

fn values(good: bool) -> Seq<int | Fail>:
  yield 1
  value = work(if good: 2 else: 5)!
  yield value

service Store:
  let count = 0
  fn take(n: int in 0..10) -> int | Fail:
    if n > 2: return Fail(message: \"store\")
    n

fn main[task, clock]():
  g <= grouped()
  if g is Fail: show(\"grouped\", g.trace())
  t <= timeout()
  if t is TimedOutError: show(\"within\", t.trace())
  u <= tasked()
  if u is TimedOutError: show(\"task within\", u.trace())
  a <= awaited()
  if a is Fail: show(\"await\", a.trace())
  tasks.all:
    bad = task result(false, \"payload\")
    bubbled = bad.then!.append(\"!\")
    r <= bubbled
    if r is Fail: show(\"then!\", r.trace())
  for value in values(false):
    if value is Fail: show(\"seq\", value.trace())
  s = Store()
  got <= s.take(5)
  if got is Fail: show(\"service\", got.trace())
  h = task s.take(7)
  g2 <= h
  if g2 is Fail: show(\"service task\", g2.trace())
",
        "grouped: work (waits.lsc:5) | grouped (waits.lsc:16)\nwithin: timeout (waits.lsc:20)\n\
         task within: tasked (waits.lsc:24) | tasked (waits.lsc:25)\nawait: work (waits.lsc:5)\n\
         then!: result (waits.lsc:34) | main (waits.lsc:61) | main (waits.lsc:62)\n\
         seq: work (waits.lsc:5) | values (waits.lsc:41)\nservice: Store.take (waits.lsc:47) | main (waits.lsc:67)\n\
         service task: Store.take (waits.lsc:47) | main (waits.lsc:69) | main (waits.lsc:70)\n",
        "",
        0,
    );
}

/// How a place names its function: a struct's method, a generic, the
/// function a closure is written in; the built-in errors' literals start a
/// trace; a field write keeps it.
#[test]
fn places_name_methods_generics_and_closures() {
    same(
        "more.lsc",
        "error struct Oops:
  message: str
  n: int

struct Config:
  name: str
  fn load(self, n: int in 0..10) -> int | Oops:
    if n > 1: return Oops(message: \"config\", n: n)
    n

fn first<T>(xs: List<T>, n: int in 0..10) -> T | Oops:
  if n > 0: return Oops(message: \"generic\", n: n)
  x = xs.get(0)
  if x is null: return Oops(message: \"empty\", n: 0)
  x

fn viaClosure(n: int in 0..10) -> int | Oops:
  f = (k) => Oops(message: \"closure\", n: 3)
  e = f(n)
  return e

fn timed() -> int | TimedOutError:
  return TimedOutError()

fn literal() -> str | IoError:
  return OtherIoError(message: \"lit\")

fn show(label: str, xs: List<str>):
  print(label + \": \" + xs.join(\" | \"))

fn main[log]():
  a = Config(name: \"c\").load(5)
  if a is Oops: show(\"method\", a.trace())
  b = first([1, 2], 3)
  if b is Oops: show(\"generic\", b.trace())
  d = viaClosure(1)
  if d is Oops: show(\"closure\", d.trace())
  t = timed()
  if t is TimedOutError: show(\"TimedOutError()\", t.trace())
  l = literal()
  if l is OtherIoError: show(\"OtherIoError lit\", l.trace())
  let mut e = Oops(message: \"direct\", n: 1)
  now e.n = 2
  show(\"field write\", e.trace())
  print(e)
",
        "method: Config.load (more.lsc:8)\ngeneric: first (more.lsc:12)\nclosure: viaClosure (more.lsc:18)\n\
         TimedOutError(): timed (more.lsc:23)\nOtherIoError lit: literal (more.lsc:26)\n\
         field write: main (more.lsc:42)\nOops(message: \"direct\", n: 2)\n",
        "",
        0,
    );
}

/// A bare built-in error name (S1-01: `TimedOutError` for `TimedOutError()`) starts
/// its trace at the name, as its literal does.
#[test]
fn a_bare_built_in_error_name_starts_its_trace() {
    same(
        "bare.lsc",
        "fn bare() -> int | TimedOutError:
  return TimedOutError

fn passes() -> int | TimedOutError:
  v = bare()!
  v

fn main[log]():
  u = passes()
  if u is TimedOutError: print(u.trace().join(\" | \"))
",
        "bare (bare.lsc:2) | passes (bare.lsc:5)\n",
        "",
        0,
    );
}

/// A control byte in a place is escaped as in the message.
#[test]
fn a_place_escapes_its_control_bytes() {
    same(
        "tab\tname.lsc",
        "error struct Bad:\n  message: str\n\nfn main() -> null | Bad:\n  return Bad(message: \"tab\\tline\\nnext\")\n",
        "",
        "Bad: tab\\tline\\nnext\n  at main (tab\\tname.lsc:5)\n",
        1,
    );
}

/// An error crossing the JavaScript boundary keeps its trace, coming in
/// (`$check_<Name>` rebuilds it) and going out (an error holding a list is
/// copied).
#[test]
fn an_error_keeps_its_trace_across_the_javascript_boundary() {
    if !node_available() {
        return;
    }
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_error_traces")
        .join(format!("boundary-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("lib.lsc"),
        "pub error struct Bad:
  code: int

pub error struct Many:
  codes: List<int>

pub fn make() -> Bad: Bad(code: 1)

pub fn places(e: Bad) -> int: e.trace().length()

pub fn many() -> Many: Many(codes: [1, 2])

pub fn manyPlaces(e: Many) -> int: e.trace().length()
",
    )
    .unwrap();
    let out = directory.join("lib.mjs");
    let build = invoke(&directory, &["build", "--target", "node", "lib.lsc", "-o", out.to_str().unwrap()]);
    assert!(build.status.success(), "{}", text(&build.stderr));
    let script = format!(
        "import {{ make, places, many, manyPlaces }} from {:?}; \
         console.log(String(places(make())), String(manyPlaces(many())));",
        out.to_str().unwrap()
    );
    let run = Command::new("node").args(["--input-type=module", "-e", &script]).output().unwrap();
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "1 1\n");
}

/// A program run by a path through a folder names its file from the
/// program's own folder, natively and on node alike: `sub/c.lsc` gives `c.lsc:N` on both.
#[test]
fn a_trace_names_the_file_from_the_programs_folder_on_both_targets() {
    same(
        "sub/c.lsc",
        "error struct Bad:
  code: int

fn main() -> null | Bad:
  return Bad(code: 3)
",
        "",
        "Bad\n  code: 3\n  at main (c.lsc:5)\n",
        1,
    );
}

/// Several sources in two folders are one program whose folder is the
/// loader's root, natively and on node alike: the file in `b/` is `b/helper.lsc`, not a name
/// from the first source's folder.
#[test]
fn several_sources_name_their_files_from_the_loaders_root_on_both_targets() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("node_error_traces")
        .join(format!("several-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("a")).unwrap();
    std::fs::create_dir_all(directory.join("b")).unwrap();
    std::fs::write(directory.join("a/main.lsc"), "fn main() -> null | Bad:\n  helper()!\n  null\n").unwrap();
    std::fs::write(
        directory.join("b/helper.lsc"),
        "error struct Bad:\n  code: int\n\nfn helper() -> null | Bad:\n  return Bad(code: 3)\n",
    )
    .unwrap();
    let sources = ["a/main.lsc", "b/helper.lsc"];
    let native = invoke(&directory, &["run", "--dev", sources[0], sources[1]]);
    let said = text(&native.stderr);
    assert!(said.contains("at helper (b/helper.lsc:5)"), "native: {said}");
    assert!(said.contains("at main (a/main.lsc:2)"), "native: {said}");
    if !node_available() {
        eprintln!("skipping the node runs: `node` is not on PATH");
        return;
    }
    let script = directory.join("program.mjs");
    let build = invoke(
        &directory,
        &[
            "build",
            "--dev",
            "--target",
            "node",
            "--main",
            sources[0],
            sources[1],
            "-o",
            script.to_str().unwrap(),
        ],
    );
    assert!(build.status.success(), "{}", text(&build.stderr));
    let node = Command::new("node").arg(&script).current_dir(&directory).output().unwrap();
    assert_eq!(text(&node.stderr), said, "node against native");
    assert_eq!(node.status.code(), native.status.code());
}
