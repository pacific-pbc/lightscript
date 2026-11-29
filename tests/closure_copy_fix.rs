//! A sweep of Nov 21: "a closure may capture only constants;
//! `x` is mutable" came back 12 times on 9 programs in 48 hours, each
//! fixed by hand as its help says. `lsc fix` now makes that copy (rule
//! `closure-copy`, compiler/lsc2/fix_repairs.lsc, `fxClosureCopy`):
//! `x_now = x` on a line of its own above the statement that holds the
//! closure, at its indentation, and the closure reads `x_now`. The fixed
//! program checks clean, prints what it should and needs no more fixing.
//! A `while` whose head holds the closure, a statement that doesn't
//! start its line, after only `let`, `mut`, `now` or a `(` that opens it,
//! keep the error: `lsc fix` leaves them and fails. In a program of
//! several files, the copy's line counts for its own file
//! (fix_sources.lsc, `fxSplitByEdit`).

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("closure-copy-fix")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(".git")).unwrap();
    std::fs::write(directory.join("main.lsc"), text).unwrap();
    directory
}

fn run(compiler: &Path, directory: &Path, args: &[&str]) -> Output {
    Command::new(compiler).args(args).arg("main.lsc").current_dir(directory).output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr)
}

/// One program, the text `lsc fix` writes, and what that prints.
struct Case {
    name: &'static str,
    source: &'static str,
    fixed: &'static str,
    prints: &'static str,
}

