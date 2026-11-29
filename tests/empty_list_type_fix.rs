//! `lsc fix`'s `empty-list-type` rule (compiler/lsc2/fix_empty_list_type.lsc):
//! an unannotated `x = []`, `let x = []` or `mut x = []` is an error, "cannot
//! infer the element type of `[]`", and where the uses after it in its block
//! agree on the element type, the error's help names the annotation, which
//! `lsc fix` writes, so the program builds (Nov 25 2026: 34 of
//! 35 such failures in one program pushed to the list later in the function).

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
        .join("empty-list-type")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// A fresh directory holding each `(path, text)` of `files`.
fn workspace_of(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = workspace(name, "");
    for (path, source) in files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, source).unwrap();
    }
    dir
}

/// Each source of the element type: `lsc fix` names the rule and writes the
/// file below, keeping `let`, `mut` or a plain binding as written, which
/// then runs and prints what it should.
#[test]
fn lsc_fix_writes_the_element_type_later_uses_name() {
    let cases = [
        (
            "push",
            "fn main():\n  mut xs = []\n  for i in 0.until(3):\n    now xs.push(i)\n  print(xs)\n",
            "fn main():\n  mut xs: List<int> = []\n  for i in 0.until(3):\n    now xs.push(i)\n  print(xs)\n",
            "[0, 1, 2]\n",
        ),
        // A push in a nested loop of a name bound after the list.
        (
            "push-nested",
            "fn main():\n  mut cells = []\n  for row in [\"a,b\", \"c\"]:\n    for cell in row.split(\",\"):\n      t = cell.trim()\n      now cells.push(t)\n  print(cells.length())\n",
            "fn main():\n  mut cells: List<str> = []\n  for row in [\"a,b\", \"c\"]:\n    for cell in row.split(\",\"):\n      t = cell.trim()\n      now cells.push(t)\n  print(cells.length())\n",
            "3\n",
        ),
        // A task's handle, as a parallel-squares row pushes it.
        (
            "task-handle",
            "fn square(n: int in 0..1000) -> int:\n  n * n\n\nfn main[task]():\n  mut hs = []\n  nums: List<int in 0..1000> = [2, 3]\n  for n in nums:\n    now hs.push(task square(n))\n  let total = 0\n  for h in hs:\n    sq <= h\n    now total = total.add(sq, saturate)\n  print(total)\n",
            "fn square(n: int in 0..1000) -> int:\n  n * n\n\nfn main[task]():\n  mut hs: List<Task<int>> = []\n  nums: List<int in 0..1000> = [2, 3]\n  for n in nums:\n    now hs.push(task square(n))\n  let total = 0\n  for h in hs:\n    sq <= h\n    now total = total.add(sq, saturate)\n  print(total)\n",
            "13\n",
        ),
        // `return x` where the function declares `-> List<str>`.
        (
            "return",
            "fn none(n: int) -> List<str>:\n  out = []\n  if n > 0: return out\n  [\"x\"]\n\nfn main():\n  print(none(1).length())\n",
            "fn none(n: int) -> List<str>:\n  out: List<str> = []\n  if n > 0: return out\n  [\"x\"]\n\nfn main():\n  print(none(1).length())\n",
            "0\n",
        ),
        // An argument for a parameter declared `List<int>`.
        (
            "parameter",
            "fn count(ns: List<int>) -> int:\n  ns.length()\n\nfn main():\n  xs = []\n  print(count(xs))\n",
            "fn count(ns: List<int>) -> int:\n  ns.length()\n\nfn main():\n  xs: List<int> = []\n  print(count(xs))\n",
            "0\n",
        ),
        // `now x = x.concat(ys)` with a known `ys`.
        (
            "concat",
            "fn main():\n  ys: List<int> = [4, 5]\n  let xs = []\n  now xs = xs.concat(ys)\n  print(xs)\n",
            "fn main():\n  ys: List<int> = [4, 5]\n  let xs: List<int> = []\n  now xs = xs.concat(ys)\n  print(xs)\n",
            "[4, 5]\n",
        ),
        // A tab between the binding's tokens, read as the check reads it
        // (the edit writes the binding's text whole); a trailing comment
        // that repeats the binding stays.
        (
            "tab",
            "fn main():\n  mut xs\t= []\n  now xs.push(1)\n  print(xs)\n",
            "fn main():\n  mut xs: List<int> = []\n  now xs.push(1)\n  print(xs)\n",
            "[1]\n",
        ),
        (
            "trailing-comment",
            "fn main():\n  mut xs = [] // xs = [] on the release\n  now xs.push(1)\n  print(xs)\n",
            "fn main():\n  mut xs: List<int> = [] // xs = [] on the release\n  now xs.push(1)\n  print(xs)\n",
            "[1]\n",
        ),
        // A struct of the program's own file, by its plain name.
        (
            "own-struct",
            "struct P:\n  n: int\n\nfn main():\n  mut ps = []\n  now ps.push(P(n: 2))\n  print(ps.length())\n",
            "struct P:\n  n: int\n\nfn main():\n  mut ps: List<P> = []\n  now ps.push(P(n: 2))\n  print(ps.length())\n",
            "1\n",
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stdout) + &text(&fix.stderr);
        if !said.contains("empty-list-type") || fixed != after {
            failures.push(format!("{name}: {said}\nwrote:\n{fixed}"));
            continue;
        }
        let ran = lsc(&dir, &["run", "--dev", "main.lsc"]);
        if !ran.status.success() || text(&ran.stdout) != printed {
            failures.push(format!("{name}: run: {}{}", text(&ran.stdout), text(&ran.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The shapes the rule leaves: uses that disagree, no use that says, and a
/// binding not spelled `x = []` on its line. Each keeps its error, its help
/// promises no edit, and `lsc fix` leaves the file byte for byte.
#[test]
fn lsc_fix_leaves_an_empty_list_its_uses_do_not_name() {
    let cases = [
        (
            "disagree",
            "fn main():\n  mut xs = []\n  now xs.push(1)\n  now xs.push(\"two\")\n  print(xs.length())\n",
        ),
        ("unused", "fn main():\n  xs = []\n  print(xs.length())\n"),
        ("spaced", "fn main():\n  mut xs=[]\n  now xs.push(1)\n  print(xs)\n"),
    ];
    let mut failures = Vec::new();
    for (name, before) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        let said = text(&fix.stderr) + &text(&fix.stdout);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let checked = text(&check.stderr) + &text(&check.stdout);
        if fixed != before
            || said.contains("empty-list-type")
            || !checked.contains("cannot infer the element type of `[]`")
            || checked.contains("makes this edit")
        {
            failures.push(format!("{name}: {said}\ncheck: {checked}\nwrote:\n{fixed}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A struct from another module: the check writes its type by a text that
/// might not resolve where the binding stands, so its help names no type
/// and `lsc fix` writes nothing.
#[test]
fn lsc_fix_leaves_an_empty_list_of_another_modules_struct() {
    let main = "import m\n\nfn main():\n  mut ps = []\n  now ps.push(m.P(n: 1))\n  print(ps.length())\n";
    let dir = workspace_of("module-struct", &[("main.lsc", main), ("m/m.lsc", "pub struct P:\n  n: int\n")]);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let checked = text(&check.stderr) + &text(&check.stdout);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stderr) + &text(&fix.stdout);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert!(
        checked.contains("cannot infer the element type of `[]`")
            && !checked.contains("the later uses of")
            && !said.contains("empty-list-type")
            && fixed == main,
        "check: {checked}\nfix: {said}\nwrote:\n{fixed}"
    );
}

/// A check looks ahead only at the error it can report, and stops at the
/// first function that fails, so seventeen such lists take seventeen
/// rounds of `lsc fix`, each writing one, and every one is written.
#[test]
fn lsc_fix_writes_each_of_many_empty_lists_round_by_round() {
    let mut source = String::new();
    for k in 0..17 {
        source.push_str(&format!("fn f{k}() -> int:\n  mut xs = []\n  now xs.push({k})\n  xs.length()\n\n"));
    }
    source.push_str("fn main():\n  print(f0())\n");
    let dir = workspace("many", &source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
    assert_eq!(
        fixed.matches("mut xs: List<int> = []").count(),
        17,
        "{}{}\nwrote:\n{fixed}",
        text(&fix.stdout),
        text(&fix.stderr)
    );
}
