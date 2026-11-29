//! A dropped value that does nothing ("this value is dropped and does
//! nothing", compiler/lsc2/typer_statements.lsc, `noEffectValue`): `lsc fix`
//! removes it (compiler/lsc2/fix_repairs.lsc, `fxDropValue`, the
//! `dropped-value` fix) and keeps what the program does.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workspace(name: &str, main: &str, file: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fix_dropped_value").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), main).unwrap();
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

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// Each case's whole fixed file, a second `lsc fix` that changes nothing, and
/// a clean check.
fn fixes(name: &str, main: &str, want: &str) {
    fixes_in(name, "main.lsc", &["check", "--dev", "main.lsc"], main, want);
}

/// `fixes` for a file of another name, whose clean check is `check`.
fn fixes_in(name: &str, file: &str, check: &[&str], main: &str, want: &str) {
    let dir = workspace(name, main, file);
    let before = lsc(&dir, check);
    assert!(
        text(&before.stderr).contains("this value is dropped and does nothing"),
        "{name}: {}",
        text(&before.stderr)
    );
    let fixed = lsc(&dir, &["fix", file]);
    assert!(fixed.status.success(), "{name}: {}", text(&fixed.stderr));
    assert!(text(&fixed.stderr).contains("dropped-value at 1 place"), "{name}: {}", text(&fixed.stderr));
    assert_eq!(read(&dir, file), want, "{name}: lsc fix left:\n{}", read(&dir, file));
    let checked = lsc(&dir, check);
    assert!(checked.status.success(), "{name}: {}", text(&checked.stderr));
    let again = lsc(&dir, &["fix", file]);
    assert!(again.status.success(), "{name}: {}", text(&again.stderr));
    assert_eq!(read(&dir, file), want, "{name}: a second lsc fix changed the file:\n{}", read(&dir, file));
    assert!(!text(&again.stderr).contains("dropped-value"), "{name}: {}", text(&again.stderr));
}

/// `lsc fix` on a node-build library `file` in `dir`: it succeeds, the result
/// passes `lsc check --dev --lib`, and its text is returned.
fn node_fixed(dir: &Path, file: &str) -> String {
    let fixed = lsc(dir, &["fix", file]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let checked = lsc(dir, &["check", "--dev", "--lib", file]);
    assert!(checked.status.success(), "lsc fix left:\n{}\n{}", read(dir, file), text(&checked.stderr));
    read(dir, file)
}

/// A program `lsc fix` leaves as it is: the file is unchanged, and the
/// error is still reported.
fn keeps_its_error(name: &str, main: &str) {
    let dir = workspace(name, main, "main.lsc");
    let fixed = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fixed.stdout) + &text(&fixed.stderr);
    assert!(!fixed.status.success(), "{name}: {said}");
    assert!(said.contains("this value is dropped and does nothing"), "{name}: {said}");
    assert_eq!(read(&dir, "main.lsc"), main, "{name}: lsc fix changed the file:\n{said}");
    let checked = lsc(&dir, &["check", "--dev", "main.lsc"]);
    assert!(text(&checked.stderr).contains("this value is dropped and does nothing"), "{name}");
}

/// A bare `3` between two statements goes with its line.
#[test]
fn lsc_fix_deletes_a_dropped_value_mid_block() {
    fixes("middle", "fn main():\n  t = 1\n  3\n  print(t)\n", "fn main():\n  t = 1\n  print(t)\n");
}

/// A name or an operator on names, and the last statement of a function
/// that returns nothing, go the same way.
#[test]
fn lsc_fix_deletes_a_dropped_name_or_operator() {
    fixes("name-last", "fn main():\n  t = 1\n  print(t)\n  t\n", "fn main():\n  t = 1\n  print(t)\n");
    fixes("operator", "fn main():\n  t = 1\n  t + 2 > 1\n  print(t)\n", "fn main():\n  t = 1\n  print(t)\n");
}

/// A block's only statement becomes `pass`.
#[test]
fn lsc_fix_writes_pass_for_the_only_statement_of_a_block() {
    fixes(
        "only",
        "fn main():\n  t = 1\n  for x in [1, 2]:\n    3\n  print(t)\n",
        "fn main():\n  t = 1\n  for x in [1, 2]:\n    pass\n  print(t)\n",
    );
}

/// The body of a one-line arm, here `| else: null`, becomes `pass`.
#[test]
fn lsc_fix_writes_pass_for_a_one_line_arm() {
    fixes(
        "else-null",
        "struct P:\n  a: int\n\nfn main():\n  v: P | int = P(a: 1)\n  if v:\n    | is P: print(1)\n    | else: null\n  print(2)\n",
        "struct P:\n  a: int\n\nfn main():\n  v: P | int = P(a: 1)\n  if v:\n    | is P: print(1)\n    | else: pass\n  print(2)\n",
    );
    fixes(
        "if-arm",
        "fn main():\n  t = 1\n  if t > 0: 3\n  print(t)\n",
        "fn main():\n  t = 1\n  if t > 0: pass\n  print(t)\n",
    );
}