const CASES: &[Case] = &[
    // The help test's own shape: a `mut` list read in a `filter`.
    Case {
        name: "filter",
        source: "fn main():\n  mut seen: List<int> = []\n  now seen.push(2)\n  xs = [1, 2, 3]\n  kept = xs.filter(x => not seen.contains(x))\n  print(kept)\n",
        fixed: "fn main():\n  mut seen: List<int> = []\n  now seen.push(2)\n  xs = [1, 2, 3]\n  seen_now = seen\n  kept = xs.filter(x => not seen_now.contains(x))\n  print(kept)\n",
        prints: "[1, 3]",
    },
    // In an `if` head inside a `for` body, the sweep's first example's
    // shape: the copy goes in the body, so each time round it reads the
    // binding as the loop left it.
    Case {
        name: "if-in-loop",
        source: "fn main():\n  let limit = 0\n  let hits = 0\n  for n in [1, 2, 3]:\n    now limit = n\n    if [1, 2, 3].any(x => x == limit): now hits = hits.add(1, saturate)\n  print(hits)\n",
        fixed: "fn main():\n  let limit = 0\n  let hits = 0\n  for n in [1, 2, 3]:\n    now limit = n\n    limit_now = limit\n    if [1, 2, 3].any(x => x == limit_now): now hits = hits.add(1, saturate)\n  print(hits)\n",
        prints: "3",
    },
    // A read inside an f-string in the closure.
    Case {
        name: "f-string",
        source: "fn main():\n  let prefix = \"a\"\n  now prefix = \"b\"\n  names = [\"x\", \"y\"].map(n => f'${prefix}-${n}')\n  print(names)\n",
        fixed: "fn main():\n  let prefix = \"a\"\n  now prefix = \"b\"\n  prefix_now = prefix\n  names = [\"x\", \"y\"].map(n => f'${prefix_now}-${n}')\n  print(names)\n",
        prints: "[\"b-x\", \"b-y\"]",
    },
    // A name the function already uses: the copy takes the next free one.
    Case {
        name: "taken-name",
        source: "fn main():\n  seen_now = 5\n  let seen = 2\n  now seen = 3\n  kept = [1, 3].filter(x => x != seen)\n  print(kept.length().add(seen_now, saturate))\n",
        fixed: "fn main():\n  seen_now = 5\n  let seen = 2\n  now seen = 3\n  seen_now2 = seen\n  kept = [1, 3].filter(x => x != seen_now2)\n  print(kept.length().add(seen_now, saturate))\n",
        prints: "6",
    },
    // A `let` statement: the parser places its node at the name, after `let`.
    Case {
        name: "let",
        source: "fn main():\n  let limit = 1\n  now limit = 2\n  xs = [1, 2, 3]\n  let kept = xs.filter(x => x > limit)\n  print(kept)\n",
        fixed: "fn main():\n  let limit = 1\n  now limit = 2\n  xs = [1, 2, 3]\n  limit_now = limit\n  let kept = xs.filter(x => x > limit_now)\n  print(kept)\n",
        prints: "[3]",
    },
    // A `mut` statement.
    Case {
        name: "mut",
        source: "fn main():\n  let limit = 1\n  now limit = 2\n  mut kept = [1, 2, 3].filter(x => x > limit)\n  now kept.push(9)\n  print(kept)\n",
        fixed: "fn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  mut kept = [1, 2, 3].filter(x => x > limit_now)\n  now kept.push(9)\n  print(kept)\n",
        prints: "[3, 9]",
    },
    // A `now` statement in a `for` body: the copy is made each time round.
    Case {
        name: "now",
        source: "fn main():\n  let limit = 0\n  let total = 0\n  for n in [1, 2]:\n    now limit = n\n    now total = total.add([1, 2, 3].filter(x => x > limit).length(), saturate)\n  print(total)\n",
        fixed: "fn main():\n  let limit = 0\n  let total = 0\n  for n in [1, 2]:\n    now limit = n\n    limit_now = limit\n    now total = total.add([1, 2, 3].filter(x => x > limit_now).length(), saturate)\n  print(total)\n",
        prints: "3",
    },
    // A call statement.
    Case {
        name: "call",
        source: "fn main():\n  let limit = 1\n  now limit = 2\n  print([1, 2, 3].filter(x => x > limit))\n",
        fixed: "fn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  print([1, 2, 3].filter(x => x > limit_now))\n",
        prints: "[3]",
    },
    // A closure in a closure: the copy goes above the outer one's statement.
    Case {
        name: "nested",
        source: "fn main():\n  let limit = 1\n  now limit = 2\n  ys = [1, 2, 3]\n  kept = [1, 2, 3].filter(x => ys.any(y => y == x and y > limit))\n  print(kept)\n",
        fixed: "fn main():\n  let limit = 1\n  now limit = 2\n  ys = [1, 2, 3]\n  limit_now = limit\n  kept = [1, 2, 3].filter(x => ys.any(y => y == x and y > limit_now))\n  print(kept)\n",
        prints: "[3]",
    },
    // A parameter the body never reads takes `limit_now`: the copy takes the
    // next free name, where a search of the body alone wrote a clash.
    Case {
        name: "param-taken",
        source: "fn pick(limit_now: int) -> List<int>:\n  let limit = 1\n  now limit = 2\n  [1, 2, 3].filter(x => x > limit)\n\nfn main():\n  print(pick(5))\n",
        fixed: "fn pick(limit_now: int) -> List<int>:\n  let limit = 1\n  now limit = 2\n  limit_now2 = limit\n  [1, 2, 3].filter(x => x > limit_now2)\n\nfn main():\n  print(pick(5))\n",
        prints: "[3]",
    },
    // A binding declared in a block function's block: the copy stays in that block, where the binding is.
    Case {
        name: "block-scoped",
        source: "fn count(xs: List<int>, body: (int) -> bool) -> int:\n  let n = 0\n  for x in xs:\n    if body(x): now n = n.add(1, saturate)\n  n\n\nfn main():\n  hits = count([1, 2]): x =>\n    let y = x\n    now y = y.add(1, saturate)\n    [3].any(z => z > y)\n  print(hits)\n",
        fixed: "fn count(xs: List<int>, body: (int) -> bool) -> int:\n  let n = 0\n  for x in xs:\n    if body(x): now n = n.add(1, saturate)\n  n\n\nfn main():\n  hits = count([1, 2]): x =>\n    let y = x\n    now y = y.add(1, saturate)\n    y_now = y\n    [3].any(z => z > y_now)\n  print(hits)\n",
        prints: "1",
    },
    // A tuple binding: its node is at its `(`, so the statement starts its
    // line.
    Case {
        name: "tuple-bind",
        source: "fn main():\n  let limit = 1\n  now limit = 2\n  (kept, n) = ([1, 2, 3].filter(x => x > limit), 1)\n  print(kept)\n",
        fixed: "fn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  (kept, n) = ([1, 2, 3].filter(x => x > limit_now), 1)\n  print(kept)\n",
        prints: "[3]",
    },
    // A statement that opens with a group: the group's node is the
    // expression inside its `(`, so the `(` stands before the statement's
    // first node, as `let` does.
    Case {
        name: "group",
        source: "fn main():\n  let limit = 1\n  now limit = 2\n  (print([1, 2, 3].filter(x => x > limit)))\n",
        fixed: "fn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  (print([1, 2, 3].filter(x => x > limit_now)))\n",
        prints: "[3]",
    },
];

