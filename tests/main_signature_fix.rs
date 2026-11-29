//! `lsc fix`'s `main-signature` rule (compiler/lsc2/fix_main_signature.lsc; Nov 24 2026): `main`'s
//! declaration is written as its error's help names it. An error `!` passes up that `main` cannot
//! return is added to its return type, and a leading `int` is the exit status `int in 0..255`; the
//! program then checks and runs.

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
        .join("main-signature")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.lsc"), source).unwrap();
    dir
}

/// The exit status and standard output of the program in `dir`'s
/// main.lsc, built with `--dev`.
fn ran(dir: &Path) -> (Option<i32>, String) {
    let exe = dir.join("main");
    let build = lsc(dir, &["build", "--dev", "main.lsc", "-o", exe.to_str().unwrap()]);
    assert!(build.status.success(), "build: {}", text(&build.stderr));
    let out = Command::new(&exe).current_dir(dir).output().unwrap();
    (out.status.code(), text(&out.stdout))
}

/// Each shape the rule writes: `lsc fix` names the rule, writes exactly
/// the declaration the help named, and the program runs.
#[test]
fn lsc_fix_writes_mains_declaration_as_its_help_names() {
    let cases = [
        (
            "no-return-type",
            "fn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  print(\"b\")\n",
            "fn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  print(\"b\")\n",
            Some(0),
            "a\nb\n",
        ),
        (
            "exit-status",
            "fn main[stdio]() -> int in 0..255:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  3\n",
            "fn main[stdio]() -> int in 0..255 | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  3\n",
            Some(3),
            "a\n",
        ),
        (
            // A module's type, written as this file names it by its import (case 3).
            "module-type",
            "import lsc/regex\n\nfn main[log]():\n  r = regex.compile(\"a+\")!\n  _ <= log.out(r.matches(\"aa\"))\n",
            "import lsc/regex\n\nfn main[log]() -> null | regex.RegexError:\n  r = regex.compile(\"a+\")!\n  _ <= log.out(r.matches(\"aa\"))\n",
            Some(0),
            "true\n",
        ),
        (
            // The same under an alias.
            "module-type-alias",
            "import lsc/regex as re\n\nfn main[log]():\n  r = re.compile(\"a+\")!\n  _ <= log.out(r.matches(\"aa\"))\n",
            "import lsc/regex as re\n\nfn main[log]() -> null | re.RegexError:\n  r = re.compile(\"a+\")!\n  _ <= log.out(r.matches(\"aa\"))\n",
            Some(0),
            "true\n",
        ),
        (
            // Another top-level function's declaration (case 4); its caller,
            // `main`, already passes the error up.
            "other-function",
            "fn number(t: str) -> int:\n  int.parse(t)!\n\nfn main[log]() -> null | ParseError:\n  _ <= log.out(number(\"3\")!)\n",
            "fn number(t: str) -> int | ParseError:\n  int.parse(t)!\n\nfn main[log]() -> null | ParseError:\n  _ <= log.out(number(\"3\")!)\n",
            Some(0),
            "3\n",
        ),
        (
            "wide-int",
            "fn main() -> int:\n  print(\"a\")\n  4\n",
            "fn main() -> int in 0..255:\n  print(\"a\")\n  4\n",
            Some(4),
            "a\n",
        ),
        (
            // The bubbled value is `main`'s last line: the help asks for a
            // closing `null` too, which the rule writes.
            "last-line",
            "fn main():\n  print(\"a\")\n  int.parse(\"3\")!\n",
            "fn main() -> null | ParseError:\n  print(\"a\")\n  int.parse(\"3\")!\n  null\n",
            Some(0),
            "a\n",
        ),
        (
            // The body ends in another value.
            "ends-in-value",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  shout(\"b\")\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  shout(\"b\")\n  null\n",
            Some(0),
            "a\n",
        ),
        (
            // After a trailing comment on the last line.
            "ends-in-value-comment",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  shout(\"b\")  // done\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  shout(\"b\")  // done\n  null\n",
            Some(0),
            "a\n",
        ),
        (
            // An `if`/`else` that ends the body with a value: `null` after it, at the body's indent.
            "ends-in-block",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if true:\n    shout(\"b\")\n  else:\n    shout(\"c\")\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if true:\n    shout(\"b\")\n  else:\n    shout(\"c\")\n  null\n",
            Some(0),
            "a\n",
        ),
        (
            // A body that ends with no value needs no `null`: an `if` with no `else`,
            "ends-in-if-no-else",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if true:\n    shout(\"b\")\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if true:\n    shout(\"b\")\n",
            Some(0),
            "a\n",
        ),
        (
            // an assignment,
            "ends-in-assign",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  let n = 0\n  now n = 1\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  let n = 0\n  now n = 1\n",
            Some(0),
            "a\n",
        ),
        (
            // `pass` (a node of kind `unit`), and an `if`/`elif` chain with no final `else`,
            "ends-in-pass",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  pass\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  pass\n",
            Some(0),
            "a\n",
        ),
        (
            "ends-in-elif-no-else",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if false:\n    shout(\"b\")\n  elif true:\n    shout(\"c\")\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if false:\n    shout(\"b\")\n  elif true:\n    shout(\"c\")\n",
            Some(0),
            "a\n",
        ),
        (
            // an `if`/`else` whose branches each end in `null`,
            "ends-in-if-else-null",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if true:\n    shout(\"b\")\n    null\n  else:\n    null\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  if true:\n    shout(\"b\")\n    null\n  else:\n    null\n",
            Some(0),
            "a\n",
        ),
        (
            // `null` itself,
            "ends-in-null",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  null\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  null\n",
            Some(0),
            "a\n",
        ),
        (
            // and `return`.
            "ends-in-return",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  return null\n",
            "fn shout(s: str) -> str:\n  s.upper()\n\nfn main[stdio]() -> null | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  return null\n",
            Some(0),
            "a\n",
        ),
        (
            "wide-int-and-error",
            "fn main[stdio]() -> int:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  0\n",
            "fn main[stdio]() -> int in 0..255 | IoError:\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  0\n",
            Some(0),
            "a\n",
        ),
    ];
    for (name, before, after, status, printed) in cases {
        let dir = workspace(name, before);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("main-signature"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), after, "{name}");
        assert_eq!(ran(&dir), (status, printed.to_string()), "{name}");
    }
}

/// What the rule leaves, with its error: a method named `main` in a type's block, and a function
/// other than `main` whose help also asks for a closing `null`, which case 4 leaves; a method and a
/// generic function, whose headers case 4 leaves too.
#[test]
fn lsc_fix_leaves_other_declarations() {
    for (name, source) in [
        (
            "method-main",
            "struct Job:\n  n: int\n\n  fn main[stdio](self):\n    _ <= stdio.output.write(\"a\\n\".bytes())!\n    print(\"b\")\n\nfn main():\n  pass\n",
        ),
        (
            "not-main",
            "fn say[stdio]():\n  _ <= stdio.output.write(\"a\\n\".bytes())!\n  print(\"b\")\n\nfn main[stdio]():\n  await say()\n",
        ),
        (
            // A method's declaration (case 4 is top-level functions only).
            "method",
            "struct P:\n  s: str\n\n  fn num(self) -> int:\n    int.parse(self.s)!\n\nfn main[log]():\n  p = P(s: \"3\")\n  _ <= log.out(p.num())\n",
        ),
        (
            // A generic function's, whose header `topLevelHeader` and the
            // rule both leave.
            "generic",
            "fn first<T>(xs: List<T>, t: str) -> int:\n  _ = xs.length()\n  int.parse(t)!\n\nfn main[log]():\n  _ <= log.out(first([1], \"3\"))\n",
        ),
    ] {
        let dir = workspace(name, source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(!fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(!text(&fix.stderr).contains("main-signature"), "{name}: {}", text(&fix.stderr));
        assert!(text(&fix.stderr).contains("the function cannot return `"), "{name}: {}", text(&fix.stderr));
        // The typer promises no edit the rule leaves (`topLevelHeader`):
        // the method and generic rows' help names no `lsc fix`, and the
        // other two ask for a closing `null`, which gets no promise.
        assert!(!text(&fix.stderr).contains("`lsc fix` makes this edit"), "{name}: {}", text(&fix.stderr));
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source, "{name}");
    }
}
