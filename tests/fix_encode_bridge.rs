//! The dead checks a sure `json.encode<T>`
//! leaves. Since phase 4 (the bridge of phases 1 to 3 is gone) a `!`, a
//! `catch`, an `is json.JsonError` test and a `| is json.JsonError:` arm on
//! a sure encode's value are the check's errors (`a_dead_check_on_a_sure_
//! encode_is_an_error`). `lsc fix` takes a `catch` out with its fallback
//! (compiler/lsc/fix_repairs.lsc, `fxDropCatch`, the `needless-catch`
//! fix), a dead `json.JsonError` test with the block it guards, or for `is
//! not` keeps the block in its place (`fxDropDeadTest`, `dead-type-test`),
//! an `if` whose whole condition is a `String` test of a sure encode's
//! `str` likewise, its `else` settled too, and sets aside what it can't
//! place. A `String` test stays legal, with its warning.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, main: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fix_encode_bridge").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), main).unwrap();
    dir
}

fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .args(args)
        .env("LSC_DIAGNOSTICS_LOG", "off")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn read(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("main.lsc")).unwrap()
}

const HEAD: &str = "import lsc/json\n\nstruct P:\n  x: int\n\nstruct F:\n  x: float64\n\n";

/// A dead `json.JsonError` test in block form goes with its block, and an
/// `is not` one leaves its block in place one level out; a `catch` inside a
/// call's arguments goes with its fallback, the rest of the call kept.
#[test]
fn lsc_fix_takes_out_block_tests_and_a_catch_inside_arguments() {
    let main = format!(
        "{HEAD}fn pair(a: str, b: int) -> str:\n  a + b.text()\n\nfn one() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t is json.JsonError:\n    print(\"error\")\n\n    return \"e\"\n  t\n\nfn two() -> str:\n  t = json.encode<P>(P(x: 2))\n  let out = \"\"\n  if t is not json.JsonError:\n    now out = t\n    now out = out + \"!\"\n  out\n\nfn three() -> str:\n  pair(json.encode<P>(P(x: 3)) catch \"y\", 2)\n\nfn main():\n  print(one())\n  print(two())\n  print(three())\n"
    );
    let dir = workspace("blocks", &main);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(fixed.status.success(), "{said}");
    let after = read(&dir);
    assert!(after.contains("fn one() -> str:\n  t = json.encode<P>(P(x: 1))\n  t\n"), "{after}");
    assert!(after.contains("  let out = \"\"\n  now out = t\n  now out = out + \"!\"\n  out\n"), "{after}");
    assert!(after.contains("  pair(json.encode<P>(P(x: 3)), 2)\n"), "{after}");
    let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&ran.stdout), "{\"x\":1}\n{\"x\":2}!\n{\"x\":3}2\n", "{}", text(&ran.stderr));
}

/// A `catch` whose fallback is not on its own line goes with all of it:
/// one that ends its line takes the fallback's line with
/// it (the CI service's instant-merge `) catch` then `""`), one whose
/// fallback runs on inside brackets takes them all, one inside an
/// `if ... else` expression stops at the `else`, which stays, one whose
/// binary fallback carries on to a later line inside brackets takes it all
/// (the node lookup's case), and one whose fallback is an `if ... else`
/// takes its own `else` with it.
#[test]
fn lsc_fix_takes_out_a_catch_whose_fallback_spans_lines() {
    let main = format!(
        "{HEAD}fn pick(s: str) -> str:\n  s\n\nfn next() -> str:\n  json.encode<P>(\n    P(x: 1)\n  ) catch\n  \"\"\n\nfn inside() -> str:\n  json.encode<P>(P(x: 2)) catch pick(\n    \"y\"\n  )\n\nfn branch(c: bool) -> str:\n  if c: json.encode<P>(P(x: 3)) catch \"z\" else: \"no\"\n\nfn cont() -> str:\n  pick(\n    json.encode<P>(P(x: 4)) catch \"y\"\n      + \"z\"\n  )\n\nfn own_if(c: bool) -> str:\n  t = json.encode<P>(P(x: 5)) catch if c: \"a\" else: \"b\"\n  t\n\nfn main():\n  print(next())\n  print(inside())\n  print(branch(true))\n  print(cont())\n  print(own_if(true))\n"
    );
    let dir = workspace("catch-lines", &main);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(fixed.status.success(), "{said}");
    let after = read(&dir);
    assert!(after.contains("fn next() -> str:\n  json.encode<P>(\n    P(x: 1)\n  )\n\n"), "{after}");
    assert!(after.contains("fn inside() -> str:\n  json.encode<P>(P(x: 2))\n\n"), "{after}");
    assert!(after.contains("  if c: json.encode<P>(P(x: 3)) else: \"no\"\n"), "{after}");
    // A binary fallback's node sits at its operator, here on a later line
    // inside brackets: its parsed span takes the `+ "z"` too.
    assert!(after.contains("  pick(\n    json.encode<P>(P(x: 4))\n  )\n"), "{after}");
    // An `if` the fallback opens keeps its own `else`.
    assert!(after.contains("  t = json.encode<P>(P(x: 5))\n  t\n"), "{after}");
    let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(
        text(&ran.stdout),
        "{\"x\":1}\n{\"x\":2}\n{\"x\":3}\n{\"x\":4}\n{\"x\":5}\n",
        "{}",
        text(&ran.stderr)
    );
}

