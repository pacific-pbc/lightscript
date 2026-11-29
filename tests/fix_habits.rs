//! `lsc fix`'s rewrites of five habits from other languages
//! (compiler/lsc2/fix_habits.lsc): `error struct E` with no body,
//! `let (a, b) = t`, `return error E(...)`, `let x: T` with no value, and
//! `import lsc/log` in a file that reads only the `log` capability. Each
//! error promises the edit, `lsc fix` makes it under its rule, and the
//! program then builds and prints what it meant; a case the rule leaves
//! keeps its error with no promise (lsc-tune's 112 failing Qwen programs,
//! Nov 28 2026).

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
        .join("fix-habits")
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

/// Each habit: the check promises the edit, `lsc fix` writes exactly it
/// under its rule, and the program runs.
#[test]
fn lsc_fix_rewrites_each_habit_and_the_program_runs() {
    let cases = [
        (
            "empty-error-struct",
            "error struct NotFound\n\nfn find(k: int) -> int | NotFound:\n  if k < 0: return NotFound()\n  k\n\nfn main():\n  print(find(-1) is NotFound)\n",
            "error struct NotFound {}\n\nfn find(k: int) -> int | NotFound:\n  if k < 0: return NotFound()\n  k\n\nfn main():\n  print(find(-1) is NotFound)\n",
            "true\n",
        ),
        (
            "empty-error-struct",
            "pub(package) error struct NotFound\n\nfn find(k: int) -> int | NotFound:\n  if k < 0: return NotFound()\n  k\n\nfn main():\n  print(find(-1) is NotFound)\n",
            "pub(package) error struct NotFound {}\n\nfn find(k: int) -> int | NotFound:\n  if k < 0: return NotFound()\n  k\n\nfn main():\n  print(find(-1) is NotFound)\n",
            "true\n",
        ),
        (
            "let-tuple",
            "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  let (base, rest) = pair(3)\n  print(f'${base} ${rest}')\n",
            "fn pair(t: int) -> (int, int):\n  (t, 4)\n\nfn main():\n  (base, rest) = pair(3)\n  print(f'${base} ${rest}')\n",
            "3 4\n",
        ),
        (
            "return-error",
            "error struct Bad {\n  msg: str\n}\n\nfn f(x: int) -> int | Bad:\n  if x < 0: return error Bad(msg: \"neg\")\n  x\n\nfn main():\n  print(f(-1) is Bad)\n",
            "error struct Bad {\n  msg: str\n}\n\nfn f(x: int) -> int | Bad:\n  if x < 0: return Bad(msg: \"neg\")\n  x\n\nfn main():\n  print(f(-1) is Bad)\n",
            "true\n",
        ),
        (
            "bare-let",
            "fn main():\n  let total: int\n  total = 3\n  now total = 7\n  print(total)\n",
            "fn main():\n  let total: int = 3\n  now total = 7\n  print(total)\n",
            "7\n",
        ),
        (
            "log-capability-import",
            "import lsc/log\n\nfn main[log]():\n  _ <= log.out(\"hi\")\n",
            "\nfn main[log]():\n  _ <= log.out(\"hi\")\n",
            "hi\n",
        ),
    ];
    for (rule, before, after, printed) in cases {
        let dir = workspace(rule, before);
        let check = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{rule}: {said}");
        assert!(said.contains("`lsc fix <file>` makes this edit"), "{rule}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = text(&fix.stdout) + &text(&fix.stderr);
        assert!(fix.status.success(), "{rule}: {fixed}");
        assert!(fixed.contains(&format!("{rule} at 1 place")), "{rule}: {fixed}");
        let written = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        // `lsc fix` formats what it writes; the rule's edit is what matters.
        assert_eq!(written.trim_start(), after.trim_start(), "{rule}");
        assert_eq!(ran(&dir), printed, "{rule}");
    }
}

/// What a rule leaves keeps its error, with no promise and no edit.
#[test]
fn lsc_fix_leaves_each_habit_it_cannot_rewrite() {
    let cases = [
        // A later `now` assigns a name, which a tuple bind cannot take.
        ("let-tuple", "fn main():\n  let (a, b) = (1, 2)\n  now a = 3\n  print(a + b)\n"),
        // The first set is in a branch.
        ("bare-let", "fn main():\n  let x: int\n  if true:\n    x = 1\n  else:\n    x = 2\n  print(x)\n"),
        // The first mention reads it.
        ("bare-let", "fn main():\n  let x: int\n  print(x)\n  x = 1\n"),
        // The file reads an item of lsc/log.
        (
            "log-capability-import",
            "import lsc/log\n\nfn main[log]():\n  l = log.new()\n  _ <= log.out(\"hi\")\n",
        ),
    ];
    for (rule, source) in cases {
        let dir = workspace(&format!("{rule}-kept"), source);
        let check = lsc(&dir, &["check", "--no-fix", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        assert!(!check.status.success(), "{rule}: {said}");
        assert!(!said.contains("`lsc fix <file>` makes this edit"), "{rule}: {said}");
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = text(&fix.stdout) + &text(&fix.stderr);
        assert!(!fixed.contains(&format!("{rule} at")), "{rule}: {fixed}");
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{rule}");
    }
}
