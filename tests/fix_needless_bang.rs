//! `!` on a value that cannot fail ("nothing to bubble"): `lsc fix` drops
//! it (compiler/lsc2/fix_repairs.lsc, `fxDropBang`, the `needless-bang`
//! fix), and leaves a `T | null`'s `!`, whose `null` takes a value or a way
//! out with `?:`, which only the program can choose (typer_errors.lsc,
//! `nullBangHelp`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, main: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fix_needless_bang").join(name);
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

/// Each `!` with nothing to pass up goes, and the program then checks
/// clean: a plain call's, a `-> null` function's, one inside a line, and
/// the second of `.await!!`.
#[test]
fn lsc_fix_drops_a_bang_on_a_value_that_cannot_fail() {
    let cases = [
        ("plain", "fn two() -> int:\n  2\n\nfn main():\n  x = two()!\n  print(x)\n", "  x = two()\n"),
        ("null-only", "fn note() -> null:\n  null\n\nfn main():\n  note()!\n  print(1)\n", "  note()\n"),
        ("in-a-line", "fn two() -> int:\n  2\n\nfn main():\n  print(two()!)\n", "  print(two())\n"),
        (
            "await-twice",
            "fn label[fs](p: str) -> str | IoError:\n  found <= fs.exists(p)\n  if found is IoError: return found\n  \
             if found: \"yes\" else: \"no\"\n\nfn main[fs]() -> null | IoError:\n  t = label(\"/\").await!!\n  print(t)\n",
            "  t = label(\"/\").await!\n",
        ),
    ];
    for (name, main, line) in cases {
        let dir = workspace(name, main);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fixed.status.success(), "{name}: {}", text(&fixed.stderr));
        assert!(text(&fixed.stderr).contains("needless-bang at 1 place"), "{name}: {}", text(&fixed.stderr));
        let after = read(&dir);
        assert!(after.contains(line), "{name}: lsc fix left:\n{after}");
        let checked = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(checked.status.success(), "{name}: {}", text(&checked.stderr));
    }
}

/// A `t!` or `p.a!` statement on a value that cannot fail, whose value is
/// dropped, goes with its line, or becomes `pass` where it is its block's
/// only statement: without the `!` it would be a bare name that does
/// nothing, which the check refuses. Where the statement ends a
/// block whose value is used, only the `!` goes.
#[test]
fn lsc_fix_drops_a_bare_bang_statement_and_keeps_a_block_value() {
    let two = "fn two() -> int:\n  2\n\n";
    let cases = [
        // not the last statement
        ("middle", "fn main():\n  t = two()\n  t!\n  print(t)\n", "  t = two()\n  print(t)\n"),
        // the last line of a function that returns nothing
        ("unit-last", "fn main():\n  t = two()\n  print(t)\n  t!\n", "  t = two()\n  print(t)\n"),
        // the only statement of a loop body
        (
            "loop-body",
            "fn main():\n  t = two()\n  for x in [1, 2]:\n    t!\n  print(t)\n",
            "  for x in [1, 2]:\n    pass\n  print(t)\n",
        ),
        // the last line of a loop body that has another
        (
            "loop-last",
            "fn main():\n  t = two()\n  for x in [1, 2]:\n    print(x)\n    t!\n  print(t)\n",
            "  for x in [1, 2]:\n    print(x)\n  print(t)\n",
        ),
        // the body of a one-line branch, then another statement
        (
            "arm",
            "fn main():\n  t = two()\n  ok = t > 1\n  if ok: t!\n  print(t)\n",
            "  if ok: pass\n  print(t)\n",
        ),
        // a pipe-case arm
        (
            "pipe-arm",
            "struct P:\n  a: int\n\nfn main():\n  t = two()\n  v: P | int = P(a: 1)\n  if v:\n    | is P: t!\n    | else: print(1)\n  print(t)\n",
            "    | is P: pass\n    | else: print(1)\n",
        ),
        // a trailing comment goes with the statement
        (
            "comment",
            "fn main():\n  t = two()\n  t!  // checked above\n  print(t)\n",
            "  t = two()\n  print(t)\n",
        ),
        // a field path
        (
            "field",
            "struct P:\n  a: int\n\nfn main():\n  p = P(a: 1)\n  p.a!\n  print(p.a)\n",
            "  p = P(a: 1)\n  print(p.a)\n",
        ),
    ];
    for (name, main, line) in cases {
        let dir = workspace(name, &format!("{two}{main}"));
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fixed.status.success(), "{name}: {}", text(&fixed.stderr));
        let after = read(&dir);
        assert!(after.contains(line), "{name}: lsc fix left:\n{after}");
        assert!(!after.contains("!\n"), "{name}: a `!` is left:\n{after}");
        let checked = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(checked.status.success(), "{name}: {}", text(&checked.stderr));
    }

    // A task wait keeps its wait: only the `!` goes.
    for (name, wait) in [("await-field", "h.await!"), ("await-prefix", "await h!")] {
        let src =
            format!("fn work() -> int:\n  2\n\nfn main[task]():\n  h = task work()\n  {wait}\n  print(1)\n");
        let dir = workspace(name, &src);
        let fixed = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fixed.status.success(), "{name}: {}", text(&fixed.stderr));
        let want = wait.trim_end_matches('!');
        assert!(
            read(&dir).contains(&format!("  {want}\n  print(1)\n")),
            "{name}: lsc fix left:\n{}",
            read(&dir)
        );
        let checked = lsc(&dir, &["check", "--dev", "main.lsc"]);
        assert!(checked.status.success(), "{name}: {}", text(&checked.stderr));
    }

    // The last statement of a block whose value is used is its value: only
    // the `!` goes.
    let value = format!("{two}fn three() -> int:\n  t = two()\n  t!\n\nfn main():\n  print(three())\n");
    let dir = workspace("bare-value", &value);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert!(read(&dir).contains("  t = two()\n  t\n"), "lsc fix left:\n{}", read(&dir));
    let checked = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
}

