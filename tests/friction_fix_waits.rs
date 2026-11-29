//! `lsc migrate` and `lsc fix` rewrite the wait changes of the friction
//! log's compiler items (docs/upgrading/next/waits-friction-log-items-1-10-11-13.md):
//! 1. A `while x <:= f():` loop whose body lets an error in `x` go round
//!    again, a compile error now (item 10), becomes the loop it was:
//!    `while true:`, then `x <= f()` and `if x is null: break`. That adds
//!    lines, in a module of its own too, and every other line of every file
//!    stays (src/fix_loops.rs). It is `lsc migrate`'s `loops-go-on`
//!    migration: `lsc fix` leaves the loop and says so.
//! 2. A wait for a function of the program's own that waits on no path
//!    (item 1's "made pure" trap) is dropped by `lsc fix` (the
//!    `needless-wait` fix): `x <= f()` becomes `x = f()` and `await f()`
//!    becomes `f()`, a module's `x <= m.f()` too (src/fix.rs,
//!    `drop_needless_wait`).
//!
//! Each fixed program runs natively and, where node is on PATH, on node.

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
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("friction_fix_waits").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// Every refusal these builds take runs the old scans too and fails where
/// they differ from the fast ones (`LSC_REFUSAL_SCANS=verify`).
fn lsc(dir: &Path, args: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path())
        .current_dir(dir)
        .env("LSC_REFUSAL_SCANS", "verify")
        .args(args)
        .output()
        .unwrap()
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

const MAIN: &str = "import reader

fn pure() -> int: 2

fn note(n: int) -> null:
  if n > 9: return null
  null

fn main[proc, log]() -> null | IoError:
  n <= pure()
  await note(n)
  count <= reader.chunks()
  _ <= log.out(count! > 0)
  after <= reader.after()
  _ <= log.out(after)
  <= note(after)
  null
";

