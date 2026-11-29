//! `lsc fix`'s `reader-lines` rule (compiler/lsc2/fix_reader_lines.lsc):
//! `while line <:= r.readLine():`, which does not compile, as `readLine()`
//! ends with `End` and `<:=` tests for `null`, is `for line in r.lines():`
//! (lsc-tune's replay on lsc-a8ae6bb0, Nov 24 2026: 15 programs).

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
        .join("reader-lines")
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

/// A named Reader and a Reader made in the head: `lsc fix` writes the
/// `for` under its rule, and the program reads every line.
#[test]
fn lsc_fix_writes_a_readline_loop_as_a_for_over_lines() {
    for (name, head) in [
        ("named", "  reader = stdio.input.reader()\n  while line <:= reader.readLine():\n"),
        ("inline", "  while line <:= stdio.input.reader().readLine():\n"),
    ] {
        let source = format!(
            "fn main[stdio]() -> null | IoError:\n  let n = 0\n{head}    print(line!)\n    now n = n.add(1, saturate)\n  print(n)\n"
        );
        let dir = workspace(name, &source);
        let fix = lsc(&dir, &["fix", "main.lsc"]);
        assert!(fix.status.success(), "{name}: {}{}", text(&fix.stdout), text(&fix.stderr));
        assert!(text(&fix.stderr).contains("reader-lines"), "{name}: {}", text(&fix.stderr));
        let want =
            source.replace("while line <:= reader.readLine():", "for line in reader.lines():").replace(
                "while line <:= stdio.input.reader().readLine():",
                "for line in stdio.input.reader().lines():",
            );
        assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), want, "{name}");
        assert_eq!(ran(&dir, "a\nb\n"), "a\nb\n2\n", "{name}");
    }
}

/// A head with more after the call, as `while line <:= r.readLine() and
/// n < 3:`, keeps its error and its text.
#[test]
fn lsc_fix_leaves_any_other_head() {
    let source = "fn main[stdio]() -> null | IoError:\n  let n = 0\n  reader = stdio.input.reader()\n  while (line <:= reader.readLine()) and n < 3:\n    now n = n.add(1, saturate)\n  print(n)\n";
    let dir = workspace("other", source);
    let fix = lsc(&dir, &["fix", "main.lsc"]);
    assert!(!text(&fix.stderr).contains("reader-lines"), "{}", text(&fix.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("main.lsc")).unwrap(), source);
}
