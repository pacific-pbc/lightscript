//! `lsc fix`'s `closure-tuple-parts` rule (compiler/lsc2/fix_closures.lsc): a closure that reads a parameter
//! only by parts, `p => p.0` or `(a, b) => b.1.compare(a.1)`, on one line
//! or across its body's lines, takes them in that parameter,
//! `((first, _)) => first`, and the program then runs. Beside it,
//! `tuple-part-binds` and `tuple-param-parts` (compiler/lsc2/
//! fix_tuple_binds.lsc): `n = result.0` is `(n, _) = result`, and a
//! function's tuple parameter read only by parts is destructured on its
//! body's first line.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(dir).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh directory holding `source` as `main.lsc`.
fn workspace(name: &str, source: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("closure-tuple-parts")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What the program in `dir`'s main.lsc writes to standard output.
fn ran(dir: &Path) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

const BEFORE: &str = "fn main[log]():
  ps = [(\"b\", 2), (\"a\", 1)]
  names = ps.sortedBy(p => p.0)
  counts = ps.map((p) => p.1)
  first = \"x\"
  firsts = ps.map(p => p.0 + first)
  (top, _) = names.get(0) ?: (\"\", 0)
  _ <= log.out(top + counts.length().text() + (firsts.get(0) ?: \"\"))
";

const AFTER: &str = "fn main[log]():
  ps = [(\"b\", 2), (\"a\", 1)]
  names = ps.sortedBy(((first_p, _)) => first_p)
  counts = ps.map(((_, second)) => second)
  first = \"x\"
  firsts = ps.map(((first_p2, _)) => first_p2 + first)
  (top, _) = names.get(0) ?: (\"\", 0)
  _ <= log.out(top + counts.length().text() + (firsts.get(0) ?: \"\"))
";

/// `p => p.0`, `(p) => p.1`, and a file that binds `first` on line 5:
/// LightScript binds no name twice in a scope or an inner one, so each
/// part that would be `first` takes `first_p`, and the next `first_p2`.
/// The parse error's help shows the closure
/// form; `lsc fix` writes each pattern and reports the rule; the program
/// runs.
#[test]
fn lsc_fix_takes_a_closures_tuple_parts_in_its_parameter() {
    let dir = workspace("parts", BEFORE);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("tuple parts are read by destructuring"), "{said}");
    assert!(said.contains("in a closure, `((first, _)) => first`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("closure-tuple-parts"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), AFTER);
    assert_eq!(ran(&dir), "a2bx\n");
}

/// A closure that reads its parameter whole as well as by parts keeps its
/// error: `lsc fix` writes nothing there.
#[test]
fn lsc_fix_leaves_a_closure_that_reads_its_parameter_whole() {
    let source = "fn main[log]():\n  ps = [(\"b\", 2)]\n  same = ps.map(p => if p.0 == \"b\": p else: p)\n  _ <= log.out(same.length().text())\n";
    let dir = workspace("whole", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// The `.` inside a bracket of the closure's body, `p => fmt(p.0)` and
/// `p => (p.1).text()`: the rule still finds the closure's `=>` and
/// writes the pattern.
#[test]
fn lsc_fix_takes_parts_read_inside_a_bracket_of_the_body() {
    let source = "fn fmt(s: str) -> str: s + \"!\"\n\nfn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  shown = ps.map(p => fmt(p.0))\n  counts = ps.map(p => (p.1).text())\n  _ <= log.out((shown.get(0) ?: \"\") + (counts.get(1) ?: \"\"))\n";
    let dir = workspace("bracket", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn fmt(s: str) -> str: s + \"!\"\n\nfn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  shown = ps.map(((first, _)) => fmt(first))\n  counts = ps.map(((_, second)) => (second).text())\n  _ <= log.out((shown.get(0) ?: \"\") + (counts.get(1) ?: \"\"))\n"
    );
    assert_eq!(ran(&dir), "b!1\n");
}

/// `lsc fix` on `before` succeeds, names `rule`, writes `after`, and the
/// program then prints `printed`.
fn fixes(name: &str, rule: &str, before: &str, after: &str, printed: &str) {
    let dir = workspace(name, before);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{name}: {said}");
    assert!(said.contains(rule), "{name}: the rule is not named: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
    assert_eq!(ran(&dir), printed, "{name}");
}

/// `lsc fix` on `source` fails, keeps the `.0` error, and leaves the file
/// as it was.
fn leaves(name: &str, source: &str) {
    let dir = workspace(name, source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!fix.status.success(), "{name}: {said}");
    assert!(said.contains("tuple parts are read by destructuring"), "{name}: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
}

/// `leaves(name, source)`, where `control`, the same program with only the
/// refused detail changed, is fixed by `rule`: so the refusal, not an
/// earlier error, is what keeps `source` as it was.
fn refuses(name: &str, rule: &str, source: &str, control: &str) {
    leaves(name, source);
    let dir = workspace(&format!("{name}-control"), control);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(said.contains(rule), "{name}: the control is not fixed by {rule}: {said}");
    assert_ne!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), control, "{name}: control");
}

/// Closures of two parameters (35 of 83
/// `.0` errors in a tuning run): `(a, b) => b.1.compare(a.1)` on one line, a comparator
/// whose body runs over the lines under its `=>` to the call's `)`, and a
/// fold whose first parameter is read whole and stays. A part takes
/// `second_a`, its parameter's name after the word; the file writes
/// `first_a`, and the first closure's pattern `second_a`, so the next takes
/// `first_a2` and `second_a2`. The program then runs.
#[test]
fn lsc_fix_takes_the_parts_of_each_parameter_across_lines() {
    fixes(
        "two-params",
        "closure-tuple-parts",
        "fn main[log]():
  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]
  first_a = \"!\"
  by_count = ps.sortedWith((a, b) => b.1.compare(a.1))
  ranked = ps.sortedWith((a, b) =>
    if a.1 != b.1: b.1.compare(a.1)
    else: a.0.compare(b.0)
  )
  total = ps.fold(0, (sum, p) => sum.add(p.1, saturate))
  (top, _) = by_count.get(0) ?: (\"\", 0)
  (best, _) = ranked.get(1) ?: (\"\", 0)
  _ <= log.out(top + best + total.text() + first_a)
",
        "fn main[log]():
  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]
  first_a = \"!\"
  by_count = ps.sortedWith(((_, second_a), (_, second_b)) => second_b.compare(second_a))
  ranked = ps.sortedWith(((first_a2, second_a2), (first_b, second_b2)) =>
    if second_a2 != second_b2: second_b2.compare(second_a2)
    else: first_a2.compare(first_b)
  )
  total = ps.fold(0, (sum, (_, second_p)) => sum.add(second_p, saturate))
  (top, _) = by_count.get(0) ?: (\"\", 0)
  (best, _) = ranked.get(1) ?: (\"\", 0)
  _ <= log.out(top + best + total.text() + first_a)
",
        "ca9!\n",
    );
}

/// A closure that reads a parameter whole as well as by parts, and a body
/// under its `=>` that a line at the `=>` line's indent ends before the
/// call's `)`, keep their error: the rule refuses the first for its whole
/// read, and proves no end for the second.
#[test]
fn lsc_fix_leaves_closures_it_cannot_prove() {
    leaves(
        "whole-and-parts",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  best = ps.fold((\"\", 0), (top, p) => if p.1 > top.1: p else: top)\n  _ <= log.out(best.length().text())\n",
    );
    leaves(
        "dedented-body",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  ranked = ps.sortedWith((a, b) =>\n    if a.1 != b.1: b.1.compare(a.1)\n  else: a.0.compare(b.0))\n  _ <= log.out(ranked.length().text())\n",
    );
}

/// The closures `closure-tuple-parts` cannot prove, each beside a control
/// it fixes: a body under its `=>` that reaches the end of the file with
/// no `)`; a parameter that is a pattern already, `((k, v)) => k.0`; and a
/// part past `.7`, which no tuple has.
#[test]
fn lsc_fix_leaves_closures_past_its_shapes() {
    refuses(
        "closure-eof",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  ys = ps.map((p) =>\n    p.0\n",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  ys = ps.map((p) =>\n    p.0\n  )\n  _ <= log.out(ys.length().text())\n",
    );
    refuses(
        "closure-pattern-param",
        "closure-tuple-parts",
        "fn main[log]():\n  qs = [((\"a\", 1), 2)]\n  ys = qs.map(((k, v)) => k.0)\n  _ <= log.out(ys.length().text())\n",
        "fn main[log]():\n  qs = [((\"a\", 1), 2)]\n  ys = qs.map((k) => k.0)\n  _ <= log.out(ys.length().text())\n",
    );
    refuses(
        "closure-past-eighth",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  ys = ps.map(p => p.8)\n  _ <= log.out(ys.length().text())\n",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  ys = ps.map(p => p.0)\n  _ <= log.out(ys.length().text())\n",
    );
}

/// A typed closure parameter never reaches `closure-tuple-parts` with its
/// type: the parser stops at its `:` first, `closure-param-types` takes
/// the type out, and then the parts go into the parameter.
#[test]
fn lsc_fix_takes_the_type_and_then_the_parts_of_a_closure_parameter() {
    fixes(
        "closure-typed-param",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  ys = ps.map((p: (str, int)) => p.1)\n  _ <= log.out(ys.length().text())\n",
        "fn main[log]():\n  ps = [(\"b\", 2)]\n  ys = ps.map(((_, second)) => second)\n  _ <= log.out(ys.length().text())\n",
        "1\n",
    );
}

/// `tuple-part-binds`: `n = result.0` and `r = result.1` on the next line
/// are one bind, `(n, r) = result`; a third bind of part `.0` starts its
/// own; a comment between two binds keeps them apart and stays; a `let`
/// that nothing writes with `now` loses its `let`; and the value may be a
/// call, as `parse("7")!`. The program then runs. It binds only names the
/// statements already bind, and `_`, so it brings no new name into scope.
#[test]
fn lsc_fix_destructures_a_bind_of_one_part() {
    fixes(
        "binds",
        "tuple-part-binds",
        "fn split(s: str) -> (str, str):
  (s, s + \"!\")

fn parse(s: str) -> (int, int) | ParseError:
  n = int.parse(s)!
  (n, 2)

fn main[log]() -> null | ParseError:
  result = split(\"a\")
  n = result.0
  r = result.1
  q = result.0
  // the second part
  s = result.1
  let v = split(\"b\").0
  x = parse(\"7\")!.1
  _ <= log.out(n + r + q + s + v + x.text())
  null
",
        "fn split(s: str) -> (str, str):
  (s, s + \"!\")

fn parse(s: str) -> (int, int) | ParseError:
  n = int.parse(s)!
  (n, 2)

fn main[log]() -> null | ParseError:
  result = split(\"a\")
  (n, r) = result
  (q, _) = result
  // the second part
  (_, s) = result
  (v, _) = split(\"b\")
  (_, x) = parse(\"7\")!
  _ <= log.out(n + r + q + s + v + x.text())
  null
",
        "aa!aa!b2\n",
    );
}

/// A typed bind, `n: str = r.0`, keeps its error; `n = r.0` is fixed.
/// (The rule's other refusal, a line inside a bracket left open above,
/// can't be reached by `lsc fix`: the parser refuses the line's `=` inside
/// a bracket, before its `.0`, so the `.0` is never the error it acts on.)
#[test]
fn lsc_fix_leaves_a_typed_bind_of_one_part() {
    refuses(
        "typed-bind",
        "tuple-part-binds",
        "fn main[log]():\n  r = (\"a\", 1)\n  n: str = r.0\n  kept = [r]\n  _ <= log.out(n)\n",
        "fn main[log]():\n  r = (\"a\", 1)\n  n = r.0\n  kept = [r]\n  _ <= log.out(n)\n",
    );
}

/// A `let` the file writes again with `now` (a tuple binds with no
/// `let`), and a part that is not the whole right side, keep their error.
#[test]
fn lsc_fix_leaves_binds_it_cannot_destructure() {
    leaves(
        "let-now",
        "fn main[log]():\n  result = (\"a\", 1)\n  kept = [result]\n  let w = result.0\n  now w = \"z\"\n  _ <= log.out(w)\n",
    );
    leaves(
        "not-whole",
        "fn main[log]():\n  result = (\"a\", 1)\n  kept = [result]\n  w = \"x\" + result.0\n  _ <= log.out(w)\n",
    );
}

/// `tuple-param-parts`: a function's parameters declared as tuples, which
/// its body reads only by parts, are destructured on the body's first
/// line, a name for each part of the declared type. The program then runs.
#[test]
fn lsc_fix_destructures_a_functions_tuple_parameters() {
    fixes(
        "params",
        "tuple-param-parts",
        "fn cmp(a: (str, int), b: (str, int)) -> Ordering:
  if a.1 != b.1:
    return b.1.compare(a.1)
  a.0.compare(b.0)

fn main[log]():
  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]
  s = ps.sortedWith((x, y) => cmp(x, y))
  (top, _) = s.get(1) ?: (\"\", 0)
  _ <= log.out(top)
",
        "fn cmp(a: (str, int), b: (str, int)) -> Ordering:
  (first_a, second_a) = a
  (first_b, second_b) = b
  if second_a != second_b:
    return second_b.compare(second_a)
  first_a.compare(first_b)

fn main[log]():
  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]
  s = ps.sortedWith((x, y) => cmp(x, y))
  (top, _) = s.get(1) ?: (\"\", 0)
  _ <= log.out(top)
",
        "a\n",
    );
}

/// `tuple-param-parts` binds no name already in scope: `cmp`'s body binds
/// `first_a` and `second_b` itself, so those parts take `first_a2` and
/// `second_b2` (a part's name skips every name the file writes,
/// `fxPartNames`). The program then runs.
#[test]
fn lsc_fix_destructures_a_tuple_parameter_past_a_local_of_its_name() {
    fixes(
        "param-local-clash",
        "tuple-param-parts",
        "fn cmp(a: (str, int), b: (str, int)) -> Ordering:\n  first_a = \"!\"\n  second_b = 0\n  if a.1 != b.1 and second_b == 0:\n    return b.1.compare(a.1)\n  (a.0 + first_a).compare(b.0 + first_a)\n\nfn main[log]():\n  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]\n  s = ps.sortedWith((x, y) => cmp(x, y))\n  (top, _) = s.get(1) ?: (\"\", 0)\n  _ <= log.out(top)\n",
        "fn cmp(a: (str, int), b: (str, int)) -> Ordering:\n  (first_a2, second_a) = a\n  (first_b, second_b2) = b\n  first_a = \"!\"\n  second_b = 0\n  if second_a != second_b2 and second_b == 0:\n    return second_b2.compare(second_a)\n  (first_a2 + first_a).compare(first_b + first_a)\n\nfn main[log]():\n  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]\n  s = ps.sortedWith((x, y) => cmp(x, y))\n  (top, _) = s.get(1) ?: (\"\", 0)\n  _ <= log.out(top)\n",
        "a\n",
    );
}

/// A parameter of the same function named as a part would be, `first_a`
/// beside `a: (str, int)`, is kept: the part takes `first_a2`. (A
/// top-level function or constant of that name is a name the file writes
/// too, and is skipped the same way.)
#[test]
fn lsc_fix_destructures_a_tuple_parameter_past_a_parameter_of_its_name() {
    fixes(
        "param-param-clash",
        "tuple-param-parts",
        "fn pick(a: (str, int), first_a: str) -> str:\n  if a.1 > 0: return a.0 + first_a\n  first_a\n\nfn main[log]():\n  _ <= log.out(pick((\"x\", 1), \"?\"))\n",
        "fn pick(a: (str, int), first_a: str) -> str:\n  (first_a2, second_a) = a\n  if second_a > 0: return first_a2 + first_a\n  first_a\n\nfn main[log]():\n  _ <= log.out(pick((\"x\", 1), \"?\"))\n",
        "x?\n",
    );
}

/// The function parameters `tuple-param-parts` cannot destructure, each
/// beside the control `fn show(a: (str, int)) -> str:` with `a.0` on its
/// body's line, which it fixes: a type that is not a plain tuple,
/// `(str, int) | null`; a part past the declared type's, `a.2` of two; and
/// a body on the line of the header's `:`.
#[test]
fn lsc_fix_leaves_tuple_parameters_past_its_shapes() {
    refuses(
        "param-nullable",
        "tuple-param-parts",
        "fn show(a: (str, int) | null) -> str:\n  a.0\n\nfn main[log]():\n  _ <= log.out(show((\"a\", 1)))\n",
        "fn show(a: (str, int)) -> str:\n  a.0\n\nfn main[log]():\n  _ <= log.out(show((\"a\", 1)))\n",
    );
    refuses(
        "param-past-type",
        "tuple-param-parts",
        "fn show(a: (str, int)) -> str:\n  a.2\n\nfn main[log]():\n  _ <= log.out(show((\"a\", 1)))\n",
        "fn show(a: (str, int)) -> str:\n  a.0\n\nfn main[log]():\n  _ <= log.out(show((\"a\", 1)))\n",
    );
    refuses(
        "param-one-line",
        "tuple-param-parts",
        "fn show(a: (str, int)) -> str: a.0\n\nfn main[log]():\n  _ <= log.out(show((\"a\", 1)))\n",
        "fn show(a: (str, int)) -> str:\n  a.0\n\nfn main[log]():\n  _ <= log.out(show((\"a\", 1)))\n",
    );
}

/// A tuple parameter the body reads whole as well keeps its error.
#[test]
fn lsc_fix_leaves_a_tuple_parameter_read_whole() {
    leaves(
        "param-whole",
        "fn keep(a: (str, int)) -> (str, int):\n  if a.0 == \"\": return (\"none\", 0)\n  a\n\nfn main[log]():\n  (name, _) = keep((\"a\", 1))\n  _ <= log.out(name)\n",
    );
}

/// `lsc fix .` on a module of `main.lsc` (`before`) and the file `sibling`
/// (`sibling_text`, which it leaves as it is) succeeds, names `rule`,
/// writes `after` in `main.lsc`, and the module then builds and prints
/// `printed`.
fn module_fixes(
    name: &str,
    rule: &str,
    before: &str,
    sibling: &str,
    sibling_text: &str,
    after: &str,
    printed: &str,
) {
    let dir = workspace(name, before);
    std::fs::write(dir.join(sibling), sibling_text).unwrap();
    let fix = lsc(&dir, &["fix", "."]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{name}: {said}");
    assert!(said.contains(rule), "{name}: the rule is not named: {said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
    assert_eq!(std::fs::read_to_string(dir.join(sibling)).unwrap(), sibling_text, "{name}: {sibling}");
    let exe = dir.join("main");
    let build = lsc(&dir, &["build", ".", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "{name}: build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{name}: run: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), printed, "{name}");
}

/// A module's items are visible in all its files, so a part's name skips
/// every name another file of the module writes, as it skips the file's
/// own. In each of these, only the sibling writes the name, so the file's
/// own names alone would give the bare one. The one-parameter closure `l => l.0`, whose part would be the bare
/// `first`, takes `first_l` beside a sibling's `fn first()`.
#[test]
fn lsc_fix_takes_a_closures_part_past_a_sibling_files_item() {
    module_fixes(
        "module-closure-one",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(l => l.0)\n  _ <= log.out(shout(names.join(\",\")))\n",
        "names.lsc",
        "fn first() -> str: \"!\"\n\nfn shout(s: str) -> str: s + first()\n",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(((first_l, _)) => first_l)\n  _ <= log.out(shout(names.join(\",\")))\n",
        "b,a!\n",
    );
}

/// A closure of two parameters beside a sibling's `const second_a`: its
/// part takes `second_a2`.
#[test]
fn lsc_fix_takes_two_parameters_parts_past_a_sibling_files_item() {
    module_fixes(
        "module-closure-two",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]\n  ranked = ps.sortedWith((a, b) => b.1.compare(a.1))\n  (top, _) = ranked.get(0) ?: (\"\", 0)\n  _ <= log.out(top + tagged())\n",
        "consts.lsc",
        "const second_a = 7\n\nfn tagged() -> str: second_a.text()\n",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]\n  ranked = ps.sortedWith(((_, second_a2), (_, second_b)) => second_b.compare(second_a2))\n  (top, _) = ranked.get(0) ?: (\"\", 0)\n  _ <= log.out(top + tagged())\n",
        "c7\n",
    );
}

/// `tuple-param-parts` beside a sibling's `const first_a`: the part takes
/// `first_a2`.
#[test]
fn lsc_fix_destructures_a_tuple_parameter_past_a_sibling_files_item() {
    module_fixes(
        "module-param",
        "tuple-param-parts",
        "fn cmp(a: (str, int), b: (str, int)) -> Ordering:\n  if a.1 != b.1:\n    return b.1.compare(a.1)\n  a.0.compare(b.0)\n\nfn main[log]():\n  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]\n  s = ps.sortedWith((x, y) => cmp(x, y))\n  (top, _) = s.get(1) ?: (\"\", 0)\n  _ <= log.out(top + mark())\n",
        "consts.lsc",
        "const first_a = \"?\"\n\nfn mark() -> str: first_a\n",
        "fn cmp(a: (str, int), b: (str, int)) -> Ordering:\n  (first_a2, second_a) = a\n  (first_b, second_b) = b\n  if second_a != second_b:\n    return second_b.compare(second_a)\n  first_a2.compare(first_b)\n\nfn main[log]():\n  ps = [(\"b\", 2), (\"a\", 2), (\"c\", 5)]\n  s = ps.sortedWith((x, y) => cmp(x, y))\n  (top, _) = s.get(1) ?: (\"\", 0)\n  _ <= log.out(top + mark())\n",
        "a?\n",
    );
}

/// The same past a run that stops before it writes a file: the sibling's
/// `struct A` names a type no file declares, so the module's check fails
/// outside every function, and the source-level rewrites are written in
/// the named sources past that stop (fix_past_stop.lsc, `fxPastStop`).
/// There too a part skips the sibling's `fn first()`: `first_l`. The error
/// stays, and `lsc fix` exits 1.
#[test]
fn lsc_fix_takes_a_closures_part_past_a_sibling_files_item_past_a_stop() {
    let before = "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(l => l.0)\n  _ <= log.out(shout(names.join(\",\")))\n";
    let sibling =
        "struct A:\n  b: Nope\n\nfn first() -> str: \"!\"\n\nfn shout(s: str) -> str: s + first()\n";
    let dir = workspace("module-past-stop", before);
    std::fs::write(dir.join("names.lsc"), sibling).unwrap();
    let fix = lsc(&dir, &["fix", "."]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert_eq!(fix.status.code(), Some(1), "{said}");
    assert!(said.contains("unknown type `Nope`"), "{said}");
    assert!(said.contains("closure-tuple-parts"), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(((first_l, _)) => first_l)\n  _ <= log.out(shout(names.join(\",\")))\n",
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("names.lsc")).unwrap(), sibling, "{said}");
}

/// Past a load stop, only native sources contribute collision names, as
/// on the full fix route. A native variant is read-only context; JS, DOM
/// and Node variants on both sides of main contribute no names or lexer
/// failures, and no target-marked file is rewritten.
#[test]
fn lsc_fix_past_stop_uses_only_native_variant_collision_context() {
    let before = "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(l => l.0)\n  _ <= log.out(names.join(\",\"))\n";
    let after = "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(((first_l, _)) => first_l)\n  _ <= log.out(names.join(\",\"))\n";
    for (name, variants) in [
        (
            "module-past-stop-target-names",
            [
                ("a.js.lsc", "const first_l = 7\n"),
                ("z.dom.lsc", "const first_l2 = 8\n"),
                ("zz.node.lsc", "const first_l3 = 9\n"),
            ],
        ),
        (
            "module-past-stop-target-unlexed",
            [
                ("a.node.lsc", "const first_l = \"unterminated\n"),
                ("b.dom.lsc", "const first_l2 = \"unterminated\n"),
                ("z.js.lsc", "const first_l3 = \"unterminated\n"),
            ],
        ),
    ] {
        let dir = workspace(name, before);
        let native = "fn first() -> str: \"!\"\n";
        let stop = "struct A:\n  b: Nope\n";
        std::fs::write(dir.join("c.native.lsc"), native).unwrap();
        std::fs::write(dir.join("stop.lsc"), stop).unwrap();
        for (file, source) in variants {
            std::fs::write(dir.join(file), source).unwrap();
        }
        let fix = lsc(&dir, &["fix", "."]);
        let said = text(&fix.stdout) + &text(&fix.stderr);
        assert_eq!(fix.status.code(), Some(1), "{name}: {said}");
        assert!(said.contains("unknown type `Nope`"), "{name}: {said}");
        assert!(said.contains("closure-tuple-parts"), "{name}: {said}");
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}: {said}");
        assert_eq!(std::fs::read_to_string(dir.join("c.native.lsc")).unwrap(), native);
        assert_eq!(std::fs::read_to_string(dir.join("stop.lsc")).unwrap(), stop);
        for (file, source) in variants {
            assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), source, "{name}: {file}");
        }
    }
}

/// A package's module that its root does not reach, which `lsc fix .`
/// fixes on its own route (fix_unreached.lsc, `fxUnreachedModules`): its
/// part skips the name its sibling file's `fn first()` writes, as on the
/// other routes, and takes `first_l`.
#[test]
fn lsc_fix_takes_a_closures_part_past_a_sibling_files_item_in_an_unreached_module() {
    let main = "fn main[log]():\n  _ <= log.out(\"hi\")\n";
    let dir = workspace("module-unreached", main);
    std::fs::write(
        dir.join("package.lsc"),
        "Package(name: \"demo/app\", version: \"0.1.0\", capabilities: [log])\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    let before = "pub fn names(ps: List<(str, int)>) -> List<str>:\n  ps.map(l => l.0)\n";
    let sibling = "fn first() -> str: \"!\"\n\npub fn shout(s: str) -> str: s + first()\n";
    std::fs::write(dir.join("lib/a.lsc"), before).unwrap();
    std::fs::write(dir.join("lib/b.lsc"), sibling).unwrap();
    let fix = lsc(&dir, &["fix", "."]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert!(said.contains("closure-tuple-parts"), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lib/a.lsc")).unwrap(),
        "pub fn names(ps: List<(str, int)>) -> List<str>:\n  ps.map(((first_l, _)) => first_l)\n",
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("lib/b.lsc")).unwrap(), sibling, "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), main, "{said}");
}

/// A sibling that does not lex leaves no name of its own known, so past
/// the stop its load makes (fix_past_stop.lsc) the rule refuses rather
/// than fall back to the file's own names (`fxTakenNames`): `main.lsc`
/// keeps `l => l.0` and the rule is not named. The load stands aside
/// ("an error as lsc loads a program for `lsc fix`"), which lsc started
/// as `lsc` gives as its error with status 1, and the compiler that
/// `LSC_TEST_COMPILER` names, as our CI's runs set it, as its stand-aside
/// line with status 2 (front.lsc, `asideIsError`).
#[test]
fn lsc_fix_leaves_a_closures_parts_beside_a_sibling_that_does_not_lex() {
    let before = "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  names = ps.map(l => l.0)\n  _ <= log.out(shout(names.join(\",\")))\n";
    let sibling = "fn first() -> str: \"!\n\nfn shout(s: str) -> str: s + first()\n";
    let dir = workspace("module-sibling-unlexed", before);
    std::fs::write(dir.join("names.lsc"), sibling).unwrap();
    let fix = lsc(&dir, &["fix", "."]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(matches!(fix.status.code(), Some(1) | Some(2)), "{said}");
    assert!(said.contains("stands aside") || said.contains("does not support"), "no stand-aside: {said}");
    assert!(!said.contains("closure-tuple-parts"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), before, "{said}");
}

/// `tuple-var-parts` (compiler/lsc2/fix_tuple_vars.lsc): a loop variable
/// read only by parts, in a call argument, a condition and an f-string's
/// `${...}`, is destructured in the loop's head, a name for each part
/// up to the highest read and `_` for one not read; a variable bound with
/// or without `let` is destructured at its binding, `now x = result.0`
/// among its reads. The program then runs.
#[test]
fn lsc_fix_destructures_a_variable_read_only_by_parts() {
    fixes(
        "var-loop",
        "tuple-var-parts",
        "fn main[log]():
  pairs = [(\"a\", 1), (\"b\", 2)]
  for t in pairs:
    if t.1 > 1: _ <= log.out(t.0)
    _ <= log.out(f'${t.0} ${t.1}')
",
        "fn main[log]():
  pairs = [(\"a\", 1), (\"b\", 2)]
  for (first_t, second_t) in pairs:
    if second_t > 1: _ <= log.out(first_t)
    _ <= log.out(f'${first_t} ${second_t}')
",
        "a 1\nb\nb 2\n",
    );
    fixes(
        "var-bind",
        "tuple-var-parts",
        "fn date() -> (int, int, int): (2026, 11, 26)

fn total(y: int, m: int, d: int) -> int: y.add(m, saturate).add(d, saturate)

fn main[log]():
  d1 = date()
  days = total(d1.0, d1.1, d1.2)
  let d2 = date()
  _ <= log.out(f'${days} ${d2.2}')
",
        "fn date() -> (int, int, int): (2026, 11, 26)

fn total(y: int, m: int, d: int) -> int: y.add(m, saturate).add(d, saturate)

fn main[log]():
  (first_d1, second_d1, third_d1) = date()
  days = total(first_d1, second_d1, third_d1)
  (_, _, third_d2) = date()
  _ <= log.out(f'${days} ${third_d2}')
",
        "2063 26\n",
    );
    fixes(
        "var-now",
        "tuple-var-parts",
        "fn step(n: int) -> (int, str): (n.add(1, saturate), \"s\")

fn main[log]():
  mut count = 0
  result = step(count)
  now count = result.0
  _ <= log.out(f'${count} ${result.1}')
",
        "fn step(n: int) -> (int, str): (n.add(1, saturate), \"s\")

fn main[log]():
  let count = 0
  (first_result, second_result) = step(count)
  now count = first_result
  _ <= log.out(f'${count} ${second_result}')
",
        "1 s\n",
    );
}

/// The pattern has every part of the tuple, which may be more than the
/// highest one read, where the file shows how many: a binding of a tuple
/// literal, `t = ("a", 1, true)` read as `t.0`, is
/// `(first_t, _, _) = ("a", 1, true)`; a call of the file's function
/// declared `-> (str, int, bool)` read as `t.0` and `t.1` gets three names;
/// and a loop over a name declared `List<(str, int, bool)>` gets three.
#[test]
fn lsc_fix_gives_a_bound_tuple_literal_its_parts() {
    fixes(
        "var-literal",
        "tuple-var-parts",
        "fn main[log]():\n  t = (\"a\", 1, true)\n  _ <= log.out(t.0)\n",
        "fn main[log]():\n  (first_t, _, _) = (\"a\", 1, true)\n  _ <= log.out(first_t)\n",
        "a\n",
    );
    fixes(
        "var-call-wider",
        "tuple-var-parts",
        "fn triple() -> (str, int, bool): (\"a\", 1, true)\n\nfn main[log]():\n  t = triple()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn triple() -> (str, int, bool): (\"a\", 1, true)\n\nfn main[log]():\n  (first_t, second_t, _) = triple()\n  _ <= log.out(f'${first_t} ${second_t}')\n",
        "a 1\n",
    );
    fixes(
        "var-list-typed-wider",
        "tuple-var-parts",
        "fn main[log]():\n  rows: List<(str, int, bool)> = [(\"a\", 1, true)]\n  for t in rows:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  rows: List<(str, int, bool)> = [(\"a\", 1, true)]\n  for (first_t, second_t, _) in rows:\n    _ <= log.out(f'${first_t} ${second_t}')\n",
        "a 1\n",
    );
}

/// A tuple whose size the file does not show is left as it is: the highest
/// part read does not show how many there are, the language has no rest
/// pattern, and a pattern of the wrong size would be a check error `lsc fix`
/// wrote. The guard that puts back a file a fix gave a new error is
/// not on main, so the rule refuses rather than rely on it. Here a loop over
/// a call's list of 3-tuples, read only as `t.0` and `t.1`, is left; the
/// control, a loop over a list literal of the same tuples, is fixed with
/// three names. A loop over a name is left where any declaration of that
/// name in the file, in any function, shows no size or another one.
#[test]
fn lsc_fix_leaves_a_tuple_whose_size_the_file_does_not_show() {
    refuses(
        "var-size-unknown",
        "tuple-var-parts",
        "fn rows() -> List<(str, int, bool)>: [(\"a\", 1, true)]\n\nfn main[log]():\n  for t in rows():\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  rows = [(\"a\", 1, true)]\n  for t in rows:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    // Here `main` declares `rows: List<(str, int)>`, and another function
    // declares a `rows` in each way that shows no size (`fxNameSizes`):
    // the declarations of `main` alone show the size. (Before this branch
    // every declaration of the name in the file counted, and each of these
    // kept the error; the same function's two declarations still do, below.)
    let main = "fn main[log]():\n  rows: List<(str, int)> = [(\"a\", 1)]\n  for t in rows:\n    _ <= log.out(t.0)\n\n";
    for (name, other) in [
        (
            "decl-for-two-names",
            "fn other[log](m: Map<str, List<(str, int, bool)>>):\n  for k, rows in m:\n    _ <= log.out(k)\n",
        ),
        (
            "decl-for-name",
            "fn other[log](g: List<List<(str, int, bool)>>):\n  for rows in g:\n    _ <= log.out(\"x\")\n",
        ),
        (
            "decl-for-pattern",
            "fn other[log](g: List<(int, List<(str, int, bool)>)>):\n  for (n, rows) in g:\n    _ <= log.out(\"x\")\n",
        ),
        (
            "decl-walrus",
            "fn load() -> List<(str, int, bool)>: [(\"a\", 1, true)]\n\nfn other[log]():\n  if (rows := load()) and true:\n    _ <= log.out(\"x\")\n",
        ),
        (
            "decl-receive",
            "fn other[log](ch: Channel<List<(str, int, bool)>>):\n  if rows <:= ch.receive():\n    _ <= log.out(\"x\")\n",
        ),
        (
            "decl-closure-param",
            "fn other(g: List<List<(str, int, bool)>>) -> List<int>: g.map(rows => rows.length())\n",
        ),
        (
            "decl-closure-params",
            "fn other(m: Map<str, List<(str, int, bool)>>) -> int:\n  m.each(): (k, rows) =>\n    pass\n  0\n",
        ),
        (
            "decl-pattern",
            "fn two() -> (int, List<(str, int, bool)>): (1, [(\"a\", 1, true)])\n\nfn other() -> int:\n  (n, rows) = two()\n  n\n",
        ),
        (
            "decl-binding-call",
            "fn load() -> List<(str, int, bool)>: [(\"a\", 1, true)]\n\nfn other() -> int:\n  rows = load()\n  rows.length()\n",
        ),
        ("decl-other-type", "fn other(rows: Rows) -> int: 1\n"),
        ("decl-list-union", "fn other(rows: List<(str, int) | null>) -> int: 1\n"),
        ("decl-one-part", "fn other(rows: List<(int)>) -> int: 1\n"),
        ("decl-other-size", "fn other(rows: List<(str, int, bool)>) -> int: rows.length()\n"),
        (
            "decl-wait",
            "fn fetchRows[task]() -> List<(str, int, bool)>: [(\"a\", 1, true)]\n\nfn other[task]() -> int:\n  rows <= fetchRows()\n  rows.length()\n",
        ),
        (
            "decl-wait-pattern",
            "fn fetchTwo[task]() -> (int, List<(str, int, bool)>): (1, [(\"a\", 1, true)])\n\nfn other[task]() -> int:\n  (n, rows) <= fetchTwo()\n  n\n",
        ),
        ("decl-whole-statement", "fn other() -> List<(str, int, bool)>:\n  rows\n"),
    ] {
        // A name a function declares is that function's, so another
        // function's `rows` of any shape no longer hides the size
        // (`fxNameSizes` reads the declarations of the function first).
        let dir = workspace(&format!("var-size-{name}"), &format!("{main}{other}"));
        lsc(&dir, &["fix", "main.lsc"]);
        let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        assert!(after.contains("for (first_t, _) in rows:"), "{name}: {after}");
    }
    // A module's constant of the name is not another function's: it is
    // in every function's scope, so it still counts.
    refuses(
        "var-size-decl-const",
        "tuple-var-parts",
        &format!("{main}const rows: List<(str, int, bool)> = [(\"a\", 1, true)]\n"),
        &format!("{main}const rs: List<(str, int, bool)> = [(\"a\", 1, true)]\n"),
    );
    // The language lead's two conditions on the per-function reading: the
    // function's own declarations of two sizes (bindings in two branches)
    // refuse, rather than pick one; and where the function declares none,
    // the file's declarations of more than one size refuse too.
    refuses(
        "var-size-two-branches",
        "tuple-var-parts",
        "fn main[log]():\n  if true:\n    rows = [(\"a\", 1)]\n    for t in rows:\n      _ <= log.out(t.0)\n  else:\n    rows = [(\"b\", 2, true)]\n    _ <= log.out(rows.length().text())\n",
        "fn main[log]():\n  if true:\n    rows = [(\"a\", 1)]\n    for t in rows:\n      _ <= log.out(t.0)\n  else:\n    rows = [(\"b\", 2)]\n    _ <= log.out(rows.length().text())\n",
    );
    refuses(
        "var-size-file-two-sizes",
        "tuple-var-parts",
        "const rows: List<(str, int)> = [(\"a\", 1)]\n\nfn other[log]():\n  rows: List<(str, int, bool)> = [(\"b\", 2, true)]\n  _ <= log.out(rows.length().text())\n\nfn main[log]():\n  for t in rows:\n    _ <= log.out(t.0)\n",
        "const rows: List<(str, int)> = [(\"a\", 1)]\n\nfn other[log]():\n  rows: List<(str, int)> = [(\"b\", 2)]\n  _ <= log.out(rows.length().text())\n\nfn main[log]():\n  for t in rows:\n    _ <= log.out(t.0)\n",
    );
    refuses(
        "var-size-binding-without-one",
        "tuple-var-parts",
        "fn load() -> List<(str, int)>: [(\"a\", 1)]\nfn main[log]():\n  rows: List<(str, int)> = [(\"a\", 1)]\n  now rows = load()\n  for t in rows:\n    _ <= log.out(t.0)\n",
        "fn load() -> List<(str, int)>: [(\"a\", 1)]\nfn main[log]():\n  rows: List<(str, int)> = [(\"a\", 1)]\n  now rows = rows.reversed()\n  for t in rows:\n    _ <= log.out(t.0)\n",
    );
}

/// A label of a call's or a struct literal's argument, `Row(rows: rows)` or
/// `f(rows: rows)`, declares nothing, so the loop over `rows` is fixed
/// (the name after the `:` reads it like any other); a function's
/// parameter of another size, `fn other(rows: List<(str, int, bool)>)`, is
/// still a declaration, and refuses. A label on a line of its own in a
/// multi-line argument list is the same.
#[test]
fn lsc_fix_reads_a_calls_label_as_no_declaration() {
    let head = "struct Row:\n  n: int\n  rows: List<(str, int)>\n\nfn count(rows: List<(str, int)>) -> int: rows.length()\n\n";
    let body = "fn main[log]():\n  rows = [(\"a\", 1), (\"b\", 2)]\n";
    for (name, call) in [
        ("label-struct", "  r = Row(n: 1, rows: rows)\n  n = count(rows: rows)\n"),
        ("label-lines", "  r = Row(\n    rows: rows\n    n: 1\n  )\n  n = count(\n    rows: rows\n  )\n"),
        // A label that is not the first, on its own line: the token before
        // it is the last argument's value, not `(` or `,`.
        (
            "label-lines-later",
            "  r = Row(\n    n: 1\n    rows: rows\n  )\n  n = count(\n    rows: rows\n  )\n",
        ),
    ] {
        fixes(
            name,
            "tuple-var-parts",
            &format!(
                "{head}{body}{call}  for t in rows:\n    _ <= log.out(f'${{t.0}} ${{n}}')\n  _ <= log.out(r.rows.length().text())\n"
            ),
            &format!(
                "{head}{body}{call}  for (first_t, _) in rows:\n    _ <= log.out(f'${{first_t}} ${{n}}')\n  _ <= log.out(r.rows.length().text())\n"
            ),
            "a 2\nb 2\n2\n",
        );
    }
    // A function's parameter is a declaration with its written size: the
    // loop in that function gets every part of it, even with a call's label
    // of the name beside it. (Another function's parameter of the name no
    // longer counts: sizes are read in the loop's own function first.)
    let count = "fn count(rows: List<(str, int, bool)>) -> int: rows.length()\n\n";
    let body = "  n = count(rows: rows)\n  for t in rows:\n    _ <= log.out(f'${t.0} ${n}')\n\n";
    let fixed =
        "  n = count(rows: rows)\n  for (first_t, _, _) in rows:\n    _ <= log.out(f'${first_t} ${n}')\n\n";
    for (name, sig, call) in [
        ("param", "fn show[log](rows: List<(str, int, bool)>):\n", "show([(\"a\", 1, true)])"),
        (
            "param-later",
            "fn show[log](k: int, rows: List<(str, int, bool)>):\n",
            "show(1, [(\"a\", 1, true)])",
        ),
        (
            "param-lines-later",
            "fn show[log](\n  k: int\n  rows: List<(str, int, bool)>\n):\n",
            "show(1, [(\"a\", 1, true)])",
        ),
    ] {
        let main = format!("fn main[log]():\n  await {call}\n");
        fixes(
            &format!("label-{name}"),
            "tuple-var-parts",
            &format!("{count}{sig}{body}{main}"),
            &format!("{count}{sig}{fixed}{main}"),
            "a 1\n",
        );
    }
}

/// A multi-line f-string in a binding's scope whose `${...}` expression
/// starts a later line left of the binding's indent does not end the
/// scope: the `${t.1}` after the line break is read too, so the binding is
/// destructured and the program runs.
#[test]
fn lsc_fix_keeps_a_scope_over_a_multiline_strings_expressions() {
    fixes(
        "scope-multiline-string",
        "tuple-var-parts",
        "fn main[log]():\n  for n in [1, 2]:\n    t = (\"a\", n)\n    _ <= log.out(f'\nx ${t.0}\n${t.1.text()}\n')\n",
        "fn main[log]():\n  for n in [1, 2]:\n    (first_t, second_t) = (\"a\", n)\n    _ <= log.out(f'\nx ${first_t}\n${second_t.text()}\n')\n",
        "x a\n1\nx a\n2\n",
    );
}

/// A name that starts a `${...}` expression on a later line of a
/// multi-line string is not a line's first token, though its line is past
/// the string token's (which holds the line the string opens on). So `xs`
/// in `${xs == ys}` is a read of the list, the loop over it shows its size,
/// and `t` is destructured; reading the line comparison as "starts its
/// line" took `xs` for a statement that begins with the name and left the
/// size unshown.
#[test]
fn lsc_fix_does_not_take_a_name_in_a_multiline_strings_expression_for_a_line_start() {
    fixes(
        "starts-line-multiline-string",
        "tuple-var-parts",
        "fn main[log]():\n  xs = [(\"a\", 1), (\"b\", 2)]\n  ys = [(\"a\", 1)]\n  _ <= log.out(f'\nsame ${xs == ys}\n')\n  for t in xs:\n    _ <= log.out(t.0)\n",
        "fn main[log]():\n  xs = [(\"a\", 1), (\"b\", 2)]\n  ys = [(\"a\", 1)]\n  _ <= log.out(f'\nsame ${xs == ys}\n')\n  for (first_t, _) in xs:\n    _ <= log.out(first_t)\n",
        "same false\na\nb\n",
    );
}

/// A scope is the loop's body or the binding's block: two loops of the same
/// variable name are each destructured; and a use of the name whole in another loop, outside the
/// scope, does not stop the rule. The program then runs.
#[test]
fn lsc_fix_scopes_a_variable_to_its_loop_or_block() {
    fixes(
        "var-scopes",
        "tuple-var-parts",
        "fn main[log]():
  pairs = [(\"a\", 1), (\"b\", 2)]
  mut kept: List<(str, int)> = []
  for t in pairs:
    now kept.push(t)
  for t in pairs:
    _ <= log.out(t.0)
  for t in pairs:
    _ <= log.out(t.1.text())
  _ <= log.out(kept.length().text())
",
        "fn main[log]():
  pairs = [(\"a\", 1), (\"b\", 2)]
  mut kept: List<(str, int)> = []
  for t in pairs:
    now kept.push(t)
  for (first_t, _) in pairs:
    _ <= log.out(first_t)
  for (_, second_t) in pairs:
    _ <= log.out(second_t.text())
  _ <= log.out(kept.length().text())
",
        "a\nb\n1\n2\n2\n",
    );
}

/// The variables `tuple-var-parts` cannot prove are read only by parts, each
/// beside the control with the refused detail changed, which it fixes: the
/// name passed whole, compared, reassigned with `now`, captured whole by a
/// closure, read with `?.`, read as a part of a part, declared `mut` or with
/// a type, or named by a closure's parameter or a label inside the scope;
/// read whole inside an f-string; a `for` head that does not start its
/// line, or with two names; a name bound with `<:=`; a part past `.7`; a
/// bound literal with fewer parts than the highest read, or with a `<` or
/// `>` outside its inner brackets.
#[test]
fn lsc_fix_leaves_variables_it_cannot_prove_read_only_by_parts() {
    let control = "fn main[log]():\n  pairs = [(\"a\", 1)]\n  for t in pairs:\n    _ <= log.out(t.0)\n";
    refuses(
        "var-whole",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  mut kept: List<(str, int)> = []\n  for t in pairs:\n    _ <= log.out(t.0)\n    now kept.push(t)\n",
        control,
    );
    refuses(
        "var-compared",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  for t in pairs:\n    if t == (\"a\", 1): _ <= log.out(t.0)\n",
        control,
    );
    refuses(
        "var-reassigned",
        "tuple-var-parts",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  let t = pair()\n  now t = (\"b\", 2)\n  _ <= log.out(t.0)\n",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  let t = pair()\n  _ <= log.out(t.0)\n",
    );
    refuses(
        "var-captured",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  for t in pairs:\n    shown = [1].map(n => (t, n))\n    _ <= log.out(t.0)\n",
        control,
    );
    refuses(
        "var-mut-binding",
        "tuple-var-parts",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  mut t = pair()\n  _ <= log.out(t.0)\n",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t = pair()\n  _ <= log.out(t.0)\n",
    );
    refuses(
        "var-typed-binding",
        "tuple-var-parts",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t: (str, int) = pair()\n  _ <= log.out(t.0)\n",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t = pair()\n  _ <= log.out(t.0)\n",
    );
    refuses(
        "var-closure-param-of-its-name",
        "tuple-var-parts",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t = pair()\n  ns = [1].map(t => t + 1)\n  _ <= log.out(t.0)\n",
        "fn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t = pair()\n  ns = [1].map(n => n + 1)\n  _ <= log.out(t.0)\n",
    );
    refuses(
        "var-label",
        "tuple-var-parts",
        "struct Box:\n  t: int\n\nfn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t = pair()\n  b = Box(t: 1)\n  _ <= log.out(t.0)\n",
        "struct Box:\n  n: int\n\nfn pair() -> (str, int): (\"a\", 1)\n\nfn main[log]():\n  t = pair()\n  b = Box(n: 1)\n  _ <= log.out(t.0)\n",
    );
    refuses(
        "var-optional-read",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  for t in pairs:\n    _ <= log.out(t.0)\n    _ <= log.out(t?.1.text())\n",
        control,
    );
    refuses(
        "var-part-of-part",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [((\"a\", 1), 2)]\n  for t in pairs:\n    _ <= log.out(t.0.0)\n",
        control,
    );
    refuses(
        "var-whole-in-fstring",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  for t in pairs:\n    _ <= log.out(f'${t} ${t.0}')\n",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  for t in pairs:\n    _ <= log.out(f'${t.1} ${t.0}')\n",
    );
    refuses(
        "var-for-not-starting-its-line",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  if true: for t in pairs: _ <= log.out(t.0)\n",
        "fn main[log]():\n  pairs = [(\"a\", 1)]\n  if true:\n    for t in pairs: _ <= log.out(t.0)\n",
    );
    refuses(
        "var-for-two-names",
        "tuple-var-parts",
        "fn main[log]():\n  m: Map<str, (str, int)> = Map()\n  for k, v in m:\n    _ <= log.out(v.0)\n",
        "fn main[log]():\n  m: List<(str, int)> = []\n  for v in m:\n    _ <= log.out(v.0)\n",
    );
    refuses(
        "var-receive-bind",
        "tuple-var-parts",
        "fn main[log]():\n  ch = Channel<(str, int)>(capacity: 1)\n  if t <:= ch.receive():\n    _ <= log.out(t.0)\n",
        "fn main[log]():\n  t = (\"a\", 1)\n  if true:\n    _ <= log.out(t.0)\n",
    );
    refuses(
        "var-part-past-the-eighth",
        "tuple-var-parts",
        "fn eight() -> (int, int, int, int, int, int, int, int): (1, 2, 3, 4, 5, 6, 7, 8)\n\nfn main[log]():\n  t = eight()\n  _ <= log.out(f'${t.0} ${t.8}')\n",
        "fn eight() -> (int, int, int, int, int, int, int, int): (1, 2, 3, 4, 5, 6, 7, 8)\n\nfn main[log]():\n  t = eight()\n  _ <= log.out(f'${t.0} ${t.7}')\n",
    );
    refuses(
        "var-literal-fewer-parts",
        "tuple-var-parts",
        "fn main[log]():\n  t = (\"a\", 1)\n  _ <= log.out(f'${t.0} ${t.2}')\n",
        "fn main[log]():\n  t = (\"a\", 1)\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    // A `<` or `>` in a bound literal may be a comparison or a type's
    // arguments, so its commas do not show the size (`fxValueSize`).
    refuses(
        "var-literal-comparison",
        "tuple-var-parts",
        "fn main[log]():\n  n = 2\n  t = (n < 3, n)\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  n = 2\n  t = (n == 3, n)\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "var-literal-comparisons",
        "tuple-var-parts",
        "fn main[log]():\n  n = 2\n  t = (n < 3, n > 1, n)\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  n = 2\n  t = (n == 3, n != 1, n)\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
}

/// What the file shows about a tuple's size, read a step further (the 19
/// rows of a tuning run that the rule left on the first head): a
/// loop over a name or a call chain whose elements are its receiver's,
/// `xs = ys.reversed()` or `out = out.slice(0, n) ?: []`; over a `map` whose
/// closure's body is a tuple literal (the closure gives the elements, not
/// the receiver); a method of a type the file declares, `p = s.pair()`; and
/// the library's `"k=v".cut("=")`. Each is fixed with a pattern of the
/// size the file shows, and the program runs.
#[test]
fn lsc_fix_reads_a_tuples_size_through_list_methods_and_methods_of_the_files_types() {
    fixes(
        "size-keeps-rebind",
        "tuple-var-parts",
        "fn main[log]():\n  mut pairs: List<(str, int, bool)> = []\n  now pairs.push((\"a\", 1, true))\n  now pairs.push((\"b\", 2, false))\n  rev = pairs.reversed()\n  for t in rev:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  mut pairs: List<(str, int, bool)> = []\n  now pairs.push((\"a\", 1, true))\n  now pairs.push((\"b\", 2, false))\n  rev = pairs.reversed()\n  for (first_t, second_t, _) in rev:\n    _ <= log.out(f'${first_t} ${second_t}')\n",
        "b 2\na 1\n",
    );
    fixes(
        "size-keeps-head-chain",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false), (\"c\", 3, true)]\n  for t in pairs.reversed().take(2):\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false), (\"c\", 3, true)]\n  for (first_t, second_t, _) in pairs.reversed().take(2):\n    _ <= log.out(f'${first_t} ${second_t}')\n",
        "c 3\nb 2\n",
    );
    fixes(
        "size-keeps-self-rebind",
        "tuple-var-parts",
        "fn main[log]():\n  let mut out: List<(int, str, bool)> = [(1, \"a\", true), (2, \"b\", false)]\n  now out = out.reversed()\n  for t in out:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  let mut out: List<(int, str, bool)> = [(1, \"a\", true), (2, \"b\", false)]\n  now out = out.reversed()\n  for (first_t, second_t, _) in out:\n    _ <= log.out(f'${first_t} ${second_t}')\n",
        "2 b\n1 a\n",
    );
    fixes(
        "size-keeps-slice-or-empty",
        "tuple-var-parts",
        "fn main[log]():\n  let mut rows: List<(int, str, bool)> = [(1, \"a\", true), (2, \"b\", false)]\n  now rows = rows.slice(0, 1) ?: []\n  for t in rows:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  let mut rows: List<(int, str, bool)> = [(1, \"a\", true), (2, \"b\", false)]\n  now rows = rows.slice(0, 1) ?: []\n  for (first_t, second_t, _) in rows:\n    _ <= log.out(f'${first_t} ${second_t}')\n",
        "1 a\n",
    );
    fixes(
        "size-map-literal-head",
        "tuple-var-parts",
        "fn main[log]():\n  words = [\"b\", \"a\"]\n  for t in words.map(w => (w, w.length())).reversed():\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  words = [\"b\", \"a\"]\n  for (first_t, second_t) in words.map(w => (w, w.length())).reversed():\n    _ <= log.out(f'${first_t} ${second_t}')\n",
        "a 1\nb 1\n",
    );
    fixes(
        "size-map-literal-is-the-closures-size",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false)]\n  wide = pairs.map(p => (p, 1))\n  for t in wide:\n    _ <= log.out(f'${t.1}')\n",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false)]\n  wide = pairs.map(p => (p, 1))\n  for (_, second_t) in wide:\n    _ <= log.out(f'${second_t}')\n",
        "1\n1\n",
    );
    fixes(
        "size-method-of-own-type",
        "tuple-var-parts",
        "struct Scanner:\n  text: str\n\n  fn new(text: str) -> Scanner: Self(text: text)\n\n  fn pair(self) -> (str, int, bool): (self.text, 1, true)\n\n  fn first(self) -> str:\n    p = self.pair()\n    p.0\n\nfn main[log]():\n  s = Scanner.new(\"x\")\n  t = s.pair()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "struct Scanner:\n  text: str\n\n  fn new(text: str) -> Scanner: Self(text: text)\n\n  fn pair(self) -> (str, int, bool): (self.text, 1, true)\n\n  fn first(self) -> str:\n    (first_p, _, _) = self.pair()\n    first_p\n\nfn main[log]():\n  s = Scanner.new(\"x\")\n  (first_t, second_t, _) = s.pair()\n  _ <= log.out(f'${first_t} ${second_t}')\n",
        "x 1\n",
    );
    fixes(
        "size-cut-or-return",
        "tuple-var-parts",
        "fn main[log]():\n  t = \"k=v\".cut(\"=\") ?: return\n  _ <= log.out(f'${t.1}${t.0}')\n",
        "fn main[log]():\n  (first_t, second_t) = \"k=v\".cut(\"=\") ?: return\n  _ <= log.out(f'${second_t}${first_t}')\n",
        "vk\n",
    );
}

/// The neighbours of those shapes that show no size, each beside a control
/// that is fixed: a `map` that is not a tuple literal, `enumerate` (the
/// receiver's tuples are not the result's), a receiver that is a call's
/// result, a chain of names that returns to itself, a function of the file
/// named like the chain's method, a method declared on two types, a
/// receiver that is not a value of the file's types (a method of the file's
/// type named like a library method does not make a string's), and a `cut`
/// the file declares or whose receiver is a name.
#[test]
fn lsc_fix_leaves_a_tuple_size_it_can_only_guess_through_a_chain_or_a_method() {
    refuses(
        "size-map-not-a-literal",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false)]\n  same = pairs.map(p => p)\n  for t in same:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false)]\n  same = pairs.reversed()\n  for t in same:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-method-element-changing",
        "tuple-var-parts",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false)]\n  numbered = pairs.chunks(2)\n  for t in numbered:\n    _ <= log.out(f'${t.0}')\n",
        "fn main[log]():\n  pairs = [(\"a\", 1, true), (\"b\", 2, false)]\n  numbered = pairs.reversed()\n  for t in numbered:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-unknown-receiver-list",
        "tuple-var-parts",
        "fn load() -> List<(str, int, bool)>: [(\"a\", 1, true)]\n\nfn main[log]():\n  pairs = load()\n  rev = pairs.reversed()\n  for t in rev:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  pairs = [(\"a\", 1, true)]\n  rev = pairs.reversed()\n  for t in rev:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-chain-cycle",
        "tuple-var-parts",
        "fn main[log]():\n  let mut b: List<(int, str, bool)> = [(1, \"a\", true)]\n  a = b.reversed()\n  now b = a.reversed()\n  for t in a:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn main[log]():\n  let mut b: List<(int, str, bool)> = [(1, \"a\", true)]\n  a = b.reversed()\n  for t in a:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-chain-own-function-named-like-the-method",
        "tuple-var-parts",
        "fn filter(n: int) -> int: n\n\nfn main[log]():\n  pairs = [(\"a\", 1, true)]\n  kept = pairs.filter(p => true)\n  for t in kept:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
        "fn keep(n: int) -> int: n\n\nfn main[log]():\n  pairs = [(\"a\", 1, true)]\n  kept = pairs.filter(p => true)\n  for t in kept:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-method-of-two-types",
        "tuple-var-parts",
        "struct Scanner:\n  text: str\n\n  fn new(text: str) -> Scanner: Self(text: text)\n\n  fn pair(self) -> (str, int, bool): (self.text, 1, true)\n\nstruct Other:\n  n: int\n\n  fn pair(self) -> (str, int):\n    (\"o\", self.n)\n\nfn main[log]():\n  s = Scanner.new(\"x\")\n  t = s.pair()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "struct Scanner:\n  text: str\n\n  fn new(text: str) -> Scanner: Self(text: text)\n\n  fn pair(self) -> (str, int, bool): (self.text, 1, true)\n\nstruct Other:\n  n: int\n\n  fn pairOf(self) -> (str, int):\n    (\"o\", self.n)\n\nfn main[log]():\n  s = Scanner.new(\"x\")\n  t = s.pair()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-method-receiver-not-of-the-files-types",
        "tuple-var-parts",
        "struct Scanner:\n  text: str\n\n  fn new(text: str) -> Scanner: Self(text: text)\n\n  fn pair(self) -> (str, int, bool): (self.text, 1, true)\n\nfn make() -> Scanner: Scanner.new(\"x\")\n\nfn main[log]():\n  s = make()\n  t = s.pair()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "struct Scanner:\n  text: str\n\n  fn new(text: str) -> Scanner: Self(text: text)\n\n  fn pair(self) -> (str, int, bool): (self.text, 1, true)\n\nfn make() -> Scanner: Scanner.new(\"x\")\n\nfn main[log]():\n  s = Scanner.new(\"x\")\n  t = s.pair()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-method-name-of-a-library-method",
        "tuple-var-parts",
        "struct Table:\n  n: int\n\n  fn split(self) -> (str, int, bool): (\"o\", self.n, true)\n\nfn main[log]():\n  line = \"a,b\"\n  t = line.split(\",\")\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "struct Table:\n  n: int\n\n  fn split(self) -> (str, int, bool): (\"o\", self.n, true)\n\nfn main[log]():\n  line = Table(n: 1)\n  t = line.split()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    // A value that only starts with a struct literal or a call of the
    // file's `-> T` function is another value.
    refuses(
        "size-method-receiver-field-of-own-type",
        "tuple-var-parts",
        "struct Table:\n  label: str\n\n  fn split(self) -> (str, int, bool): (\"o\", 1, true)\n\nfn main[log]():\n  line = Table(label: \"a,b\").label\n  t = line.split(\",\")\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "struct Table:\n  label: str\n\n  fn split(self) -> (str, int, bool): (\"o\", 1, true)\n\nfn main[log]():\n  line = Table(label: \"a,b\")\n  t = line.split()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-method-receiver-after-constructor-call",
        "tuple-var-parts",
        "struct Parser:\n  text: str\n\n  fn new(x: str) -> Parser: Parser(text: x)\n\n  fn split(self) -> (str, int, bool): (\"o\", 1, true)\n\nfn main[log]():\n  p = Parser.new(\"a,b\").text\n  t = p.split(\",\")\n  _ <= log.out(f'${t.0} ${t.1}')\n",
        "struct Parser:\n  text: str\n\n  fn new(x: str) -> Parser: Parser(text: x)\n\n  fn split(self) -> (str, int, bool): (\"o\", 1, true)\n\nfn main[log]():\n  p = Parser.new(\"a,b\")\n  t = p.split()\n  _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    refuses(
        "size-cut-own-function",
        "tuple-var-parts",
        "fn cut(s: str) -> int: 1\n\nfn main[log]():\n  t = \"k=v\".cut(\"=\") ?: return\n  _ <= log.out(f'${t.1}${t.0}')\n",
        "fn cutter(s: str) -> int: 1\n\nfn main[log]():\n  t = \"k=v\".cut(\"=\") ?: return\n  _ <= log.out(f'${t.1}${t.0}')\n",
    );
    refuses(
        "size-cut-of-a-name",
        "tuple-var-parts",
        "fn main[log]():\n  s = \"k=v\"\n  t = s.cut(\"=\") ?: return\n  _ <= log.out(f'${t.1}${t.0}')\n",
        "fn main[log]():\n  t = \"k=v\".cut(\"=\") ?: return\n  _ <= log.out(f'${t.1}${t.0}')\n",
    );
}

/// `s.cut(sep)!` of a literal is what a model writes, and `!` is an error of
/// its own ("nothing to bubble": `cut` gives `null`, not an error): the rule
/// still writes the pattern its 2 parts show, so the `.0` error is gone and
/// the next error is that one. A typed empty list written as a constructor,
/// `List<(A, B, C)>()`, is another error `lsc fix` repairs (it is
/// `xs: List<(A, B, C)> = []`); with the loop over its reversed copy, the
/// loop is destructured with all three parts in the same run, and the
/// program runs.
#[test]
fn lsc_fix_writes_a_cut_with_a_bang_and_a_constructor_typed_list() {
    let dir = workspace(
        "size-cut-bang",
        "fn main():\n  let pair = \"k=v\".cut(\"=\")!\n  print(pair.0 + \" \" + pair.1)\n",
    );
    let _ = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("(first_pair, second_pair) = \"k=v\".cut(\"=\")!"), "{fixed}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(!said.contains("tuple parts are read by destructuring"), "{said}");
    assert!(said.contains("nothing to bubble"), "{said}");

    let dir = workspace(
        "size-constructor-typed",
        "fn main[log]():\n  mut pairs = List<(str, int, bool)>()\n  now pairs.push((\"a\", 1, true))\n  now pairs.push((\"b\", 2, false))\n  rev = pairs.reversed()\n  for t in rev:\n    _ <= log.out(f'${t.0} ${t.1}')\n",
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("for (first_t, second_t, _) in rev:"), "{fixed}");
    assert_eq!(ran(&dir), "b 2\na 1\n");
}

/// A closure's tuple has the size of what it runs over, not the highest
/// part it reads: a comparator over 3-tuples reads only `.0` and takes
/// three names (`lsc fix` once wrote two, "tuple destructuring needs 3
/// names, found 2"). The same through `map`, `filter` and `fold`'s element
/// parameter, each over a receiver whose tuples have the size the file
/// shows, and the program runs.
#[test]
fn lsc_fix_gives_a_closure_the_full_width_of_its_receivers_tuples() {
    fixes(
        "full-width",
        "closure-tuple-parts",
        "fn main[log]():
  pairs: List<(str, int, bool)> = [(\"b\", 2, true), (\"a\", 1, false)]
  sorted = pairs.sortedWith((x, y) => x.0.compare(y.0))
  for t in sorted:
    _ <= log.out(f'${t.0} ${t.1}')
",
        "fn main[log]():
  pairs: List<(str, int, bool)> = [(\"b\", 2, true), (\"a\", 1, false)]
  sorted = pairs.sortedWith(((first_x, _, _), (first_y, _, _)) => first_x.compare(first_y))
  for (first_t, second_t, _) in sorted:
    _ <= log.out(f'${first_t} ${second_t}')
",
        "a 1\nb 2\n",
    );
    fixes(
        "full-width-methods",
        "closure-tuple-parts",
        "fn main[log]():
  rows = [(\"b\", 2, true), (\"a\", 1, false)]
  names = rows.map(r => r.0)
  kept = rows.filter(r => r.1 > 1).length()
  total = rows.fold(0, (sum, r) => sum.add(r.1, saturate))
  top = rows.sortedBy(r => r.0).reversed().map(r => r.0)
  _ <= log.out(names.join(\"\") + kept.text() + total.text() + top.join(\"\"))
",
        "fn main[log]():
  rows = [(\"b\", 2, true), (\"a\", 1, false)]
  names = rows.map(((first, _, _)) => first)
  kept = rows.filter(((_, second, _)) => second > 1).length()
  total = rows.fold(0, (sum, (_, second_r, _)) => sum.add(second_r, saturate))
  top = rows.sortedBy(((first_r, _, _)) => first_r).reversed().map(((first_r2, _, _)) => first_r2)
  _ <= log.out(names.join(\"\") + kept.text() + total.text() + top.join(\"\"))
",
        "ba13ba\n",
    );
}

/// A closure whose receiver's tuple size the file does not show keeps its
/// error, each beside a control that is fixed: the receiver is a call's
/// result, a parameter with no tuple type, a list whose declarations
/// disagree, or a `map` whose closure does not give a tuple literal; a
/// `fold`'s total is not an element; a closure that is not the argument of
/// a List method has no receiver.
#[test]
fn lsc_fix_leaves_a_closure_whose_tuple_size_the_file_does_not_show() {
    let control = "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  ys = ps.sortedWith((a, b) => a.0.compare(b.0))\n  _ <= log.out(ys.length().text())\n";
    refuses(
        "size-call-result",
        "closure-tuple-parts",
        "fn load() -> List<(str, int, bool)>: [(\"b\", 2, true)]\n\nfn main[log]():\n  ys = load().sortedWith((a, b) => a.0.compare(b.0))\n  _ <= log.out(ys.length().text())\n",
        control,
    );
    refuses(
        "size-unknown-param",
        "closure-tuple-parts",
        "fn order(ps: List<Row>) -> List<Row>: ps.sortedWith((a, b) => a.0.compare(b.0))\n\nfn main[log]():\n  _ <= log.out(\"x\")\n",
        "fn order(ps: List<(str, int)>) -> List<(str, int)>: ps.sortedWith((a, b) => a.0.compare(b.0))\n\nfn main[log]():\n  _ <= log.out(\"x\")\n",
    );
    refuses(
        "size-disagreeing-declarations",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  ps = [(\"c\", 3, true)]\n  ys = ps.sortedWith((a, b) => a.0.compare(b.0))\n  _ <= log.out(ys.length().text())\n",
        control,
    );
    refuses(
        "size-map-unknown",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  ws = ps.map(p => p)\n  ys = ws.map(w => w.0)\n  _ <= log.out(ys.length().text())\n",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  ws = ps.map(p => (p, 1, 2))\n  ys = ws.map(w => w.0)\n  _ <= log.out(ys.length().text())\n",
    );
    refuses(
        "size-fold-total",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  best = ps.fold((\"\", 0), (top, p) => if p.1 > 0: (p.0, p.1) else: (top.0, top.1))\n  _ <= log.out(best.0)\n",
        control,
    );
    refuses(
        "size-no-receiver",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  key = p => p.0\n  ys = ps.map(key)\n  _ <= log.out(ys.length().text())\n",
        control,
    );
    // A size smaller than the part read is no size to write.
    refuses(
        "size-too-small",
        "closure-tuple-parts",
        "fn main[log]():\n  ps = [(\"b\", 2), (\"a\", 1)]\n  ys = ps.map(p => p.2)\n  _ <= log.out(ys.length().text())\n",
        "fn main[log]():\n  ps = [(\"b\", 2, true), (\"a\", 1, true)]\n  ys = ps.map(p => p.2)\n  _ <= log.out(ys.length().text())\n",
    );
}

/// `tuple-part-binds` takes its pattern's size from the tuple it binds, as
/// `closure-tuple-parts` does: `n = result.0` over a 3-tuple is
/// `(n, _, _) = result`, never `(n, _) = result`; where the file does not
/// show the size, the bind keeps its error (a `for` variable and a
/// variable read only by parts are then left to `tuple-var-parts`).
#[test]
fn lsc_fix_gives_a_bind_of_one_part_the_full_width_of_its_tuple() {
    fixes(
        "bind-full-width",
        "tuple-part-binds",
        "fn split(s: str) -> (str, str, int):
  (s, s + \"!\", 3)

fn main[log]():
  result = split(\"a\")
  n = result.0
  c = result.2
  let v = split(\"b\").1
  _ <= log.out(n + v + c.text())
",
        "fn split(s: str) -> (str, str, int):
  (s, s + \"!\", 3)

fn main[log]():
  result = split(\"a\")
  (n, _, c) = result
  (_, v, _) = split(\"b\")
  _ <= log.out(n + v + c.text())
",
        "ab!3\n",
    );
    refuses(
        "bind-size-unknown",
        "tuple-part-binds",
        "fn load() -> (str, int, bool):\n  (\"a\", 1, true)\n\nfn main[log]():\n  r = load()\n  kept = [r]\n  n = kept.get(0)!.0\n  _ <= log.out(n)\n",
        "fn load() -> (str, int):\n  (\"a\", 1)\n\nfn main[log]():\n  r = load()\n  kept = [r]\n  n = r.0\n  _ <= log.out(n)\n",
    );
}

/// `lsc fix` on `source` succeeds, the file then holds each of `needles`,
/// and the program prints `printed` (for a file other rules change as well,
/// where the whole text is not the point).
fn fixed_has(name: &str, source: &str, needles: &[&str], printed: &str) {
    let dir = workspace(name, source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{name}: {said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    for n in needles {
        assert!(after.contains(n), "{name}: no `{n}` in\n{after}");
    }
    assert_eq!(ran(&dir), printed, "{name}");
}

/// The library's `m.entries()`, `xs.enumerate()` and `xs.zip(ys)` are lists
/// of two-part tuples whatever they are called on: a closure over them, a
/// field's `p.ages.entries()` among them, takes two names. Beside it, a
/// function of the file named `entries` may be what the call is, so the
/// size is not shown.
#[test]
fn lsc_fix_reads_two_parts_from_entries_enumerate_and_zip() {
    fixes(
        "entries",
        "closure-tuple-parts",
        "struct People:
  ages: Map<str, int>

fn main[log]():
  mut ages = Map<str, int>()
  now ages[\"b\"] = 2
  now ages[\"a\"] = 1
  p = People(ages: ages)
  entries = ages.entries()
  ranked = entries.sortedWith((x, y) => x.0.compare(y.0))
  shown = p.ages.entries().map(e => e.0 + \"=\" + e.1.text()).join(\",\")
  ns = [3, 4]
  both = [\"x\", \"y\"].zip(ns).map(z => z.1)
  (top, _) = ranked.get(0) ?: (\"\", 0)
  _ <= log.out(shown + top + both.length().text())
",
        "struct People:
  ages: Map<str, int>

fn main[log]():
  mut ages = Map<str, int>()
  now ages[\"b\"] = 2
  now ages[\"a\"] = 1
  p = People(ages: ages)
  entries = ages.entries()
  ranked = entries.sortedWith(((first_x, _), (first_y, _)) => first_x.compare(first_y))
  shown = p.ages.entries().map(((first, second)) => first + \"=\" + second.text()).join(\",\")
  ns = [3, 4]
  both = [\"x\", \"y\"].zip(ns).map(((_, second_z)) => second_z)
  (top, _) = ranked.get(0) ?: (\"\", 0)
  _ <= log.out(shown + top + both.length().text())
",
        "b=2,a=1a2\n",
    );
    // A method of the file's own type named `entries` may be what the call
    // is: without the guard on a declared name (`fxFnDeclared`), the chain
    // `s.entries()` would read 2 parts and the closure would be written
    // two names wide over its 3-tuples.
    refuses(
        "entries-user-method",
        "closure-tuple-parts",
        "struct S:\n  n: int\n\n  fn entries(self) -> List<(str, int, bool)>: [(\"a\", self.n, true)]\n\nfn main[log]():\n  s = S(n: 1)\n  ys = s.entries().map(e => e.0)\n  _ <= log.out(ys.length().text())\n",
        "fn main[log]():\n  ages = Map<str, int>()\n  ys = ages.entries().map(e => e.0)\n  _ <= log.out(ys.length().text())\n",
    );
}

/// A list that starts empty and is filled by pushes shows the size of its
/// pushes where every push of the name in the file is a tuple literal of
/// one size; a push of two sizes or of a value that is no tuple literal
/// shows none.
#[test]
fn lsc_fix_reads_the_size_of_an_empty_list_from_its_pushes() {
    fixed_has(
        "pushes",
        "fn main[log]():
  counts = Map<str, int>()
  now counts[\"b\"] = 2
  now counts[\"a\"] = 1
  result = []
  for word, n in counts:
    now result.push((word, n, true))
  ranked = result.sortedWith((a, b) => a.0.compare(b.0))
  (top, _, _) = ranked.get(0) ?: (\"\", 0, false)
  _ <= log.out(top)
",
        &["sortedWith(((first_a, _, _), (first_b, _, _)) => first_a.compare(first_b))"],
        "a\n",
    );
    let before = |pushes: &str| {
        format!(
            "fn main[log]():\n  result = []\n{pushes}  ranked = result.sortedWith((a, b) => a.0.compare(b.0))\n  _ <= log.out(ranked.length().text())\n"
        )
    };
    refuses(
        "pushes-two-sizes",
        "closure-tuple-parts",
        &before("  now result.push((\"a\", 1))\n  now result.push((\"b\", 2, true))\n"),
        &before("  now result.push((\"a\", 1))\n  now result.push((\"b\", 2))\n"),
    );
    refuses(
        "pushes-not-a-literal",
        "closure-tuple-parts",
        &before("  t = (\"a\", 1)\n  now result.push(t)\n"),
        &before("  now result.push((\"a\", 1))\n"),
    );
}

/// An element of a typed list, `xs[i]` (or `xs.get(i)!`, `xs.last()!`, below), shows
/// the list's size to a bind of one of its parts; so does the second name
/// of `for i, p in xs.enumerate():`. A Map's `get(k)!` shows none.
#[test]
fn lsc_fix_reads_a_tuples_size_from_the_list_it_is_an_element_of() {
    fixes(
        "element-sizes",
        "tuple-part-binds",
        "fn main[log]():
  mut rows: List<(str, int, bool)> = []
  now rows.push((\"b\", 2, true))
  now rows.push((\"a\", 1, false))
  for i in rows.indices():
    pair = rows[i]
    name = pair.0
    n = rows[i].1
    _ <= log.out(name + n.text())
  for i, row in rows.enumerate():
    shown = row.0
    _ <= log.out(shown + i.text())
",
        "fn main[log]():
  mut rows: List<(str, int, bool)> = []
  now rows.push((\"b\", 2, true))
  now rows.push((\"a\", 1, false))
  for i in rows.indices():
    pair = rows[i]
    (name, _, _) = pair
    (_, n, _) = rows[i]
    _ <= log.out(name + n.text())
  for i, row in rows.enumerate():
    (shown, _, _) = row
    _ <= log.out(shown + i.text())
",
        "b2\na1\nb0\na1\n",
    );
    refuses(
        "element-map-get",
        "tuple-part-binds",
        "fn main[log]():\n  m = Map<str, (int, int, int)>()\n  n = m.get(\"a\")!.1\n  _ <= log.out(n.text())\n",
        "fn main[log]():\n  ps: List<(int, int)> = [(1, 2)]\n  n = ps.get(0)!.1\n  _ <= log.out(n.text())\n",
    );
}

/// `xs.sort((a, b) => ...)` is an error (the method is `sortedWith`) that
/// no rule respells; its comparator over a typed list still takes the
/// list's full width, so the tuple error is not what is left.
#[test]
fn lsc_fix_sizes_a_comparator_of_an_unknown_method_named_sort() {
    let dir = workspace(
        "sort",
        "fn main[log]():\n  mut rows: List<(str, int, bool)> = []\n  now rows.sort((a, b) => a.0.compare(b.0))\n  _ <= log.out(rows.length().text())\n",
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!said.contains("tuple destructuring needs"), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("((first_a, _, _), (first_b, _, _)) =>"), "{after}");
}

/// A list that grows by `xs = xs + [(a, b)]` (an error that a later rule
/// respells) shows the size of the tuple it adds, so a closure over it
/// takes that many names.
#[test]
fn lsc_fix_reads_the_size_of_a_list_that_grows_by_a_sum() {
    let dir = workspace(
        "sum",
        "fn main[log]():\n  items: List<(str, int)> = []\n  now items = items + [(\"a\", 1)]\n  now items = items.sortedBy(p => p.0)\n  _ <= log.out(items.length().text())\n",
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!said.contains("tuple destructuring needs"), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("sortedBy(((first, _)) => first)"), "{after}");
}

/// `xs.last()!` and `xs.get(i)!` of a typed list show its size too (the `!`
/// is an error that stays, as it is in the programs that write it).
#[test]
fn lsc_fix_reads_a_tuples_size_from_a_lists_get_and_last() {
    let dir = workspace(
        "get-last",
        "fn main[log]():\n  rows: List<(str, int, bool)> = [(\"a\", 1, true)]\n  n = rows.last()!.1\n  m = rows.get(0)!.1\n  _ <= log.out(n.text() + m.text())\n",
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!said.contains("tuple destructuring needs"), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("(_, n, _) = rows.last()!"), "{after}");
    assert!(after.contains("(_, m, _) = rows.get(0)!"), "{after}");
}

/// A name a function declares is that function's: `items` typed with
/// 2-tuples in one function and with ints in another gives the closure in
/// the first its size. A comparator that starts its line, after a line
/// that ends in `)`, is a closure on the list too. Where the same function
/// declares the name twice with two sizes, the closure keeps its error.
#[test]
fn lsc_fix_reads_a_names_size_in_the_function_that_declares_it() {
    fixed_has(
        "scoped",
        "fn sorted() -> List<(str, int, bool)>:
  result = []
  now result.push((\"b\", 2, true))
  now result.push((\"a\", 1, false))
  result.sortedWith((a, b) => a.0.compare(b.0))

fn count(n: int) -> int:
  items: List<int> = [n]
  items.length()

fn main[log]():
  items: List<(str, int)> = [(\"b\", 2), (\"a\", 1)]
  ys = items.sortedBy(p => p.0)
  (top, _) = ys.get(0) ?: (\"\", 0)
  (first, _, _) = sorted().get(0) ?: (\"\", 0, false)
  _ <= log.out(top + first + count(1).text())
",
        &[
            "result.sortedWith(((first_a, _, _), (first_b, _, _)) => first_a.compare(first_b))",
            "ys = items.sortedBy(((first_p, _)) => first_p)",
        ],
        "aa1\n",
    );
    leaves(
        "scoped-two-sizes",
        "fn main[log]():\n  items: List<(str, int)> = [(\"b\", 2)]\n  other = [(\"a\", 1, true)]\n  items = other\n  ys = items.sortedBy(p => p.0)\n  _ <= log.out(ys.length().text())\n",
    );
}

/// `pair = parsed`, where `parsed = parse(s)` is the one function's
/// `(str, int) | ParseError` that a check then narrowed, is the tuple: a
/// bind of its part has the tuple's size. A union of two tuples shows none.
#[test]
fn lsc_fix_reads_a_tuples_size_through_an_alias_of_a_narrowed_union() {
    let main = "fn main[log]() -> null | ParseError:
  parsed = parse(\"7\")
  if parsed is ParseError: return parsed
  pair = parsed
  name = pair.0
  _ <= log.out(name)
  null
";
    fixes(
        "alias-union",
        "tuple-part-binds",
        &format!("fn parse(s: str) -> (str, int) | ParseError:\n  n = int.parse(s)!\n  (s, n)\n\n{main}"),
        &format!(
            "fn parse(s: str) -> (str, int) | ParseError:\n  n = int.parse(s)!\n  (s, n)\n\n{}",
            main.replace("name = pair.0", "(name, _) = pair")
        ),
        "7\n",
    );
    refuses(
        "alias-two-tuples",
        "tuple-part-binds",
        &format!("fn parse(s: str) -> (str, int) | (str, int, bool):\n  (s, 1, true)\n\n{main}"),
        &format!("fn parse(s: str) -> (str, int) | ParseError:\n  n = int.parse(s)!\n  (s, n)\n\n{main}"),
    );
}

/// A function of the file named `map` may be what `rows.map(...)` calls, so
/// the closure's size is not shown (`fxClosureElems` refuses a declared
/// method name); renamed, the same closure over the typed list is fixed.
#[test]
fn lsc_fix_leaves_a_closure_of_a_method_the_file_declares() {
    let main = "  rows: List<(str, int)> = [(\"a\", 1)]\n  ys = rows.map(r => r.0)\n  _ <= log.out(ys.length().text())\n";
    refuses(
        "declared-map",
        "closure-tuple-parts",
        &format!("fn map(r: int) -> int: r\n\nfn main[log]():\n{main}"),
        &format!("fn mapper(r: int) -> int: r\n\nfn main[log]():\n{main}"),
    );
}

/// The block form `xs.each(): r =>` over a typed list takes the full
/// width too (a later rule writes the loop in its place).
#[test]
fn lsc_fix_gives_an_each_block_the_full_width() {
    let dir = workspace(
        "each",
        "fn main():\n  rows: List<(str, int, bool)> = [(\"a\", 1, true)]\n  rows.each(): r => print(r.0)\n",
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(!said.contains("tuple destructuring needs"), "{said}");
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("(first, _, _)"), "{after}");
    assert!(!after.contains("r.0"), "{after}");
}

/// A bind of one part of a tuple that is a parameter typed `(A, B, C)` or a
/// binding typed so takes the typed size (`fxBoundNameSize`).
#[test]
fn lsc_fix_gives_a_bind_of_a_typed_tuple_its_typed_width() {
    fixes(
        "typed-tuples",
        "tuple-part-binds",
        "fn show(t: (str, int, bool)) -> str:
  name = t.0
  name

fn main[log]():
  u: (str, int, bool) = (\"b\", 2, true)
  n = u.1
  _ <= log.out(show((\"a\", 1, true)) + n.text())
",
        "fn show(t: (str, int, bool)) -> str:
  (name, _, _) = t
  name

fn main[log]():
  u: (str, int, bool) = (\"b\", 2, true)
  (_, n, _) = u
  _ <= log.out(show((\"a\", 1, true)) + n.text())
",
        "a2\n",
    );
}

/// `pub fn` ends a function's range too: another `pub fn`'s `rows` of
/// another size does not hide the loop's.
#[test]
fn lsc_fix_scopes_a_name_to_a_pub_function() {
    let dir = workspace(
        "pub-fn",
        "pub fn show[log]():\n  rows: List<(str, int)> = [(\"a\", 1)]\n  for t in rows:\n    _ <= log.out(t.0)\n\npub fn other(rows: List<(str, int, bool)>) -> int: rows.length()\n",
    );
    lsc(&dir, &["fix", "main.lsc"]);
    let after = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(after.contains("for (first_t, _) in rows:"), "{after}");
}

/// Pushes count in the function that holds them: two functions that each
/// start `result = []` and push 2-tuples and 3-tuples get closures of
/// their own widths. A function whose `result` also gets `concat`ed,
/// `insert`ed or `tryPush`ed elements, or gets none by a push, shows no
/// size, beside another function's pushes.
#[test]
fn lsc_fix_reads_pushes_in_the_function_that_holds_them() {
    fixed_has(
        "pushes-per-function",
        "fn two() -> List<(str, int)>:
  result = []
  now result.push((\"b\", 2))
  now result.push((\"a\", 1))
  result.sortedWith((a, b) => a.0.compare(b.0))

fn three() -> List<(str, int, bool)>:
  result = []
  now result.push((\"b\", 2, true))
  result.sortedWith((a, b) => a.0.compare(b.0))

fn main[log]():
  (x, _) = two().get(0) ?: (\"\", 0)
  (y, _, _) = three().get(0) ?: (\"\", 0, false)
  _ <= log.out(x + y)
",
        &[
            "result.sortedWith(((first_a, _), (first_b, _)) => first_a.compare(first_b))",
            "result.sortedWith(((first_a2, _, _), (first_b2, _, _)) => first_a2.compare(first_b2))",
        ],
        "ab\n",
    );
    // `other` ends in a read of its list, not a bare name, so nothing but the
    // per-function reading keeps its pushes from sizing main's `result`.
    let other = "fn other() -> List<(str, int)>:\n  result = []\n  now result.push((\"a\", 1))\n  result.reversed()\n\n";
    let main = |lines: &str| {
        format!(
            "{other}fn main[log]():\n  rows: List<(str, int)> = [(\"a\", 1)]\n  result = []\n{lines}  ys = result.sortedWith((a, b) => a.0.compare(b.0))\n  _ <= log.out(ys.length().text() + rows.length().text())\n"
        )
    };
    refuses(
        "pushes-and-concat",
        "closure-tuple-parts",
        &main("  now result.push((\"a\", 1))\n  now result = result.concat(rows)\n"),
        &main("  now result.push((\"a\", 1))\n"),
    );
    refuses("no-push-here", "closure-tuple-parts", &main(""), &main("  now result.push((\"a\", 1))\n"));
    // Elements that arrive by `insert` or `tryPush` are no push: beside a
    // push of the same function, the list shows no size.
    refuses(
        "pushes-and-insert",
        "closure-tuple-parts",
        &main("  now result.push((\"a\", 1))\n  now result.insert(0, (\"b\", 2))\n"),
        &main("  now result.push((\"a\", 1))\n"),
    );
    refuses(
        "pushes-and-try-push",
        "closure-tuple-parts",
        &main("  now result.push((\"a\", 1))\n  now result.tryPush((\"b\", 2))\n"),
        &main("  now result.push((\"a\", 1))\n"),
    );
}