/// A trailing comment goes with the line.
#[test]
fn lsc_fix_takes_the_trailing_comment_with_the_line() {
    fixes(
        "comment",
        "fn main():\n  t = 1\n  3  // meant to return\n  print(t)\n",
        "fn main():\n  t = 1\n  print(t)\n",
    );
}

/// A trailing `null` that ends a `test` body goes.
#[test]
fn lsc_fix_deletes_a_trailing_null_in_a_test_body() {
    let head = "import lsc/testing\n\nfn three() -> int:\n  3\n\ndescribe \"sum\":\n  it \"adds\":\n    a = three()\n    testing.expectEqual(a, 3)!\n";
    fixes_in(
        "test-body",
        "sum.test.lsc",
        &["check", "--dev", "--tests", "."],
        &format!("{head}    null\n"),
        head,
    );
}

/// The same where no function comes before the `it` in its file (a test
/// file of `describe` blocks alone).
#[test]
fn lsc_fix_deletes_a_trailing_null_in_a_test_file_with_no_function() {
    let head =
        "import lsc/testing\n\ndescribe \"sum\":\n  it \"adds\":\n    testing.expectEqual(1 + 2, 3)!\n";
    fixes_in(
        "test-no-fn",
        "sum.test.lsc",
        &["check", "--dev", "--tests", "."],
        &format!("{head}    null\n"),
        head,
    );
}

/// A `| is null: null` arm becomes `pass`.
#[test]
fn lsc_fix_writes_pass_for_an_is_null_arm() {
    fixes(
        "is-null-arm",
        "fn main():\n  v: int | null = 1\n  if v:\n    | is null: null\n    | else: print(1)\n  print(2)\n",
        "fn main():\n  v: int | null = 1\n  if v:\n    | is null: pass\n    | else: print(1)\n  print(2)\n",
    );
}

/// A value that ends a branch of an `if` that has an `else` becomes `pass`
/// where other statements come before it, not a deleted line: deleting it
/// leaves the branch's other value (`two()`'s `int` here, a call's `Session`
/// against another branch's `Transition` in the sites this change was run
/// over), and where both branches then hold a value of their own type the
/// check refuses the `if`.
#[test]
fn lsc_fix_writes_pass_for_a_value_ending_a_branch_that_has_an_else() {
    fixes(
        "branch-with-else",
        "fn two() -> int:\n  2\n\nfn main():\n  t = 1\n  if t > 0:\n    two()\n    3\n  else:\n    print(1)\n  print(t)\n",
        "fn two() -> int:\n  2\n\nfn main():\n  t = 1\n  if t > 0:\n    two()\n    pass\n  else:\n    print(1)\n  print(t)\n",
    );
    fixes(
        "both-branches",
        "struct A:\n  n: int\n\nstruct B:\n  n: int\n\nfn a() -> A:\n  A(n: 1)\n\nfn b() -> B:\n  B(n: 2)\n\nfn main():\n  t = 1\n  for k in [1, 2]:\n    if k == t:\n      a()\n      null\n    else:\n      b()\n  print(t)\n",
        "struct A:\n  n: int\n\nstruct B:\n  n: int\n\nfn a() -> A:\n  A(n: 1)\n\nfn b() -> B:\n  B(n: 2)\n\nfn main():\n  t = 1\n  for k in [1, 2]:\n    if k == t:\n      a()\n      pass\n    else:\n      b()\n  print(t)\n",
    );
}

/// A dropped value that is not the last statement of its block is deleted
/// even inside a branch.
#[test]
fn lsc_fix_deletes_a_value_in_the_middle_of_a_branch() {
    fixes(
        "branch-middle",
        "fn main():\n  t = 1\n  if t > 0:\n    print(1)\n    3\n    print(2)\n  else:\n    print(3)\n  print(t)\n",
        "fn main():\n  t = 1\n  if t > 0:\n    print(1)\n    print(2)\n  else:\n    print(3)\n  print(t)\n",
    );
}

/// A statement that runs over lines is left alone, with its error: an open
/// bracket, a trailing operator, and a string that spans lines (`"` and
/// `raw'`).
#[test]
fn lsc_fix_leaves_a_dropped_value_that_runs_over_lines() {
    keeps_its_error("open-bracket", "fn main():\n  t = 1\n  (3\n    + 4)\n  print(t)\n");
    keeps_its_error("trailing-operator", "fn main():\n  t = 1\n  3 +\n    4\n  print(t)\n");
    keeps_its_error("multiline-string", "fn main():\n  t = 1\n  \"\n    a note\n  \"\n  print(t)\n");
    keeps_its_error("multiline-raw", "fn main():\n  t = 1\n  raw'\n    a note\n  '\n  print(t)\n");
}

