//! `lsc fix --fluent` (compiler/lsc/fix_fluent.lsc and fix_fluent_rules.lsc): the opt-in
//! rewrites of hand-written loops onto `flatMap`, `map`, `minBy` and
//! `maxBy`.
//!
//! 1. `fluent_rewrites_each_rule`: `--check` notes each loop it would
//!    rewrite, writes nothing and exits 3; the rewrite writes what the
//!    rules' templates say, the program prints what it printed before,
//!    and a second run finds nothing (`--check` exits 0).
//! 2. `fluent_keeps_let_mut_and_comments`: the rewritten binding keeps
//!    `let` or `mut` where the code after the loop changes it, and each
//!    comment of the lines it replaces goes above the new line.
//! 3. `fluent_leaves_each_case_with_its_condition`: each loop that item
//!    6.2's conditions leave (a float key over `[-0.0, 0.0]` and
//!    `[1.0, nan]`, a key that starts at a value, as `longest([""])`, a
//!    key that calls a function, a `>=` test with a tie, a body with
//!    `break` or `!`, a key binding read after the loop, a stored key
//!    other than the tested one, a line before the test that logs, a key
//!    that starts at a value that logs, a key that calls the program's own
//!    `length` or `add`), a `concat` under a test, and one with a comment
//!    inside what it adds, is noted with the condition it fails and left
//!    as it is.
//! 4. `fluent_drops_a_rewrite_that_does_not_check_the_same`: a rewrite whose
//!    closure would capture a `let` binding is checked again and dropped,
//!    with why; one whose call's type is narrower than the binding's
//!    written type keeps that type.
//! 5. `fluent_rewrites_one_value_lists_as_map`: `concat([v])` and an inner
//!    push loop over `[v]` become `map` (rule `map`), dropping the written
//!    type where `map`'s own type is the same and keeping it where not, and
//!    a least-so-far loop whose test the rule does not follow is noted with
//!    `<`.
//! 6. `fluent_rewrites_an_element_that_waits`, whose closure waits in
//!    order as the loop did, and `fluent_rewrites_a_module_of_a_folder`.
//! 7. `fluent_does_not_mix_with_prod_fmt_or_deps`. The check that the Rust
//!    lsc's `fix --fluent` said to run lsc2 went with the Rust lsc.
//!
//! These run lsc2 as lsc2 builds itself (stage 2) for this host, the
//! compiler that ships as `lsc` (`shipped`).

#[path = "support/lsc.rs"]
mod shared_lsc;

use std::path::{Path, PathBuf};
use std::process::Command;

use shared_lsc::lsc_stage_2;

/// The folder for this binary's scratch files: `LSC_TEST_TARGET_TMPDIR`
/// when the run sets it (Bazel's copied_test, for a moved binary, whose
/// compile-time CARGO_TARGET_TMPDIR is a placeholder), else cargo's
/// CARGO_TARGET_TMPDIR.
fn target_tmpdir() -> std::path::PathBuf {
    std::env::var_os("LSC_TEST_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
}

/// lsc as it ships, built by lsc itself for this host.
fn shipped() -> &'static Path {
    lsc_stage_2()
}

/// A fresh project for one test: it holds `.git`, so that the log goes in
/// its `.lightscript`, and `files`.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory =
        target_tmpdir().join("compiler-lsc-fix-fluent").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    let directory = directory.canonicalize().unwrap();
    for (file, text) in files {
        let path = directory.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    directory
}

