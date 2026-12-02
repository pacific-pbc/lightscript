//! `lsc fix`'s `missing-bang` rule (compiler/lsc/fix_missing_bang.lsc): a value whose one error is
//! `IoError`, used without `!`, as a Reader's `line` in `for line in r.lines():`, takes the `!` its
//! help names, for a name alone, in `main` or in a function whose return type already holds
//! `IoError`. Any other function keeps its error (Nov 24 2026).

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
        .join("missing-bang")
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

/// Each shape: `lsc fix` names the rule, writes exactly the `!` (and, in a
/// `main` with no return type, `main-signature`'s declaration), and the
/// program reads its lines.
#[test]
fn lsc_fix_writes_the_bang_its_help_names() {
    let cases = [
        (
            "method-in-main",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(line.trim())\n",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(line!.trim())\n",
        ),
        (
            // `pub fn main`: the same, read past its `pub`.
            "pub-main-with-no-return-type",
            "pub fn main[stdio]():\n  for line in stdio.input.reader().lines():\n    print(line.trim())\n",
            "pub fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(line!.trim())\n",
        ),
        (
            "main-with-no-return-type",
            "fn main[stdio]():\n  for line in stdio.input.reader().lines():\n    print(line.trim())\n",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(line!.trim())\n",
        ),
        (
            "value-in-main",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(shout(line))\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(shout(line!))\n",
        ),
        (
            "function-that-passes-io-error-up",
            "fn echo[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(line.trim())\n  null\n\nfn main[stdio]() -> null | IoError:\n  echo()!\n",
            "fn echo[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    print(line!.trim())\n  null\n\nfn main[stdio]() -> null | IoError:\n  echo()!\n",
        ),
        (
            "block-call",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    [\"a\"].each(): w =>\n      print(line.trim() + w)\n",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    [\"a\"].each(): w =>\n      print(line!.trim() + w)\n",
        ),
        // A block call after its call's `!`.
        (
            "bubble-block-call",
            "error struct Bad:\n  message: str\n\nfn eachOf(xs: List<str>, body: (str) -> null) -> null | Bad:\n  if xs.length() == 0: return Bad(message: \"none\")\n  for x in xs: body(x)\n  null\n\nfn main[stdio]() -> null | IoError | Bad:\n  for line in stdio.input.reader().lines():\n    eachOf([\"a\"])!: w =>\n      print(line.trim() + w)\n      null\n",
            "error struct Bad:\n  message: str\n\nfn eachOf(xs: List<str>, body: (str) -> null) -> null | Bad:\n  if xs.length() == 0: return Bad(message: \"none\")\n  for x in xs: body(x)\n  null\n\nfn main[stdio]() -> null | IoError | Bad:\n  for line in stdio.input.reader().lines():\n    eachOf([\"a\"])!: w =>\n      print(line!.trim() + w)\n      null\n",
        ),
        // A block call after `.await`, which the lexer reads as a name after `.`.
        (
            "await-block-call",
            "struct Words:\n  items: List<str>\n\n  fn load[clock](self, body: (str) -> str) -> List<str>:\n    await clock.sleepMs(0)\n    [for w in self.items: body(w)]\n\nfn main[stdio, clock]() -> null | IoError:\n  q = Words(items: [\"a\"])\n  for line in stdio.input.reader().lines():\n    got = q.load().await: w =>\n      line.trim() + w\n    print(got.join(\"\"))\n",
            "struct Words:\n  items: List<str>\n\n  fn load[clock](self, body: (str) -> str) -> List<str>:\n    await clock.sleepMs(0)\n    [for w in self.items: body(w)]\n\nfn main[stdio, clock]() -> null | IoError:\n  q = Words(items: [\"a\"])\n  for line in stdio.input.reader().lines():\n    got = q.load().await: w =>\n      line!.trim() + w\n    print(got.join(\"\"))\n",
        ),
    ];
    // Every case is checked, and each failure named, so a run shows which shapes a change breaks.
    let mut failures = Vec::new();
    for (name, before, after) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let said = text(&fix.stdout) + &text(&fix.stderr);
        if !fix.status.success() || !text(&fix.stderr).contains("missing-bang") {
            failures.push(format!("{name}: not written: {said}"));
            continue;
        }
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if fixed != after {
            failures.push(format!("{name}: wrote\n{fixed}"));
            continue;
        }
        let printed = ran(&dir, " a \nb\n").to_lowercase();
        if !(printed.contains('a') && printed.contains('b')) {
            failures.push(format!("{name}: printed {printed}"));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// An outer `if`'s `else:`, shallower than a closure in the branch before it, is no part of that
/// closure: the rule writes `line!` there. Only a closure that ends the branch before the `else:`,
/// outside brackets, reaches this; the one here is used on no later line and keeps an error of its
/// own, so this checks the edit alone, not a build.
#[test]
fn lsc_fix_writes_the_bang_after_an_outer_else() {
    let before = "fn main[stdio]() -> null | IoError:\n  c = 1 > 2\n  for line in stdio.input.reader().lines():\n    if c:\n      f = x => x + 1\n    else: print(line.trim())\n";
    let after = "fn main[stdio]() -> null | IoError:\n  c = 1 > 2\n  for line in stdio.input.reader().lines():\n    if c:\n      f = x => x + 1\n    else: print(line!.trim())\n";
    let dir = workspace("else-after-closure", before);
    let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
    let said = text(&check.stderr) + &text(&check.stdout);
    assert!(said.contains("the value may be the error `IoError`"), "{said}");
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(text(&fix.stderr).contains("missing-bang"), "{}{}", text(&fix.stdout), text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after);
}

/// A function whose return type does not hold `IoError` keeps its error and
/// its text: `!` there would give its callers a new error type. So do a
/// use in a closure's body, inline, as the closure's parameter or in an
/// `if`'s indented block there, where `!` would add the error to the
/// closure's own result and pass nothing up,
/// and a field (not a name alone). A block call's block is no closure:
/// its `!` is the caller's, and the first test writes it.
#[test]
fn lsc_fix_leaves_a_function_that_does_not_pass_io_error_up() {
    let mut failures = Vec::new();
    for (name, source) in [
        (
            "plain-function",
            "fn firstLength[stdio]() -> int:\n  for line in stdio.input.reader().lines():\n    return line.length()\n  0\n\nfn main[stdio]():\n  n <= firstLength()\n  print(n)\n",
        ),
        (
            "closure-inline",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    parts = [\"a\"].map(w => line.trim() + w)\n    print(parts.length())\n",
        ),
        (
            "closure-parameter",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    parts = [line].map(l => l.trim())\n    print(parts.length())\n",
        ),
        (
            "closure-if-block",
            "fn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    parts = [\"a\"].map(w => if w == \"a\":\n      line.trim()\n    else:\n      w\n    )\n    print(parts.length())\n",
        ),
        (
            // A method named `main` that returns nothing, as a top-level
            // `main` with no return type would: the rule leaves it, and its
            // help promises no edit, since the typer names it `Job.main`
            // (`bangFixes`: a unit return, which its `main` branch reads).
            "method-main",
            "struct Job:\n  n: int\n\n  fn main[stdio](self):\n    for line in stdio.input.reader().lines():\n      if line.length() > 3: return\n\nfn main():\n  pass\n",
        ),
        (
            "field",
            "struct Holder:\n  line: IoError | str\n\nfn main[stdio]() -> null | IoError:\n  for line in stdio.input.reader().lines():\n    h = Holder(line: line)\n    if h.line.trim() == \"x\": return null\n",
        ),
    ] {
        let dir = workspace(name, source);
        // The check's error is the one the rule writes for, so a source
        // that fails another way can't pass.
        let check = lsc(&dir, &["check", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        // Every case is checked, and each failure named, so a run shows
        // which refusals a change breaks.
        if !said.contains("the value may be the error `IoError`") {
            failures.push(format!("{name}: not the rule's error: {said}"));
        } else if said.contains("`lsc fix <file>` makes this edit") {
            // The help promises no edit the rule leaves (`bangFixes`).
            failures.push(format!("{name}: its help promises the edit: {said}"));
        } else if fix.status.success() || text(&fix.stderr).contains("missing-bang") || fixed != source {
            failures.push(format!("{name}: written: {}{}", text(&fix.stdout), text(&fix.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Case 1 for an error other than `IoError` (Nov 27 2026,
/// from a model run, where 5 programs stopped on
/// `files.isEmpty()` for a `List<str> | lsc/flags.FlagError`): the help
/// promises the edit, `lsc fix` writes the `!` (and, in `main`,
/// `main-signature` makes its return type hold the error as the file's
/// import names it), and the program then checks clean.
#[test]
fn lsc_fix_writes_the_bang_for_another_error() {
    let flags_cli = "import lsc/flags\n\nfn cli() -> flags.Command:\n  flags.command(\"count\", \"Count files.\").arg(flags.restArgs(\"files\", \"files\"))\n\n";
    let cases = [
        (
            "flag-error-in-main",
            format!("{flags_cli}fn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Help: return 2\n  if parsed is flags.FlagError: return 2\n  files = parsed.getList(\"files\")\n  if files.isEmpty(): return 1\n  0\n"),
            format!("{flags_cli}fn main[args]() -> int in 0..255 | flags.FlagError:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Help: return 2\n  if parsed is flags.FlagError: return 2\n  files = parsed.getList(\"files\")\n  if files!.isEmpty(): return 1\n  0\n"),
        ),
        (
            "flag-error-in-a-function-that-returns-it",
            format!("{flags_cli}fn count(parsed: flags.Parsed) -> int | flags.FlagError:\n  files = parsed.getList(\"files\")\n  files.length()\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    n = count(parsed) catch 0\n    if n > 0: return 1\n  0\n"),
            format!("{flags_cli}fn count(parsed: flags.Parsed) -> int | flags.FlagError:\n  files = parsed.getList(\"files\")\n  files!.length()\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    n = count(parsed) catch 0\n    if n > 0: return 1\n  0\n"),
        ),
        (
            // A `main` with no return type whose body ends in no value:
            // `main-signature` writes `-> null | flags.FlagError`.
            "flag-error-in-main-with-no-return-type",
            format!("{flags_cli}fn main[args]():\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    files = parsed.getList(\"files\")\n    print(files.length())\n"),
            format!("{flags_cli}fn main[args]() -> null | flags.FlagError:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    files = parsed.getList(\"files\")\n    print(files!.length())\n"),
        ),
        (
            "own-error-in-a-function-that-returns-it",
            "error struct Bad:\n  message: str\n\nfn size(v: str | Bad) -> int | Bad:\n  v.length()\n\nfn main():\n  print(size(\"ab\") catch 0)\n".to_string(),
            "error struct Bad:\n  message: str\n\nfn size(v: str | Bad) -> int | Bad:\n  v!.length()\n\nfn main():\n  print(size(\"ab\") catch 0)\n".to_string(),
        ),
    ];
    let mut failures = Vec::new();
    for (name, before, after) in cases {
        let dir = workspace(name, &before);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        if !said.contains("`lsc fix <file>` makes this edit") {
            failures.push(format!("{name}: its help promises no edit: {said}"));
            continue;
        }
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if !fix.status.success() || !text(&fix.stderr).contains("missing-bang") || fixed != after {
            failures.push(format!(
                "{name}: wrote\n{fixed}\nfix said: {}{}",
                text(&fix.stdout),
                text(&fix.stderr)
            ));
            continue;
        }
        let again = lsc(&dir, &["check", "--dev", "main.lsc"]);
        if !again.status.success() {
            failures.push(format!("{name}: the fixed program fails: {}", text(&again.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// Case 1 for another error leaves a function whose return type does not
/// hold the error (its callers would see a new error type), as for
/// `IoError`; unlike `IoError`, a `main` with no return type whose body
/// ends in a value, where `main-signature` writes no closing `null` for a
/// module's error; and a value that `!` would leave a union whose other
/// member lacks the method, as `str | null | Bad`, whose help shows no call
/// with `!`. No help here promises an edit.
#[test]
fn lsc_fix_leaves_another_error_it_cannot_pass_up() {
    let flags_cli = "import lsc/flags\n\nfn cli() -> flags.Command:\n  flags.command(\"count\", \"Count files.\").arg(flags.restArgs(\"files\", \"files\"))\n\n";
    let cases = [
        (
            "function-that-does-not-return-it",
            format!("{flags_cli}fn count(parsed: flags.Parsed) -> int:\n  files = parsed.getList(\"files\")\n  files.length()\n\nfn main[args]() -> int in 0..255:\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    if count(parsed) > 0: return 1\n  0\n"),
            "the value may be the error `flags.FlagError`",
        ),
        (
            // A `main` with no return type whose body ends in a value, which
            // would need a closing `null` that `main-signature` does not
            // write for a module's error: no promise, and no edit.
            "flag-error-in-main-that-ends-in-a-value",
            format!("{flags_cli}fn count(n: int) -> int:\n  n\n\nfn main[args]():\n  parsed = flags.parse(cli(), args.list())\n  if parsed is flags.Parsed:\n    files = parsed.getList(\"files\")\n    print(files.length())\n  count(1)\n"),
            "the value may be the error `flags.FlagError`",
        ),
        (
            "null-left-after-the-bang",
            "error struct Bad:\n  message: str\n\nfn size(v: str | null | Bad) -> int | Bad:\n  v.length()\n\nfn main():\n  print(size(\"ab\") catch 0)\n".to_string(),
            "the value may be the error `Bad`",
        ),
    ];
    let mut failures = Vec::new();
    for (name, source, error) in cases {
        let dir = workspace(name, &source);
        let check = lsc(&dir, &["check", "--dev", "main.lsc"]);
        let said = text(&check.stderr) + &text(&check.stdout);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        let fixed = std::fs::read_to_string(dir.join("main.lsc")).unwrap();
        if !said.contains(error) {
            failures.push(format!("{name}: not the rule's error: {said}"));
        } else if said.contains("`lsc fix <file>` makes this edit") {
            failures.push(format!("{name}: its help promises the edit: {said}"));
        } else if text(&fix.stderr).contains("missing-bang") || fixed != source {
            failures.push(format!("{name}: written: {}{}", text(&fix.stdout), text(&fix.stderr)));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}
