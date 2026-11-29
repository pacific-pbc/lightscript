//! `lsc fix`'s `reassign-now` rule (compiler/lsc2/fix_reassign.lsc): a
//! reassignment of a `let` binding written as Python writes it, `n = v`,
//! takes the `now` its error names, at its line's start or after a block
//! head's `:`, a block call's block among them. A second `let` and a field
//! keep their error (Nov 24 2026).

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
        .join("reassign-now")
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

/// Each shape: `lsc fix` names the rule, writes exactly the `now`, and the
/// program prints what Python's reassignment would.
#[test]
fn lsc_fix_writes_now_on_a_reassignment() {
    let cases = [
        (
            "own-line",
            "fn main():\n  let n = 0\n  for v in [3, 5, 2]:\n    n = v\n  print(n)\n",
            "fn main():\n  let n = 0\n  for v in [3, 5, 2]:\n    now n = v\n  print(n)\n",
            "2\n",
        ),
        (
            "after-if-head",
            "fn main():\n  let best = 0\n  for v in [3, 5, 2]:\n    if v > best: best = v\n  print(best)\n",
            "fn main():\n  let best = 0\n  for v in [3, 5, 2]:\n    if v > best: now best = v\n  print(best)\n",
            "5\n",
        ),
        (
            "after-elif-head",
            "fn main():\n  let word = \"a\"\n  for v in [1, 2]:\n    if v == 1: pass\n    elif v == 2: word = \"b\"\n  print(word)\n",
            "fn main():\n  let word = \"a\"\n  for v in [1, 2]:\n    if v == 1: pass\n    elif v == 2: now word = \"b\"\n  print(word)\n",
            "b\n",
        ),
        (
            "block-call",
            "fn main():\n  let total = 0\n  [1, 2, 3].each(): x =>\n    total = total.add(x, saturate)\n  print(total)\n",
            "fn main():\n  let total = 0\n  [1, 2, 3].each(): x =>\n    now total = total.add(x, saturate)\n  print(total)\n",
            "6\n",
        ),
        // A block call after its call's `!`.
        (
            "bubble-block-call",
            "error struct Bad:\n  message: str\n\nfn eachOf(xs: List<int>, body: (int) -> null) -> null | Bad:\n  if xs.length() == 0: return Bad(message: \"none\")\n  for x in xs: body(x)\n  null\n\nfn main() -> null | Bad:\n  let total = 0\n  eachOf([1, 2, 3])!: x =>\n    total = total.add(x, saturate)\n    null\n  print(total)\n",
            "error struct Bad:\n  message: str\n\nfn eachOf(xs: List<int>, body: (int) -> null) -> null | Bad:\n  if xs.length() == 0: return Bad(message: \"none\")\n  for x in xs: body(x)\n  null\n\nfn main() -> null | Bad:\n  let total = 0\n  eachOf([1, 2, 3])!: x =>\n    now total = total.add(x, saturate)\n    null\n  print(total)\n",
            "6\n",
        ),
        // A block call after `.await`, which the lexer reads as a name after
        // `.` (a case that shares fix_in_closure.lsc).
        (
            "await-block-call",
            "struct Nums:\n  items: List<int>\n\n  fn each[clock](self, body: (int) -> null):\n    await clock.sleepMs(0)\n    for n in self.items: body(n)\n\nfn main[clock]():\n  let total = 0\n  q = Nums(items: [1, 2, 3])\n  q.each().await: n =>\n    total = total.add(n, saturate)\n    null\n  print(total)\n",
            "struct Nums:\n  items: List<int>\n\n  fn each[clock](self, body: (int) -> null):\n    await clock.sleepMs(0)\n    for n in self.items: body(n)\n\nfn main[clock]():\n  let total = 0\n  q = Nums(items: [1, 2, 3])\n  q.each().await: n =>\n    now total = total.add(n, saturate)\n    null\n  print(total)\n",
            "6\n",
        ),
    ];
    for (name, before, after, printed) in cases {
        let dir = workspace(name, before);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(said.contains("is already declared; use `now"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("reassign-now"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
        assert_eq!(ran(&dir, ""), printed, "{name}");
    }
}

/// An outer `if`'s `else:`, shallower than a closure in the branch before
/// it, is no part of that closure: the rule writes `now` there. Only a closure on the line right before the `else:` reaches
/// this, and such a closure, used on no later line, keeps an error of its
/// own, so this checks the edit alone, not a build.
#[test]
fn lsc_fix_writes_now_after_an_outer_else() {
    let before =
        "fn main():\n  let n = 0\n  c = n == 0\n  if c:\n    f = x => x + 1\n  else: n = 1\n  print(n)\n";
    let after =
        "fn main():\n  let n = 0\n  c = n == 0\n  if c:\n    f = x => x + 1\n  else: now n = 1\n  print(n)\n";
    let dir = workspace("else-after-closure", before);
    let check = lsc(&dir, &["check", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("is already declared; use `now"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(text(&fix.stderr).contains("reassign-now"), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
}

/// Each refusal keeps its error and its text, and the rule does not fire:
/// a second `let` (which may mean a new value), a statement in an `if` in
/// a closure's body, on its line or in its indented `if` or `else` block,
/// whose captures may not change. Each asserts
/// the check's own error first, so a source that fails another way can't
/// pass. A field is `index-field-now`'s (below).
#[test]
fn lsc_fix_leaves_what_is_not_a_plain_reassignment() {
    for (name, source) in [
        ("second-let", "fn main():\n  let n = 0\n  let n = 1\n  print(n)\n"),
        (
            "closure-if",
            "fn main():\n  let best = 0\n  seen = [3, 5].map(x => if x > 0: best = x else: x)\n  print(seen.length() + best)\n",
        ),
        (
            "closure-if-block",
            "fn main():\n  let best = 0\n  seen = [3, 5].map(x => if x > 0:\n    best = x\n    x\n  else:\n    x\n  )\n  print(seen.length() + best)\n",
        ),
        (
            "closure-else-block",
            "fn main():\n  let best = 0\n  seen = [3, 5].map(x => if x > 5:\n    x\n  else:\n    best = x\n    x\n  )\n  print(seen.length() + best)\n",
        ),
    ] {
        let dir = workspace(name, source);
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(said.contains("is already declared; use `now"), "{name}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("reassign-now"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}

/// A field assigned without `now` is not this rule's: `reassign-now` does
/// not fire there, and `index-field-now` (tests/fix_index_field_now.rs)
/// writes the `now`.
#[test]
fn a_field_gets_its_now_from_index_field_now() {
    let source =
        "struct Counter:\n  n: int\n\nfn main():\n  let c = Counter(n: 0)\n  c.n = 1\n  print(c.n)\n";
    let dir = workspace("field", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    let said = text(&fix.stderr);
    assert!(!said.contains("reassign-now"), "{said}");
    assert!(said.contains("index-field-now"), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("main.lsc")).unwrap(),
        "struct Counter:\n  n: int\n\nfn main():\n  let c = Counter(n: 0)\n  now c.n = 1\n  print(c.n)\n"
    );
}