/// A one-line `if` with no `else` whose body is `null` (a replayed
/// program's `if v is null: null`) has `pass` for its body, and the
/// `null` that ends a function declared `-> null` is that function's
/// value, which stays.
#[test]
fn lsc_fix_writes_pass_for_a_one_line_if_with_no_else() {
    fixes(
        "if-no-else",
        "fn lookup(n: int) -> int | null:\n  if n > 0: return n\n  null\n\nfn report(n: int) -> null:\n  v = lookup(n)\n  if v is null: null\n  null\n\nfn main():\n  _ = report(4)\n  print(\"done\")\n",
        "fn lookup(n: int) -> int | null:\n  if n > 0: return n\n  null\n\nfn report(n: int) -> null:\n  v = lookup(n)\n  if v is null: pass\n  null\n\nfn main():\n  _ = report(4)\n  print(\"done\")\n",
    );
}

/// An implementation with no result of a requirement the fix widens keeps
/// its body's `null`: `lsc fix` declares `-> null`, and that `null` is then
/// the value, so the dropped-value repair leaves it (the same program as
/// tests/m3_fix_host_waits.rs's `STORE`).
#[test]
fn lsc_fix_keeps_the_null_an_implementation_result_declaration_asks_for() {
    let store = "interface Store:\n  fn save[task](self, key: str)\n\nstruct Memory impl Store:\n  n: int in 0..10\n\n  fn save[task](self, key: str):\n    null\n\npub fn keep[task](s: Store, key: str) -> str:\n  _ <= s.save(key)\n  \"kept\"\n\npub fn memory() -> Store:\n  Memory(n: 1) as Store\n";
    let dir = workspace("store", store, "store.node.lsc");
    // The widened requirement leaves errors `lsc fix` does not repair in the
    // callers (as in tests/m3_fix_host_waits.rs, whose fix exits 1), so
    // only the fixed text is checked here.
    let _ = lsc(&dir, &["fix", "store.node.lsc"]);
    let after = read(&dir, "store.node.lsc");
    assert!(after.contains("  fn save[task](self, key: str) -> null:\n    null\n"), "lsc fix left:\n{after}");
    assert!(!after.contains("pass"), "lsc fix left:\n{after}");
}

/// In a node build the dropped `null`s of a method are repaired where they
/// are not the method's last statement on a line of its own: a `| is null:
/// null` arm and a `null` in the middle of the body, the end of a branch of a
/// multi-line `if (`, and a one-line `if v > 0: null` that ends a method. Each
/// result passes the check. (The `null` that ends a method with no result
/// stays, the test above.)
#[test]
fn lsc_fix_repairs_the_other_dropped_nulls_of_a_method_in_a_node_build() {
    let src = "struct Memory:\n  n: int in 0..10\n\n  fn arms(self, v: int | null):\n    null\n    if v:\n      | is null: null\n      | else: print(1)\n    print(2)\n\n  fn multi(self, v: int):\n    if (\n      v > 0\n    ):\n      print(1)\n      null\n    print(2)\n\n  fn one(self, v: int):\n    if v > 0: null\n\npub fn run() -> int:\n  m = Memory(n: 1)\n  m.arms(2)\n  m.multi(2)\n  m.one(2)\n  3\n";
    let dir = workspace("node-methods", src, "memory.node.lsc");
    let after = node_fixed(&dir, "memory.node.lsc");
    assert!(
        after.contains("  fn arms(self, v: int | null):\n    if v:\n      | is null: pass\n      | else: print(1)\n    print(2)\n"),
        "lsc fix left:\n{after}"
    );
    assert!(after.contains("      print(1)\n      pass\n    print(2)\n"), "lsc fix left:\n{after}");
    assert!(after.contains("  fn one(self, v: int):\n    if v > 0: pass\n"), "lsc fix left:\n{after}");
}

/// A value that ends a branch of an `if (` whose condition runs over lines
/// becomes `pass`, as for a one-line condition: the header line that closes
/// the condition is `):`, which is no function's signature.
#[test]
fn lsc_fix_writes_pass_for_a_branch_end_under_a_multiline_condition() {
    fixes(
        "multiline-if",
        "fn two() -> int:\n  2\n\nfn main():\n  t = 1\n  if (\n    t > 0\n  ):\n    two()\n    3\n  else:\n    print(1)\n  print(t)\n",
        "fn two() -> int:\n  2\n\nfn main():\n  t = 1\n  if (\n    t > 0\n  ):\n    two()\n    pass\n  else:\n    print(1)\n  print(t)\n",
    );
}