/// A `T | null`'s `!` keeps its error, whose help names `?:`, and `lsc fix`
/// leaves the file as it was.
#[test]
fn lsc_fix_leaves_a_bang_on_a_value_that_may_be_null() {
    let main = "fn main():\n  m = Map<str, int>()\n  v = m.get(\"a\")!\n  print(v)\n";
    let dir = workspace("may-be-null", main);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fixed.status.success());
    let said = text(&fixed.stderr);
    assert!(said.contains("nothing to bubble: `m.get(\"a\")` has no error type"), "{said}");
    assert!(said.contains("give the `null` a value with `?:`"), "{said}");
    assert!(!said.contains("makes this edit"), "{said}");
    assert_eq!(read(&dir), main);
}

/// A function whose body holds an error lsc2's fix does not repair, here a
/// `JsonError` test that never holds, is set aside, and the rest of the
/// program is still fixed: the needless `!` in `main` goes, the set-aside
/// function keeps its text, and its error is still reported (as in a tuning
/// run's promise-miss programs, json-config). Before, such an error in
/// a function's body made `lsc fix` refuse the whole program.
#[test]
fn lsc_fix_sets_aside_a_function_it_does_not_repair_and_fixes_the_rest() {
    let kind = "fn kind(text: str) -> str:\n  doc = json.parse(text)\n  if doc is json.JsonError: return \"bad\"\n  \
                node = doc.get(doc.root(), \"n\")\n  if node is json.JsonError: return \"never\"\n  \"ok\"\n";
    let main = format!(
        "import lsc/json\n\n{kind}\nfn two() -> int:\n  2\n\nfn main[log]():\n  x = two()!\n  _ <= log.out(x.text() + kind(\"{{}}\"))\n"
    );
    let dir = workspace("set-aside", &main);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(said.contains("1 function has an error that lsc fix does not repair"), "{said}");
    assert!(said.contains("needless-bang at 1 place"), "{said}");
    let after = read(&dir);
    assert!(after.contains("  x = two()\n"), "the needless `!` stays:\n{after}");
    assert!(after.contains(kind), "the set-aside function changed:\n{after}");
    let check = lsc(&dir, &["check", "main.lsc"]);
    let checked = text(&check.stdout) + &text(&check.stderr);
    assert!(!check.status.success(), "{checked}");
    assert!(checked.contains("this test is never true"), "{checked}");
}