/// Each case is the error with its help line naming `lsc fix`; `lsc fix`
/// writes the copy under rule `closure-copy`; the result prints what it
/// should and needs no more fixing.
#[test]
fn lsc_fix_copies_a_captured_mutable_binding() {
    let lsc = Path::new(lsc_test_compiler::path());
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(case.name, case.source);
        let check = run(lsc, &directory, &["check", "--dev"]);
        let said = text(&check);
        if check.status.success()
            || !said.contains("a closure may capture only constants;")
            || !said.contains("`lsc fix` makes the copy")
        {
            failures.push(format!("{}: `lsc check` exited {:?}:\n{said}", case.name, check.status.code()));
            continue;
        }
        let fix = run(lsc, &directory, &["fix"]);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if !fix.status.success() || written != case.fixed || !text(&fix).contains("closure-copy") {
            failures.push(format!(
                "{}: `lsc fix` exited {:?} and wrote\n{written}\nnot\n{}\n{}",
                case.name,
                fix.status.code(),
                case.fixed,
                text(&fix)
            ));
            continue;
        }
        let ran = run(lsc, &directory, &["run", "--dev"]);
        if !ran.status.success() || String::from_utf8_lossy(&ran.stdout).trim_end() != case.prints {
            failures.push(format!(
                "{}: the fixed program exited {:?} and printed {:?}, not {:?}\n{}",
                case.name,
                ran.status.code(),
                String::from_utf8_lossy(&ran.stdout),
                case.prints,
                String::from_utf8_lossy(&ran.stderr)
            ));
        }
        let again = run(lsc, &directory, &["fix", "--check"]);
        if !again.status.success() {
            failures.push(format!(
                "{}: a second `lsc fix --check` exited {:?}",
                case.name,
                again.status.code()
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// A function that keeps another error after its copy: `lsc fix` writes
/// the copy, reports the other error at its line in the written file (7,
/// its 6 moved down by the copy), counts the copy in the summary for the
/// function it sets aside, and fails.
#[test]
fn lsc_fix_leaves_a_function_with_another_error() {
    let lsc = Path::new(lsc_test_compiler::path());
    let source = "fn main():\n  let limit = 1\n  now limit = 2\n  kept = [1, 2, 3].filter(x => x > limit)\n  print(kept)\n  bad: int = \"s\"\n";
    let fixed = "fn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  kept = [1, 2, 3].filter(x => x > limit_now)\n  print(kept)\n  bad: int = \"s\"\n";
    let directory = project("other-error", source);
    let fix = run(lsc, &directory, &["fix"]);
    let said = text(&fix);
    assert!(
        !fix.status.success() && said.contains("main.lsc:7:14: error: expected `int`, found `str`"),
        "{said}"
    );
    assert!(said.contains("but wrote 1 copy of a captured binding there"), "{said}");
    assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), fixed, "{said}");
}

/// Copies in two functions, the second below the first: the first copy
/// moves the second function's lines down a line, and `lsc fix` still
/// places the second copy right.
#[test]
fn lsc_fix_copies_in_two_functions() {
    let lsc = Path::new(lsc_test_compiler::path());
    let source = "fn first():\n  let a = 1\n  now a = 2\n  print([1, 2, 3].filter(x => x > a))\n\nfn main():\n  let b = 1\n  now b = 3\n  print([1, 2, 3, 4].filter(x => x > b))\n  first()\n";
    let fixed = "fn first():\n  let a = 1\n  now a = 2\n  a_now = a\n  print([1, 2, 3].filter(x => x > a_now))\n\nfn main():\n  let b = 1\n  now b = 3\n  b_now = b\n  print([1, 2, 3, 4].filter(x => x > b_now))\n  first()\n";
    let directory = project("two-functions", source);
    let fix = run(lsc, &directory, &["fix"]);
    let said = text(&fix);
    assert!(fix.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), fixed, "{said}");
    let ran = run(lsc, &directory, &["run", "--dev"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[4]\n[3]\n", "{}", text(&ran));
}

/// A copy in `main` and a type error in a later function: `lsc fix` keeps
/// the copy, sets the later function aside, reports its error at its line
/// in the written file (9, its 8 moved down by the copy), counts the copy
/// among its edits (the summary's "there" counts only what it wrote in
/// the function it sets aside) and fails.
#[test]
fn lsc_fix_counts_a_copy_beside_a_function_it_sets_aside() {
    let lsc = Path::new(lsc_test_compiler::path());
    let source = "fn main():\n  let limit = 1\n  now limit = 2\n  kept = [1, 2, 3].filter(x => x > limit)\n  print(kept)\n\nfn later() -> int:\n  bad: int = \"s\"\n  bad\n";
    let fixed = "fn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  kept = [1, 2, 3].filter(x => x > limit_now)\n  print(kept)\n\nfn later() -> int:\n  bad: int = \"s\"\n  bad\n";
    let directory = project("set-aside", source);
    let fix = run(lsc, &directory, &["fix"]);
    let said = text(&fix);
    assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), fixed, "{said}");
    assert!(said.contains("main.lsc:9:14: error: expected `int`, found `str`"), "{said}");
    assert!(!fix.status.success(), "{said}");
    assert!(said.contains("closure-copy at 1 place"), "{said}");
    assert!(said.contains("made 1 edit in 1 file"), "{said}");
    assert!(!said.contains("copy of a captured binding there"), "{said}");
}

/// A program of two files, with an `import`: `lsc fix` makes the copy in
/// each, and the line it adds counts for the file it is in alone
/// (fix_sources.lsc, `fxSplitByEdit`), so each file is written whole, with
/// the module's lines where they were and the program's last line kept.
/// Before, it refused: a copy cut back by the old line counts moved a line
/// into the next file and dropped the program's last.
/// The language lead's design, Nov 22: about 80% of these errors in a week of
/// lsc's logs were in programs of several files.
#[test]
fn lsc_fix_copies_in_a_program_of_several_files() {
    let lsc = Path::new(lsc_test_compiler::path());
    let main = "import util\n\nfn main():\n  let limit = 1\n  now limit = 2\n  kept = [1, 2, 3].filter(x => x > limit)\n  print(kept)\n  print(util.above([4, 5, 6]))\n";
    let util = "pub fn above(xs: List<int>) -> List<int>:\n  let floor = 4\n  now floor = 5\n  xs.filter(x => x >= floor)\n";
    let main_fixed = "import util\n\nfn main():\n  let limit = 1\n  now limit = 2\n  limit_now = limit\n  kept = [1, 2, 3].filter(x => x > limit_now)\n  print(kept)\n  print(util.above([4, 5, 6]))\n";
    let util_fixed = "pub fn above(xs: List<int>) -> List<int>:\n  let floor = 4\n  now floor = 5\n  floor_now = floor\n  xs.filter(x => x >= floor_now)\n";
    let directory = project("several-files", main);
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util).unwrap();
    let fix = run(lsc, &directory, &["fix"]);
    let said = text(&fix);
    assert!(fix.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), main_fixed, "{said}");
    assert_eq!(std::fs::read_to_string(directory.join("util/util.lsc")).unwrap(), util_fixed, "{said}");
    let again = run(lsc, &directory, &["fix", "--check"]);
    assert!(again.status.success(), "{}", text(&again));
    let ran = run(lsc, &directory, &["run", "--dev"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[3]\n[5, 6]\n", "{}", text(&ran));
}

/// A copy in the first file and a counter's step, with its note, in the
/// second: the note is placed by the second file's start after the copy,
/// so it names the step's own line there (fix_sources.lsc, `fxPlacesOf`),
/// not the line under it.
#[test]
fn lsc_fix_places_a_note_in_the_file_after_a_copy() {
    let lsc = Path::new(lsc_test_compiler::path());
    let main = "import util\n\nfn main():\n  let limit = 1\n  now limit = 2\n  kept = [1, 2, 3].filter(x => x > limit)\n  print(kept)\n  print(util.count())\n";
    let util = "pub fn count() -> int:\n  let runs = 0\n  while true:\n    now runs = runs + 1\n    if runs > 2: break\n  runs\n";
    let directory = project("note-after-copy", main);
    std::fs::create_dir_all(directory.join("util")).unwrap();
    std::fs::write(directory.join("util/util.lsc"), util).unwrap();
    let fix = run(lsc, &directory, &["fix"]);
    let said = text(&fix);
    assert!(fix.status.success(), "{said}");
    assert!(
        std::fs::read_to_string(directory.join("main.lsc")).unwrap().contains("  limit_now = limit\n"),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(directory.join("util/util.lsc")).unwrap(),
        util.replace("runs + 1", "runs.add(1, saturate)"),
        "{said}"
    );
    assert!(said.contains("util/util.lsc:4: note: `runs.add(1, saturate)`"), "{said}");
    let ran = run(lsc, &directory, &["run", "--dev"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "[3]\n3\n", "{}", text(&ran));
}

/// A `while` whose head holds the closure, which reads the head again each
/// time round, and a statement after `if c:` on its line: `lsc fix` leaves
/// the text and fails with the error.
#[test]
fn lsc_fix_leaves_a_while_head_and_a_statement_mid_line() {
    let lsc = Path::new(lsc_test_compiler::path());
    for (name, source) in [
        (
            "while-head",
            "fn main():\n  let limit = 0\n  while [1, 2, 3].any(x => x > limit):\n    now limit = limit.add(1, saturate)\n  print(limit)\n",
        ),
        (
            "mid-line",
            "fn main():\n  let limit = 1\n  now limit = 2\n  if limit > 0: print([1, 2, 3].filter(x => x > limit))\n",
        ),
    ] {
        let directory = project(name, source);
        let fix = run(lsc, &directory, &["fix"]);
        let said = text(&fix);
        assert!(
            !fix.status.success() && said.contains("a closure may capture only constants"),
            "{name}: {said}"
        );
        assert_eq!(std::fs::read_to_string(directory.join("main.lsc")).unwrap(), source, "{name}");
    }
}
