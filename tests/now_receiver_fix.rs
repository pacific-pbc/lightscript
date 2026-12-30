//! `lsc fix`'s `now-receiver` rule (compiler/lsc/fix_now_receiver.lsc): a
//! call of a changing method, written without `now`,
//! takes the `now` its error names, before the receiver, a name or a field
//! path, wherever the call stands: a statement, a value, after a block
//! head, in a block call's block (Nov 24 2026). A name whose
//! binding can't be `mut` gets the check's "not a `mut` binding" error
//! instead, which this rule leaves alone.

#[path = "support/child_stdin.rs"]
mod child_stdin;
#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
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
        .join("now-receiver")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// What the program in `dir`'s main.lsc prints with `input` on its
/// standard input, built with `--dev`.
fn ran(dir: &Path, input: &str) -> String {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let mut child =
        Command::new(&exe).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child_stdin::feed(&mut child.stdin.take().unwrap(), input.as_bytes());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "run: {}", text(&out.stderr));
    text(&out.stdout)
}

/// Each shape: the check's error, its first line exactly, then `lsc fix` names the rule, writes
/// exactly the `now`, and the program prints what the call does.
#[test]
fn lsc_fix_writes_now_before_a_changing_receiver() {
    let cases = [
        (
            "statement",
            "fn main():\n  mut xs: List<int> = []\n  xs.push(1)\n  print(xs.length())\n",
            "fn main():\n  mut xs: List<int> = []\n  now xs.push(1)\n  print(xs.length())\n",
            "1\n",
            "`push` changes `xs`; write `now xs.push(...)`",
        ),
        (
            "value",
            "fn main():\n  mut xs: List<int> = [1, 2]\n  v = xs.pop()\n  print(v ?: 0)\n",
            "fn main():\n  mut xs: List<int> = [1, 2]\n  v = now xs.pop()\n  print(v ?: 0)\n",
            "2\n",
            "`pop` changes `xs`; write `now xs.pop(...)`",
        ),
        (
            "after-if-head",
            "fn main():\n  mut xs: List<int> = []\n  for v in [1, 2, 3]:\n    if v > 1: xs.push(v)\n  print(xs.length())\n",
            "fn main():\n  mut xs: List<int> = []\n  for v in [1, 2, 3]:\n    if v > 1: now xs.push(v)\n  print(xs.length())\n",
            "2\n",
            "`push` changes `xs`; write `now xs.push(...)`",
        ),
        (
            "block-call",
            "fn main():\n  mut xs: List<int> = []\n  [1, 2].each(): x =>\n    xs.push(x)\n  print(xs.length())\n",
            "fn main():\n  mut xs: List<int> = []\n  [1, 2].each(): x =>\n    now xs.push(x)\n  print(xs.length())\n",
            "2\n",
            "`push` changes `xs`; write `now xs.push(...)`",
        ),
        (
            "field",
            "struct H:\n  xs: List<int>\n\nfn main():\n  mut h = H(xs: [])\n  h.xs.push(1)\n  print(h.xs.length())\n",
            "struct H:\n  xs: List<int>\n\nfn main():\n  mut h = H(xs: [])\n  now h.xs.push(1)\n  print(h.xs.length())\n",
            "1\n",
            "`push` changes `h.xs`; write `now h.xs.push(...)`",
        ),
        (
            // A local declared without `mut`: `binding-keyword` writes it in
            // the next round, as the check's next error asks.
            "plain-decl",
            "fn main():\n  xs: List<int> = []\n  xs.push(1)\n  print(xs.length())\n",
            "fn main():\n  mut xs: List<int> = []\n  now xs.push(1)\n  print(xs.length())\n",
            "1\n",
            "`push` changes `xs`; write `now xs.push(...)`",
        ),
        (
            "mut-param",
            "fn add(mut xs: List<int>):\n  xs.push(1)\n\nfn main():\n  mut ys: List<int> = []\n  add(mut ys)\n  print(ys.length())\n",
            "fn add(mut xs: List<int>):\n  now xs.push(1)\n\nfn main():\n  mut ys: List<int> = []\n  add(mut ys)\n  print(ys.length())\n",
            "1\n",
            "`push` changes `xs`; write `now xs.push(...)`",
        ),
        (
            "indexed-element",
            "fn main():\n  mut xs = [[1]]\n  i = 0\n  if i < xs.length(): xs[i].push(2)\n  print(xs.get(0)?.length() ?: 0)\n",
            "fn main():\n  mut xs = [[1]]\n  i = 0\n  if i < xs.length(): now xs[i].push(2)\n  print(xs.get(0)?.length() ?: 0)\n",
            "2\n",
            "`push` changes `xs[i]`; write `now xs[i].push(...)`",
        ),
        (
            "field-indexed-element",
            "struct Grid:\n  mut rows: List<List<int>>\n\nfn main():\n  mut g = Grid(rows: [[1]])\n  i = 0\n  if i < g.rows.length(): g.rows[i].push(2)\n  print(g.rows.get(0)?.length() ?: 0)\n",
            "struct Grid:\n  mut rows: List<List<int>>\n\nfn main():\n  mut g = Grid(rows: [[1]])\n  i = 0\n  if i < g.rows.length(): now g.rows[i].push(2)\n  print(g.rows.get(0)?.length() ?: 0)\n",
            "2\n",
            "`push` changes `g.rows[i]`; write `now g.rows[i].push(...)`",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after, printed, error) in cases {
        let dir = workspace(name, before);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        if !said.contains(&format!("error: {error}\n")) {
            failures.push(format!("{name}: not the rule's error: {said}"));
            continue;
        }
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if !fix.status.success() || !text(&fix.stderr).contains("now-receiver") || fixed != after {
            failures.push(format!("{name}: {}{}\nwrote:\n{fixed}", text(&fix.stdout), text(&fix.stderr)));
            continue;
        }
        let out = ran(&dir, "");
        if out != printed {
            failures.push(format!("{name}: printed {out:?}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A receiver whose binding can't be `mut` (a `for` head, a `:=` name, a
/// parameter without `mut`, a local of a type that refuses `mut`) gets the
/// check's "not a `mut` binding" error, not "write `now`", so `lsc fix`
/// writes no `now` there, which would only meet that error with no edit
/// (a replay: 3 of 70 programs; Nov 24 2026).
#[test]
fn a_receiver_that_cant_be_mut_gets_the_mut_error() {
    let cases = [
        ("for-head", "fn main():\n  for xs in [[1], [2]]:\n    xs.push(3)\n    print(xs.length())\n"),
        ("plain-param", "fn add(xs: List<int>):\n  xs.push(1)\n\nfn main():\n  add([])\n"),
        ("walrus", "fn main():\n  if xs := [[1]].get(0):\n    xs.push(2)\n    print(xs.length())\n"),
        (
            "optional-local",
            "fn main():\n  xs: List<int> | null = [1]\n  if xs != null:\n    xs.push(2)\n    print(xs.length())\n",
        ),
    ];
    // The error's first line: a parameter takes `mut`; the others can't be
    // declared `mut`, so their line says why (and the help names the copy).
    let error = |name: &str| match name {
        "plain-param" => "error: `xs` is not a `mut` binding; declare it with `mut xs = ...`\n",
        "for-head" => "error: `xs` is not a `mut` binding, and a `for` head can't be declared `mut`\n",
        "walrus" => "error: `xs` is not a `mut` binding, and a `:=` name can't be declared `mut`\n",
        _ => "error: `xs` is not a `mut` binding, and its type `List<int> | null` can't be `mut`\n",
    };
    let mut failures = Vec::new();
    for (name, before) in cases {
        let dir = workspace(name, before);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        if !said.contains(error(name)) || said.contains("write `now xs.push") {
            failures.push(format!("{name}: not the `mut` error alone: {said}"));
            continue;
        }
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if fixed != before || text(&fix.stderr).contains("now-receiver") {
            failures.push(format!("{name}: {}{}\nwrote:\n{fixed}", text(&fix.stdout), text(&fix.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