/// What `lsc fix` can't place stays as it was, byte for byte, its function
/// set aside and named, its error standing: a
/// test followed by `else`, a test in an `elif` head, a test inside a
/// larger condition, a dead `if` alone in its block (taking it out would
/// leave the `for` empty), and a block holding a `###` comment block. (A
/// `catch` whose fallback carries on to the next line after an operator
/// goes whole since the fallback is parsed as an expression:
/// `lsc_fix_takes_a_fallback_by_its_parsed_expression`.)
#[test]
fn lsc_fix_leaves_tests_it_cannot_place() {
    for (name, body) in [
        (
            "else",
            "fn f() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t is json.JsonError:\n    return \"e\"\n  else:\n    return t\n",
        ),
        (
            "elif",
            "fn f() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t == \"\":\n    return \"empty\"\n  elif t is json.JsonError:\n    return \"e\"\n  t\n",
        ),
        (
            "compound",
            "fn f() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t is json.JsonError and true: return \"e\"\n  t\n",
        ),
        (
            "alone-in-block",
            "fn f() -> str:\n  t = json.encode<P>(P(x: 1))\n  for x in [1, 2]:\n    if t is json.JsonError: continue\n  t\n",
        ),
        (
            "block-comment",
            "fn f() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t is json.JsonError:\n    ###\n    why\n    ###\n    return \"e\"\n  t\n",
        ),
    ] {
        let main = format!("{HEAD}{body}\nfn main():\n  print(f())\n");
        let dir = workspace(name, &main);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fixed.stdout) + &text(&fixed.stderr);
        assert!(!fixed.status.success(), "{name}: lsc fix passed: {said}");
        assert!(said.contains("1 function has an error that lsc fix does not repair"), "{name}: {said}");
        assert_eq!(read(&dir), main, "{name}: the file changed: {said}");
    }
}

