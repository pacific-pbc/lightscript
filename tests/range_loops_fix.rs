//! `for i in a..b:` and its kin, which lsc
//! refuses, are what agents type for a count. `lsc fix` writes each as
//! the range loop (rule `range-loops`): `a..b` and `a..<b`
//! as `a.until(b)`, `a..=b` as `a.through(b)`, in a `for` head or a list
//! comprehension's, and a start that is more than a name, a number or a
//! chain of calls in parentheses. The fixed program runs on native and on
//! node and prints the same, and needs no more fixing. A `..` in a range
//! type is no such head, and the fix leaves it.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh project folder (its `.git` makes it the root `lsc fix` logs
/// in) holding `main.lsc`.
fn project(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("range-loops-fix")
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

struct Case {
    name: &'static str,
    main: &'static str,
    fixed: &'static str,
    prints: &'static str,
}

const CASES: &[Case] = &[
    Case {
        name: "bare",
        main: "fn main[log]():\n  for i in 0..3:\n    _ <= log.out(i)\n",
        fixed: "fn main[log]():\n  for i in 0.until(3):\n    _ <= log.out(i)\n",
        prints: "0\n1\n2",
    },
    Case {
        name: "exclusive",
        main: "fn main[log]():\n  n = 3\n  for i in 1..<n:\n    _ <= log.out(i)\n",
        fixed: "fn main[log]():\n  n = 3\n  for i in 1.until(n):\n    _ <= log.out(i)\n",
        prints: "1\n2",
    },
    Case {
        name: "inclusive",
        main: "fn main[log]():\n  n = 3\n  for i in 1..=n:\n    _ <= log.out(i)\n",
        fixed: "fn main[log]():\n  n = 3\n  for i in 1.through(n):\n    _ <= log.out(i)\n",
        prints: "1\n2\n3",
    },
    Case {
        name: "underscore",
        main: "fn main[log]():\n  let k = 0\n  for _ in 0..4:\n    now k = k + 1\n  _ <= log.out(k)\n",
        fixed: "fn main[log]():\n  let k = 0\n  for _ in 0.until(4):\n    now k = k + 1\n  _ <= log.out(k)\n",
        prints: "4",
    },
    Case {
        name: "comprehension",
        main: "fn main[log]():\n  pids = [for i in 0..3: 300000 + i]\n  _ <= log.out(pids.map(p => p.text()).join(\" \"))\n",
        fixed: "fn main[log]():\n  pids = [for i in 0.until(3): 300000 + i]\n  _ <= log.out(pids.map(p => p.text()).join(\" \"))\n",
        prints: "300000 300001 300002",
    },
    Case {
        name: "sum-start",
        main: "fn main[log]():\n  a = 1\n  for i in a + 1..5:\n    _ <= log.out(i)\n",
        fixed: "fn main[log]():\n  a = 1\n  for i in (a + 1).until(5):\n    _ <= log.out(i)\n",
        prints: "2\n3\n4",
    },
    Case {
        name: "parenthesized-start",
        main: "fn main[log]():\n  a = 1\n  for i in (a + 1)..4:\n    _ <= log.out(i)\n",
        fixed: "fn main[log]():\n  a = 1\n  for i in (a + 1).until(4):\n    _ <= log.out(i)\n",
        prints: "2\n3",
    },
    Case {
        name: "negative-start",
        main: "fn main[log]():\n  for i in -1..1:\n    _ <= log.out(i)\n",
        fixed: "fn main[log]():\n  for i in (-1).until(1):\n    _ <= log.out(i)\n",
        prints: "-1\n0",
    },
    Case {
        name: "call-end",
        main: "fn main[log]():\n  xs = [5, 6]\n  for i in 0..xs.length():\n    _ <= log.out(xs[i])\n",
        fixed: "fn main[log]():\n  xs = [5, 6]\n  for i in 0.until(xs.length()):\n    _ <= log.out(xs[i])\n",
        prints: "5\n6",
    },
];

/// Each case fails `lsc check` at the `..` with the help that names the
/// range loop; `lsc fix` writes it under rule `range-loops`; the result
/// prints what it should on native and on node, and needs no more fixing.
#[test]
fn lsc_fix_writes_range_loops() {
    let lsc = Path::new(lsc_test_compiler::path());
    let node = Command::new("node").arg("--version").output().is_ok();
    let mut failures = Vec::new();
    for case in CASES {
        let directory = project(case.name, case.main);
        let check = run(lsc, &directory, &["check"]);
        let said = text(&check);
        if check.status.success()
            || !said.contains("found `..`")
            || !said.contains("a range loop is `for i in a.until(b):`")
        {
            failures.push(format!("{}: `lsc check` exited {:?}:\n{said}", case.name, check.status.code()));
            continue;
        }
        let fix = run(lsc, &directory, &["fix"]);
        let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
        if !fix.status.success() || written != case.fixed || !text(&fix).contains("range-loops") {
            failures.push(format!(
                "{}: `lsc fix` exited {:?} and wrote\n{written}\nnot\n{}\n{}",
                case.name,
                fix.status.code(),
                case.fixed,
                text(&fix)
            ));
            continue;
        }
        let mut targets = vec![vec!["run"]];
        if node {
            targets.push(vec!["run", "--target", "node"]);
        }
        for args in targets {
            let ran = run(lsc, &directory, &args);
            if !ran.status.success() || String::from_utf8_lossy(&ran.stdout).trim_end() != case.prints {
                failures.push(format!(
                    "{}: `lsc {}` of the fixed program exited {:?} and printed {:?}, not {:?}\n{}",
                    case.name,
                    args.join(" "),
                    ran.status.code(),
                    String::from_utf8_lossy(&ran.stdout),
                    case.prints,
                    String::from_utf8_lossy(&ran.stderr)
                ));
            }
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

/// A `..` outside a `for` head, here a range type written in place of an
/// expression, is no range loop: the help names the range type and the
/// loop, and `lsc fix` leaves the text and fails.
#[test]
fn lsc_fix_leaves_other_dots() {
    let lsc = Path::new(lsc_test_compiler::path());
    let main = "fn main[log]():\n  x = 0..3\n  _ <= log.out(x)\n";
    let directory = project("not-a-head", main);
    let check = run(lsc, &directory, &["check"]);
    let said = text(&check);
    assert!(!check.status.success(), "{said}");
    assert!(said.contains("`..` appears only in a range type"), "{said}");
    let fix = run(lsc, &directory, &["fix"]);
    let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    assert!(!fix.status.success(), "{}", text(&fix));
    assert_eq!(written, main);
}

/// A program's own `indices` that a `for` head's
/// `xs.indices()` reached before the built-in is an error that names the
/// plain call, never a silent switch, and `lsc fix` writes it (rule
/// `own-range-methods`): the program keeps calling its own function.
#[test]
fn lsc_fix_keeps_a_programs_own_indices() {
    let lsc = Path::new(lsc_test_compiler::path());
    let main = "fn indices(xs: List<int>) -> List<int>:\n  [for x in xs: x + 0]\n\nfn main[log]():\n  xs = [5, 6]\n  for i in xs.indices():\n    _ <= log.out(i)\n";
    let fixed = "fn indices(xs: List<int>) -> List<int>:\n  [for x in xs: x + 0]\n\nfn main[log]():\n  xs = [5, 6]\n  for i in indices(xs):\n    _ <= log.out(i)\n";
    let directory = project("own-indices", main);
    let check = run(lsc, &directory, &["check"]);
    let said = text(&check);
    assert!(!check.status.success(), "{said}");
    assert!(
        said.contains("is `List<int>`'s built-in method `indices`, not your function `indices`"),
        "{said}"
    );
    let fix = run(lsc, &directory, &["fix"]);
    let written = std::fs::read_to_string(directory.join("main.lsc")).unwrap();
    assert!(fix.status.success(), "{}", text(&fix));
    assert_eq!(written, fixed, "{}", text(&fix));
    assert!(text(&fix).contains("own-range-methods"), "{}", text(&fix));
    let ran = run(lsc, &directory, &["run"]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim_end(), "5\n6", "{}", text(&ran));
}
