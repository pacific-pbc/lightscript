//! `lsc fix`'s `closure-param-types` rule (compiler/lsc2/fix_closures.lsc;
//! a survey of Nov 21 2026): a closure written
//! with typed parameters, or a typed return, is written without them, and
//! the program then runs.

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
        .join("closure-types")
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
  xs = [3, 1, 2]
  ys = xs.map((k: int) => k.add(1, saturate))
  m = Map(\"a\": 1)
  has = (d: Map<str, int>, k: str) => d.has(k)
  words = [\"ccc\", \"a\", \"bb\"]
  sorted = words.sortedBy((w: str) -> int: w.length())
  _ <= log.out(ys.length().text() + has(m, \"a\").text() + (sorted.get(0) ?: \"\"))
";

const AFTER: &str = "fn main[log]():
  xs = [3, 1, 2]
  ys = xs.map((k) => k.add(1, saturate))
  m = Map(\"a\": 1)
  has = (d, k) => d.has(k)
  words = [\"ccc\", \"a\", \"bb\"]
  sorted = words.sortedBy((w) => w.length())
  _ <= log.out(ys.length().text() + has(m, \"a\").text() + (sorted.get(0) ?: \"\"))
";

/// One typed parameter, two with a generic type whose `,` is the type's,
/// and a typed return written `-> T:`: the parse error's help names `lsc
/// fix`, which writes each without types and reports the rule; the program
/// runs.
#[test]
fn lsc_fix_takes_the_types_out_of_a_closures_parameters() {
    let dir = workspace("closures", BEFORE);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr);
    assert!(said.contains("expected `)`, found `:`"), "{said}");
    assert!(
        said.contains("where these parentheses are a closure's, `lsc fix <file>` takes the types out"),
        "{said}"
    );
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("closure-param-types"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), AFTER);
    assert_eq!(ran(&dir), "3truea\n");
}

/// A `:` where a `)` goes that is no closure's keeps its error, and `lsc
/// fix` writes nothing.
#[test]
fn lsc_fix_leaves_a_colon_that_is_no_closures() {
    let source = "fn main[log]():\n  x = (a: 1)\n  _ <= log.out(\"x\")\n";
    let dir = workspace("not-closure", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(text(&fix.stderr).contains("expected `)`, found `:`"), "{}", text(&fix.stderr));
    assert!(!text(&fix.stderr).contains("closure-param-types"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// A function type with named parameters, as TypeScript writes one, has a
/// closure's shape, but its rewrite fails to parse at its own `=>`: the
/// user's error comes back at its own place, and nothing is written.
#[test]
fn lsc_fix_leaves_a_function_types_named_parameters() {
    let source =
        "fn apply(f: (k: int) => int, v: int) -> int:\n  f(v)\n\nfn main[log]():\n  _ <= log.out(\"x\")\n";
    let dir = workspace("fn-type", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(
        text(&fix.stderr).contains("main.lsc:1:15: error: expected `)`, found `:`"),
        "{}",
        text(&fix.stderr)
    );
    assert!(!text(&fix.stderr).contains("closure-param-types"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}

/// The guard is measured in the rewritten text: a typed closure whose own
/// body fails to parse passes the guard, so the body's error is the one
/// the user sees. The closure's rewrite, made before that error, is written
/// all the same, as `lsc fix` writes a named file's syntax edits before an
/// error it cannot rewrite.
#[test]
fn lsc_fix_passes_a_closure_whose_body_fails_and_shows_the_bodys_error() {
    let source = "fn main[log]():\n  xs = [1]\n  ys = xs.map((k: int) => )\n  _ <= log.out(\"x\")\n";
    let dir = workspace("broken-body", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!fix.status.success(), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert!(!text(&fix.stderr).contains("expected `)`, found `:`"), "{}", text(&fix.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "fn main[log]():\n  xs = [1]\n  ys = xs.map((k) => )\n  _ <= log.out(\"x\")\n"
    );
}

/// A `,` after `-> T` that ends the call's argument, and a default value
/// in a typed parameter: neither is written, and each keeps its error.
#[test]
fn lsc_fix_leaves_a_return_type_before_a_comma_and_a_default_value() {
    for (name, line) in [
        ("comma", "  g((w: str) -> int, x: 1)"),
        ("default", "  f = (k: int = 1) => k"),
        // A range type's `<` opens no bracket: the `,` and the
        // `=` still end the type, so the help promises nothing either.
        ("comma-range", "  g((w: str) -> int in 0..<3, x: 1)"),
        ("default-range", "  f = (a: int in 0..<3, b: int = 1) => a"),
    ] {
        let source = format!("fn main[log]():\n{line}\n  _ <= log.out(\"x\")\n");
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        assert!(
            !text(&check.stderr).contains("`lsc fix <file>` takes the types out"),
            "{name}: the help promises an edit the rule refuses: {}",
            text(&check.stderr)
        );
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("closure-param-types"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}

/// A typed closure whose body holds another typed closure on the same
/// line: the first rewrite's refusal at the inner `:` comes after the outer
/// body opens, measured in the rewritten text, so both are written.
#[test]
fn lsc_fix_writes_a_typed_closure_inside_another() {
    let source = "fn main[log]():\n  g = (c: int) => c\n  h = (a: int, b: int) => g((c: int) => c)\n  _ <= log.out(\"x\")\n";
    let dir = workspace("nested", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("  g = (c) => c\n"), "{fixed}\n{}", text(&fix.stderr));
    assert!(fixed.contains("  h = (a, b) => g((c) => c)\n"), "{fixed}\n{}", text(&fix.stderr));
}

/// A typed return longer than the start of the body, whose body holds a
/// typed closure: the guard is where the rewritten `=>` starts, so the
/// inner closure's refusal comes after it, and both are written.
#[test]
fn lsc_fix_writes_a_typed_return_whose_body_holds_a_typed_closure() {
    let source =
        "fn main[log]():\n  h = (a: int) -> Map<str, int>: f((c: int) => c)\n  _ <= log.out(\"x\")\n";
    let dir = workspace("typed-return-nested", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(fixed.contains("  h = (a) => f((c) => c)\n"), "{fixed}\n{}", text(&fix.stderr));
}