/// A failed build's `lsc fix --errors-only` writes no `dead-type-test` edit,
/// which only a plain `lsc fix` makes: a dead test of a fallible encode under
/// its own `catch` stays, while the build's own needless `!` is repaired.
#[test]
fn an_errors_only_fix_writes_no_dead_test_edit() {
    let main = format!(
        "{HEAD}fn two() -> int:\n  2\n\nfn f() -> str:\n  t = json.encode<F>(F(x: 1.5)) catch \"\"\n  if t is json.JsonError: return \"e\"\n  t\n\nfn main():\n  x = two()!\n  print(f())\n  print(x)\n"
    );
    let dir = workspace("errors-only-dead-test", &main);
    let fixed = lsc(&dir, &["fix", "--errors-only", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    let after = read(&dir);
    assert!(
        after.contains("  if t is json.JsonError: return \"e\"\n"),
        "the dead test went: {said}\n{after}"
    );
    assert!(after.contains("  x = two()\n"), "the needless `!` stayed: {said}\n{after}");
}

/// A value merely computed from an encode, or a fallible encode under its
/// own `catch`, is no sure encode's: a dead check on it keeps the error it
/// has without this change.
#[test]
fn the_bridge_leaves_values_computed_from_an_encode() {
    for (name, body) in [
        ("length", "fn f() -> int:\n  n = json.encode<P>(P(x: 1)).length()\n  n catch 0\n"),
        (
            "caught-fallible",
            "fn f() -> str:\n  t = json.encode<F>(F(x: 1.5)) catch \"\"\n  if t is json.JsonError: return \"e\"\n  t\n",
        ),
    ] {
        let main = format!("{HEAD}{body}\nfn main():\n  print(f())\n");
        let dir = workspace(name, &main);
        let out = lsc(&dir, &["check", "--dev", "--no-fix", "main.lsc"]);
        assert!(!out.status.success(), "{name}: built");
        let said = text(&out.stderr);
        assert!(said.contains("never one") || said.contains("never true"), "{name}: {said}");
    }
}

/// `lsc fix` of a program that imports lsc's own libraries proposes no
/// edit to their files, which it cannot write (typer_errors.lsc,
/// `fixWrites`). On release lsc-776c9de6, every fix of a program importing
/// lsc/flags set itself aside on lsc/flags/describe.lsc's then-dead `is
/// json.JsonError`; lsc/jobs, lsc/push and lsc/store the same (a tuning
/// replay: 186 rows).
#[test]
fn lsc_fix_asks_no_edit_of_lscs_own_libraries() {
    for package in ["flags", "jobs", "push", "store"] {
        let main = format!("import lsc/{package}\n\nfn main[log]():\n  n = 3 * \"ab\"\n  log(n)\n");
        let dir = workspace(&format!("lib-{package}"), &main);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fix.stderr);
        assert!(!said.contains("would rewrite in memory"), "lsc/{package}: {said}");
        assert!(fix.status.success(), "lsc/{package}: {said}");
        assert!(read(&dir).contains("\"ab\".repeat(3)"), "lsc/{package}: {}\n{said}", read(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A one-line dead test whose body reads the error (`text.message`) goes
/// too: under `lsc fix` the dead branch still checks with the value a
/// `JsonError`, so its body makes no error of its own that would set the
/// function aside (from lib/jobs/store.lsc's `encodeAll`).
#[test]
fn lsc_fix_takes_out_a_one_line_dead_test_whose_body_reads_the_error() {
    let main = "import lsc/json\n\nstruct Change:\n  x: int\n\nfn encodeAll(changes: List<Change>) -> List<str> | IoError:\n  mut texts: List<str> = []\n  for c in changes:\n    text = json.encode<Change>(c)\n    if text is json.JsonError: return OtherIoError(message: \"encode: \" + text.message)\n    now texts.push(text)\n  texts\n\nfn main[log]():\n  r = encodeAll([Change(x: 1)])\n  if r is IoError: return\n  log(r.join(\",\"))\n";
    let dir = workspace("one-line-dead", main);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert!(said.contains("dead-type-test at 1 place"), "{said}");
    let fixed = read(&dir);
    assert!(!fixed.contains("is json.JsonError"), "{fixed}");
    assert!(fixed.contains("    text = json.encode<Change>(c)\n    now texts.push(text)\n"), "{fixed}");
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "{\"x\":1}\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A dead test after a sure encode inside a generic function, called at
/// two types, is taken out of the function once: `lsc fix` writes no copy
/// (the instances' section, `instancesSection()`; typer_errors.lsc,
/// `fixWrites`), and the function's own nodes carry the edit.
#[test]
fn lsc_fix_takes_a_dead_test_out_of_a_generic_function_once() {
    let main = format!(
        "{HEAD}fn tagged<T>(vs: List<T>) -> str:\n  t = json.encode<P>(P(x: vs.length()))\n  if t is json.JsonError: return \"e\"\n  t\n\nfn main():\n  print(tagged([1, 2]))\n  print(tagged([\"a\"]))\n"
    );
    let dir = workspace("generic", &main);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stdout) + &text(&fix.stderr);
    assert!(fix.status.success(), "{said}");
    assert!(said.contains("dead-type-test at 1 place"), "{said}");
    let fixed = read(&dir);
    assert!(
        fixed.contains("fn tagged<T>(vs: List<T>) -> str:\n  t = json.encode<P>(P(x: vs.length()))\n  t\n"),
        "{fixed}"
    );
    let again = lsc(&dir, &["fix", "main.lsc"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(read(&dir), fixed);
    let run = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(text(&run.stdout), "{\"x\":2}\n{\"x\":1}\n", "{}", text(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The maintainers' ask in phase 4 of the encode-bridge design: the
/// positive test of a sure encode's `str`, `is String` and `is str`, `is
/// not String` and `is not str`, in an `if` head, an `if` expression and a
/// bound local's test, warns once each, as the dead `is json.JsonError`
/// does. The same tests on an encode that can fail (a float, a
/// `json.Raw`), and on a `str | int` value, warn not at all.
#[test]
fn a_positive_string_test_of_a_sure_encode_warns_once_each() {
    let sure = [
        (
            "is-str",
            "is",
            "keep what this test guards without the test, and delete its `else`, if it has one: the value is already a `str`",
            "  t = json.encode<P>(P(x: 1))\n  if t is str: return t\n  \"{}\"\n",
        ),
        (
            "not-str",
            "is not",
            "the branch this test guards never runs: delete it, and use the encode's text directly",
            "  t = json.encode<P>(P(x: 1))\n  if t is not str: return \"{}\"\n  t\n",
        ),
        (
            "expr-str",
            "is",
            "keep what this test guards without the test, and delete its `else`, if it has one: the value is already a `str`",
            "  text = json.encode<P>(P(x: 1))\n  body = if text is str: text else: \"{}\"\n  body\n",
        ),
        (
            "call",
            "is",
            "keep what this test guards without the test, and delete its `else`, if it has one: the value is already a `str`",
            "  if json.encode<P>(P(x: 1)) is str: return \"yes\"\n  \"no\"\n",
        ),
        (
            "compound-and",
            "is",
            "the test is always `true` here (`false` for `is not`): replace it and simplify the condition",
            "  t = json.encode<P>(P(x: 1))\n  ok = t.length() > 0\n  if t is str and ok: return t\n  \"{}\"\n",
        ),
        (
            "compound-or-not",
            "is not",
            "the test is always `true` here (`false` for `is not`): replace it and simplify the condition",
            "  t = json.encode<P>(P(x: 1))\n  n = t.length()\n  if t is not str or n == 0: return \"{}\"\n  t\n",
        ),
        (
            "as-value",
            "is",
            "the test is always `true` here (`false` for `is not`): replace it and simplify the condition",
            "  t = json.encode<P>(P(x: 1))\n  ok = t is str\n  if ok: return t\n  \"{}\"\n",
        ),
        (
            "arm-str",
            "| is",
            "the arms after this one never run: delete them, and keep this arm's body",
            "  t = json.encode<P>(P(x: 1))\n  if t:\n    | is str: t\n    | else: \"{}\"\n",
        ),
        (
            "arm-call",
            "| is",
            "the arms after this one never run: delete them, and keep this arm's body",
            "  if json.encode<P>(P(x: 1)):\n    | is str: \"yes\"\n    | else: \"no\"\n",
        ),
    ];
    for (name, form, help, body) in sure {
        let main = format!("{HEAD}fn f() -> str:\n{body}\nfn main():\n  print(f())\n");
        let dir = workspace(&format!("string-test-{name}"), &main);
        let ran = lsc(&dir, &["run", "--dev", "--no-fix", "main.lsc"]);
        assert!(ran.status.success(), "{name}: {}", text(&ran.stderr));
        assert_eq!(text(&ran.stderr), "", "{name}: a run prints no warning");
        let checked = lsc(&dir, &["check", "--dev", "--no-fix", "main.lsc"]);
        let warned = text(&checked.stderr);
        assert!(checked.status.success(), "{name}: {warned}");
        assert_eq!(warned.matches("warning: ").count(), 1, "{name}: {warned}");
        assert!(
            warned.contains(&format!("warning: `{form} str` on a `json.encode<T>` that cannot fail")),
            "{name}: {warned}"
        );
        assert!(warned.contains("use the value directly"), "{name}: {warned}");
        assert!(warned.contains(&format!("help: {help}")), "{name}: {warned}");
    }
    let quiet = [
        (
            "float",
            "struct G:\n  x: float64\n\nfn f() -> str:\n  t = json.encode<G>(G(x: 1.5))\n  if t is str: t else: t.message\n",
        ),
        (
            "float-not",
            "struct G:\n  x: float64\n\nfn f() -> str:\n  t = json.encode<G>(G(x: 1.5))\n  if t is not str: return t.message\n  t\n",
        ),
        (
            "raw",
            "struct G:\n  x: json.Raw\n\nfn f(g: G) -> str:\n  t = json.encode<G>(g)\n  if t is str: t else: t.message\n",
        ),
        (
            "arm-float",
            "struct G:\n  x: float64\n\nfn f() -> str:\n  t = json.encode<G>(G(x: 1.5))\n  if t:\n    | is str: t\n    | else: t.message\n",
        ),
        (
            "arm-raw",
            "struct G:\n  x: json.Raw\n\nfn f(g: G) -> str:\n  t = json.encode<G>(g)\n  if t:\n    | is str: t\n    | else: t.message\n",
        ),
        ("arm-union", "fn f() -> str:\n  v: str | int = 3\n  if v:\n    | is str: v\n    | else: \"n\"\n"),
        ("union", "fn f() -> str:\n  v: str | int = 3\n  if v is str: v else: \"n\"\n"),
    ];
    for (name, body) in quiet {
        let main = format!("{HEAD}{body}\nfn main():\n  pass\n");
        let dir = workspace(&format!("string-test-quiet-{name}"), &main);
        let checked = lsc(&dir, &["check", "--dev", "--no-fix", "main.lsc"]);
        let warned = text(&checked.stderr);
        assert!(checked.status.success(), "{name}: {warned}");
        assert!(!warned.contains("cannot fail"), "{name}: {warned}");
    }
}

/// The fallback a needless `catch` takes with it is its parsed expression
/// (the `catch` node's `orExpr`), not a token scan: a binary
/// fallback that carries on to the next line after its operator goes whole,
/// as does a call whose arguments run over lines with its `)`, an
/// interpolated string with an expression in it, and the postfix tails no
/// node sits at: a field's name, a call with no arguments, a method call,
/// and a call on the right of an operator. The
/// tail takes a type list's `>` and the brackets after it, as in
/// `Set<String>()` and `Map<String, int>()`. The
/// tail stays on its line: a next line that opens with `(` (a tuple
/// assignment) or `[` (a list) starts a statement of its own, which stays.
#[test]
fn lsc_fix_takes_a_fallback_by_its_parsed_expression() {
    let main = format!(
        "{HEAD}fn pick(a: str, b: str) -> str:\n  a + b\n\nfn carries() -> str:\n  json.encode<P>(P(x: 1)) catch \"a\" +\n    \"b\"\n\nfn called() -> str:\n  json.encode<P>(P(x: 2)) catch pick(\n    \"a\"\n    \"b\"\n  )\n\nfn shown(n: int) -> str:\n  json.encode<P>(P(x: n)) catch f'no ${{n}} here'\n\nstruct O:\n  name: str\n\n  fn m(self) -> str:\n    self.name\n\nfn g() -> str:\n  \"g\"\n\nfn field(o: O) -> str:\n  json.encode<P>(P(x: 4)) catch o.name\n\nfn bare() -> str:\n  json.encode<P>(P(x: 5)) catch g()\n\nfn method(o: O) -> str:\n  json.encode<P>(P(x: 6)) catch o.m()\n\nfn joined() -> str:\n  json.encode<P>(P(x: 7)) catch \"a\" + g()\n\nfn pair() -> (str, int):\n  (\"p\", 1)\n\nfn tupled() -> str:\n  t = json.encode<P>(P(x: 8)) catch \"\"\n  (a, b) = pair()\n  t + a + b.text()\n\nfn listed() -> str:\n  t = json.encode<P>(P(x: 9)) catch \"\"\n  [1, 2].length().text() + t\n\nfn setted() -> str | Set<str>:\n  json.encode<P>(P(x: 10)) catch Set<str>()\n\nfn mapped() -> str | Map<str, int>:\n  json.encode<P>(P(x: 11)) catch Map<str, int>()\n\nfn main():\n  o = O(name: \"o\")\n  print(carries())\n  print(called())\n  print(shown(3))\n  print(field(o))\n  print(bare())\n  print(method(o))\n  print(joined())\n  print(tupled())\n  print(listed())\n  s = setted()\n  if s is str: print(s)\n  m = mapped()\n  if m is str: print(m)\n"
    );
    let dir = workspace("parsed-fallback", &main);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(fixed.status.success(), "{said}");
    let after = read(&dir);
    assert!(after.contains("fn carries() -> str:\n  json.encode<P>(P(x: 1))\n\n"), "{after}");
    assert!(after.contains("fn called() -> str:\n  json.encode<P>(P(x: 2))\n\n"), "{after}");
    assert!(after.contains("fn shown(n: int) -> str:\n  json.encode<P>(P(x: n))\n\n"), "{after}");
    assert!(after.contains("fn field(o: O) -> str:\n  json.encode<P>(P(x: 4))\n\n"), "{after}");
    assert!(after.contains("fn bare() -> str:\n  json.encode<P>(P(x: 5))\n\n"), "{after}");
    assert!(after.contains("fn method(o: O) -> str:\n  json.encode<P>(P(x: 6))\n\n"), "{after}");
    assert!(after.contains("fn joined() -> str:\n  json.encode<P>(P(x: 7))\n\n"), "{after}");
    assert!(after.contains("  t = json.encode<P>(P(x: 8))\n  (a, b) = pair()\n"), "{after}");
    assert!(after.contains("  t = json.encode<P>(P(x: 9))\n  [1, 2].length().text() + t\n"), "{after}");
    assert!(after.contains("fn setted() -> str | Set<str>:\n  json.encode<P>(P(x: 10))\n\n"), "{after}");
    assert!(after.contains("fn mapped() -> str | Map<str, int>:\n  json.encode<P>(P(x: 11))\n\n"), "{after}");
    assert!(!after.contains("catch"), "{after}");
    let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(
        text(&ran.stdout),
        "{\"x\":1}\n{\"x\":2}\n{\"x\":3}\n{\"x\":4}\n{\"x\":5}\n{\"x\":6}\n{\"x\":7}\n{\"x\":8}p1\n2{\"x\":9}\n{\"x\":10}\n{\"x\":11}\n",
        "{}",
        text(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Phase 4: an `if` whose whole condition is a `str` test of a sure
/// encode's `str` is settled by `lsc fix` (`fxDropDeadTest`, with
/// `fxDropElse`): `is str` keeps what it guards, one level out, and
/// drops its `else`; `is not str` drops what it guards and keeps its
/// `else`, one level out, a nested `if ... else` in it included. A test inside a larger condition stays, with its
/// warning, and its function builds as it did.
#[test]
fn lsc_fix_settles_a_string_test_of_a_sure_encode() {
    let main = format!(
        "{HEAD}fn one() -> str:\n  t = json.encode<P>(P(x: 1))\n  if t is str:\n    print(t)\n  t\n\nfn two() -> str:\n  t = json.encode<P>(P(x: 2))\n  if t is not str: return \"bad\"\n  t + \"!\"\n\nfn three() -> str:\n  t = json.encode<P>(P(x: 3))\n  if t is str:\n    print(\"ok\")\n  else:\n    print(\"bad\")\n  t\n\nfn four() -> str:\n  t = json.encode<P>(P(x: 4))\n  if t is not str:\n    print(\"bad\")\n    return \"bad\"\n  else:\n    if t.length() > 0:\n      print(\"four\")\n    else:\n      print(\"empty\")\n  t\n\nfn five() -> str:\n  t = json.encode<P>(P(x: 5))\n  ok = t.length() > 0\n  if t is str and ok: return t\n  \"none\"\n\nfn six() -> str:\n  t = json.encode<P>(P(x: 6))\n  if t is not str:\n    print(\"bad\")\n\n  // between the arms\n  else: // the text\n\n    // inside the arm\n    print(\"six\")\n  t\n\nfn main():\n  print(one())\n  print(two())\n  print(three())\n  print(four())\n  print(five())\n  print(six())\n"
    );
    let dir = workspace("string-tests", &main);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(fixed.status.success(), "{said}");
    let after = read(&dir);
    assert!(after.contains("fn one() -> str:\n  t = json.encode<P>(P(x: 1))\n  print(t)\n  t\n"), "{after}");
    assert!(after.contains("fn two() -> str:\n  t = json.encode<P>(P(x: 2))\n  t + \"!\"\n"), "{after}");
    assert!(
        after.contains("fn three() -> str:\n  t = json.encode<P>(P(x: 3))\n  print(\"ok\")\n  t\n"),
        "{after}"
    );
    assert!(
        after.contains(
            "fn four() -> str:\n  t = json.encode<P>(P(x: 4))\n  if t.length() > 0:\n    print(\"four\")\n  else:\n    print(\"empty\")\n  t\n"
        ),
        "{after}"
    );
    assert!(after.contains("  if t is str and ok: return t\n"), "{after}");
    assert!(
        after.contains(
            "fn six() -> str:\n  t = json.encode<P>(P(x: 6))\n\n  // between the arms\n\n  // inside the arm\n  print(\"six\")\n  t\n"
        ),
        "{after}"
    );
    let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
    assert_eq!(
        text(&ran.stdout),
        "{\"x\":1}\n{\"x\":1}\n{\"x\":2}!\nok\n{\"x\":3}\nfour\n{\"x\":4}\n{\"x\":5}\nsix\n{\"x\":6}\n",
        "{}",
        text(&ran.stderr)
    );
}

/// The `str` tests `lsc fix` does not settle keep their warning and are
/// no error under `lsc fix`, so another repair in the same function still
/// applies: an `if` used as a value, a one-line `if
/// ... else`, an `elif` head, an `else: <statement>`, an `if` followed by an
/// `elif`, a never-true `if` alone in its block, and a test in a larger
/// condition, each beside a needless `!` that goes.
#[test]
fn string_tests_lsc_fix_cannot_settle_leave_their_function_repaired() {
    for (name, body, kept) in [
        ("value", "  body = if t is str: t else: \"{}\"\n  body\n", "  body = if t is str: t else: \"{}\"\n"),
        (
            "one-line",
            "  if t is str: print(t) else: print(\"x\")\n  t\n",
            "  if t is str: print(t) else: print(\"x\")\n",
        ),
        (
            "elif",
            "  if n > 5:\n    print(\"big\")\n  elif t is str:\n    print(t)\n  t\n",
            "  elif t is str:\n",
        ),
        (
            "else-inline",
            "  if t is str:\n    print(t)\n  else: print(\"x\")\n  t\n",
            "  if t is str:\n    print(t)\n  else: print(\"x\")\n",
        ),
        (
            "then-elif",
            "  if t is str:\n    print(t)\n  elif n > 5:\n    print(\"big\")\n  t\n",
            "  if t is str:\n    print(t)\n  elif n > 5:\n",
        ),
        (
            "alone",
            "  for k in [1, 2]:\n    if t is not str: continue\n  t\n",
            "    if t is not str: continue\n",
        ),
        ("compound", "  if t is str and n > 0:\n    print(t)\n  t\n", "  if t is str and n > 0:\n"),
    ] {
        let main = format!(
            "{HEAD}fn two() -> int:\n  2\n\nfn f() -> str:\n  t = json.encode<P>(P(x: 1))\n  n = two()!\n{body}\nfn main():\n  print(f())\n"
        );
        let dir = workspace(&format!("unsettled-{name}"), &main);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fixed.stdout) + &text(&fixed.stderr);
        assert!(fixed.status.success(), "{name}: {said}");
        let after = read(&dir);
        assert!(after.contains("  n = two()\n"), "{name}: the needless `!` stayed: {said}\n{after}");
        assert!(after.contains(kept), "{name}: the test changed: {said}\n{after}");
        let checked = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let warned = text(&checked.stdout) + &text(&checked.stderr);
        assert!(
            warned.contains("str` on a `json.encode<T>` that cannot fail"),
            "{name}: no warning: {warned}"
        );
    }
}

/// In phase 4 the bridge is gone, so a `!`, a
/// `catch`, an `is json.JsonError` test or a `| is json.JsonError:` arm on
/// a sure encode's value, the call or a name bound to it (each program here
/// built under the bridge, phases 1 to 3), is the check's error again, and
/// a run refuses it. The check reports the first error it meets, named
/// here per case, with `lsc fix`'s help where the error has an edit.
#[test]
fn a_dead_check_on_a_sure_encode_is_an_error() {
    for (name, error, body) in [
        (
            "tests-and-a-case-arm",
            "this test is never true",
            "{HEAD}struct Q:\n  y: str\n\nfn arms(v: P | Q, flag: bool) -> str:\n  e = if v:\n    | is P: json.encode<P>(v)\n    | is Q: json.encode<Q>(v)\n  if e is json.JsonError: return \"error \" + e.message\n  f = if flag: json.encode<P>(P(x: 9)) else: \"null\"\n  if f is json.JsonError: return f.message\n  e + f\n\nfn cased() -> str:\n  t = json.encode<P>(P(x: 4))\n  if t:\n    | is json.JsonError: \"error\"\n    | else: t\n\nfn other() -> str:\n  t = json.encode<P>(P(x: 5))\n  if t is str: t else: t.message\n\nfn main():\n  print(arms(P(x: 1), true))\n  print(cased())\n  print(other())\n",
        ),
        (
            "case-arm-giving-null",
            "unreachable case",
            "{HEAD}fn nulled() -> str:\n  t = json.encode<P>(P(x: 8))\n  r = if t:\n    | is str: t\n    | is json.JsonError: null\n  if r == null: return \"none\"\n  r\n\nfn main():\n  print(nulled())\n",
        ),
        (
            "tests-and-catches-through-bindings",
            "this test is never true",
            "{HEAD}fn label(n: int) -> str:\n  \"n\" + n.text()\n\nfn size(b: Bytes) -> int:\n  b.length()\n\nfn probed(k: bool) -> int:\n  record = json.encode<P>(P(x: 1))\n  if record is json.JsonError: return 0\n  text = if k: json.encode<P>(P(x: 22)) else: record\n  size((text catch \"\").bytes())\n\nfn called(c: bool) -> str:\n  t = if c: json.encode<P>(P(x: 3)) else: label(4)\n  t catch \"err\"\n\nfn main():\n  print(probed(true))\n  print(called(false))\n",
        ),
        (
            "case-arm-in-a-value",
            "unreachable case",
            "{HEAD}fn valued() -> str:\n  t = json.encode<P>(P(x: 6))\n  r = if t:\n    | is str: t\n    | is json.JsonError: \"err\"\n  r\n\nfn main():\n  print(valued())\n",
        ),
        (
            "catch-on-a-bound-encode-in-arguments",
            "`catch` replaces an error",
            "{HEAD}fn send(b: Bytes) -> int:\n  b.length()\n\nfn main():\n  report = json.encode<P>(P(x: 1))\n  n = send((report catch \"\").bytes())\n  print(n)\n",
        ),
        (
            "catch-on-the-call",
            "`catch` replaces an error",
            "{HEAD}fn main():\n  t = json.encode<P>(P(x: 1)) catch \"y\"\n  print(t)\n",
        ),
        (
            "tests-on-an-if-of-encodes",
            "this test is never true",
            "{HEAD}fn picked(kind: str) -> str:\n  record = json.encode<P>(P(x: 1))\n  if record is json.JsonError: return record.message\n  text = if kind == \"a\":\n    json.encode<P>(P(x: 2))\n  elif kind == \"b\":\n    json.encode<P>(P(x: 3))\n  else:\n    record\n  if text is json.JsonError: return text.message\n  text\n\nfn main():\n  print(picked(\"a\"))\n  print(picked(\"z\"))\n",
        ),
    ] {
        let main = body.replace("{HEAD}", HEAD);
        let dir = workspace(&format!("dead-{name}"), &main);
        let checked = lsc(&dir, &["check", "--dev", "--no-fix", "main.lsc"]);
        let said = text(&checked.stderr);
        assert!(!checked.status.success(), "{name}: built: {said}");
        assert!(said.contains(&format!("error: {error}")), "{name}: not `{error}`: {said}");
        // The `!`, `catch` and `is` errors carry `lsc fix`'s edit; a case
        // arm's "unreachable case" is a hand edit.
        if !error.starts_with("unreachable") {
            assert!(said.contains("lsc fix"), "{name}: no `lsc fix` help: {said}");
        }
        let ran = lsc(&dir, &["run", "--dev", "--no-fix", "main.lsc"]);
        assert!(!ran.status.success(), "{name}: ran: {}", text(&ran.stdout));
    }
}

/// An `--errors-only` fix, as a failed build starts, now repairs a dead `!`
/// on a sure encode with the build's other errors: the bridge no longer
/// keeps it building (phase 4).
#[test]
fn an_errors_only_fix_repairs_a_dead_bang_on_a_sure_encode() {
    let main = format!(
        "{HEAD}fn two() -> int:\n  2\n\nfn f() -> str | json.JsonError:\n  t = json.encode<P>(P(x: 1))!\n  t\n\nfn main():\n  x = two()!\n  print(f() catch \"e\")\n  print(x)\n"
    );
    let dir = workspace("errors-only", &main);
    let fixed = lsc(&dir, &["fix", "--errors-only", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    let after = read(&dir);
    assert!(after.contains("  x = two()\n"), "the build's own error is repaired: {said}\n{after}");
    assert!(after.contains("  t = json.encode<P>(P(x: 1))\n"), "the dead `!` is repaired: {said}\n{after}");
}

/// Guards the output of `lsc fix --root-only` around `deadTypeTest`'s
/// String-test check: a sure-encode `if t is not str:` is still simplified, a
/// root needless wait on a dependency's interface method is still repaired,
/// the dependency's files stay untouched, and ordinary `is str` / `is not str`
/// checks stay intact. It checks no timing and passes without the speed fix
/// too; the speed fix is verified separately by benchmarks.
#[test]
fn lsc_fix_root_only_guards_settled_if_head_on_non_encode_string_tests() {
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fix_encode_bridge").join("root-only-string-tests");
    let _ = std::fs::remove_dir_all(&dir);
    let dep = dir.join("dep");
    std::fs::create_dir_all(&dep).unwrap();
    std::fs::write(dep.join("lightscript.toml"), "name = \"dep\"\n").unwrap();

    // Pad the dependency module with many nodes before the root module so any
    // whole-program scan in `settledIfHead` would walk every dependency node.
    let mut dep_src = String::from(
        "pub interface PipeIo:\n  fn read(self) -> str\n\npub struct MemIo impl PipeIo:\n  value: str\n\n  fn read(self) -> str:\n    self.value\n\n",
    );
    for i in 0..200 {
        dep_src.push_str(&format!(
            "pub fn pad_{i}(a: int, b: int) -> int:\n  x = a.add(b, saturate).add({i}, saturate)\n  y = x.add(a, saturate).add(1, saturate)\n  y.add(b, saturate)\n\n"
        ));
    }
    let dep_file = dep.join("mod.lsc");
    std::fs::write(&dep_file, &dep_src).unwrap();

    std::fs::write(
        dir.join("lightscript.toml"),
        "name = \"app\"\n\n[dependencies]\ndep = { path = \"dep\" }\n",
    )
    .unwrap();

    let mut main_src = String::from(
        "import dep\nimport lsc/json\n\nstruct P:\n  x: int\n\nfn check_strings(flag: bool, s: str | int) -> int:\n  let n = 0\n",
    );
    for _ in 0..60 {
        main_src.push_str(
            "  if flag and s is str:\n    now n = n.add(1, saturate)\n  if s is not str:\n    now n = n.add(2, saturate)\n",
        );
    }
    main_src.push_str(
        "  n\n\nfn use_pipe(io: dep.PipeIo) -> str:\n  text <= io.read()\n  text\n\nfn encoded() -> str:\n  t = json.encode<P>(P(x: 7))\n  if t is not str: return \"\"\n  t\n\nfn main():\n  print(check_strings(true, \"ok\"))\n  print(use_pipe(dep.MemIo(value: \"hi\") as dep.PipeIo))\n  print(encoded())\n",
    );
    std::fs::write(dir.join("main.lsc"), &main_src).unwrap();

    let fixed = lsc(&dir, &["fix", "--root-only", "."]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(fixed.status.success(), "lsc fix --root-only failed: {said}");

    let after_main = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    let after_dep = std::fs::read_to_string(&dep_file).unwrap();
    assert_eq!(after_dep, dep_src, "--root-only must not edit dependency files");
    assert!(
        after_main.contains("  text = io.read()\n"),
        "expected needless wait on dep interface method to be fixed:\n{after_main}"
    );
    assert!(
        !after_main.contains("if t is not str:"),
        "expected sure-encode `if t is not str:` to be simplified:\n{after_main}"
    );
    assert!(
        after_main.contains("if flag and s is str:") && after_main.contains("if s is not str:"),
        "ordinary non-encode `is str` / `is not str` checks must stay intact:\n{after_main}"
    );

    let ran = lsc(&dir, &["run", "--dev", "."]);
    assert!(ran.status.success(), "fixed program did not run: {}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "60\nhi\n{\"x\":7}\n");
}