/// What a command printed, and its exit status.
struct Printed {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

/// With the fix log at the project's root, which .cargo/config.toml turns
/// off for the tests (`LSC_FIX_LOG`): these check the log.
fn printed(program: &Path, directory: &Path, args: &[&str]) -> Printed {
    let output = Command::new(program)
        .current_dir(directory)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .env_remove("LSC_FIX_LOG")
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("starting {}: {e}", program.display()));
    Printed {
        status: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// What the program `file` prints when lsc runs it.
fn ran(directory: &Path, file: &str) -> String {
    let got = printed(shipped(), directory, &["run", file]);
    assert_eq!(got.status, Some(0), "`run {file}`: {}", got.stderr);
    got.stdout
}

fn read(directory: &Path, file: &str) -> String {
    std::fs::read_to_string(directory.join(file)).unwrap()
}

/// One loop of each rule and shape: `concat` and an inner push loop for
/// `flatMap`, a best-so-far loop through a binding of `best`, a plain one,
/// one that keeps its key in a binding of its own, and an `is` test.
const REWRITES: &str = "struct P:
  k: int
  name: str

fn flat(xss: List<List<int>>) -> List<int>:
  let out: List<int> = []
  for xs in xss:
    now out = out.concat(xs)
  out

fn pushed(xss: List<List<int>>) -> List<int>:
  mut out: List<int> = []
  for xs in xss:
    for y in xs:
      now out.push(y)
  out

fn best(ps: List<P>) -> P | null:
  let best: P | null = null
  for p in ps:
    b = best
    if b == null or p.k > b.k:
      now best = p
  best

fn least(ps: List<P>) -> P | null:
  let low: P | null = null
  for p in ps:
    if low == null or p.k < low.k:
      now low = p
  low

fn keyed(ps: List<P>) -> P | null:
  let top: P | null = null
  let top_k = 0
  for p in ps:
    k = p.k.mul(2, saturate)
    if top == null or k > top_k:
      now top = p
      now top_k = k
  top

fn isTest(xs: List<int>) -> int | null:
  let most: int | null = null
  for x in xs:
    if most is int:
      if x > most: now most = x
    else:
      now most = x
  most

fn main[log]():
  ps = [P(k: 1, name: \"a\"), P(k: 3, name: \"b\"), P(k: 2, name: \"c\"), P(k: 3, name: \"d\")]
  log(flat([[1], [2, 3]]).length())
  log(pushed([[1], [2, 3]]).length())
  log(best(ps)?.name ?: \"none\")
  log(least(ps)?.name ?: \"none\")
  log(keyed(ps)?.name ?: \"none\")
  log(isTest([3, 9, 2, 9]) ?: 0)
  log(best([])?.name ?: \"none\")
";

/// `REWRITES` once `lsc fix --fluent` has run.
const REWRITTEN: &str = "struct P:
  k: int
  name: str

fn flat(xss: List<List<int>>) -> List<int>:
  out = xss.flatMap(xs => xs)
  out

fn pushed(xss: List<List<int>>) -> List<int>:
  out = xss.flatMap(xs => xs)
  out

fn best(ps: List<P>) -> P | null:
  best = ps.maxBy(p => p.k)
  best

fn least(ps: List<P>) -> P | null:
  low = ps.minBy(p => p.k)
  low

fn keyed(ps: List<P>) -> P | null:
  top = ps.maxBy(p => p.k.mul(2, saturate))
  top

fn isTest(xs: List<int>) -> int | null:
  most = xs.maxBy(x => x)
  most

fn main[log]():
  ps = [P(k: 1, name: \"a\"), P(k: 3, name: \"b\"), P(k: 2, name: \"c\"), P(k: 3, name: \"d\")]
  log(flat([[1], [2, 3]]).length())
  log(pushed([[1], [2, 3]]).length())
  log(best(ps)?.name ?: \"none\")
  log(least(ps)?.name ?: \"none\")
  log(keyed(ps)?.name ?: \"none\")
  log(isTest([3, 9, 2, 9]) ?: 0)
  log(best([])?.name ?: \"none\")
";

#[test]
fn fluent_rewrites_each_rule() {
    let directory = project("rewrites", &[("a.lsc", REWRITES)]);
    let before = ran(&directory, "a.lsc");
    assert_eq!(before, "3\n3\nb\na\nb\n9\nnone\n");
    let check = printed(shipped(), &directory, &["fix", "--fluent", "--check", "a.lsc"]);
    assert_eq!(
        (check.status, check.stdout.as_str(), check.stderr.as_str()),
        (
            Some(3),
            "",
            "a.lsc:7: note: this loop could be `xss.flatMap(xs => xs)`
a.lsc:13: note: this loop could be `xss.flatMap(xs => xs)`
a.lsc:20: note: this loop could be `ps.maxBy(p => p.k)`
a.lsc:28: note: this loop could be `ps.minBy(p => p.k)`
a.lsc:36: note: this loop could be `ps.maxBy(p => p.k.mul(2, saturate))`
a.lsc:45: note: this loop could be `xs.maxBy(x => x)`
lsc fix --fluent: flat-map: 2 would be rewritten, 0 left
lsc fix --fluent: map: 0 would be rewritten, 0 left
lsc fix --fluent: min-by: 1 would be rewritten, 0 left
lsc fix --fluent: max-by: 3 would be rewritten, 0 left
"
        )
    );
    assert_eq!(read(&directory, "a.lsc"), REWRITES, "`--check` writes nothing");
    assert!(!directory.join(".lightscript").exists(), "`--check` writes no log");
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "a.lsc"]);
    assert_eq!(
        (fixed.status, fixed.stdout.as_str(), fixed.stderr.as_str()),
        (
            Some(0),
            "",
            "lsc fix: flat-map at 2 places: rewrites a loop that adds each element's list to a list as `out = xs.flatMap(x => e)`
lsc fix: min-by at 1 place: rewrites a loop that keeps the least element as `best = xs.minBy(x => key(x))`
lsc fix: max-by at 3 places: rewrites a loop that keeps the greatest element as `best = xs.maxBy(x => key(x))`
lsc fix: made 6 edits in 1 file; each edit is in .lightscript/fix.log
lsc fix --fluent: flat-map: 2 rewritten, 0 left
lsc fix --fluent: map: 0 rewritten, 0 left
lsc fix --fluent: min-by: 1 rewritten, 0 left
lsc fix --fluent: max-by: 3 rewritten, 0 left
"
        )
    );
    assert_eq!(read(&directory, "a.lsc"), REWRITTEN);
    // Each rewrite's block names the rule that wrote it.
    let log = read(&directory, ".lightscript/fix.log");
    let logged = log.split_once('\n').map(|(_, rest)| rest).unwrap_or("");
    let edits = [
        "a.lsc: fixed",
        "a.lsc:6:  [flat-map]",
        "  -   let out: List<int> = []",
        "  -   for xs in xss:",
        "  -     now out = out.concat(xs)",
        "  +   out = xss.flatMap(xs => xs)",
        "a.lsc:10:  [flat-map]",
        "  -   mut out: List<int> = []",
        "  -   for xs in xss:",
        "  -     for y in xs:",
        "  -       now out.push(y)",
        "  +   out = xss.flatMap(xs => xs)",
        "a.lsc:14:  [max-by]",
        "  -   let best: P | null = null",
        "  -   for p in ps:",
        "  -     b = best",
        "  -     if b == null or p.k > b.k:",
        "  -       now best = p",
        "  +   best = ps.maxBy(p => p.k)",
        "a.lsc:18:  [min-by]",
        "  -   let low: P | null = null",
        "  -   for p in ps:",
        "  -     if low == null or p.k < low.k:",
        "  -       now low = p",
        "  +   low = ps.minBy(p => p.k)",
        "a.lsc:22:  [max-by]",
        "  -   let top: P | null = null",
        "  -   let top_k = 0",
        "  -   for p in ps:",
        "  -     k = p.k.mul(2, saturate)",
        "  -     if top == null or k > top_k:",
        "  -       now top = p",
        "  -       now top_k = k",
        "  +   top = ps.maxBy(p => p.k.mul(2, saturate))",
        "a.lsc:26:  [max-by]",
        "  -   let most: int | null = null",
        "  -   for x in xs:",
        "  -     if most is int:",
        "  -       if x > most: now most = x",
        "  -     else:",
        "  -       now most = x",
        "  +   most = xs.maxBy(x => x)",
    ];
    assert!(logged.starts_with(&format!("{}\nlsc fix: flat-map at 2 places", edits.join("\n"))), "{log}");
    assert_eq!(ran(&directory, "a.lsc"), before, "the rewritten program prints what it printed");
    // Once rewritten, nothing is left to rewrite.
    let again = printed(shipped(), &directory, &["fix", "--fluent", "--check", "a.lsc"]);
    assert_eq!(
        (again.status, again.stderr.as_str()),
        (
            Some(0),
            "lsc fix --fluent: flat-map: 0 would be rewritten, 0 left
lsc fix --fluent: map: 0 would be rewritten, 0 left
lsc fix --fluent: min-by: 0 would be rewritten, 0 left
lsc fix --fluent: max-by: 0 would be rewritten, 0 left
"
        )
    );
    let twice = printed(shipped(), &directory, &["fix", "--fluent", "--exit-changed", "a.lsc"]);
    assert_eq!(twice.status, Some(0), "{}", twice.stderr);
    assert_eq!(read(&directory, "a.lsc"), REWRITTEN);
    // Plain `lsc fix --check` finds nothing in either text.
    let plain = printed(shipped(), &directory, &["fix", "--check", "a.lsc"]);
    assert_eq!((plain.status, plain.stderr.as_str()), (Some(0), ""));
    let _ = std::fs::remove_dir_all(&directory);
}

/// An accumulator that the code after the loop changes, assigns or
/// changes in place, and comments in the lines the rewrite replaces, in a
/// file in `lsc fmt` form, which the rewrite keeps.
const KEEPS: &str = "fn more(xss: List<List<int>>) -> List<int>:
  // the flat list
  mut out: List<int> = []  // starts empty
  // each list in turn
  for xs in xss:
    for y in xs:
      now out.push(y)  // one by one
  now out.push(0)
  out

fn again(xss: List<List<int>>) -> List<int>:
  let out: List<int> = []
  for xs in xss:
    now out = out.concat(xs.reversed())
  now out = out.concat([9])
  out

fn main[log]():
  log(more([[1], [2, 3]]).length())
  log(again([[1, 2], [3]]).get(0) ?: -1)
";

const KEPT: &str = "fn more(xss: List<List<int>>) -> List<int>:
  // the flat list
  // starts empty
  // each list in turn
  // one by one
  mut out = xss.flatMap(xs => xs)
  now out.push(0)
  out

fn again(xss: List<List<int>>) -> List<int>:
  let out = xss.flatMap(xs => xs.reversed())
  now out = out.concat([9])
  out

fn main[log]():
  log(more([[1], [2, 3]]).length())
  log(again([[1, 2], [3]]).get(0) ?: -1)
";

#[test]
fn fluent_keeps_let_mut_and_comments() {
    let directory = project("keeps", &[("k.lsc", KEEPS)]);
    let before = ran(&directory, "k.lsc");
    assert_eq!(before, "4\n2\n");
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "k.lsc"]);
    assert_eq!(fixed.status, Some(0), "{}", fixed.stderr);
    assert_eq!(read(&directory, "k.lsc"), KEPT);
    assert_eq!(ran(&directory, "k.lsc"), before);
    let _ = std::fs::remove_dir_all(&directory);
}

/// Each loop the rewrite leaves, and a `concat` under a test. Three that the rewrite would change: one that
/// tests one key and stores another, one that logs before its test, and one
/// whose key starts at a value that logs; and a `concat` with a comment
/// inside what it adds, which the rewrite would write twice. Also keys that call the program's own `length`
/// and `add`, which never end for `n > 4`: the loop never calls the key of a list of one element,
/// and `maxBy` would.
const LEFT: &str = "error struct Bad:
  at: int

fn floats(xs: List<float64>) -> float64 | null:
  let best: float64 | null = null
  for x in xs:
    if best == null or x > best:
      now best = x
  best

fn longest(xs: List<str>) -> str | null:
  let best: str | null = null
  let best_len = 0
  for x in xs:
    if x.length() > best_len:
      now best = x
      now best_len = x.length()
  best

fn score(s: str) -> int:
  s.length()

fn byScore(xs: List<str>) -> str | null:
  let best: str | null = null
  for x in xs:
    if best == null or score(x) > score(best):
      now best = x
  best

fn lastTie(xs: List<str>) -> str | null:
  let best: str | null = null
  for x in xs:
    if best == null or x.length() >= best.length():
      now best = x
  best

fn withBreak(xs: List<int>) -> int | null:
  let best: int | null = null
  for x in xs:
    if x > 100: break
    if best == null or x > best:
      now best = x
  best

fn checked(x: int) -> int | Bad:
  if x < 0: return Bad(at: x)
  x

fn withBang(xs: List<int>) -> int | null | Bad:
  let best: int | null = null
  for x in xs:
    v = checked(x)!
    if best == null or v > best:
      now best = v
  best

fn keyAfter(xs: List<str>) -> str:
  let best: str | null = null
  let best_len = 0
  for x in xs:
    n = x.length()
    if best == null or n > best_len:
      now best = x
      now best_len = n
  f'${best ?: \"\"} ${best_len}'

fn evens(xss: List<List<int>>) -> List<int>:
  let out: List<int> = []
  for xs in xss:
    if xs.length() > 1:
      now out = out.concat(xs)
  out

struct Item:
  n: int
  m: int
  name: str

fn pick(items: List<Item>) -> Item | null:
  let best: Item | null = null
  let best_k = 0
  for x in items:
    k = x.n
    j = x.m
    if best == null or k > best_k:
      now best = x
      now best_k = j
  best

fn seen[log](items: List<Item>) -> Item | null:
  let best: Item | null = null
  for x in items:
    _ = noted(x)
    if best == null or x.n > best.n:
      now best = x
  best

fn start[log]() -> int:
  log(\"start\")
  0

fn started[log](items: List<Item>) -> Item | null:
  let best: Item | null = null
  let best_n = start()
  for x in items:
    if best == null or x.n > best_n:
      now best = x
      now best_n = x.n
  best

fn commented(xs: List<int>) -> List<int>:
  let out: List<int> = []
  for x in xs:
    now out = out.concat([
      // twice
      x.mul(2, saturate),
    ])
  out

struct Spinner:
  n: int
  name: str

  fn length(self) -> int:
    if self.n > 4:
      while true:
        pass
    self.n

fn longestSpinner(items: List<Spinner>) -> Spinner | null:
  let best: Spinner | null = null
  for x in items:
    if best == null or x.length() > best.length():
      now best = x
  best

struct Adder:
  n: int
  name: str

  fn add(self, y: int, how: int) -> int:
    if self.n > 4:
      while true:
        pass
    y.sub(how, saturate)

fn mostAdded(items: List<Adder>, saturate: int) -> Adder | null:
  let best: Adder | null = null
  for x in items:
    if best == null or x.add(1, saturate) > best.add(1, saturate):
      now best = x
  best

fn main[log]():
  log(floats([-0.0, 0.0]) ?: 9.0)
  log(floats([1.0, float64.nan]) ?: 9.0)
  log(longest([\"\"]) ?: \"null\")
  log(byScore([\"a\", \"bb\"]) ?: \"null\")
  log(lastTie([\"aa\", \"bb\"]) ?: \"null\")
  log(withBreak([1, 200, 3]) ?: 0)
  r = withBang([1, 2])
  if r is int: log(r)
  log(keyAfter([\"a\", \"bbb\"]))
  log(evens([[1], [2, 3]]).length())
  items = [Item(n: 5, m: 0, name: \"a\"), Item(n: 3, m: 0, name: \"b\")]
  log(pick(items)?.name ?: \"null\")
  seen_best = seen(items)
  log(seen_best?.name ?: \"null\")
  started_best = started(items)
  log(started_best?.name ?: \"null\")
  log(commented([1, 2]).length())
  log(longestSpinner([Spinner(n: 7, name: \"only\")])?.name ?: \"null\")
  log(mostAdded([Adder(n: 7, name: \"only\")], 0)?.name ?: \"null\")

fn noted[log](x: Item) -> str:
  log(f'seen ${x.name}')
  x.name
";

#[test]
fn fluent_leaves_each_case_with_its_condition() {
    let directory = project("left", &[("b.lsc", LEFT)]);
    // What each loop gives, which a helper would not always give: the
    // loop keeps -0.0 of [-0.0, 0.0], 1.0 of [1.0, nan], and null for
    // `longest([""])`, and the last of two tied keys; `pick` keeps `b`,
    // where `maxBy(x => x.n)` keeps `a`, and `seen` and `started` log
    // (`seen` through `noted`, whose result it binds to `_` before its
    // test: a log line is no binding, so the `_` note needs one);
    // `longestSpinner` and `mostAdded` end, where `maxBy` would not.
    let before = ran(&directory, "b.lsc");
    assert_eq!(
        before,
        "-0.0\n1.0\nnull\nbb\nbb\n1\n2\nbbb 3\n2\nb\nseen a\nseen b\na\nstart\na\n2\nonly\nonly\n"
    );
    let check = printed(shipped(), &directory, &["fix", "--fluent", "--check", "b.lsc"]);
    assert_eq!(
        (check.status, check.stdout.as_str(), check.stderr.as_str()),
        (
            Some(0),
            "",
            "b.lsc:6: note: this loop could be `xs.maxBy(...)` but ranks a float key, where `<` and `>` treat NaN and -0.0 unlike `maxBy`, which ranks by `Order`
b.lsc:14: note: this loop could be `xs.maxBy(...)` but starts its key `best_len` at `0`, so the first element need not replace it: as with `longest([\"\"])`, the loop can keep `null` where `maxBy` keeps the first element
b.lsc:25: note: this loop could be `xs.maxBy(...)` but has a key that calls `score`, which the rule cannot prove ends and does nothing else
b.lsc:32: note: this loop could be `xs.maxBy(...)` but keeps the last greatest element on a tie
b.lsc:39: note: this loop could be `xs.maxBy(...)` but holds `break`
b.lsc:51: note: this loop could be `xs.maxBy(...)` but holds `!`
b.lsc:60: note: this loop could be `xs.maxBy(...)` but reads `best_len` after the loop, and the rewrite drops it
b.lsc:69: note: this loop could be `xss.flatMap(xs => ...)` but adds to `out` under a test
b.lsc:82: note: this loop could be `items.maxBy(...)` but keeps a key in `best_k` other than the one it tests
b.lsc:92: note: this loop could be `items.maxBy(...)` but binds `_` before its test, and the rewrite would drop it: only a binding of `best` or of the key the test reads may come first
b.lsc:105: note: this loop could be `items.maxBy(...)` but starts its key `best_n` at a value that calls `start`, which the rule cannot prove ends and does nothing else
b.lsc:113: note: this loop could be `xs.map(x => ...)` but has a comment inside what it adds, which the rewrite would write twice
b.lsc:132: note: this loop could be `items.maxBy(...)` but has a key that calls `.length()`, a method the program declares, which the rule cannot prove ends and does nothing else
b.lsc:149: note: this loop could be `items.maxBy(...)` but has a key that calls `.add()`, a method the program declares, which the rule cannot prove ends and does nothing else
lsc fix --fluent: flat-map: 0 would be rewritten, 1 left
lsc fix --fluent: map: 0 would be rewritten, 1 left
lsc fix --fluent: min-by: 0 would be rewritten, 0 left
lsc fix --fluent: max-by: 0 would be rewritten, 12 left
"
        )
    );
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "b.lsc"]);
    assert_eq!(
        (fixed.status, fixed.stderr.as_str()),
        (
            Some(0),
            "lsc fix --fluent: flat-map: 0 rewritten, 1 left
lsc fix --fluent: map: 0 rewritten, 1 left
lsc fix --fluent: min-by: 0 rewritten, 0 left
lsc fix --fluent: max-by: 0 rewritten, 12 left
lsc fix --fluent: `lsc fix --fluent --check` names each place it left and why
"
        )
    );
    assert_eq!(read(&directory, "b.lsc"), LEFT);
    assert!(!directory.join(".lightscript/fix.log").exists());
    let _ = std::fs::remove_dir_all(&directory);
}

/// A key whose closure would capture a `let` binding, which is dropped, and
/// an element binding whose written type is wider than the helper's result,
/// which the rewrite keeps. `main` logs with `log.info`: a bare `log(x)`
/// links even a lone file (modules.lsc, `linksAlone`), so `lsc fix --fluent`
/// would check the rewrite linked, whose note quotes the error's place and
/// help too (fix_fluent.lsc, `flCheck`).
const DROPS: &str = "struct P:
  k: int
  name: str

fn nearest(xs: List<int>, target: int) -> int | null:
  let goal = target
  now goal = goal.add(1, saturate)
  let best: int | null = null
  for x in xs:
    if best == null or x.sub(goal, saturate) < best.sub(goal, saturate):
      now best = x
  best

fn top(ps: List<P>) -> P | str | null:
  let best: P | str | null = null
  for p in ps:
    if best is P:
      if p.k > best.k: now best = p
    else:
      now best = p
  best

fn main[log]():
  log.info(nearest([5, 1, 3], 0) ?: -1)
  t = top([P(k: 1, name: \"a\"), P(k: 2, name: \"b\")])
  if t is P: log.info(t.name)
";

/// `DROPS` once `lsc fix --fluent` has run.
const DROPPED: &str = "struct P:
  k: int
  name: str

fn nearest(xs: List<int>, target: int) -> int | null:
  let goal = target
  now goal = goal.add(1, saturate)
  let best: int | null = null
  for x in xs:
    if best == null or x.sub(goal, saturate) < best.sub(goal, saturate):
      now best = x
  best

fn top(ps: List<P>) -> P | str | null:
  best: P | str | null = ps.maxBy(p => p.k)
  best

fn main[log]():
  log.info(nearest([5, 1, 3], 0) ?: -1)
  t = top([P(k: 1, name: \"a\"), P(k: 2, name: \"b\")])
  if t is P: log.info(t.name)
";

#[test]
fn fluent_drops_a_rewrite_that_does_not_check_the_same() {
    let directory = project("drops", &[("d.lsc", DROPS)]);
    let before = ran(&directory, "d.lsc");
    assert_eq!(before, "1\nb\n");
    let check = printed(shipped(), &directory, &["fix", "--fluent", "--check", "d.lsc"]);
    assert_eq!(
        (check.status, check.stderr.as_str()),
        (
            Some(3),
            "d.lsc:9: note: this loop could be `xs.minBy(x => x.sub(goal, saturate))` but does not check once rewritten: a closure may capture only constants; `goal` is mutable
d.lsc:16: note: this loop could be `ps.maxBy(p => p.k)`
lsc fix --fluent: flat-map: 0 would be rewritten, 0 left
lsc fix --fluent: map: 0 would be rewritten, 0 left
lsc fix --fluent: min-by: 0 would be rewritten, 1 left
lsc fix --fluent: max-by: 1 would be rewritten, 0 left
"
        )
    );
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "d.lsc"]);
    assert_eq!(fixed.status, Some(0), "{}", fixed.stderr);
    assert_eq!(read(&directory, "d.lsc"), DROPPED);
    assert_eq!(ran(&directory, "d.lsc"), before, "the rewritten program prints what it printed");
    let _ = std::fs::remove_dir_all(&directory);
}

/// Loops that add one value for each element, `[v]`, as `concat` and as an
/// inner push loop, which rule `map` rewrites; one that adds two, which
/// stays `flat-map`'s; a least-so-far loop whose test the rule does not
/// follow, whose note names `<`; and one whose value joins Strings, so
/// `map`'s own type, `List<String in 1..2147483647>`, is narrower than the
/// `List<String>` its declaration writes, which the rewrite keeps.
const MAPS: &str = "struct P:
  k: int
  name: str

fn names(ps: List<P>) -> List<str>:
  let out: List<str> = []
  for p in ps:
    now out = out.concat([p.name])
  out

fn doubled(xs: List<int>) -> List<int>:
  mut out: List<int> = []
  for x in xs:
    for y in [x.mul(2, saturate)]:
      now out.push(y)
  out

fn pairs(xs: List<int>) -> List<int>:
  let out: List<int> = []
  for x in xs:
    now out = out.concat([x, x])
  out

fn earliest(ps: List<P>) -> P | null:
  let first: P | null = null
  for p in ps:
    if first == null or p.k < first.k or (p.k == first.k and p.name < first.name):
      now first = p
  first

fn labels(ps: List<P>) -> List<str>:
  let out: List<str> = []
  for p in ps:
    now out = out.concat([p.name + \"!\"])
  out

fn main[log]():
  ps = [P(k: 2, name: \"b\"), P(k: 1, name: \"z\"), P(k: 1, name: \"a\")]
  log(names(ps).join(\",\"))
  log(doubled([1, 2, 3]).map(n => n.text()).join(\",\"))
  log(pairs([1, 2]).length())
  log(earliest(ps)?.name ?: \"none\")
  log(labels(ps).join(\",\"))
";

/// `MAPS` once `lsc fix --fluent` has run.
const MAPPED: &str = "struct P:
  k: int
  name: str

fn names(ps: List<P>) -> List<str>:
  out = ps.map(p => p.name)
  out

fn doubled(xs: List<int>) -> List<int>:
  out = xs.map(x => x.mul(2, saturate))
  out

fn pairs(xs: List<int>) -> List<int>:
  out = xs.flatMap(x => [x, x])
  out

fn earliest(ps: List<P>) -> P | null:
  let first: P | null = null
  for p in ps:
    if first == null or p.k < first.k or (p.k == first.k and p.name < first.name):
      now first = p
  first

fn labels(ps: List<P>) -> List<str>:
  out: List<str> = ps.map(p => p.name + \"!\")
  out

fn main[log]():
  ps = [P(k: 2, name: \"b\"), P(k: 1, name: \"z\"), P(k: 1, name: \"a\")]
  log(names(ps).join(\",\"))
  log(doubled([1, 2, 3]).map(n => n.text()).join(\",\"))
  log(pairs([1, 2]).length())
  log(earliest(ps)?.name ?: \"none\")
  log(labels(ps).join(\",\"))
";

#[test]
fn fluent_rewrites_one_value_lists_as_map() {
    let directory = project("maps", &[("m.lsc", MAPS)]);
    let before = ran(&directory, "m.lsc");
    assert_eq!(before, "b,z,a\n2,4,6\n4\na\nb!,z!,a!\n");
    let check = printed(shipped(), &directory, &["fix", "--fluent", "--check", "m.lsc"]);
    assert_eq!(
        (check.status, check.stdout.as_str(), check.stderr.as_str()),
        (
            Some(3),
            "",
            "m.lsc:7: note: this loop could be `ps.map(p => p.name)`
m.lsc:13: note: this loop could be `xs.map(x => x.mul(2, saturate))`
m.lsc:20: note: this loop could be `xs.flatMap(x => [x, x])`
m.lsc:26: note: this loop could be `ps.minBy(...)` but tests in a way the rule does not follow, not as `first == null or key(p) < key(first)`
m.lsc:33: note: this loop could be `ps.map(p => p.name + \"!\")`
lsc fix --fluent: flat-map: 1 would be rewritten, 0 left
lsc fix --fluent: map: 3 would be rewritten, 0 left
lsc fix --fluent: min-by: 0 would be rewritten, 1 left
lsc fix --fluent: max-by: 0 would be rewritten, 0 left
"
        )
    );
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "m.lsc"]);
    assert_eq!(
        (fixed.status, fixed.stderr.as_str()),
        (
            Some(0),
            "lsc fix: flat-map at 1 place: rewrites a loop that adds each element's list to a list as `out = xs.flatMap(x => e)`
lsc fix: map at 3 places: rewrites a loop that adds one value for each element to a list as `out = xs.map(x => v)`
lsc fix: made 4 edits in 1 file; each edit is in .lightscript/fix.log
lsc fix --fluent: flat-map: 1 rewritten, 0 left
lsc fix --fluent: map: 3 rewritten, 0 left
lsc fix --fluent: min-by: 0 rewritten, 1 left
lsc fix --fluent: max-by: 0 rewritten, 0 left
lsc fix --fluent: `lsc fix --fluent --check` names each place it left and why
"
        )
    );
    assert_eq!(read(&directory, "m.lsc"), MAPPED);
    assert_eq!(ran(&directory, "m.lsc"), before, "the rewritten program prints what it printed");
    let again = printed(shipped(), &directory, &["fix", "--fluent", "--check", "m.lsc"]);
    assert_eq!(again.status, Some(0), "{}", again.stderr);
    assert!(
        again.stderr.contains("lsc fix --fluent: map: 0 would be rewritten, 0 left\n"),
        "{}",
        again.stderr
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// `flatMap`'s `e` may wait: the closure waits there, once for
/// each element, in order, as the loop did.
#[test]
fn fluent_rewrites_an_element_that_waits() {
    let waits = "fn twice[log, fs](x: int) -> List<int>:\n  _ <= fs.exists(\".\")\n  log(x)\n  [x, x]\n\nfn main[log, fs]():\n  let out: List<int> = []\n  for x in [1, 2]:\n    now out = out.concat(twice(x).await)\n  log(out.length())\n";
    let directory = project("waits", &[("w.lsc", waits)]);
    let before = ran(&directory, "w.lsc");
    assert_eq!(before, "1\n2\n4\n");
    let check = printed(shipped(), &directory, &["fix", "--fluent", "--check", "w.lsc"]);
    assert_eq!(check.status, Some(3), "{}", check.stderr);
    assert!(
        check.stderr.starts_with("w.lsc:8: note: this loop could be `[1, 2].flatMap(x => twice(x).await)`\n"),
        "{}",
        check.stderr
    );
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "w.lsc"]);
    assert_eq!(fixed.status, Some(0), "{}", fixed.stderr);
    assert_eq!(
        read(&directory, "w.lsc"),
        "fn twice[log, fs](x: int) -> List<int>:\n  _ <= fs.exists(\".\")\n  log(x)\n  [x, x]\n\nfn main[log, fs]():\n  out = [1, 2].flatMap(x => twice(x).await)\n  log(out.length())\n"
    );
    assert_eq!(ran(&directory, "w.lsc"), before);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn fluent_rewrites_a_module_of_a_folder() {
    let main =
        "import words\n\nfn main[log]():\n  log(words.longest([\"a\", \"bbb\", \"cc\"]) ?: \"none\")\n";
    let words = "pub fn longest(xs: List<str>) -> str | null:\n  let best: str | null = null\n  for x in xs:\n    if best == null or x.length() > best.length():\n      now best = x\n  best\n";
    let directory = project("module", &[("app/main.lsc", main), ("app/words/words.lsc", words)]);
    let check = printed(shipped(), &directory, &["fix", "--fluent", "--check", "app"]);
    assert_eq!(check.status, Some(3), "{}", check.stderr);
    assert!(
        check
            .stderr
            .starts_with("app/words/words.lsc:3: note: this loop could be `xs.maxBy(x => x.length())`\n"),
        "{}",
        check.stderr
    );
    let fixed = printed(shipped(), &directory, &["fix", "--fluent", "app"]);
    assert_eq!(fixed.status, Some(0), "{}", fixed.stderr);
    assert_eq!(
        read(&directory, "app/words/words.lsc"),
        "pub fn longest(xs: List<str>) -> str | null:\n  best = xs.maxBy(x => x.length())\n  best\n"
    );
    assert_eq!(read(&directory, "app/main.lsc"), main);
    assert_eq!(ran(&directory, "app"), "bbb\n");
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn fluent_does_not_mix_with_prod_or_fmt() {
    let directory = project("mix", &[("a.lsc", REWRITES)]);
    for flag in ["--prod", "--fmt"] {
        let got = printed(shipped(), &directory, &["fix", "--fluent", flag, "a.lsc"]);
        assert_eq!(got.status, Some(1), "{flag}: {}", got.stderr);
        assert!(got.stderr.contains("`--fluent` makes only the fluent rewrites"), "{flag}: {}", got.stderr);
        assert_eq!(read(&directory, "a.lsc"), REWRITES, "{flag}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}