const READER: &str = "pub fn chunks[proc]() -> int | IoError:
  p <= proc.start(\"/bin/echo\", args: [\"hi\"])
  child = p!
  let count = 0
  while chunk <:= child.stdout.read(max: 16384):
    now count = count.add(1, saturate)
  let more = 0
  while (piece <:= child.stdout.read(max: 16384)) and more < 3:
    now more = more + 1
  _ <= child.wait()
  now child.close()
  count

pub fn after() -> int: 1
";

/// `lsc fix` drops the needless waits, a fix, and leaves the loops, a
/// migration, saying which `lsc migrate` writes them.
#[test]
fn lsc_fix_drops_needless_waits_and_leaves_the_loops_to_lsc_migrate() {
    let dir = workspace("loops-fix", &[("main.lsc", MAIN), ("reader/reader.lsc", READER)]);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let check = lsc(&dir, &["check", "main.lsc"]);
    let err = text(&check.stderr);
    for want in [
        "reader/reader.lsc:5:9: error: this loop goes round again after an error",
        "main.lsc:10:8: error: nothing to wait for: `pure` does not do I/O",
    ] {
        assert!(err.contains(want), "{want}:\n{err}");
    }
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(fixed.status.code(), Some(1), "{}", text(&fixed.stderr));
    let err = text(&fixed.stderr);
    assert!(err.contains("lsc fix: left code for 1 migration, which only `lsc migrate` rewrites"), "{err}");
    assert!(err.contains("  loops-go-on, since "), "{err}");
    let main_fixed = MAIN
        .replace("n <= pure()", "n = pure()")
        .replace("await note(n)", "note(n)")
        .replace("after <= reader.after()", "after = reader.after()")
        .replace("  <= note(after)", "  note(after)");
    assert_eq!(read(&dir, "main.lsc"), main_fixed);
    assert_eq!(read(&dir, "reader/reader.lsc"), READER);
}

/// A loop whose body stops at the error, returns it, passes it up with
/// `!`, or tests it with `is` before going round is no error, and `lsc fix`
/// leaves it as it is.
#[test]
fn a_loop_that_handles_its_error_is_left_as_it_is() {
    let main = "fn main[proc, log]() -> null | IoError:
  p <= proc.start(\"/bin/echo\", args: [\"hi\"])
  child = p!
  let out = \"\".bytes()
  while chunk <:= child.stdout.read(max: 16384):
    now out = out + chunk!
  while piece <:= child.stdout.read(max: 16384):
    if piece:
      | is IoError: return piece
      | else: _ <= log.out(piece.length())
  while part <:= child.stdout.read(max: 16384):
    if part is IoError: break
    _ <= log.out(part.length())
  while bit <:= child.stdout.read(max: 16384):
    if bit is IoError: continue
    _ <= log.out(bit.length())
  _ <= log.out(out.textLossy().trim())
  _ <= child.wait()
  now child.close()
  null
";
    let dir = workspace("handled", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(read(&dir, "main.lsc"), main);
    runs_on_both(&dir, &["main.lsc"], "hi\n");
}

/// A needless wait in a head binding (the head rule's `if y <= f():`,
/// and `<:=`) becomes `:=`, in brackets before `and`, for a module's
/// function too; the file's other needless waits are fixed with it.
#[test]
fn a_needless_wait_in_a_head_binding_becomes_a_plain_binding() {
    let main = "import util

fn pure(n: int in 0..9) -> int in 0..9 | null:
  if n == 0: return null
  n

fn failing(n: int in 0..9) -> int in 0..9 | IoError | null:
  if n == 1: return OtherIoError(message: \"one\")
  pure(n)

fn main[log]() -> null | IoError:
  if y <= pure(2):
    _ <= log.out(y)
  while w <= pure(0):
    _ <= log.out(w)
  if z <= util.pure(3) and z > 2:
    _ <= log.out(z)
  if v <= failing(4)!:
    _ <= log.out(v)
  await util.quiet(5)
  if q <:= util.pure(6):
    _ <= log.out(q)
  _ <= log.out(\"end\")
  null
";
    let util = "pub fn pure(n: int in 0..9) -> int in 0..9 | null:
  if n == 0: return null
  n

pub fn quiet(n: int in 0..9):
  pass
";
    let dir = workspace("heads", &[("main.lsc", main), ("util/util.lsc", util)]);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let err = text(&check.stderr);
    for want in [
        "main.lsc:12:11: error: nothing to wait for: `pure` does not do I/O",
        "as in `if y := pure(2):`",
        "main.lsc:14:14: error: nothing to wait for: `pure` does not do I/O",
        "as in `while w := pure(0):`",
        "main.lsc:16:15: error: nothing to wait for: `util.pure` does not do I/O",
        "as in `if (z := util.pure(3)) and z > 2:`",
        "as in `if v := failing(4)!:`",
        "as in `util.quiet(5)`",
        "as in `if q := util.pure(6):`",
    ] {
        assert!(err.contains(want), "{want}:\n{err}");
    }
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        main.replace("if y <= pure(2):", "if y := pure(2):")
            .replace("while w <= pure(0):", "while w := pure(0):")
            .replace("if z <= util.pure(3) and z > 2:", "if (z := util.pure(3)) and z > 2:")
            .replace("if v <= failing(4)!:", "if v := failing(4)!:")
            .replace("await util.quiet(5)", "util.quiet(5)")
            .replace("if q <:= util.pure(6):", "if q := util.pure(6):")
    );
    runs_on_both(&dir, &["main.lsc"], "2\n3\n4\n6\nend\n");
}

/// A statement `<=` whose call is on the next line: `lsc fix` leaves that
/// wait, and its error, for a hand fix, so the file keeps its lines.
#[test]
fn a_needless_statement_wait_over_two_lines_is_left_as_it_is() {
    let main = "fn f(): pass\n\nfn main():\n  <=\n    f()\n";
    let dir = workspace("two-lines", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert_eq!(fixed.status.code(), Some(1), "{err}");
    assert!(err.contains("nothing to wait for: `f` does not do I/O"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
}

/// A wait on `print` whose value is bound or used: taking the wait off
/// would leave `x = print(1)`, which has no value, one error for another,
/// so `lsc fix` leaves it (the language lead; a tuning
/// replay). A statement's wait on `print`, at its line's start or
/// after a block head's `:`, still goes.
#[test]
fn a_needless_wait_on_a_bound_print_is_left_as_it_is() {
    let main = "fn main():\n  x <= print(1)\n";
    let dir = workspace("print-bound", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let err = text(&fixed.stderr);
    assert_eq!(fixed.status.code(), Some(1), "{err}");
    assert!(err.contains("nothing to wait for: `print` does not do I/O"), "{err}");
    assert_eq!(read(&dir, "main.lsc"), main);
    let main = "fn f(): pass\n\nfn main():\n  shown = true\n  if shown: await print(1)\n  <= print(2)\n  if shown: <= print(3)\n  if shown: <= f()\n";
    let dir = workspace("print-statements", &[("main.lsc", main)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn f(): pass\n\nfn main():\n  shown = true\n  if shown: print(1)\n  print(2)\n  if shown: print(3)\n  if shown: f()\n"
    );
}

/// A call of a function that lists `keychain` waits (src/check.rs,
/// `call_wait`), even where its body does not, so `if got <= token():`
/// whose body reads `got` nowhere gets the help that names the wait, as
/// for any call that can wait (`may_wait` once lacked
/// `keychain`). Checked only: a native build on Linux refuses `keychain`.
#[test]
fn a_head_wait_for_a_function_that_lists_keychain_gets_its_help() {
    let dir = workspace(
        "keychain-wait",
        &[(
            "main.lsc",
            "fn token[keychain]() -> int | null:\n  1\n\nfn main[keychain, log]():\n  if got <= token(): _ <= log.out(\"got one\")\n",
        )],
    );
    let out = lsc(&dir, &["check", "main.lsc"]);
    assert!(!out.status.success(), "{}", text(&out.stderr));
    let wanted = "help: `got <= token()` in a head waits and binds `got` only when the body reads `got`; to wait and test for `null` without reading it, write `got <:= token()`";
    assert!(text(&out.stderr).contains(wanted), "{}", text(&out.stderr));
}

const NOTE: &str = "fn note[fs](p: str):
  t <= fs.readTextStrict(p)

";

/// `lsc fix` on `main.lsc` holding `NOTE` and `body`: the text it leaves
/// and its standard error.
fn fixed_text(name: &str, body: &str) -> (String, String) {
    let source = format!("{NOTE}{body}");
    let dir = workspace(name, &[("main.lsc", source.as_str())]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    (read(&dir, "main.lsc"), text(&fixed.stderr))
}

/// A plain `x = f()` of a waiting function that gives no value becomes
/// `await f()`, as the check's message asks, beside an ordinary missing
/// wait in the same round (tests/help/friction-wait-no-value.lsc).
#[test]
fn a_no_value_calls_plain_binding_becomes_await() {
    let body = "fn size[fs](p: str) -> int:
  t <= fs.readTextStrict(p)
  if t is str: t.length() else: 0

fn main[fs, log]():
  x = note(\"/etc/hosts\")
  n = size(\"/etc/hosts\")
  _ <= log.out(n > 0)
";
    let (after, stderr) = fixed_text("no-value-plain", body);
    assert_eq!(
        after,
        format!(
            "{NOTE}fn size[fs](p: str) -> int:
  t <= fs.readTextStrict(p)
  if t is str: t.length() else: 0

fn main[fs, log]():
  await note(\"/etc/hosts\")
  n <= size(\"/etc/hosts\")
  _ <= log.out(n > 0)
"
        ),
        "{stderr}"
    );
}

/// Anywhere else a no-value call is bound, `lsc fix` writes no wait there
/// and the check's own error reaches the author: `let y = note(p)` and
/// `w: null = note(p)` keep their text, and `mut y = note(p)` keeps its
/// call (`<=` would still be an error, and replacing the name would garble
/// `let`, `mut` or the type). Before the fix, `let y = note(p)` became
/// `let await note(p)`, whose reread failed with a syntax error
/// ("expected") about text not in the file, and the check's own error
/// never showed. For `mut y = note(p)` the check's first error is that
/// `mut` needs a struct or collection, since the binding's type is `null`:
/// `lsc fix` writes `let` in its place (`binding-keyword`), and the
/// call is then a `let` binding's, left alone as the first case's is; its
/// wait line is not asserted here.
#[test]
fn a_no_value_calls_other_bindings_are_left_alone() {
    let cases = [
        ("no-value-let", "  let y = note(\"/etc/hosts\")\n", "  let y = note(\"/etc/hosts\")\n", true),
        ("no-value-typed", "  w: null = note(\"/etc/hosts\")\n", "  w: null = note(\"/etc/hosts\")\n", true),
        ("no-value-mut", "  mut y = note(\"/etc/hosts\")\n", "  let y = note(\"/etc/hosts\")\n", false),
    ];
    for (name, line, left, says_wait) in cases {
        let body = format!("fn main[fs, log]():\n{line}  _ <= log.out(\"done\")\n");
        let (after, stderr) = fixed_text(name, &body);
        let want = format!("fn main[fs, log]():\n{left}  _ <= log.out(\"done\")\n");
        assert_eq!(after, format!("{NOTE}{want}"), "{name}: {stderr}");
        assert!(!stderr.contains("go on making"), "{name}: {stderr}");
        assert!(!stderr.contains("expected"), "{name}: a syntax error in text lsc fix wrote: {stderr}");
        if says_wait {
            assert!(stderr.contains("`note` waits for I/O; write `await note(...)`"), "{name}: {stderr}");
        }
    }
}

/// A statement `note(p)` of a no-value call is no binding: it takes
/// `await`, as any waiting call's statement does (tests/s9_fix_waits.rs).
#[test]
fn a_no_value_calls_statement_takes_await() {
    let body = "fn main[fs, log]():\n  note(\"/etc/hosts\")\n  _ <= log.out(\"done\")\n";
    let (after, stderr) = fixed_text("no-value-statement", body);
    assert_eq!(
        after,
        format!("{NOTE}fn main[fs, log]():\n  await note(\"/etc/hosts\")\n  _ <= log.out(\"done\")\n"),
        "{stderr}"
    );
}

/// A needless wait on a built-in method goes, as on a function of the
/// program's own (tests/help/wait-no-io-method.lsc); a built-in whose
/// message says more, as `reader`'s, is not that error and keeps its text.
#[test]
fn a_builtins_needless_wait_goes_and_readers_stays() {
    let dir = workspace(
        "builtin-needless",
        &[("main.lsc", "fn main[log]():\n  xs = [1, 2, 3]\n  n <= xs.length()\n  _ <= log.out(n)\n")],
    );
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(
        read(&dir, "main.lsc"),
        "fn main[log]():\n  xs = [1, 2, 3]\n  n = xs.length()\n  _ <= log.out(n)\n",
        "{}",
        text(&fixed.stderr)
    );
    let reader = "fn main[stdio, log]():\n  r <= stdio.input.reader()\n  _ <= log.out(\"made\")\n";
    let dir = workspace("reader-needless", &[("main.lsc", reader)]);
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    assert_eq!(read(&dir, "main.lsc"), reader, "{}", text(&fixed.stderr));
}
