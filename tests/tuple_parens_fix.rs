//! `lsc fix`'s `tuple-parens` rule (compiler/lsc2/parser.lsc,
//! `tupleParensRange`; fix_syntax.lsc): Python's tuple binding, `a, b = x`,
//! is refused with an error that says how LightScript binds a tuple's
//! parts, and `lsc fix` puts the names, and a value of several parts, in
//! parentheses; `now a, b = b, a + b` gets help alone (a replay of lsc's
//! fixes, Nov 24 2026).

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
        .join("tuple-parens")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What the program in `dir`'s main.lsc prints, built with `--dev`.
fn ran(dir: &Path) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

/// Each shape: the check names the parentheses and promises the edit,
/// `lsc fix` writes exactly it under its rule, and the program runs.
#[test]
fn lsc_fix_puts_a_tuple_bindings_names_in_parentheses() {
    let cases = [
        (
            "call",
            "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  base, rest = pair(3)\n  print(f'${base} ${rest}')\n",
            "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  (base, rest) = pair(3)\n  print(f'${base} ${rest}')\n",
            "3 4\n",
        ),
        (
            "values",
            "fn main():\n  t = 10\n  base, rest = t + 1, t - 1\n  print(f'${base} ${rest}')\n",
            "fn main():\n  t = 10\n  (base, rest) = (t + 1, t - 1)\n  print(f'${base} ${rest}')\n",
            "11 9\n",
        ),
        (
            "after-a-head",
            "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  let base = 0\n  if true: a, b = pair(3)\n  print(base)\n",
            "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  let base = 0\n  if true: (a, b) = pair(3)\n  print(base)\n",
            "0\n",
        ),
        (
            "three-and-skip",
            "fn main():\n  triple = (1, 2, 3)\n  a, _, c = triple\n  print(f'${a} ${c}')\n",
            "fn main():\n  triple = (1, 2, 3)\n  (a, _, c) = triple\n  print(f'${a} ${c}')\n",
            "1 3\n",
        ),
    ];
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(said.contains("a tuple's parts are bound in parentheses"), "{name}: {said}");
        assert!(said.contains("`lsc fix` makes this edit"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("tuple-parens"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
        assert_eq!(ran(&dir), printed, "{name}");
    }
}

/// `now a, b = b, a + b`, Python's swap-and-step: `now` assigns one name
/// at a time, so the help says to bind the new parts first, promises no
/// edit, and `lsc fix` leaves the text.
#[test]
fn lsc_check_explains_a_now_tuple_binding_and_fix_leaves_it() {
    let source =
        "fn main():\n  let a = 0\n  let b = 1\n  for _ in 0.until(5):\n    now a, b = b, a + b\n  print(a)\n";
    let dir = workspace("now", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("`now` assigns one name at a time, not a tuple's parts"), "{said}");
    assert!(said.contains("then assign each name: `now a = next_a`"), "{said}");
    assert!(!said.contains("`lsc fix` makes this edit"), "{said}");
    assert!(!said.contains("repairs this error"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// What the rule leaves, with no promise: Go's `a, b := f()`, which binds
/// with `:=`.
#[test]
fn lsc_check_promises_no_tuple_edit_it_does_not_make() {
    let source = "fn f() -> (int, int):\n  (1, 2)\n\nfn main():\n  a, b := f()\n  print(a)\n";
    let dir = workspace("go-style", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(!said.contains("tuple-parens") && !said.contains("puts the names"), "{said}");
}

/// A Python binding the parentheses do not fix: `a, b = pair(3) pair(4)`
/// still fails on its line with them, so the check names the parentheses
/// but promises no edit, and `lsc fix` leaves the text
/// (`Parser.tupleParensParse`).
#[test]
fn lsc_check_withholds_the_promise_where_the_parentheses_do_not_parse() {
    let source =
        "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  a, b = pair(3) pair(4)\n  print(a)\n";
    let dir = workspace("still-fails", source);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("a tuple's parts are bound in parentheses"), "{said}");
    assert!(!said.contains("`lsc fix` makes this edit"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}
